//! Somebody who presses anything at any time, for a whole evening: gamepads come and go,
//! the window loses the focus, and data files break and get mended, on every screen that
//! there is. Nothing may crash, nobody may get stuck, and there's always a way back to the
//! start. The same seed always does the same.
//!
//! ```text
//! MONKEY=0..200 cargo test -p client monkey -- --nocapture
//! ```

use crate::controls::MOST_PLAYERS;
use crate::evening::{Computer, meet_in_lobby};
use crate::menu::{Item, Screen};
use crate::picks::Picks;
use crate::remembered::Remembered;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use harness::control::{Pad, PadButton};
use sim::Phase;
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 24) as usize % end
    }

    fn one<T: Clone>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())].clone()
    }
}

const KEYS: [(KeyCode, Key); 13] = [
    (KeyCode::F1, Key::F1),
    (KeyCode::Enter, Key::Enter),
    (KeyCode::Enter, Key::Enter),
    (KeyCode::Escape, Key::Escape),
    (KeyCode::Space, Key::Space),
    (KeyCode::Space, Key::Space),
    (KeyCode::ArrowUp, Key::ArrowUp),
    (KeyCode::ArrowDown, Key::ArrowDown),
    (KeyCode::ArrowLeft, Key::ArrowLeft),
    (KeyCode::ArrowRight, Key::ArrowRight),
    (KeyCode::Backspace, Key::Backspace),
    (KeyCode::Delete, Key::Delete),
    (KeyCode::Tab, Key::Tab),
];

fn press_key(computer: &mut Computer, key_code: KeyCode, logical_key: Key) {
    let world = computer.app.world_mut();
    let window = world.query_filtered::<Entity, With<Window>>().single(world).unwrap();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        let (key_code, logical_key) = (key_code, logical_key.clone());
        let text = None;
        let event = KeyboardInput { key_code, logical_key, state, text, repeat: false, window };
        computer.app.world_mut().write_message(event);
        computer.wait(0.02);
    }
}

fn change_file(computer: &mut Computer, name: &str, change: impl Fn(&str) -> Option<String>) {
    let path = computer.home.join("data").join(name);
    let whole = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data").join(name);
    let whole = std::fs::read_to_string(whole).unwrap();
    match change(&whole) {
        Some(text) => std::fs::write(&path, text).unwrap(),
        None => _ = std::fs::remove_file(&path),
    }
    computer.session_mut().folder.forget();
}

/// One thing that somebody does. Most of them are short.
fn act(computer: &mut Computer, dice: &mut Dice) -> String {
    let pad = dice.below(5);
    let buttons: Vec<PadButton> = PadButton::ALL.iter().map(|(_, button)| *button).collect();
    match dice.below(40) {
        0..=17 => {
            let button = dice.one(&buttons);
            computer.tap(pad, button);
            format!("pad {pad} taps {button:?}")
        }
        18..=20 => {
            let hold: Vec<PadButton> = buttons.into_iter().filter(|_| dice.below(5) == 0).collect();
            let mut stick =
                || sim::Vec2::new(dice.below(3) as f32 - 1.0, dice.below(3) as f32 - 1.0);
            let (left, right) = (stick(), stick());
            computer.hold(pad, Some(Pad { hold: hold.clone(), left, right }));
            computer.wait(dice.below(40) as f32 / 60.0);
            format!("pad {pad} holds {hold:?}")
        }
        21 | 22 => {
            computer.pull_out(pad);
            format!("pad {pad} is pulled out")
        }
        23 | 24 => {
            computer.plug_in(pad);
            format!("pad {pad} is plugged in")
        }
        25..=30 => {
            let (code, key) = dice.one(&KEYS);
            press_key(computer, code, key.clone());
            format!("key {key:?}")
        }
        31 => {
            let letter = dice.one(&["x", "y", "a", "1", ".", ":", "\u{e9}", "-"]);
            press_key(computer, KeyCode::KeyX, Key::Character(letter.into()));
            format!("letter {letter}")
        }
        32 => {
            // They do something together with F1.
            let keys = [(KeyCode::KeyP, "p"), (KeyCode::KeyR, "r"), (KeyCode::KeyT, "t")];
            let (code, letter) = dice.one(&keys);
            press_key(computer, code, Key::Character(letter.into()));
            format!("key {letter}")
        }
        33 => {
            let world = computer.app.world_mut();
            let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
            window.focused = !window.focused;
            computer.wait(0.1);
            "the focus changes".into()
        }
        34 => {
            let files = ["feel.toml", "bots.toml", "maps/bridge.toml", "maps/switchback.toml"];
            let more = ["modifiers/dust.toml", "spiders/short.toml", "weapons/spear.toml"];
            let name = dice.one(&[&files[..], &more[..]].concat());
            let way = dice.below(6);
            change_file(computer, name, |whole| match way {
                0 => Some(String::new()),
                1 => None,
                2 => Some(whole[..whole.len() / 2].into()),
                3 => Some(whole.replace('5', "-5")),
                _ => Some(whole.into()),
            });
            computer.wait(0.4);
            format!("{name} is saved, way {way}")
        }
        35 => {
            let seconds = dice.one(&[1.0, 2.0, 5.0, 15.0]);
            computer.wait(seconds);
            format!("{seconds} seconds")
        }
        _ => {
            computer.wait(dice.below(60) as f32 / 60.0);
            "a moment".into()
        }
    }
}

/// What has to be right at any time.
fn look_for_nonsense(computer: &Computer) -> Result<(), String> {
    let (session, seats) = (computer.session(), computer.seats());
    let players = session.game.players();
    if seats.devices.len() > MOST_PLAYERS || !(1..=MOST_PLAYERS).contains(&players) {
        return Err(format!("{} seats and {players} players", seats.devices.len()));
    }
    for (i, device) in seats.devices.iter().enumerate() {
        if seats.devices[..i].contains(device) {
            return Err(format!("{device:?} has two seats"));
        }
    }
    let is_here = session.online.is_none() && session.watching.is_none();
    if *session.menu.screen() == Screen::Closed && is_here {
        // With F1, people who tune the feel can stop the time.
        if session.game.paused && !session.show_details {
            return Err("the match stands still without a menu".into());
        }
        if seats.devices.is_empty() {
            return Err("nobody plays this match".into());
        }
        // After a match there's always room, because the next one can be bigger.
        let is_over = matches!(session.game.phase(), Phase::MatchOver { .. });
        if seats.devices.len() > players && !is_over {
            return Err(format!(
                "{} people for {players} spiders, {:?}",
                seats.devices.len(),
                session.problem
            ));
        }
    }
    let view = session.shown().view();
    if view.spiders.iter().any(|spider| !spider.at.is_finite()) {
        return Err("a spider is nowhere".into());
    }
    Ok(())
}

/// Whatever is on the screen, somebody with a gamepad gets back to the start.
fn goes_home(computer: &mut Computer) -> Result<(), String> {
    const PAD: usize = 9;
    for name in ["feel.toml", "bots.toml", "maps/bridge.toml", "maps/switchback.toml"] {
        change_file(computer, name, |whole| Some(whole.into()));
    }
    computer.plug_in(PAD);
    computer.wait(2.0);
    for _ in 0..40 {
        computer.wait(1.3);
        match computer.screen().clone() {
            Screen::Start => return Ok(()),
            Screen::Closed => computer.tap(PAD, PadButton::Select),
            _ if computer.session().menu.items().contains(&Item::LeaveMatch) => {
                computer.pick(PAD, Item::LeaveMatch);
            }
            _ => computer.tap(PAD, PadButton::B),
        }
    }
    Err(format!("it stays on {:?}", computer.screen()))
}

/// Returns what somebody did, if that led to something that shouldn't be.
fn one_evening(seed: u64) -> Result<(), String> {
    let mut dice = Dice::new(seed);
    let mut computer = Computer::new(&format!("monkey {seed}"));
    computer.session_mut().menu.bots.wanted = dice.one(&[None, Some(1), Some(3)]);
    let mut done = Vec::new();
    for _ in 0..250 {
        done.push(format!("{:?}: {}", computer.screen().clone(), act(&mut computer, &mut dice)));
        // Somebody who quits begins another evening.
        let world = computer.app.world_mut();
        if world.resource_mut::<Messages<AppExit>>().drain().count() > 0 {
            break;
        }
        look_for_nonsense(&computer).map_err(|what| {
            let last = done.len().saturating_sub(25);
            format!("seed {seed}: {what}\n{}", done[last..].join("\n"))
        })?;
    }
    goes_home(&mut computer).map_err(|what| {
        let last = done.len().saturating_sub(25);
        format!("seed {seed}: {what}\n{}", done[last..].join("\n"))
    })
}

/// Two of them, each at home, from the lobby on. What comes when is up to the network, so
/// these evenings aren't always the same.
fn one_evening_between_two_homes(seed: u64) -> Result<(), String> {
    let mut dice = Dice::new(seed);
    let mut both = ["Ann", "Bo"].map(|name| Computer::new(&format!("{name} monkey {seed}")));
    meet_in_lobby(&mut both);
    let mut done = Vec::new();
    let tell = |what: String, done: &[String]| {
        let last = done.len().saturating_sub(25);
        format!("seed {seed}: {what}\n{}", done[last..].join("\n"))
    };
    let mut matches = 0;
    for _ in 0..100 {
        let who = dice.below(2);
        let screen = both[who].screen().clone();
        done.push(format!("{who} on {screen:?}: {}", act(&mut both[who], &mut dice)));
        if both[0].session().menu.lit() == Some(Item::StartMatch) && dice.below(3) == 0 {
            both[0].tap(0, PadButton::A);
            done.push("0 starts the match".into());
        }
        // The packets between them are real.
        for _ in 0..30 {
            both.iter_mut().for_each(Computer::picture);
            std::thread::sleep(Duration::from_millis(1));
        }
        for computer in &both {
            look_for_nonsense(computer).map_err(|what| tell(what, &done))?;
            let online = computer.session().online.as_ref();
            matches += u32::from(online.is_some_and(|online| online.is_playing()));
        }
        let quit = |computer: &mut Computer| {
            let world = computer.app.world_mut();
            world.resource_mut::<Messages<AppExit>>().drain().count() > 0
        };
        if both.iter_mut().any(quit) {
            break;
        }
    }
    println!("seed {seed}: {} things done, {matches} looks at a match", done.len());
    both.iter_mut().try_for_each(|it| goes_home(it).map_err(|what| tell(what, &done)))
}

fn seeds(few: Range<u64>) -> Range<u64> {
    let Ok(more) = std::env::var("MONKEY") else { return few };
    let (from, until) = more.split_once("..").expect("MONKEY=FROM..UNTIL");
    from.parse().unwrap()..until.parse().unwrap()
}

fn try_evenings(few: Range<u64>, evening: fn(u64) -> Result<(), String>) {
    let mut wrong = Vec::new();
    for seed in seeds(few) {
        let result = std::panic::catch_unwind(|| evening(seed));
        let what = result.unwrap_or_else(|_| Err(format!("seed {seed}: it crashed")));
        wrong.extend(what.err().inspect(|what| println!("{what}\n")));
    }
    assert!(wrong.is_empty(), "{} evenings went wrong", wrong.len());
}

#[test]
fn a_monkey_finds_no_way_to_break_an_evening() {
    try_evenings(0..4, one_evening);
}

#[test]
fn two_monkeys_find_no_way_to_break_an_evening_online() {
    try_evenings(0..1, one_evening_between_two_homes);
}

/// The file from last time can be from an older version, cut off, or edited by hand. The
/// game starts with it all the same.
#[test]
fn any_file_from_last_time_lets_the_game_start() {
    let whole = "name=Sam\naddress=192.0.2.10:9000\nvolume=3\nmap=all\nswords=short,long,short,regular\n\
                 colors=violet,,mint,\nheads=,skull,,\nwins=3\nweapons=few,-pistol\nbots=Hard\nshake=less\n\
                 flashes=off\nback=1700000000 7777 2 00000000000000ff 0 - 10.0.0.1:7777\n";
    let values = [
        "",
        "=",
        "-1",
        "0",
        "99999999999999999999",
        "all",
        "gone",
        "short",
        ",,,,,,,,",
        "a,b,c,d,e,f,g",
        "few,-pistol,-shotgun,-spear,-grenade,-sword",
        "\u{e9}\u{0}",
        "1 2 3 4 5 6 7 8 9",
        "NaN",
    ];
    let path = std::env::temp_dir().join(format!("spiders-{}-any-file", std::process::id()));
    let data = crate::files::DataFolder::find().unwrap().read().unwrap();
    let mut dice = Dice::new(7);
    for _ in 0..3000 {
        let mut lines: Vec<String> = whole.lines().map(String::from).collect();
        for _ in 0..1 + dice.below(3) {
            let number = dice.below(lines.len());
            let key = lines[number].split('=').next().unwrap_or_default().to_string();
            match dice.below(5) {
                0 => lines[number] = key,
                1 => lines.truncate(number + 1),
                2 => lines.swap(0, number),
                _ => lines[number] = format!("{key}={}", dice.one(&values)),
            }
        }
        let text = lines.join("\n");
        std::fs::write(&path, &text).unwrap();
        let remembered = Remembered::read(path.clone());
        let picks: Picks = remembered.picks.clone().fit(&data);
        for players in 1..=MOST_PLAYERS {
            let config = picks.config(players, 1);
            if let Err(error) = crate::game::Game::new(data.clone(), &config) {
                panic!("{error}, with {players} players and\n{text}");
            }
        }
        // Written down and read again, it stays as it is.
        let mut again = Remembered::read(path.clone());
        again.keep_picks(&Picks { wins_needed: Some(4), ..picks.clone() });
        again.keep_picks(&picks);
        let last = Remembered::read(path.clone()).picks.fit(&data);
        assert_eq!(
            (last.maps, last.swords, last.weapons),
            (picks.maps, picks.swords, picks.weapons)
        );
    }
    std::fs::remove_file(path).unwrap();
}
