//! Whole evenings without a window: gamepads that don't exist go through menus
//! and matches, on one screen and between two computers. Everything from the
//! messages of the driver on is the real game.

use crate::comfort::Amount;
use crate::controls::{Device, Seats};
use crate::files::DataFolder;
use crate::hints::Tool;
use crate::menu::{Ahead, Behind, Goal, Item, Screen};
use crate::neon::Eye;
use crate::online::Now;
use crate::picks::{BotPicks, Picks};
use crate::pretend::{Driver, PretendPads};
use crate::remembered::Remembered;
use crate::speaker::Speaker;
use crate::way_back::WayBack;
use crate::{Options, Session, add_rules, again, start};
use bevy::clipboard::Clipboard;
use bevy::ecs::system::SystemState;
use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::CursorMoved;
use harness::bots::Bot;
use harness::control::{Pad, PadButton};
use harness::looks::{HEADS, head_name};
use sim::{Buttons, Level, ModifierPick, Phase};
use sound::bank::Sound;
use sound::mixer::Order;
use std::path::{Path, PathBuf};
use std::time::Duration;

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// A computer with the game on it. Its folder is gone after the test.
pub struct Computer {
    pub app: App,
    pads: PretendPads,
    pub home: PathBuf,
}

impl Drop for Computer {
    fn drop(&mut self) {
        // The last match may still be on its way to the disk.
        if let Some(mut recording) = self.session_mut().game.recording.take() {
            recording.finish_and_wait();
        }
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

impl Computer {
    /// One round wins a match here, so that nobody has to wait for long.
    pub fn new(name: &str) -> Self {
        let home = std::env::temp_dir().join(format!("evening-{}-{name}", std::process::id()));
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), &home.join("data"));
        let options = Options::default();
        let mut session = start(&options).unwrap();
        session.folder = DataFolder::at(home.join("data"));
        session.remembered = None;
        session.picks = Picks::default();
        // Whatever the game next to these files remembers is from somebody's real evening.
        session.menu.pick_maps(&Picks::default().maps);
        session.menu.weapons = Picks::default().weapons;
        session.menu.wins_needed = None;
        // Alone, one would fight a bot, and that ends some matches early. Who wants to see
        // one asks for it.
        session.menu.bots = BotPicks { wanted: Some(0), ..BotPicks::default() };
        let skills = session.skills.names();
        session.menu.offer_skills(skills);
        session.menu.name = name.into();
        session.menu.address.clear();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .init_resource::<Clipboard>()
            .add_message::<CursorMoved>();
        app.world_mut().spawn(Window::default());
        app.world_mut().spawn((Camera::default(), GlobalTransform::default(), Eye));
        add_rules(&mut app, session, options);
        let mut computer = Computer { app, pads: PretendPads::default(), home };
        computer.change_feel("wins_needed = 7", "wins_needed = 1");
        computer.wait(0.5);
        computer
    }

    pub fn session(&self) -> &Session {
        self.app.world().resource::<Session>()
    }

    pub fn session_mut(&mut self) -> Mut<'_, Session> {
        self.app.world_mut().resource_mut::<Session>()
    }

    pub fn seats(&self) -> &Seats {
        self.app.world().resource::<Seats>()
    }

    pub fn screen(&self) -> &Screen {
        self.session().menu.screen()
    }

    fn frame(&self) -> u32 {
        self.session().shown().sim().frame()
    }

    pub fn picture(&mut self) {
        self.app.update();
    }

    pub fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            self.picture();
        }
    }

    /// Someone holds a gamepad like this from now on. Nothing pulls it out.
    pub fn hold(&mut self, number: usize, pad: Option<Pad>) {
        self.pads.hold(number, pad);
        let world = self.app.world_mut();
        let mut state = SystemState::<Driver>::new(world);
        self.pads.send(&mut state.get_mut(world).unwrap());
        state.apply(world);
        self.picture();
    }

    pub fn plug_in(&mut self, number: usize) {
        self.hold(number, Some(Pad::default()));
    }

    pub fn pull_out(&mut self, number: usize) {
        self.hold(number, None);
    }

    pub fn tap(&mut self, number: usize, button: PadButton) {
        self.hold(number, Some(Pad { hold: vec![button], ..Pad::default() }));
        self.plug_in(number);
    }

    /// Moves the light to an item and picks it.
    pub fn pick(&mut self, number: usize, item: Item) {
        for _ in 0..50 {
            if self.session().menu.lit() == Some(item) {
                return self.tap(number, PadButton::A);
            }
            let is_keypad = self.session().menu.keypad_width().is_some();
            self.tap(number, if is_keypad { PadButton::Right } else { PadButton::Down });
        }
        panic!("{item:?} isn't on {:?}", self.screen());
    }

    fn change_feel(&mut self, from: &str, to: &str) {
        let path = self.home.join("data/feel.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(&path, text.replace(from, to)).unwrap();
        // The game asks when a file was saved, and tests are quick.
        self.session_mut().folder.forget();
    }

    /// Two people sit down with these gamepads and begin.
    fn begin_here(&mut self, numbers: &[usize]) {
        self.pick(numbers[0], Item::PlayHere);
        for number in numbers {
            self.tap(*number, PadButton::A);
        }
        self.wait(1.0);
        self.tap(numbers[0], PadButton::Start);
        assert_eq!(*self.screen(), Screen::Map(Ahead::Match));
        self.wait(0.5);
        self.tap(numbers[0], PadButton::Start);
        assert_eq!(*self.screen(), Screen::Closed);
    }

    /// What a bot would do with a gamepad.
    fn let_bot_play(&mut self, bot: &mut Bot, number: usize, player: usize) {
        let shown = self.session().shown();
        let input = bot.next(&shown.view(), &shown.sim().solids(), player);
        let buttons = [
            (Buttons::JUMP, PadButton::LB),
            (Buttons::WEB, PadButton::RB),
            (Buttons::USE, PadButton::RT),
        ];
        let held = buttons.iter().filter(|(button, _)| input.holds(*button));
        let hold = held.map(|(_, button)| *button).collect();
        let webs = input.holds(Buttons::WEB);
        let walk = sim::Vec2::new(f32::from(input.move_x), f32::from(input.move_y)) / 127.0;
        let left = if webs { input.web_direction() } else { walk };
        self.hold(number, Some(Pad { hold, left, right: input.aim_direction() }));
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (path, to) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &to);
        } else {
            std::fs::copy(path, to).unwrap();
        }
    }
}

#[test]
fn an_evening_on_one_couch() {
    let mut couch = Computer::new("couch");
    assert_eq!(couch.session().tool, Tool::Keyboard);
    couch.plug_in(0);
    couch.plug_in(1);
    assert_eq!(couch.session().tool, Tool::Xbox, "nobody has used anything yet");

    // The press that opens a screen does nothing on it.
    couch.tap(0, PadButton::A);
    assert_eq!((couch.screen(), couch.seats().devices.len()), (&Screen::JoinHere, 0));
    couch.tap(0, PadButton::Start);
    couch.tap(0, PadButton::A);
    assert_eq!(*couch.screen(), Screen::JoinHere, "a second press at once isn't meant so");
    couch.tap(1, PadButton::A);
    couch.tap(1, PadButton::B);
    assert_eq!((couch.screen(), couch.seats().devices.len()), (&Screen::JoinHere, 1));
    couch.tap(1, PadButton::A);
    couch.wait(1.0);
    // Someone without a seat goes back, and next time everyone joins again.
    couch.tap(6, PadButton::B);
    assert_eq!((couch.screen(), couch.seats().devices.len()), (&Screen::Start, 0));
    couch.pick(0, Item::PlayHere);
    couch.tap(0, PadButton::A);
    couch.tap(1, PadButton::A);
    couch.wait(1.0);
    couch.tap(0, PadButton::A);
    // Both said "go on" at the same time, and that was all they said.
    couch.tap(1, PadButton::A);
    assert_eq!(*couch.screen(), Screen::Map(Ahead::Match));
    couch.wait(0.5);

    // The button that begins the match is still down when it runs.
    let held = Pad { hold: vec![PadButton::A], ..Pad::default() };
    couch.hold(0, Some(held));
    assert_eq!(couch.session().game.players(), 2);
    couch.wait(0.9);
    let at = |couch: &Computer| couch.session().shown().view().spiders[0].at;
    let start = at(&couch);
    for _ in 0..60 {
        couch.picture();
        assert!((at(&couch) - start).length() < 0.1, "it jumped");
    }
    assert_eq!(couch.session().game.phase(), Phase::Fight);

    // Bots play with the gamepads until somebody has won.
    let mut bots = [Bot::new(1), Bot::new(2)];
    for _ in 0..60 * 120 {
        for (player, bot) in bots.iter_mut().enumerate() {
            couch.let_bot_play(bot, player, player);
        }
        if matches!(couch.session().game.phase(), Phase::MatchOver { .. }) {
            break;
        }
    }
    assert!(matches!(couch.session().game.phase(), Phase::MatchOver { .. }));
    couch.plug_in(0);
    couch.tap(0, PadButton::Start);
    assert!(couch.session().over_for > 0.0, "the result stays for a moment");
    couch.wait(1.5);
    couch.plug_in(7);
    couch.tap(7, PadButton::A);
    couch.tap(0, PadButton::Start);
    assert_eq!((couch.session().game.players(), couch.frame() < 10), (3, true));

    couch.tap(0, PadButton::Select);
    couch.pick(1, Item::LeaveMatch);
    assert_eq!((couch.screen(), couch.seats().devices.len()), (&Screen::Start, 0));
    // The match has been written down, and one can watch it.
    couch.wait(0.5);
    couch.pick(1, Item::Replays);
    assert!(!couch.session().menu.replays.is_empty());
    couch.tap(1, PadButton::A);
    assert!(couch.session().watching.is_some());
    couch.wait(3.0);
    let before = couch.frame();
    couch.tap(1, PadButton::Left);
    assert!(couch.frame() < before);
    couch.tap(1, PadButton::B);
    assert_eq!(*couch.screen(), Screen::Replays);
}

/// Who plays which seat, as it looks: people have names, and bots a head of their own.
fn heads(couch: &Computer) -> Vec<&'static str> {
    let (shown, players) = (couch.session().shown(), couch.session().game.players());
    (0..players).map(|player| head_name(shown.looks().head(player))).collect()
}

#[test]
fn somebody_alone_fights_bots_and_a_late_friend_takes_the_seat_of_one() {
    let mut couch = Computer::new("bots");
    // Bots are quick, and a match that's over has other rules.
    couch.change_feel("wins_needed = 1", "wins_needed = 7");
    couch.session_mut().menu.bots.wanted = None;
    (0..2).for_each(|number| couch.plug_in(number));
    couch.pick(0, Item::PlayHere);
    couch.tap(0, PadButton::A);
    couch.wait(1.0);
    // Alone, there's one without asking. Here it's two, and they get better.
    assert_eq!(couch.session().menu.bot_count(), 1);
    couch.tap(0, PadButton::X);
    assert_eq!(couch.session().menu.bots.skill, "Normal");
    couch.tap(1, PadButton::Y);
    assert_eq!((couch.session().menu.bot_count(), couch.seats().devices.len()), (2, 1));
    couch.tap(0, PadButton::A);
    couch.wait(0.5);
    couch.tap(0, PadButton::A);
    assert_eq!((couch.screen(), heads(&couch)), (&Screen::Closed, vec!["alien", "bot", "bot"]));
    let places = |couch: &Computer| -> Vec<sim::Vec2> {
        let view = couch.session().game.sim().view();
        view.spiders.iter().map(|spider| spider.at).collect()
    };
    let before = places(&couch);
    let mut moved = [false; 3];
    for _ in 0..8 {
        couch.wait(0.5);
        for (moved, (now, before)) in moved.iter_mut().zip(places(&couch).iter().zip(&before)) {
            *moved |= (*now - *before).length() > 1.0;
        }
    }
    assert_eq!(moved[1..], [true, true], "the bots play");

    // A stray press doesn't end a bot's fight. Somebody who means it gets the seat.
    let color = couch.session().shown().looks().color(1);
    couch.tap(1, PadButton::A);
    assert_eq!(couch.seats().devices.len(), 1);
    assert!(couch.session().hint.is_some());
    couch.tap(1, PadButton::Start);
    assert_eq!((couch.screen(), couch.seats().devices.len()), (&Screen::Closed, 2));
    assert_eq!(heads(&couch), ["alien", "angry", "bot"]);
    assert_eq!(couch.session().shown().looks().color(1), color);
    assert_eq!(couch.seats().looks().color(1), color);

    // The other bot fights on, but the next match is only for the two of them.
    couch.tap(0, PadButton::Start);
    assert_eq!(*couch.screen(), Screen::Paused);
    let frame = couch.frame();
    couch.wait(0.5);
    assert_eq!(couch.frame(), frame, "bots wait as well");
    couch.pick(0, Item::Restart);
    assert_eq!(heads(&couch), ["alien", "angry"]);
    couch.wait(4.0);
    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::LeaveMatch);
    couch.wait(0.5);

    // The replays go exactly the same way again, and the bots still look like bots.
    couch.pick(0, Item::Replays);
    let replays = couch.session().menu.replays.clone();
    assert_eq!(replays.len(), 2);
    for entry in replays {
        let replay = sim::Replay::from_bytes(&std::fs::read(&entry.path).unwrap()).unwrap();
        assert!(replay.frames() > 200);
        let players = replay.config().players.len();
        assert!(sim::Playback::new(replay).unwrap().verify().is_ok());
        let looks = entry.about.unwrap().looks;
        assert_eq!(players == 3, looks.head(2) == HEADS.len(), "{players} players");
    }
}

/// Whoever is alone may pick as many bots as they want. That was for one person, so friends
/// who sit down find empty seats, and a bot only comes when somebody adds one after that.
#[test]
fn bots_never_take_a_seat_beside_friends_by_themselves() {
    let mut couch = Computer::new("friends");
    couch.session_mut().menu.bots.wanted = None;
    (0..4).for_each(|number| couch.plug_in(number));
    let bots = |couch: &Computer| couch.session().menu.bot_count();
    let people = |couch: &Computer| couch.seats().devices.len();

    // Where people say that they play.
    couch.pick(0, Item::PlayHere);
    couch.tap(0, PadButton::A);
    couch.tap(0, PadButton::X);
    couch.tap(0, PadButton::X);
    assert_eq!((people(&couch), bots(&couch)), (1, 3));
    couch.tap(1, PadButton::A);
    assert_eq!((people(&couch), bots(&couch)), (2, 0));
    couch.tap(1, PadButton::X);
    couch.tap(2, PadButton::A);
    assert_eq!((people(&couch), bots(&couch)), (3, 0), "that one was for two people");
    // The fourth seat gets one when somebody says so, also after a look at the maps.
    couch.tap(2, PadButton::X);
    assert_eq!(bots(&couch), 1);
    couch.wait(1.0);
    couch.tap(0, PadButton::Start);
    assert_eq!(*couch.screen(), Screen::Map(Ahead::Match));
    couch.tap(0, PadButton::B);
    assert_eq!((couch.screen(), bots(&couch)), (&Screen::JoinHere, 1));
    couch.wait(1.0);
    couch.tap(0, PadButton::Start);
    couch.wait(0.5);
    couch.tap(0, PadButton::Start);
    assert_eq!(heads(&couch), ["alien", "angry", "skull", "bot"]);
    // And it stays for the next match, until its seat is taken.
    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::Restart);
    assert_eq!(heads(&couch), ["alien", "angry", "skull", "bot"]);
    couch.tap(3, PadButton::Start);
    assert_eq!(heads(&couch)[3], "alien");

    // Somebody who comes late to a fight against bots gets a new match, without them.
    couch.tap(0, PadButton::Select);
    couch.pick(0, Item::LeaveMatch);
    couch.session_mut().menu.bots.wanted = Some(2);
    couch.begin_here(&[0]);
    assert_eq!(heads(&couch), ["alien", "bot", "bot"]);
    couch.tap(1, PadButton::Select);
    couch.pick(1, Item::OneMore);
    assert_eq!((couch.screen(), heads(&couch)), (&Screen::Closed, vec!["alien", "angry"]));
}

#[test]
fn without_bots_there_is_somebody_to_practice_on() {
    let mut couch = Computer::new("practice");
    couch.session_mut().menu.bots.wanted = None;
    couch.plug_in(0);
    couch.pick(0, Item::PlayHere);
    couch.tap(0, PadButton::A);
    couch.wait(1.0);
    for count in [2, 3, 0] {
        couch.tap(0, PadButton::X);
        assert_eq!(couch.session().menu.bot_count(), count);
    }
    couch.tap(0, PadButton::A);
    couch.wait(0.5);
    couch.tap(0, PadButton::A);
    assert_eq!(heads(&couch), ["alien", "angry"]);
    let at = |couch: &Computer| couch.session().game.sim().view().spiders[1].at;
    couch.wait(1.0);
    let before = at(&couch);
    couch.wait(2.0);
    assert!((at(&couch) - before).length() < 0.1, "it stands still");
}

#[test]
fn modifiers_are_off_until_somebody_wants_them_and_stay_for_a_rematch() {
    let mut couch = Computer::new("modifiers");
    (0..2).for_each(|number| couch.plug_in(number));
    couch.begin_here(&[0, 1]);
    let modifiers = |couch: &Computer| couch.session().shown().sim().config().modifiers.clone();
    assert_eq!(modifiers(&couch), []);

    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::PickAgain);
    couch.wait(1.0);
    couch.tap(0, PadButton::Start);
    couch.wait(0.5);
    couch.pick(0, Item::Modifiers);
    // Anybody may.
    couch.tap(1, PadButton::Right);
    couch.tap(1, PadButton::Right);
    let first = couch.session().menu.choices.modifiers[0].id.clone();
    let wanted = [ModifierPick { modifier: first, level: Level::Strong }];
    couch.tap(1, PadButton::B);
    couch.tap(0, PadButton::A);
    assert_eq!(*couch.screen(), Screen::Map(Ahead::Match), "a second press at once isn't meant so");
    couch.wait(0.5);
    couch.tap(0, PadButton::A);
    assert_eq!((couch.screen(), modifiers(&couch)), (&Screen::Closed, wanted.to_vec()));
    couch.wait(4.0);
    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::Restart);
    assert_eq!(modifiers(&couch), wanted);

    // The replay knows about them.
    couch.wait(4.0);
    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::LeaveMatch);
    couch.wait(0.5);
    couch.pick(0, Item::Replays);
    couch.tap(0, PadButton::A);
    assert!(couch.session().watching.is_some());
    assert_eq!(modifiers(&couch), wanted);
}

#[test]
fn people_decide_how_long_a_match_takes() {
    let mut couch = Computer::new("length");
    (0..2).for_each(|number| couch.plug_in(number));
    couch.begin_here(&[0, 1]);
    let needed = |couch: &Computer| couch.session().shown().sim().wins_needed();
    assert_eq!(needed(&couch), 1, "the number in the feel file");

    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::PickAgain);
    couch.wait(1.0);
    couch.tap(0, PadButton::Start);
    couch.wait(0.5);
    // Anybody may.
    couch.tap(1, PadButton::Down);
    assert_eq!(couch.session().menu.lit(), Some(Item::Wins));
    couch.tap(1, PadButton::Right);
    couch.tap(0, PadButton::Start);
    assert_eq!((couch.screen(), needed(&couch)), (&Screen::Closed, 2));

    // One won round isn't enough anymore.
    play_to_the_end(&mut couch, [1, 2]);
    let wins = couch.session().shown().view().players.iter().map(|it| it.wins).max();
    assert_eq!(wins, Some(2));
    // And it's the same for a rematch.
    (0..2).for_each(|number| couch.plug_in(number));
    couch.wait(1.5);
    couch.tap(0, PadButton::Start);
    assert!(couch.frame() < 10);
    assert_eq!(needed(&couch), 2);
}

/// Bots play with these gamepads until somebody has won the match.
fn play_to_the_end(couch: &mut Computer, seeds: [u64; 2]) {
    let mut bots = seeds.map(Bot::new);
    for _ in 0..60 * 120 {
        for (player, bot) in bots.iter_mut().enumerate() {
            couch.let_bot_play(bot, player, player);
        }
        if matches!(couch.session().game.phase(), Phase::MatchOver { .. }) {
            return;
        }
    }
    panic!("nobody has won");
}

/// Whether the last knockout is on the screen in slow motion.
fn shows_it_again(computer: &Computer) -> bool {
    again::showing(computer.session()).is_some()
}

/// Goes on until that begins.
fn wait_for_it(computer: &mut Computer) {
    let after = computer.session().game.data().last_knockout.after;
    for _ in 0..(after * 60.0) as u32 + 30 {
        if shows_it_again(computer) {
            return;
        }
        computer.picture();
    }
    panic!("it never came");
}

#[test]
fn the_last_knockout_comes_once_more_and_any_button_skips_it() {
    let mut couch = Computer::new("again");
    couch.session_mut().speaker = Speaker::for_test();
    (0..3).for_each(|number| couch.plug_in(number));
    couch.begin_here(&[0, 1]);
    play_to_the_end(&mut couch, [1, 2]);
    assert!(!shows_it_again(&couch), "first comes the win");
    // Somebody still has a button down, and somebody else is still jumping around.
    couch.hold(0, Some(Pad { hold: vec![PadButton::RB], ..Pad::default() }));
    couch.plug_in(1);
    couch.session_mut().speaker.told();
    wait_for_it(&mut couch);
    let sound = couch.session().game.data().last_knockout.sound;
    assert!(couch.session_mut().speaker.told().contains(&Order::Slow(Some(sound))));
    couch.tap(1, PadButton::RT);
    let (frame, hash) = (couch.frame(), couch.session().shown().sim().hash());
    couch.wait(1.0);
    assert!(shows_it_again(&couch), "neither of those skips it");
    // The match behind it waits, and nothing in it has changed.
    assert_eq!((couch.frame(), couch.session().shown().sim().hash()), (frame, hash));

    // Start skips it, and that's all it does. A second press at once doesn't count.
    couch.tap(1, PadButton::Start);
    couch.tap(1, PadButton::Start);
    assert!(!shows_it_again(&couch));
    assert!(couch.session_mut().speaker.told().contains(&Order::Slow(None)));
    couch.wait(0.5);
    assert!(matches!(couch.session().game.phase(), Phase::MatchOver { .. }));
    couch.wait(6.0);
    assert!(!shows_it_again(&couch), "it comes only once");
    couch.tap(1, PadButton::Start);
    assert!(couch.frame() < 10, "and now it's the next match");

    // After that one, nobody touches anything.
    play_to_the_end(&mut couch, [3, 4]);
    (0..2).for_each(|number| couch.plug_in(number));
    wait_for_it(&mut couch);
    let mut pictures = 0;
    while shows_it_again(&couch) {
        couch.picture();
        pictures += 1;
    }
    let seconds = pictures as f32 / 60.0;
    assert!((2.0..6.5).contains(&seconds), "{seconds} seconds");
    couch.wait(0.5);
    // One of the fight's buttons skips it as well, only not right away.
    couch.tap(0, PadButton::Start);
    play_to_the_end(&mut couch, [5, 6]);
    (0..2).for_each(|number| couch.plug_in(number));
    wait_for_it(&mut couch);
    couch.wait(0.5);
    couch.tap(2, PadButton::RB);
    assert!(!shows_it_again(&couch));
    couch.wait(0.5);
    // And whoever is in a hurry begins the next match before it comes at all.
    couch.tap(0, PadButton::Start);
    play_to_the_end(&mut couch, [7, 8]);
    (0..2).for_each(|number| couch.plug_in(number));
    couch.wait(1.5);
    couch.tap(0, PadButton::Start);
    assert!(couch.frame() < 10);
    couch.wait(4.0);
    assert!(!shows_it_again(&couch));
}

#[test]
fn a_round_that_is_not_the_last_one_does_not_come_again() {
    let mut couch = Computer::new("rounds");
    couch.change_feel("wins_needed = 1", "wins_needed = 2");
    couch.change_feel("end_delay   = 2.0", "end_delay   = 5.0");
    couch.wait(0.5);
    (0..2).for_each(|number| couch.plug_in(number));
    couch.begin_here(&[0, 1]);
    let mut bots = [Bot::new(1), Bot::new(2)];
    let mut rounds = 0;
    for _ in 0..60 * 240 {
        for (player, bot) in bots.iter_mut().enumerate() {
            couch.let_bot_play(bot, player, player);
        }
        assert!(!shows_it_again(&couch));
        match couch.session().game.phase() {
            Phase::RoundOver { .. } => rounds = couch.session().shown().view().round,
            Phase::MatchOver { .. } => break,
            _ => {}
        }
    }
    assert!(rounds > 0);
    (0..2).for_each(|number| couch.plug_in(number));
    wait_for_it(&mut couch);
}

/// The sword in everybody's hands, and the map, in the match on the screen.
fn played_with(computer: &Computer) -> (Vec<String>, String) {
    let sim = computer.session().shown().sim();
    (sim.swords().to_vec(), sim.map_file().into())
}

#[test]
fn everybody_picks_a_sword_and_the_next_match_has_the_same() {
    let mut couch = Computer::new("picks");
    let file = couch.home.join("online.txt");
    couch.session_mut().remembered = Some(Remembered::read(file.clone()));
    (0..3).for_each(|number| couch.plug_in(number));
    couch.pick(0, Item::PlayHere);
    (0..2).for_each(|number| couch.tap(number, PadButton::A));
    assert_eq!(couch.seats().swords()[..2], ["regular", "long"]);
    // Everyone has their own arrows. Up and down go between head, color and sword.
    couch.tap(0, PadButton::Left);
    couch.tap(1, PadButton::Right);
    assert_eq!(couch.seats().swords()[..2], ["short", "short"]);
    couch.tap(1, PadButton::Right);
    couch.tap(0, PadButton::Up);
    couch.tap(0, PadButton::Left);
    couch.tap(0, PadButton::Up);
    couch.tap(0, PadButton::Left);
    assert_eq!(couch.seats().swords()[..2], ["short", "regular"]);
    let looks = couch.seats().looks();
    // Mint, the last one, is too close to the second player's cyan.
    assert_eq!((looks.name(0), looks.head(0), looks.name(1)), ("Gold", 2, "Cyan"));
    // The light stays where it is, also for somebody who doesn't play.
    assert_eq!(couch.session().menu.lit(), Some(Item::StartHere));
    couch.wait(1.0);
    couch.tap(1, PadButton::A);
    couch.wait(0.5);
    // Back to change something, and nobody has lost their seat.
    couch.tap(1, PadButton::B);
    assert_eq!((couch.screen(), couch.seats().devices.len()), (&Screen::JoinHere, 2));
    couch.tap(1, PadButton::A);
    couch.wait(0.5);
    couch.tap(1, PadButton::Right);
    couch.tap(1, PadButton::A);
    let first = (vec!["short".into(), "regular".into()], "switchback".into());
    assert_eq!((couch.screen(), played_with(&couch)), (&Screen::Closed, first.clone()));
    assert_eq!(couch.session().shown().looks(), looks);

    // The same again, and then other ones without a way through the whole menu.
    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::Restart);
    assert_eq!(played_with(&couch), first);
    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::PickAgain);
    assert_eq!((couch.screen(), couch.seats().devices.len()), (&Screen::JoinHere, 2));
    // From the head down to the sword.
    couch.tap(0, PadButton::Down);
    couch.tap(0, PadButton::Down);
    couch.tap(0, PadButton::Left);
    couch.tap(2, PadButton::A);
    assert_eq!(couch.seats().swords()[..3], ["long", "regular", "short"]);
    // Whoever moves up takes their sword along.
    couch.tap(0, PadButton::B);
    assert_eq!(couch.seats().swords()[..2], ["regular", "short"]);
    couch.wait(1.0);
    couch.tap(1, PadButton::A);
    couch.wait(0.5);
    couch.tap(1, PadButton::A);
    assert_eq!(played_with(&couch), (vec!["regular".into(), "short".into()], "switchback".into()));

    // And the next evening.
    let picks = Remembered::read(file).picks;
    assert_eq!(
        (picks.maps[0].as_str(), &picks.swords[..2]),
        ("switchback", &["regular", "short"].map(String::from)[..])
    );
    // The first one took their look along when they left. The second one never picked.
    assert_eq!(picks.looks.len(), 4);
    assert!(picks.looks[..2].iter().all(|look| look.color.is_empty()), "{:?}", picks.looks);
}

#[test]
fn a_match_waits_for_a_lost_gamepad() {
    let mut couch = Computer::new("lost");
    (0..3).for_each(|number| couch.plug_in(number));
    couch.begin_here(&[0, 1]);
    couch.wait(2.0);
    couch.pull_out(1);
    assert_eq!((couch.screen(), couch.seats().lost()), (&Screen::Paused, vec![1]));
    let frame = couch.frame();
    couch.wait(1.0);
    assert_eq!(couch.frame(), frame);

    // It comes back, and somebody says when to go on.
    couch.plug_in(1);
    assert_eq!((couch.screen(), couch.seats().lost()), (&Screen::Paused, vec![]));
    couch.tap(1, PadButton::Start);
    couch.wait(0.5);
    assert!(couch.frame() > frame);

    // The next time it stays away, and the third one plays on for it.
    couch.pull_out(1);
    couch.tap(2, PadButton::A);
    assert_eq!((couch.screen(), couch.seats().lost()), (&Screen::Paused, vec![]));
    couch.tap(2, PadButton::A);
    assert_eq!(*couch.screen(), Screen::Closed);
    let at = couch.session().shown().view().spiders[1].at;
    couch.hold(2, Some(Pad { left: sim::Vec2::X, ..Pad::default() }));
    couch.wait(0.3);
    assert!((couch.session().shown().view().spiders[1].at - at).length() > 0.5);
    couch.plug_in(2);

    // Without anyone for it, the match can go on all the same. But the next one
    // asks again.
    couch.pull_out(2);
    couch.tap(0, PadButton::Start);
    couch.wait(0.5);
    assert_eq!((couch.screen(), couch.seats().lost()), (&Screen::Closed, vec![1]));
    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::Restart);
    assert_eq!(*couch.screen(), Screen::Paused);
}

#[test]
fn someone_who_comes_late_asks_first() {
    let mut couch = Computer::new("late");
    (0..3).for_each(|number| couch.plug_in(number));
    // Alone against a spider that stands still, until a second one sits down.
    couch.begin_here(&[0]);
    couch.wait(2.0);
    let frame = couch.frame();
    couch.tap(1, PadButton::A);
    assert_eq!(couch.seats().devices.len(), 2);
    assert!(couch.frame() > frame, "the match went on");
    // A third one would need a new match, and a stray press doesn't begin one.
    couch.tap(2, PadButton::A);
    assert_eq!((couch.screen(), couch.seats().devices.len()), (&Screen::Closed, 2));
    assert!(couch.session().hint.is_some());
    couch.tap(2, PadButton::Start);
    assert_eq!(couch.session().menu.lit(), Some(Item::OneMore));
    couch.tap(2, PadButton::A);
    assert_eq!((couch.screen(), couch.session().game.players()), (&Screen::Closed, 3));
    // Those who play don't get asked.
    couch.tap(0, PadButton::Start);
    assert_eq!(couch.session().menu.lit(), Some(Item::GoOn));
}

#[test]
fn another_window_pauses_the_match() {
    let mut couch = Computer::new("focus");
    couch.plug_in(0);
    couch.begin_here(&[0]);
    let focus = |couch: &mut Computer, focused| {
        let world = couch.app.world_mut();
        world.query::<&mut Window>().single_mut(world).unwrap().focused = focused;
        couch.picture();
    };
    focus(&mut couch, false);
    assert_eq!(*couch.screen(), Screen::Paused);
    // A gamepad also works without the focus.
    couch.tap(0, PadButton::Start);
    couch.wait(0.5);
    assert_eq!(*couch.screen(), Screen::Closed);
}

#[test]
fn the_feel_file_counts_at_once_and_a_typo_changes_nothing() {
    let mut couch = Computer::new("feel");
    couch.plug_in(0);
    couch.begin_here(&[0]);
    let first = couch.session().game.data().hash();
    couch.change_feel("gravity    = 20.0", "gravity    = 9.0");
    couch.wait(0.5);
    let second = couch.session().game.data().hash();
    assert_ne!(first, second);
    couch.change_feel("gravity    = 9.0", "gravity    = 9.O");
    couch.wait(0.5);
    assert!(couch.session().problem.as_ref().unwrap().contains("feel.toml, line"));
    assert_eq!(couch.session().game.data().hash(), second);
    // Also in the next match, and while one stands still.
    couch.tap(0, PadButton::Start);
    couch.pick(0, Item::Restart);
    couch.wait(0.5);
    assert_eq!(couch.session().game.data().hash(), second);
    assert!(couch.session().problem.is_some());
    couch.tap(0, PadButton::Start);
    couch.change_feel("gravity    = 9.O", "gravity    = 20.0");
    couch.wait(0.5);
    assert_eq!(couch.session().game.data().hash(), first);
    assert!(couch.session().problem.is_none());
    // The camera moves differently at once, but it's still the same match.
    let closest = couch.session().game.data().camera.closest;
    couch.change_feel("closest    = ", "closest = 2");
    couch.wait(0.5);
    assert!(couch.session().game.data().camera.closest > closest);
    assert_eq!(couch.session().game.data().hash(), first);
}

/// Somebody tidies up the data folder while others are in the menu.
#[test]
fn a_sword_that_is_gone_keeps_nobody_from_playing() {
    let mut couch = Computer::new("gone");
    (0..2).for_each(|number| couch.plug_in(number));
    couch.pick(0, Item::PlayHere);
    (0..2).for_each(|number| couch.tap(number, PadButton::A));
    couch.tap(0, PadButton::Left);
    assert_eq!(couch.seats().swords()[0], "short");
    std::fs::remove_file(couch.home.join("data/spiders/short.toml")).unwrap();
    couch.session_mut().folder.forget();
    couch.wait(1.0);
    couch.tap(0, PadButton::A);
    couch.wait(0.5);
    couch.tap(0, PadButton::A);
    assert_eq!((couch.screen(), &couch.session().problem), (&Screen::Closed, &None));
    assert_eq!(played_with(&couch).0, ["regular", "long"]);
}

/// Pictures on both computers in turn, until something has happened.
fn until(both: &mut [Computer; 2], what: &str, done: impl Fn(&[Computer; 2]) -> bool) {
    for _ in 0..60 * 60 {
        if done(both) {
            return;
        }
        both.iter_mut().for_each(Computer::picture);
        // The packets between them are real.
        std::thread::sleep(Duration::from_millis(1));
    }
    let screens = both.each_ref().map(Computer::screen);
    panic!("not after a long time either: {what}, but {screens:?}");
}

/// Everybody's sword and the map, as this computer shows them in the lobby.
fn seen_in_lobby(computer: &Computer) -> (Vec<String>, String) {
    let online = computer.session().online.as_ref().unwrap();
    let Now::Lobby(lobby) = online.now() else { return Default::default() };
    let choices = &computer.session().menu.choices;
    let players = lobby.machines.iter().flat_map(|machine| &machine.players);
    let sword = |player: &sim::PlayerSetup| choices.held_by(&player.spider).unwrap().id.clone();
    (players.map(sword).collect(), lobby.maps[0].clone())
}

fn is_playing(computer: &Computer) -> bool {
    computer.session().online.as_ref().is_some_and(|online| online.is_playing())
}

/// Ann opens a match, and Bo joins it.
pub fn meet_in_lobby(both: &mut [Computer; 2]) {
    // Other tests may run at the same time, so it takes a port that's free. It has
    // to be the same one after the match.
    let free = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    both[0].session_mut().menu.port = free;
    // The same rounds every time.
    both[0].session_mut().seed = 1;
    both.iter_mut().for_each(|computer| computer.plug_in(0));
    let [ann, bo] = both;
    ann.pick(0, Item::Open);
    ann.pick(0, Item::Next);
    ann.tap(0, PadButton::A);
    ann.wait(1.0);
    ann.tap(0, PadButton::A);
    assert_eq!(*ann.screen(), Screen::Lobby(Goal::Open));

    bo.pick(0, Item::Join);
    bo.pick(0, Item::Address);
    for c in format!("127.0.0.1:{free}").chars() {
        bo.pick(0, Item::Key(c));
    }
    bo.tap(0, PadButton::Start);
    assert_eq!(bo.session().menu.lit(), Some(Item::Next));
    bo.tap(0, PadButton::A);
    bo.tap(0, PadButton::A);
    bo.wait(1.0);
    bo.tap(0, PadButton::A);
    assert_eq!(*bo.screen(), Screen::Lobby(Goal::Join));
    // Guests who press buttons while they wait stay where they are.
    bo.tap(0, PadButton::A);

    until(both, "everyone is there", |both| both[0].session().online.as_ref().unwrap().can_start());
}

#[test]
fn an_evening_between_two_homes() {
    let mut both = [Computer::new("Ann"), Computer::new("Bo")];
    meet_in_lobby(&mut both);
    // Bo wants the short sword, and Ann another map and the long one. That doesn't
    // start the match.
    both[1].tap(0, PadButton::Left);
    both[0].tap(0, PadButton::Right);
    // From the sword around to the head, and then to the color. To the left of cyan
    // comes orange, but that's Ann's.
    let looks = |it: &Computer| it.session().online.as_ref().unwrap().looks().unwrap().0;
    both[1].tap(0, PadButton::X);
    both[1].tap(0, PadButton::Left);
    both[1].tap(0, PadButton::X);
    both[1].tap(0, PadButton::Left);
    until(&mut both, "both see what Bo looks like", |both| {
        both.iter()
            .map(looks)
            .all(|it| (it.name(0), it.name(1), it.head(1)) == ("Orange", "Mint", 0))
    });
    both[1].tap(0, PadButton::X);
    let picked_looks = looks(&both[0]);
    both[0].pick(0, Item::PickMap);
    assert_eq!(*both[0].screen(), Screen::Map(Ahead::Lobby));
    // It also takes two won rounds now.
    both[0].tap(0, PadButton::Down);
    both[0].tap(0, PadButton::Right);
    both[0].tap(0, PadButton::Up);
    both[0].tap(0, PadButton::Right);
    both[0].tap(0, PadButton::A);
    assert_eq!(*both[0].screen(), Screen::Lobby(Goal::Open));
    assert_eq!(both[0].session().menu.lit(), Some(Item::PickMap));
    let picked = (vec!["long".to_string(), "short".to_string()], "switchback".to_string());
    until(&mut both, "both see it", |both| both.iter().all(|it| seen_in_lobby(it) == picked));
    // Giant swords for both, and Bo hears about it.
    let giant = [ModifierPick { modifier: "overgrown".into(), level: Level::Strong }];
    both[0].pick(0, Item::Modifiers);
    assert_eq!(*both[0].screen(), Screen::Modifiers(Ahead::Lobby));
    let overgrown = both[0].session().menu.choices.modifiers.iter();
    let number = overgrown.map(|it| it.id.as_str()).position(|id| id == "overgrown").unwrap();
    both[0].pick(0, Item::Modifier(number));
    both[0].tap(0, PadButton::Right);
    until(&mut both, "both know what's on", |both| {
        both.iter().all(|it| {
            let online = it.session().online.as_ref().unwrap();
            let is_right = |it: &net::Lobby| it.modifiers == giant && it.wins_needed == Some(2);
            matches!(online.now(), Now::Lobby(lobby) if is_right(&lobby))
        })
    });
    assert_eq!(*both[0].screen(), Screen::Modifiers(Ahead::Lobby));
    both[0].tap(0, PadButton::B);
    assert_eq!(both[0].session().menu.lit(), Some(Item::Modifiers));
    // Many weapons, but no pistol, and every round on another map.
    both[0].tap(0, PadButton::Up);
    both[0].tap(0, PadButton::A);
    assert_eq!(*both[0].screen(), Screen::Weapons(Ahead::Lobby));
    for button in [PadButton::Right, PadButton::Down, PadButton::Left, PadButton::B] {
        both[0].tap(0, button);
    }
    assert_eq!(both[0].session().menu.lit(), Some(Item::Weapons));
    both[0].tap(0, PadButton::Up);
    for button in [PadButton::A, PadButton::Right, PadButton::A] {
        both[0].tap(0, button);
    }
    let weapons = crate::picks::read_weapons("many,-pistol");
    let maps = ["bridge", "switchback"];
    until(&mut both, "both know about the weapons and the maps", |both| {
        both.iter().all(|it| {
            let online = it.session().online.as_ref().unwrap();
            let is_right = |it: &net::Lobby| it.maps == maps && it.weapons == weapons;
            matches!(online.now(), Now::Lobby(lobby) if is_right(&lobby))
        })
    });
    both[0].tap(0, PadButton::Up);
    both[0].tap(0, PadButton::A);
    until(&mut both, "the match runs", |both| both.iter().all(is_playing));
    // Nobody knows before which map is the first one.
    let on_the_same = both.iter().map(played_with).collect::<Vec<_>>();
    assert_eq!((&on_the_same[0], &on_the_same[0].0), (&on_the_same[1], &picked.0));
    both.iter().for_each(|it| assert_eq!(it.session().shown().looks(), picked_looks));
    for computer in &both {
        let sim = computer.session().shown().sim();
        assert_eq!((&sim.config().modifiers[..], sim.wins_needed()), (&giant[..], 2));
        assert_eq!(
            (&sim.config().maps[..], &sim.config().weapons),
            (&maps.map(String::from)[..], &weapons)
        );
    }

    // Bo's gamepad is gone, and nobody waits for that.
    both[1].pull_out(0);
    let frame = both[1].frame();
    until(&mut both, "the match goes on", |both| both[1].frame() > frame + 60);
    assert_eq!((both[1].screen(), both[1].seats().lost()), (&Screen::Closed, vec![0]));
    both[1].plug_in(5);
    both[1].tap(5, PadButton::A);
    assert!(both[1].seats().lost().is_empty());
    // Start asks before it leaves, and the match goes on meanwhile.
    both[1].tap(5, PadButton::Start);
    assert_eq!(*both[1].screen(), Screen::Leave);
    // Less flashes for Bo alone, while the match goes on.
    both[1].pick(5, Item::Comfort);
    both[1].tap(5, PadButton::Down);
    both[1].tap(5, PadButton::Left);
    let frame = both[1].frame();
    until(&mut both, "the match goes on behind it", |both| both[1].frame() > frame + 30);
    assert_eq!(*both[1].screen(), Screen::Comfort(Behind::Leave));
    let flashes = both.each_ref().map(|it| it.session().menu.comfort.flashes);
    assert_eq!(flashes, [Amount::Full, Amount::Less]);
    both[1].tap(5, PadButton::B);
    assert_eq!(*both[1].screen(), Screen::Leave);
    both[1].tap(5, PadButton::Start);
    assert_eq!(*both[1].screen(), Screen::Closed);

    play_until(&mut both, [0, 5], "somebody wins", |both| !both.iter().any(is_playing));
    // Both see how it ended. Ann has seen enough and goes ahead, and Bo sees the rest.
    until(&mut both, "both see it again", |both| both.iter().all(shows_it_again));
    let hashes = both.each_ref().map(|it| it.session().online.as_ref().unwrap().hash);
    assert_eq!(hashes[0], hashes[1]);
    both[0].tap(0, PadButton::Start);
    assert!(!shows_it_again(&both[0]) && shows_it_again(&both[1]));
    both[0].wait(0.5);
    both[0].tap(0, PadButton::Start);
    assert!(matches!(both[0].screen(), Screen::Lobby(_)));
    let mut pictures = 0;
    while shows_it_again(&both[1]) {
        both.iter_mut().for_each(Computer::picture);
        std::thread::sleep(Duration::from_millis(1));
        pictures += 1;
    }
    assert!(pictures > 60, "Bo saw only {pictures} pictures more");
    assert_eq!(*both[1].screen(), Screen::Closed, "and then the result");
    until(&mut both, "both are in the lobby again", |both| {
        let in_lobby = |it: &Computer| matches!(it.screen(), Screen::Lobby(_));
        both.iter().all(in_lobby) && both[0].session().online.as_ref().unwrap().can_start()
    });
    until(&mut both, "both see the same again", |both| {
        both.iter().all(|it| seen_in_lobby(it) == (picked.0.clone(), maps[0].into()))
    });
    let seats = &both[1].seats().devices;
    assert!(matches!(seats[..], [Device::Gamepad(_)]), "the same gamepad still plays");

    // Bo has had enough.
    both[1].tap(5, PadButton::B);
    assert_eq!(*both[1].screen(), Screen::Start);
    until(&mut both, "Ann is alone in the lobby", |both| {
        !both[0].session().online.as_ref().unwrap().can_start()
    });
}

/// One won round isn't the end, and nothing is left from the last game.
fn for_a_long_match(computer: &mut Computer) {
    let file = computer.home.join("online.txt");
    let mut session = computer.session_mut();
    session.remembered = Some(Remembered::read(file));
    session.picks.wins_needed = Some(2);
    session.menu.wins_needed = Some(2);
}

/// Bots play for both, with these gamepads.
fn play_until(
    both: &mut [Computer; 2],
    pads: [usize; 2],
    what: &str,
    done: impl Fn(&[Computer; 2]) -> bool,
) {
    let mut bots = [Bot::new(3), Bot::new(4)];
    for _ in 0..60 * 400 {
        if done(both) {
            // Nobody keeps a button down.
            return both.iter_mut().zip(pads).for_each(|(computer, pad)| computer.plug_in(pad));
        }
        for (player, (computer, bot)) in both.iter_mut().zip(&mut bots).enumerate() {
            computer.let_bot_play(bot, pads[player], player);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("not after a long time either: {what}");
}

/// How many rounds everybody has won.
fn score(computer: &Computer) -> Vec<u32> {
    computer.session().shown().view().players.iter().map(|player| player.wins).collect()
}

fn words(computer: &Computer) -> String {
    crate::message(computer.session()).0
}

fn way_back(computer: &Computer) -> Option<WayBack> {
    Remembered::read(computer.home.join("online.txt")).way_back
}

/// Only this computer still does something, until somebody there waits for the next round.
fn goes_on_alone(computer: &mut Computer, missing: &str) {
    let mut has_said_why = false;
    for _ in 0..60 * 60 {
        computer.picture();
        std::thread::sleep(Duration::from_millis(1));
        has_said_why |= words(computer) == format!("Nobody wins\n{missing} dropped out");
        if *computer.screen() == Screen::Waiting {
            break;
        }
    }
    assert_eq!((computer.screen(), has_said_why), (&Screen::Waiting, true));
}

/// The game on this computer is gone from one moment to the next. A new one only knows
/// what's in the file, and the first thing that it offers is the way back.
fn start_again(computer: &mut Computer, name: &str) {
    let file = std::fs::read(computer.home.join("online.txt")).unwrap();
    *computer = Computer::new(&format!("{name} again"));
    std::fs::write(computer.home.join("online.txt"), file).unwrap();
    for_a_long_match(computer);
    computer.session_mut().menu.name = name.into();
    computer.session_mut().menu.can_go_back = true;
    computer.plug_in(0);
    assert_eq!(computer.session().menu.lit(), Some(Item::BackToMatch));
}

#[test]
fn somebody_who_drops_out_or_closes_the_game_is_back_in_the_next_round() {
    let mut both = [Computer::new("Ann back"), Computer::new("Bo back")];
    both.iter_mut().for_each(for_a_long_match);
    for (computer, name) in both.iter_mut().zip(["Ann", "Bo"]) {
        computer.session_mut().menu.name = name.into();
    }
    meet_in_lobby(&mut both);
    both[0].pick(0, Item::StartMatch);
    play_until(&mut both, [0, 0], "somebody wins a round", |both| {
        both.iter().all(|it| is_playing(it) && score(it).iter().sum::<u32>() == 1)
    });
    until(&mut both, "the next one runs", |both| {
        both.iter().all(|it| it.session().shown().view().phase == Phase::Fight)
    });
    let won = score(&both[0]);
    assert!(both.iter().all(|it| way_back(it).is_some()), "both could come back");

    // Bo's computer does nothing for a while. Ann gets no point for that, and whatever
    // she still presses from the fight doesn't end the match.
    goes_on_alone(&mut both[0], "Bo");
    both[0].wait(1.5);
    both[0].tap(0, PadButton::A);
    both[0].tap(0, PadButton::A);
    assert_eq!((both[0].screen(), both[0].session().menu.lit()), (&Screen::Waiting, None));
    let only_bo = |both: &mut [Computer; 2]| both[1].picture();
    for _ in 0..600 {
        only_bo(&mut both);
        if *both[1].screen() == Screen::Returning {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(*both[1].screen(), Screen::Returning);
    until(&mut both, "both play again", |both| both.iter().all(is_playing));
    both.iter().for_each(|it| assert_eq!((it.screen(), score(it)), (&Screen::Closed, won.clone())));
    assert!(both[0].session().online.as_ref().unwrap().is_news(1));

    // Now Bo's game is gone, and then Ann's, who opened the match.
    for (who, name) in [(1, "Bo"), (0, "Ann")] {
        until(&mut both, "the next round runs", |both| {
            both.iter().all(|it| it.session().shown().view().phase == Phase::Fight)
        });
        start_again(&mut both[who], name);
        goes_on_alone(&mut both[1 - who], name);
        both[who].tap(0, PadButton::A);
        assert_eq!(*both[who].screen(), Screen::Returning);
        until(&mut both, "both play again", |both| both.iter().all(is_playing));
        for computer in &both {
            assert_eq!((computer.screen(), score(computer)), (&Screen::Closed, won.clone()));
            let names = [0, 1].map(|player| computer.session().shown().name(player));
            assert_eq!(names, ["Ann", "Bo"]);
        }
    }

    // To the end, which both see the same way, and then there's nothing to come back to.
    play_until(&mut both, [0, 0], "somebody wins the match", |both| !both.iter().any(is_playing));
    until(&mut both, "both see it again", |both| both.iter().all(shows_it_again));
    let hashes = both.each_ref().map(|it| it.session().online.as_ref().unwrap().hash);
    // Ann has none if the last one was for a frame that her new game wasn't there for.
    if hashes[0].is_some() {
        assert_eq!(hashes[0], hashes[1]);
    }
    assert!(both.iter().all(|it| way_back(it).is_none()));
    until(&mut both, "both are in the lobby again", |both| {
        both[0].session().online.as_ref().unwrap().can_start()
    });
}

#[test]
fn nobody_has_to_wait_for_somebody() {
    let mut both = [Computer::new("Ann alone"), Computer::new("Bo alone")];
    both.iter_mut().for_each(for_a_long_match);
    both[1].session_mut().menu.name = "Bo".into();
    meet_in_lobby(&mut both);
    both[0].pick(0, Item::StartMatch);
    until(&mut both, "the match runs", |both| both.iter().all(is_playing));
    until(&mut both, "both have written it down", |both| {
        both.iter().all(|it| way_back(it).is_some())
    });
    goes_on_alone(&mut both[0], "Bo");
    let [ann, bo] = &mut both;
    // The first press only shows the way out.
    ann.tap(0, PadButton::B);
    assert_eq!(
        (ann.screen(), ann.session().menu.lit()),
        (&Screen::Waiting, Some(Item::LeaveMatch))
    );
    ann.wait(1.0);
    ann.tap(0, PadButton::A);
    assert_eq!((ann.screen(), way_back(ann)), (&Screen::Start, None));
    assert_eq!(ann.session().menu.lit(), Some(Item::PlayHere));

    // Nobody answers Bo anymore. Maybe it's only the network, so there's still a way back.
    for _ in 0..600 {
        bo.picture();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(*bo.screen(), Screen::Returning);
    bo.pick(0, Item::LeaveMatch);
    assert_eq!((bo.screen(), bo.session().menu.lit()), (&Screen::Start, Some(Item::BackToMatch)));
    // Until there's another match.
    bo.tap(0, PadButton::A);
    bo.wait(130.0);
    assert!(matches!(bo.screen(), Screen::Over(_)), "{:?}", bo.screen());
    assert_eq!(bo.session().menu.lit(), Some(Item::Again));
    bo.tap(0, PadButton::A);
    assert_eq!(*bo.screen(), Screen::Returning);
}

/// How often a sound comes among these orders.
fn plays(orders: &[Order], sound: Sound) -> usize {
    let is_it = |order: &&Order| matches!(order, Order::Play(play) if play.sound == sound);
    orders.iter().filter(is_it).count()
}

#[test]
fn every_moment_is_heard_once() {
    let mut couch = Computer::new("Sound");
    couch.session_mut().speaker = Speaker::for_test();
    couch.plug_in(0);
    couch.wait(0.2);
    let told = couch.session_mut().speaker.told();
    assert!(told.contains(&Order::Behind(true)), "nobody plays yet");
    assert!(told.iter().any(|order| matches!(order, Order::Tune(_))));
    couch.pick(0, Item::PlayHere);
    couch.tap(0, PadButton::A);
    couch.wait(1.0);
    let told = couch.session_mut().speaker.told();
    assert!(plays(&told, Sound::MenuChoose) == 1 && plays(&told, Sound::Join) == 1, "{told:?}");
    couch.tap(0, PadButton::A);
    couch.wait(0.5);
    couch.tap(0, PadButton::A);
    couch.wait(1.5);
    let told = couch.session_mut().speaker.told();
    assert!(told.contains(&Order::Behind(false)));
    assert_eq!(plays(&told, Sound::Go), 1, "{told:?}");
    // Holding the button is one jump, however long.
    couch.hold(0, Some(Pad { hold: vec![PadButton::A], ..Pad::default() }));
    couch.wait(0.3);
    let told = couch.session_mut().speaker.told();
    assert_eq!(plays(&told, Sound::Jump), 1, "{told:?}");
    couch.plug_in(0);
    // Everybody stands still during a pause, and it's only said once.
    couch.tap(0, PadButton::Start);
    couch.wait(0.5);
    let told = couch.session_mut().speaker.told();
    let calm = told.iter().filter(|order| **order == Order::Calm).count();
    assert_eq!((couch.screen(), calm), (&Screen::Paused, 1));
}

/// In a pause and in the menu, and the match doesn't move for it.
#[test]
fn whoever_wants_less_shaking_gets_it_and_plays_the_same_match() {
    let mut couch = Computer::new("comfort");
    (0..2).for_each(|number| couch.plug_in(number));
    couch.begin_here(&[0, 1]);
    couch.wait(1.0);
    couch.tap(0, PadButton::Start);
    let before = couch.session().game.sim().hash();
    couch.pick(0, Item::Comfort);
    assert_eq!(*couch.screen(), Screen::Comfort(Behind::Paused));
    couch.tap(1, PadButton::Left);
    couch.wait(1.0);
    let (menu, sim) = (&couch.session().menu, couch.session().game.sim());
    assert_eq!((menu.comfort.shake, menu.comfort.flashes), (Amount::Less, Amount::Full));
    assert_eq!(sim.hash(), before, "it's still a pause");
    // Back to the pause, and from there back to the match.
    couch.tap(0, PadButton::Start);
    assert_eq!(*couch.screen(), Screen::Paused);
    couch.tap(0, PadButton::Start);
    assert_eq!(*couch.screen(), Screen::Closed);
    couch.wait(0.5);
    assert_ne!(couch.session().game.sim().hash(), before);
}

#[test]
fn the_volume_and_the_feel_file_count_at_once() {
    let mut couch = Computer::new("Volume");
    couch.session_mut().speaker = Speaker::for_test();
    couch.plug_in(0);
    let step = couch.session().menu.volume;
    // Picking it makes it one step louder.
    couch.pick(0, Item::Volume);
    couch.tap(0, PadButton::Left);
    couch.tap(0, PadButton::Left);
    assert_eq!(couch.session().menu.volume, step - 1);
    let told = couch.session_mut().speaker.told();
    let volumes = |told: &[Order]| -> Vec<f32> {
        let of = |order: &Order| if let Order::Volume(it) = order { Some(*it) } else { None };
        told.iter().filter_map(of).collect()
    };
    let heard = volumes(&told);
    assert!(heard.len() == 4 && heard[3] < heard[0], "{heard:?}");
    (0..20).for_each(|_| couch.tap(0, PadButton::Left));
    assert_eq!(volumes(&couch.session_mut().speaker.told()).last(), Some(&0.0));
    couch.change_feel("knockout    =   0.0", "knockout    =  -9.0");
    couch.wait(0.5);
    let told = couch.session_mut().speaker.told();
    let tuned = |order: &Order| matches!(order, Order::Tune(feel) if feel.knockout == -9.0);
    assert!(told.iter().any(tuned), "{told:?}");
}
