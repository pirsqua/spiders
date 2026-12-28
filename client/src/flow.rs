//! What leads from one screen to the next: carries out what someone picked in
//! the menu, and follows what happens online.

use crate::address::Address;
use crate::controls::Seats;
use crate::hands::Hands;
use crate::menu::{Goal, Item, Order, Press, Screen};
use crate::online::{How, Now, Online, Plan};
use crate::watch::Watching;
use crate::{Options, Session, recording, reload_files, replays, restart};
use bevy::prelude::*;
use std::path::Path;

/// How many spiders there are before anybody has joined.
const TO_START_WITH: usize = 2;

pub fn use_menu(
    mut session: ResMut<Session>,
    mut seats: ResMut<Seats>,
    options: Res<Options>,
    mut hands: Hands,
    mut exit: MessageWriter<AppExit>,
) {
    let session = &mut *session;
    follow_online(session, options.demo, hands.want_to_go_on());

    let before = session.menu.screen().clone();
    let presses = hands.presses(session.menu.is_typing());
    if before == Screen::Closed {
        let leaves_replay = session.watching.as_ref().is_some_and(|it| it.wants_to_leave);
        if hands.want_menu() || leaves_replay {
            ask_or_leave(session, &mut seats);
        }
        return;
    }
    for (device, press) in presses {
        // The first press takes a seat, and the next one goes on.
        let picks = matches!(press, Press::Confirm { .. });
        if picks && session.menu.lit() == Some(Item::Connect) && seats.take(device) {
            session.menu.note = None;
            continue;
        }
        match session.menu.press(press) {
            None => {}
            Some(Order::Quit) => {
                exit.write(AppExit::Success);
            }
            Some(order) => carry_out(order, session, &mut seats),
        }
        // Going back is also how someone who joined by accident gets out again.
        if matches!(before, Screen::Players(_)) && matches!(session.menu.screen(), Screen::Form(_))
        {
            seats.clear();
        }
        // The next press was meant for the old screen.
        if *session.menu.screen() != before {
            break;
        }
    }
}

fn carry_out(order: Order, session: &mut Session, seats: &mut Seats) {
    match order {
        Order::Quit => {}
        Order::PlayHere => {
            seats.clear();
            restart(session, TO_START_WITH);
            session.menu.show(Screen::Closed);
        }
        Order::Connect(_) if seats.devices.is_empty() => {
            session.menu.note = Some("Press Space, or A on a gamepad, to say who plays.".into());
        }
        Order::Connect(goal) => connect_from_menu(session, goal, seats.devices.len()),
        Order::StartMatch => {
            if let Some(online) = &mut session.online {
                online.start_match();
            }
        }
        Order::Again => connect_again(session),
        Order::ListReplays => list_replays(session),
        Order::Watch(number) => {
            if let Some(entry) = session.menu.replays.get(number) {
                let path = entry.path.clone();
                watch(session, &path);
            }
        }
        Order::Leave => leave(session, seats),
    }
}

pub fn list_replays(session: &mut Session) {
    let folder = session.folder.beside(recording::FOLDER);
    // The whole path, because people have to find it.
    let shown = std::path::absolute(&folder).unwrap_or(folder.clone());
    session.menu.show_replays(replays::find(&folder), shown);
}

/// Shows a replay, or says in the list why that's not possible.
pub fn watch(session: &mut Session, path: &Path) {
    match Watching::open(path) {
        Ok(watching) => {
            session.watching = Some(watching);
            session.clear_stage();
            session.menu.show(Screen::Closed);
        }
        Err(problem) => {
            eprintln!("{}: {problem}", path.display());
            session.menu.note = Some(problem);
        }
    }
}

/// Someone wants out of a running match, or back from a replay to the list.
fn ask_or_leave(session: &mut Session, seats: &mut Seats) {
    if session.watching.take().is_some() {
        session.clear_stage();
        return session.menu.show(Screen::Replays);
    }
    match &session.online {
        Some(online) if online.is_playing() => session.menu.show(Screen::Leave),
        _ => leave(session, seats),
    }
}

/// Back to the start, with a fight between nobody behind the menu.
fn leave(session: &mut Session, seats: &mut Seats) {
    match session.online.take() {
        Some(mut online) => online.leave(),
        None => {
            session.game.paused = false;
            session.game.slow_motion = false;
            restart(session, TO_START_WITH);
        }
    }
    seats.clear();
    session.menu.show(Screen::Start);
}

/// Opens or joins a match with what's in the menu.
pub fn connect_from_menu(session: &mut Session, goal: Goal, players: usize) {
    let how = match goal {
        Goal::Open => How::Open { port: session.menu.port },
        Goal::Join => match Address::read(&session.menu.address) {
            Ok(address) => How::Join(address),
            Err(problem) => {
                session.menu.show(Screen::Form(Goal::Join));
                session.menu.note = Some(problem);
                return;
            }
        },
    };
    let name = session.menu.name.clone();
    if let Some(remembered) = &mut session.remembered {
        remembered.keep(&name, &session.menu.address);
    }
    connect(session, Plan { how, name, players, seed: 0, again: false, settings: default() });
}

/// The same again: the opener opens, the others join, and all of them meet in
/// the same lobby.
fn connect_again(session: &mut Session) {
    let Some(plan) = session.plan.clone() else { return };
    let have_played = session.online.as_ref().is_some_and(Online::has_played);
    connect(session, Plan { again: plan.again || have_played, ..plan });
}

fn connect(session: &mut Session, plan: Plan) {
    // The old match has to let go of the port first.
    if let Some(mut old) = session.online.take() {
        old.leave();
    }
    session.plan = Some(plan.clone());
    // Files that were saved during the last match count from now on.
    reload_files(session);
    if let Some(problem) = &session.problem {
        let why = format!("There's a mistake in a data file. Fix it and try again.\n{problem}");
        return session.menu.show(Screen::Over(why));
    }
    session.seed += 1;
    let plan = Plan { seed: session.seed, ..plan };
    let goal = goal(&plan);
    let data = session.game.data().clone();
    session.online = Some(Online::start(plan, data, &session.folder.home()));
    session.menu.show(Screen::Lobby(goal));
}

fn goal(plan: &Plan) -> Goal {
    match plan.how {
        How::Open { .. } => Goal::Open,
        How::Join(_) => Goal::Join,
    }
}

/// Shows the screen that fits to what happens online.
fn follow_online(session: &mut Session, demo: bool, skip_result: bool) {
    let Some(online) = &mut session.online else { return };
    if online.is_done(skip_result) {
        return connect_again(session);
    }
    // Nobody is there to press the button in a demo.
    if demo && online.is_lobby_quiet() {
        online.start_match();
    }
    let screen = match online.now() {
        Now::LookingUp | Now::Lobby(_) | Now::Checking => Screen::Lobby(goal(&online.plan)),
        Now::Playing if *session.menu.screen() == Screen::Leave => Screen::Leave,
        Now::Playing => Screen::Closed,
        Now::Over(why) => Screen::Over(why.into()),
    };
    session.menu.show(screen);
}

/// Someone closes the window in the middle of it. The others shouldn't have to
/// find that out by waiting, and the replay gets its last seconds.
pub fn say_goodbye(mut session: ResMut<Session>, mut exits: MessageReader<AppExit>) {
    if exits.read().count() == 0 {
        return;
    }
    if let Some(recording) = &mut session.game.recording {
        recording.finish_and_wait();
    }
    if let Some(online) = &mut session.online {
        online.leave();
        if let Some(recording) = online.recording() {
            recording.finish_and_wait();
        }
    }
}
