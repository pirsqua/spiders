//! What leads from one screen to the next: carries out what someone picked in
//! the menu, and follows what happens online.

use crate::address::Address;
use crate::comfort::Comfort;
use crate::controls::{Device, Pick, Push, Seats};
use crate::couch;
use crate::hands::{Hands, Knob};
use crate::menu::{Ahead, Behind, Goal, Item, Menu, Order, Press, Screen};
use crate::online::{How, Now, Online, Plan};
use crate::picks::Picks;
use crate::watch::Watching;
use crate::way_back::WayBack;
use crate::{Clock, Options, Session};
use crate::{again, recording, reload_files, replays, restart, watch_screen};
use bevy::prelude::*;
use sim::{Look, ModifierPick, WeaponPicks};
use sound::bank::{SEATS, Sound};
use sound::mixer::Play;
use std::path::Path;

/// How many spiders there are before anybody has joined.
const TO_START_WITH: usize = 2;

/// After somebody sat down, a press that says "go on" doesn't count for this
/// long, in seconds. People like to press twice, and others want to join too.
const TIME_TO_JOIN: f32 = 0.6;

/// When a match ends or a lobby opens by itself, people still press the buttons
/// that they've just played with. Those don't count for this long, in seconds.
const TIME_TO_LOOK: f32 = 1.0;

/// The map is there right after everyone said "go on". Somebody else's press for
/// that doesn't begin the match, for this long, in seconds.
const TIME_FOR_MAP: f32 = 0.4;

/// Carries out what people press, and lets the menu answer with a sound.
pub fn use_menu(
    mut session: ResMut<Session>,
    mut seats: ResMut<Seats>,
    options: Res<Options>,
    clock: Res<Clock>,
    mut hands: Hands,
    mut exit: MessageWriter<AppExit>,
) {
    let (session, seats) = (&mut *session, &mut *seats);
    let before = Answer::new(&session.menu, seats);
    let presses = follow_presses(session, seats, &options, &clock, &mut hands, &mut exit);
    if let Some(play) = before.sound(&Answer::new(&session.menu, seats), &presses) {
        session.speaker.play(play);
    }
}

/// Everything that a press in the menu can change.
#[derive(PartialEq)]
struct Answer {
    screen: Screen,
    seats: usize,
    /// What's lit, written, picked or turned up.
    small: (Option<Item>, String, String, u8),
    picks: (Vec<Look>, Vec<String>, Vec<Pick>),
    bots: (usize, String),
    modifiers: Vec<ModifierPick>,
    weapons: WeaponPicks,
    wins: u32,
    comfort: Comfort,
}

impl Answer {
    fn new(menu: &Menu, seats: &Seats) -> Self {
        let texts = (menu.name.clone(), menu.address.clone());
        let small = (menu.lit(), texts.0, texts.1, menu.volume);
        let picks = (seats.wishes(), seats.swords(), seats.picking());
        let bots = (menu.bot_count(), menu.bots.skill.clone());
        let (modifiers, weapons) = (menu.modifiers.clone(), menu.weapons.clone());
        let (screen, seats) = (menu.screen().clone(), seats.devices.len());
        let (wins, comfort) = (menu.wins(), menu.comfort);
        Answer { screen, seats, small, picks, bots, modifiers, weapons, wins, comfort }
    }

    /// Only for what somebody did. When a screen comes up by itself, it's silent.
    fn sound(&self, after: &Answer, presses: &[Press]) -> Option<Play> {
        let goes_back = presses.contains(&Press::Back);
        if after.seats > self.seats {
            // Everybody has the same note as later in the match.
            let higher = SEATS[(after.seats - 1) % SEATS.len()];
            return Some(Play { higher, ..Play::new(Sound::Join) });
        }
        let sound = match () {
            () if presses.is_empty() || self == after => return None,
            () if goes_back => Sound::MenuBack,
            () if self.screen != after.screen => Sound::MenuChoose,
            () => Sound::MenuMove,
        };
        Some(Play::new(sound))
    }
}

/// Returns what was pressed.
fn follow_presses(
    session: &mut Session,
    seats: &mut Seats,
    options: &Options,
    clock: &Clock,
    hands: &mut Hands,
    exit: &mut MessageWriter<AppExit>,
) -> Vec<Press> {
    // Whatever somebody presses to skip the last knockout means nothing else.
    let is_skipping = again::skip(session, hands.pressed());
    let knobs = if is_skipping { Vec::new() } else { hands.knobs() };
    let skips_result = knobs.iter().any(|(_, knob)| *knob == Knob::Start);
    let before = session.menu.screen().clone();
    follow_online(session, options.demo, skips_result);
    session.screen_for += clock.seconds;
    if *session.menu.screen() != before {
        session.screen_for = 0.0;
    }

    let before = session.menu.screen().clone();
    let presses = hands.presses(&before, session.menu.is_typing());
    session.tool = hands.tool();
    seats.quiet_for += clock.seconds;
    let mut interrupted = seats.notice(&hands.pads());
    interrupted |= hands.lost_focus();
    if before == Screen::Closed {
        // Nobody comes to end the pause of a demo.
        let interrupted = interrupted && !options.demo;
        follow_match(session, seats, &presses, &knobs, interrupted);
        return presses.into_iter().map(|(_, press)| press).collect();
    }
    if is_joining(&before)
        || matches!(
            before,
            Screen::Map(Ahead::Match)
                | Screen::Modifiers(Ahead::Match)
                | Screen::Weapons(Ahead::Match)
        )
    {
        seats.forget_lost();
    }
    let pressed = presses.iter().map(|(_, press)| press.clone()).collect();
    for (device, press) in presses {
        session.menu.people = seats.devices.len();
        let goes_on = matches!(press, Press::Confirm { .. } | Press::Start);
        if goes_on && session.screen_for < TIME_TO_LOOK {
            continue;
        }
        if is_joining(&before) && joins_or_leaves(session, seats, device, &press) {
            continue;
        }
        if matches!(before, Screen::Lobby(_)) && picks_in_lobby(session, seats, device, &press) {
            continue;
        }
        // Whoever plays with something else from now on says so with it.
        if goes_on && seats.take_over(device) {
            continue;
        }
        match session.menu.press(press) {
            None => {}
            Some(Order::Quit) => {
                exit.write(AppExit::Success);
            }
            Some(Order::BackToMatch) => go_back_in(session, seats, device),
            Some(order) => carry_out(order, session, seats),
        }
        // They count at once, and in the lobby everybody sees them right away.
        let Menu { modifiers, weapons, wins_needed, .. } = &session.menu;
        let Picks { modifiers: old, weapons: old_weapons, wins_needed: old_wins, .. } =
            &session.picks;
        if (modifiers, weapons, wins_needed) != (old, old_weapons, old_wins) {
            session.picks.modifiers.clone_from(modifiers);
            session.picks.weapons.clone_from(weapons);
            session.picks.wins_needed = *wins_needed;
            keep_picks(session, seats);
        }
        match session.menu.screen() {
            Screen::Map(Ahead::Match) if before != Screen::Map(Ahead::Match) => {
                session.screen_for = TIME_TO_LOOK - TIME_FOR_MAP;
            }
            // The light begins on the one that everybody sees.
            Screen::Map(Ahead::Lobby) if matches!(before, Screen::Lobby(_)) => {
                session.menu.pick_maps(&session.picks.maps);
            }
            _ => {}
        }
        // Whoever goes back starts over, also with who plays.
        if is_joining(&before) && matches!(session.menu.screen(), Screen::Start | Screen::Form(_)) {
            seats.clear();
        }
        // The next press was meant for the old screen.
        if *session.menu.screen() != before {
            break;
        }
    }
    session.menu.people = seats.devices.len();
    pressed
}

/// The screens where people say with what they play.
fn is_joining(screen: &Screen) -> bool {
    matches!(screen, Screen::JoinHere | Screen::Players(_))
}

/// The first press takes a seat, and the next one goes on. Going back is also how
/// someone who joined by accident gets out again. Says whether that was all this
/// press did.
fn joins_or_leaves(
    session: &mut Session,
    seats: &mut Seats,
    device: Device,
    press: &Press,
) -> bool {
    // Up and down are for a player's own picks. So the light may still be where the
    // mouse left it, and that's not what they mean.
    let goes_on = matches!(press, Press::Confirm { .. } | Press::Start);
    if goes_on && seats.devices.contains(&device) {
        session.menu.press(Press::Point(0));
    }
    let is_lit = matches!(session.menu.lit(), Some(Item::Connect | Item::StartHere));
    let choices = &session.menu.choices;
    match press {
        Press::Confirm { .. } | Press::Start if is_lit => {
            let joins = seats.take(device);
            if joins {
                session.menu.note = None;
                session.menu.bots.sit_down(seats.devices.len());
            }
            joins || seats.quiet_for < TIME_TO_JOIN
        }
        Press::Back => seats.leave(device),
        Press::Up => seats.push(device, Push::Up, choices),
        Press::Down => seats.push(device, Push::Down, choices),
        Press::Left => seats.push(device, Push::Sideways(-1), choices),
        Press::Right => seats.push(device, Push::Sideways(1), choices),
        // Anybody may, so everybody's own stick stays for their own picks.
        Press::Erase | Press::Type('x' | 'X') if *session.menu.screen() == Screen::JoinHere => {
            session.menu.turn_bots(1);
            true
        }
        Press::Upper | Press::Type('y' | 'Y') if *session.menu.screen() == Screen::JoinHere => {
            session.menu.turn_skill(1);
            true
        }
        _ => false,
    }
}

/// In the lobby, left and right are for everybody's own head, color or sword, and X
/// says for which of them. Says whether that was all this press did.
fn picks_in_lobby(session: &mut Session, seats: &mut Seats, device: Device, press: &Press) -> bool {
    let Some(player) = seats.seat_of(device) else { return false };
    let by = match press {
        Press::Left => -1,
        Press::Right => 1,
        // On a gamepad, X is what deletes a letter elsewhere.
        Press::Erase | Press::Type('x' | 'X') => {
            seats.next_pick(player);
            return true;
        }
        _ => return false,
    };
    // Nobody can take a color that's too close to somebody's on another computer.
    let lobby = session.online.as_ref().and_then(Online::looks);
    let (looks, first) = lobby.unwrap_or_else(|| (seats.looks(), 0));
    seats.turn(player, by, &session.menu.choices, &looks, first + player);
    keep_picks(session, seats);
    true
}

/// What's picked now counts for the match and for the next time, and online for the
/// others too.
fn keep_picks(session: &mut Session, seats: &mut Seats) {
    session.picks.swords = seats.swords();
    seats.last_swords.clone_from(&session.picks.swords);
    session.picks.looks = seats.wishes();
    seats.last_looks.clone_from(&session.picks.looks);
    if let Some(remembered) = &mut session.remembered {
        remembered.keep_picks(&session.picks);
    }
    if let Some(online) = &mut session.online {
        online.pick(&session.picks);
    }
    if let Some(plan) = &mut session.plan {
        // For the next match in the same lobby.
        plan.picks = session.picks.clone();
    }
}

/// What people press while there's no menu, and what isn't for their spider.
fn follow_match(
    session: &mut Session,
    seats: &mut Seats,
    presses: &[(Device, Press)],
    knobs: &[(Device, Knob)],
    interrupted: bool,
) {
    let wants_menu = knobs.iter().any(|(_, knob)| *knob == Knob::Menu);
    if let Some(watching) = &mut session.watching {
        for (_, press) in presses.iter().filter(|(device, _)| *device != Device::KeyboardAndMouse) {
            watch_screen::push(watching, press);
        }
        if wants_menu || watching.wants_to_leave {
            session.watching = None;
            session.clear_stage();
            session.menu.show(Screen::Replays);
        }
    } else if let Some(online) = &session.online {
        let is_playing = online.is_playing();
        for (device, knob) in knobs {
            let says_so = matches!(knob, Knob::Jump | Knob::Start);
            if says_so && seats.take_over(*device) {
                continue;
            }
            match knob {
                // The match goes on meanwhile, so it only asks.
                Knob::Start | Knob::Menu if is_playing => session.menu.show(Screen::Leave),
                Knob::Menu => return leave(session, seats),
                _ => {}
            }
        }
    } else if session.game.by_script {
        if wants_menu {
            leave(session, seats);
        }
    } else if let Some(order) = couch::follow(session, seats, knobs, interrupted) {
        carry_out(order, session, seats);
    }
}

fn carry_out(order: Order, session: &mut Session, seats: &mut Seats) {
    match order {
        // These take more than what's in here.
        Order::Quit | Order::BackToMatch => {}
        Order::PlayHere | Order::Connect(_) if seats.devices.is_empty() => {
            session.menu.note = Some("Press A on a gamepad, or Space, to say who plays.".into());
        }
        Order::PlayHere | Order::Restart => play_here(session, seats),
        Order::TakeMap => {
            if let Some(map) = session.menu.choices.maps.get(session.menu.map) {
                session.picks.maps.clone_from(&map.maps);
                keep_picks(session, seats);
            }
            session.menu.back_to_lobby();
        }
        Order::PickAgain => {
            show_a_fight(session);
            session.menu.show(Screen::JoinHere);
        }
        Order::OneMore => {
            if let Some(device) = seats.newcomer.take() {
                seats.take(device);
                session.menu.bots.sit_down(seats.devices.len());
            }
            play_here(session, seats);
        }
        Order::GoOn => couch::go_on(session),
        Order::Connect(goal) => {
            keep_picks(session, seats);
            connect_from_menu(session, goal, seats.devices.len());
        }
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

/// Begins a match on this screen, with everyone who has a seat.
fn play_here(session: &mut Session, seats: &mut Seats) {
    let people = seats.devices.len();
    session.menu.people = people;
    let bots = session.menu.bot_count();
    if let Some(map) = session.menu.choices.maps.get(session.menu.map) {
        if people + bots > map.most_players {
            let note = format!("Only {} can start there.", map.most_players);
            session.menu.note = Some(note);
            return;
        }
        session.picks.maps.clone_from(&map.maps);
        session.picks.modifiers.clone_from(&session.menu.modifiers);
        session.picks.weapons.clone_from(&session.menu.weapons);
        session.picks.wins_needed = session.menu.wins_needed;
        session.picks.bots = session.menu.bots.clone();
        keep_picks(session, seats);
    }
    session.game.paused = false;
    // Someone who plays alone and wants no bots gets a second spider to practice on.
    if !restart(session, people.max(TO_START_WITH - bots.min(1)), bots) {
        // The mistake is on the screen. Nobody should end up in the fight behind the menu.
        return;
    }
    session.menu.show(Screen::Closed);
    // Buttons that are still down belong to the last match, or to the menu.
    seats.let_go();
    if !seats.lost().is_empty() {
        couch::pause(session);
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

/// Back to the start, with a fight between nobody behind the menu.
fn leave(session: &mut Session, seats: &mut Seats) {
    match session.online.take() {
        Some(mut online) => {
            online.leave(true);
            keep_way_back(session, online.way_back);
        }
        None => show_a_fight(session),
    }
    session.menu.can_go_back = way_back(session).is_some();
    seats.clear();
    session.menu.show(Screen::Start);
}

/// The one between nobody that goes on behind the menu.
fn show_a_fight(session: &mut Session) {
    session.game.paused = false;
    session.game.slow_motion = false;
    restart(session, TO_START_WITH, 0);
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
    let picks = session.picks.clone();
    connect(
        session,
        Plan { how, name, players, picks, seed: 0, again: false, back: None, settings: default() },
    );
}

/// Into the last online match, if that could still be running.
pub fn way_back(session: &Session) -> Option<&WayBack> {
    session.remembered.as_ref()?.way_back.as_ref().filter(|way| way.is_fresh())
}

fn keep_way_back(session: &mut Session, way_back: Option<WayBack>) {
    if let Some(remembered) = &mut session.remembered {
        remembered.keep_way_back(way_back);
    }
}

/// Somebody was in an online match, and the game was closed. Whoever asks for the way
/// back has the first seat there. The other ones are like those whose gamepad is gone, so
/// the next press on another device takes one.
fn go_back_in(session: &mut Session, seats: &mut Seats, device: Device) {
    let Some(way) = way_back(session).cloned() else { return };
    let opener = way.ticket.addresses.first().copied().flatten();
    let how = match opener.map(|address| Address::read(&address.to_string())) {
        Some(Ok(address)) => How::Join(address),
        // Nobody has an address for themselves, so that's whoever opened it.
        _ => How::Open { port: way.port },
    };
    seats.clear();
    seats.take(device);
    seats.keep_free(way.players);
    connect(
        session,
        Plan {
            how,
            name: session.menu.name.clone(),
            players: way.players,
            picks: session.picks.clone(),
            seed: 0,
            again: true,
            back: Some(way.ticket),
            settings: default(),
        },
    );
}

/// The same again: the opener opens, the others join, and all of them meet in
/// the same lobby.
fn connect_again(session: &mut Session) {
    let Some(plan) = session.plan.clone() else { return };
    let have_played = session.online.as_ref().is_some_and(Online::has_played);
    // Unless there's still a match to get back into.
    let still_runs = session.online.as_ref().filter(|online| online.nobody_answered());
    let back = still_runs.and_then(|online| Some(online.way_back.as_ref()?.ticket.clone()));
    connect(session, Plan { again: plan.again || have_played, back, ..plan });
}

fn connect(session: &mut Session, plan: Plan) {
    // The old match has to let go of the port first.
    let mut way_back = way_back(session).cloned();
    if let Some(mut old) = session.online.take() {
        old.leave(true);
        way_back = old.way_back;
    }
    session.plan = Some(plan.clone());
    // Files that were saved during the last match count from now on.
    reload_files(session);
    if let Some(problem) = &session.problem {
        let why = format!("There's a mistake in a data file. Fix it and try again.\n{problem}");
        return session.menu.show(Screen::Over(why));
    }
    session.seed += 1;
    let picks = plan.picks.fit(session.game.data());
    let plan = Plan { seed: session.seed, picks, ..plan };
    let screen = match plan.back {
        Some(_) => Screen::Returning,
        None => Screen::Lobby(goal(&plan)),
    };
    let data = session.game.data().clone();
    let mut online = Online::start(plan, data, &session.folder.home());
    online.way_back = way_back;
    session.online = Some(online);
    session.menu.show(screen);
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
    if let Some(remembered) = &mut session.remembered {
        remembered.keep_way_back(online.way_back.clone());
    }
    if online.is_done(skip_result) {
        return connect_again(session);
    }
    // Nobody is there to press the button in a demo.
    if demo && online.is_lobby_quiet() {
        online.start_match();
    }
    let screen = match online.now() {
        // The others may come and go meanwhile.
        Now::Lobby(_)
            if matches!(
                session.menu.screen(),
                Screen::Map(Ahead::Lobby)
                    | Screen::Modifiers(Ahead::Lobby)
                    | Screen::Weapons(Ahead::Lobby)
            ) =>
        {
            return;
        }
        Now::LookingUp | Now::Lobby(_) | Now::Checking => Screen::Lobby(goal(&online.plan)),
        // The match goes on behind these.
        Now::Playing
            if matches!(session.menu.screen(), Screen::Leave | Screen::Comfort(Behind::Leave)) =>
        {
            return;
        }
        Now::Waiting(_) if *session.menu.screen() == Screen::Comfort(Behind::Leave) => return,
        Now::Playing => Screen::Closed,
        Now::Waiting(_) => Screen::Waiting,
        Now::Returning(_) => Screen::Returning,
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
        online.leave(false);
        if let Some(recording) = online.recording() {
            recording.finish_and_wait();
        }
    }
}
