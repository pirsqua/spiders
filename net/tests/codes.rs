//! Finding each other with a code, through the real library and a small internet on this
//! computer. Time is real in here, so these tests take as long as it says.

mod common;
#[path = "common/helpers.rs"]
mod helpers;

use common::{BUILD, SMALL_MAPS, data, me, sim_tests::Bot, table};
use helpers::Internet;
use net::{Address, Code, EndReason, Helpers, IrohTransport, OnlineGame, Route, Settings};
use net::{Signal, Stage, Ticket, Transport, Trouble};
use sim::Input;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Test machines pause a program now and then, and that's not what these are about.
fn settings() -> Settings {
    Settings {
        silence_limit: Duration::from_secs(4),
        lobby_limit: Duration::from_secs(20),
        check_limit: Duration::from_secs(20),
        ..Settings::default()
    }
}

fn transport(code: Option<Code>, helpers: &Helpers) -> Box<dyn Transport> {
    Box::new(IrohTransport::new(code, helpers.clone()).unwrap())
}

/// A computer in a home of its own.
struct Home {
    game: Option<OnlineGame>,
    bot: Bot,
    last: Instant,
    hashes: BTreeMap<u32, u64>,
}

impl Home {
    fn new(game: OnlineGame, number: u64) -> Self {
        let (bot, last) = (Bot::new(number + 1), Instant::now());
        Home { game: Some(game), bot, last, hashes: BTreeMap::new() }
    }

    fn game(&mut self) -> &mut OnlineGame {
        self.game.as_mut().expect("this one is closed")
    }

    fn stage(&self) -> Stage<'_> {
        self.game.as_ref().expect("this one is closed").stage()
    }

    fn update(&mut self) {
        let Some(game) = &mut self.game else { return };
        let input: Input = self.bot.next();
        game.update(std::mem::replace(&mut self.last, Instant::now()).elapsed(), &[input]);
        if let Stage::Playing(session) = game.stage() {
            let last = session.final_frame();
            let new = last.saturating_sub(20)..=last;
            self.hashes.extend(new.filter_map(|it| Some((it, session.final_hash(it)?))));
        }
    }

    fn in_lobby(&self) -> usize {
        match self.stage() {
            Stage::Lobby(lobby) => lobby.machines.len(),
            _ => 0,
        }
    }

    fn is_playing_with(&self, machines: usize) -> bool {
        let Stage::Playing(session) = self.stage() else { return false };
        session.who_is_here().iter().filter(|here| **here).count() == machines
    }

    fn routes(&self) -> impl Iterator<Item = Route> + '_ {
        (0..3).filter_map(|machine| self.game.as_ref()?.route(machine))
    }

    fn frame(&self) -> u32 {
        match self.stage() {
            Stage::Playing(session) => session.final_frame(),
            _ => 0,
        }
    }
}

fn open(transport: Box<dyn Transport>) -> OnlineGame {
    let mut game = OnlineGame::open(transport, data(), me("Ann", 1), table(4), settings());
    game.set_maps(SMALL_MAPS.map(String::from).into());
    game.set_wins_needed(Some(10));
    game
}

fn join(transport: Box<dyn Transport>, code: Code, name: &str) -> OnlineGame {
    OnlineGame::join(transport, data(), me(name, 1), code.address(), settings())
}

fn run_until(homes: &mut [Home], what: &str, done: impl Fn(&[Home]) -> bool) {
    let began = Instant::now();
    while !done(homes) {
        assert!(began.elapsed() < Duration::from_secs(60), "not within a minute: {what}");
        homes.iter_mut().for_each(Home::update);
        std::thread::sleep(Duration::from_millis(3));
    }
}

/// Ann has opened a match, and so many others have found it with the code.
fn together(code: Code, guests: usize, helpers: &Helpers) -> Vec<Home> {
    let mut homes = vec![Home::new(open(transport(Some(code), helpers)), 0)];
    for guest in 1..=guests {
        let game = join(transport(None, helpers), code, &format!("Guest {guest}"));
        homes.push(Home::new(game, guest as u64));
    }
    run_until(&mut homes, "everybody is in the lobby", |homes| {
        homes.iter().all(|home| home.in_lobby() == homes.len())
    });
    homes
}

fn start(homes: &mut [Home]) {
    homes[0].game().start();
    run_until(homes, "the match runs", |homes| {
        homes.iter().all(|home| home.is_playing_with(homes.len()))
    });
}

fn assert_same_game(homes: &[Home]) {
    for home in &homes[1..] {
        let first = &homes[0].hashes;
        let both = || home.hashes.iter().filter(|(frame, _)| first.contains_key(frame));
        assert!(both().count() > 100, "only {} frames in common", both().count());
        both().for_each(|(frame, hash)| assert_eq!(hash, &first[frame], "frame {frame}"));
    }
}

#[test]
fn three_homes_find_each_other_with_a_code() {
    let internet = Internet::new();
    for only_relay in [false, true] {
        let helpers = Helpers { only_relay, ..internet.helpers() };
        let mut homes = together(Code::random(), 2, &helpers);
        // The guests look for the way to each other before the match begins.
        let wanted = if only_relay { Route::Relay } else { Route::Direct };
        run_until(&mut homes, "everybody has found everybody", |homes| {
            homes.iter().all(|home| home.routes().filter(|it| *it == wanted).count() == 2)
        });
        assert!(homes.iter_mut().all(|home| home.game().signal() == Signal::Good));
        start(&mut homes);
        run_until(&mut homes, "five seconds were played", |homes| homes[0].frame() > 300);
        assert_same_game(&homes);
    }
}

/// The game was closed, or crashed. Guests have a new key when they open it again, and the
/// opener has the one that belongs to the code.
#[test]
fn a_closed_game_finds_the_way_back() {
    let internet = Internet::new();
    let (code, helpers) = (Code::random(), internet.helpers());
    let mut homes = together(code, 2, &helpers);
    start(&mut homes);
    for (closed, code) in [(2, None), (0, Some(code))] {
        let ticket = homes[closed].game().ticket().unwrap().to_string();
        homes[closed].game = None;
        run_until(&mut homes, "the others have noticed", |homes| {
            homes.iter().filter(|home| home.game.is_some()).all(|home| home.is_playing_with(2))
        });
        let ticket: Ticket = ticket.parse().unwrap();
        assert!(ticket.addresses.iter().flatten().all(|it| matches!(it, Address::Key(_))));
        let way = transport(code, &helpers);
        let game = OnlineGame::come_back(way, data(), BUILD, ticket, settings());
        homes[closed] = Home::new(game, closed as u64);
        run_until(&mut homes, "all three are in the match again", |homes| {
            homes.iter().all(|home| home.is_playing_with(3))
        });
        let frame = homes[1].frame();
        run_until(&mut homes, "they've played on", |homes| homes[1].frame() > frame + 150);
        assert_same_game(&homes);
    }
}

/// After a match, everybody meets in the lobby again, and nobody has to look for anybody.
#[test]
fn the_next_lobby_uses_the_same_connections() {
    let internet = Internet::new();
    let code = Code::random();
    let mut homes = together(code, 1, &internet.helpers());
    start(&mut homes);
    for (i, home) in homes.iter_mut().enumerate() {
        let mut game = home.game.take().unwrap();
        game.leave(true);
        let way = game.into_transport();
        home.game = Some(if i == 0 { open(way) } else { join(way, code, "Bo") });
    }
    let began = Instant::now();
    run_until(&mut homes, "both are in the lobby", |homes| {
        homes.iter().all(|home| home.in_lobby() == 2)
    });
    assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
}

#[test]
fn it_says_why_nobody_answers() {
    let internet = Internet::new();
    let trouble = |game: &OnlineGame| match game.route(0) {
        Some(Route::None(trouble)) => trouble,
        _ => Trouble::Looking,
    };
    let patient = settings().lobby_limit;
    let why = |helpers: &Helpers, code: Code, wanted: Trouble| {
        let mut home = Home::new(join(transport(None, helpers), code, "Bo"), 1);
        let began = Instant::now();
        while trouble(home.game()) != wanted {
            assert!(began.elapsed() < patient / 2, "{:?}", trouble(home.game()));
            home.update();
            std::thread::sleep(Duration::from_millis(3));
        }
        home
    };
    // Nobody has ever had this code.
    let code = Code::random();
    let mut home = why(&internet.helpers(), code, Trouble::Unknown);
    // Somebody had this one, but isn't there anymore.
    let old = Code::random();
    let mut opener = transport(Some(old), &internet.helpers());
    while opener.signal() != Signal::Good {
        std::thread::sleep(Duration::from_millis(3));
    }
    opener.finish();
    drop(opener);
    std::thread::sleep(Duration::from_secs(1));
    why(&internet.helpers(), old, Trouble::Silent);
    // And this is without any internet.
    let nowhere = Some("http://127.0.0.1:9".to_string());
    let helpers = Helpers { relay: nowhere.clone(), lookup: nowhere, ..Helpers::default() };
    why(&helpers, old, Trouble::Offline);
    // Trying goes on for a while, because the opener may only be a moment late.
    home.last = Instant::now() - patient;
    home.update();
    let Stage::Ended(reason) = home.stage() else { panic!("still trying") };
    assert_eq!(*reason, EndReason::CodeLeadsNowhere(Trouble::Unknown));
}
