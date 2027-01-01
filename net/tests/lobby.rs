//! Getting a match started, and saying clearly why when that doesn't work.

mod common;

use common::{BAD, GOOD, Party, address, data, holding, me, me_with, ms, sim_tests, sword_data};
use net::packet::{LobbyMessage, MatchPlan, Packet};
use net::{Conditions, FakeTransport, Me, OnlineGame, Settings, Stage, Transport};
use sim::{
    GameData, Input, Level, Look, ModifierPick, Often, PlayerSetup, WeaponKind, WeaponPicks,
};
use std::net::SocketAddr;
use std::time::Duration;

/// A lobby with someone who opened it, for up to four players.
fn opened(conditions: Conditions) -> Party {
    let mut party = Party::new(1, conditions);
    party.open(1, 4, Settings::default());
    party
}

fn join(party: &mut Party, name: &str) {
    party.join(me(name, 1), data(), Settings::default());
}

fn is_playing(game: &OnlineGame) -> bool {
    matches!(game.stage(), Stage::Playing(_))
}

fn start_and_wait(party: &mut Party) {
    party.machines[0].game.start();
    party.run(Duration::from_secs(9));
}

#[test]
fn everyone_gets_a_seat_in_the_order_they_came() {
    let mut party = opened(GOOD);
    party.join(me("Ann", 2), data(), Settings::default());
    party.run(Duration::from_secs(1));
    join(&mut party, "Bo");
    party.run(Duration::from_secs(1));
    for machine in &party.machines {
        let Stage::Lobby(lobby) = machine.game.stage() else { panic!("not in the lobby") };
        let lobby: Vec<_> =
            lobby.machines.iter().map(|it| (it.name.as_str(), it.players.len())).collect();
        assert_eq!(lobby, [("Opener", 1), ("Ann", 2), ("Bo", 1)]);
    }
    party.machines[0].game.start();
    party.run(Duration::from_secs(3));
    let seats: Vec<_> = party.machines.iter().map(|it| it.session().my_players()).collect();
    assert_eq!(seats, [0..1, 1..3, 3..4]);
    party.assert_in_sync(&[0, 1, 2]);
}

/// Someone opens a match with these data files and spiders, and others join with theirs.
fn picking(conditions: Conditions, seed: u64, everyone: &[&[&str]]) -> Party {
    let mut party = Party::new(seed, conditions);
    for (i, spiders) in everyone.iter().enumerate() {
        if i == 0 {
            let transport = Box::new(party.network.connect(address(0)));
            let (me, table) = (me_with("Opener", spiders), common::table(4));
            let game = OnlineGame::open(transport, sword_data(), me, table, Settings::default());
            let mut opener = common::Machine::new(game, 0, spiders.len());
            opener.data = sword_data();
            party.machines.push(opener);
        } else {
            party.join(me_with(&format!("Guest {i}"), spiders), sword_data(), Settings::default());
            party.run_until("they're there", |party| party.in_lobby() == i + 1);
        }
    }
    party
}

/// What this machine shows in the lobby: the map, and everybody's spider.
fn seen_by(party: &Party, machine: usize) -> (String, Vec<String>) {
    let Stage::Lobby(lobby) = party.machines[machine].game.stage() else {
        panic!("{machine} isn't in the lobby");
    };
    let players = lobby.machines.iter().flat_map(|it| &it.players);
    (lobby.maps[0].clone(), players.map(|it| it.spider.clone()).collect())
}

/// What this machine plays with.
fn played_by(party: &Party, machine: usize) -> (String, Vec<String>) {
    let config = party.machines[machine].session().sim().config();
    (config.maps[0].clone(), config.players.iter().map(|it| it.spider.clone()).collect())
}

fn picks(map: &str, spiders: &[&str]) -> (String, Vec<String>) {
    (map.into(), spiders.iter().map(|it| it.to_string()).collect())
}

#[test]
fn everyone_sees_what_the_others_pick() {
    let mut party = picking(BAD, 1, &[&["basic"], &["long", "short"]]);
    party.run(Duration::from_secs(2));
    for machine in 0..2 {
        assert_eq!(seen_by(&party, machine), picks("first", &["basic", "long", "short"]));
    }
    // They go through all of them, and end somewhere else.
    for spider in ["long", "short", "basic", "long"] {
        party.machines[1].game.set_players(holding(&[spider, "basic"]));
        // Their own screen doesn't wait for the opener.
        assert_eq!(seen_by(&party, 1).1[1..], [spider, "basic"]);
        party.run(ms(30));
    }
    party.machines[0].game.set_players(holding(&["short"]));
    party.machines[0].game.set_maps(vec!["bridge".into()]);
    // The map belongs to the one who opened the match.
    party.machines[1].game.set_maps(vec!["first".into()]);
    party.run(Duration::from_secs(2));
    // Someone who comes late sees it as well.
    party.join(me_with("Late", &["long"]), sword_data(), Settings::default());
    party.run(Duration::from_secs(3));
    let last = picks("bridge", &["short", "long", "basic", "long"]);
    (0..3).for_each(|machine| assert_eq!(seen_by(&party, machine), last));
    party.machines[0].game.start();
    party.run(Duration::from_secs(5));
    (0..3).for_each(|machine| assert_eq!(played_by(&party, machine), last));
    party.assert_in_sync(&[0, 1, 2]);
}

/// Like the map: everybody sees them, the opener decides, and the match has them.
#[test]
fn modifiers_are_the_same_for_everyone() {
    let mut party = picking(BAD, 3, &[&["basic"], &["long"], &["short"]]);
    let pick = |modifier: &str, level| ModifierPick { modifier: modifier.into(), level };
    let wanted = vec![pick("dust", Level::Strong), pick("overgrown", Level::Normal)];
    party.machines[0].game.set_modifiers(vec![pick("overgrown", Level::Strong)]);
    party.run(ms(300));
    party.machines[0].game.set_modifiers(wanted.clone());
    party.machines[1].game.set_modifiers(Vec::new());
    party.run(Duration::from_secs(2));
    for machine in &party.machines {
        let Stage::Lobby(lobby) = machine.game.stage() else { panic!("not in the lobby") };
        assert_eq!(lobby.modifiers, wanted);
    }
    party.machines[0].game.start();
    party.machines[0].game.set_modifiers(Vec::new());
    party.run(Duration::from_secs(6));
    for machine in &party.machines {
        assert_eq!(machine.session().sim().config().modifiers, wanted);
    }
    assert!(party.assert_in_sync(&[0, 1, 2]) > 60);
}

/// The same for how long a match takes. Only the opener's number counts, and the match
/// ends for everybody in the same frame.
#[test]
fn everyone_plays_to_the_same_number_of_wins() {
    let mut party = picking(BAD, 3, &[&["basic"], &["long"], &["short"]]);
    let seen = |party: &Party| {
        party
            .machines
            .iter()
            .map(|machine| match machine.game.stage() {
                Stage::Lobby(lobby) => lobby.wins_needed,
                _ => panic!("not in the lobby"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(seen(&party), [None; 3]);
    party.machines[0].game.set_wins_needed(Some(7));
    party.run(ms(300));
    party.machines[0].game.set_wins_needed(Some(1));
    party.machines[2].game.set_wins_needed(Some(9));
    party.run(Duration::from_secs(2));
    assert_eq!(seen(&party), [Some(1); 3]);
    party.machines[0].game.start();
    party.machines[0].game.set_wins_needed(None);
    party.run(Duration::from_secs(6));
    for machine in &party.machines {
        let sim = machine.session().sim();
        assert_eq!((sim.config().wins_needed, sim.wins_needed()), (Some(1), 1));
    }
    assert!(party.assert_in_sync(&[0, 1, 2]) > 60);
}

/// The same for the maps that take turns and the weapons that appear.
#[test]
fn everyone_gets_the_same_maps_and_weapons() {
    let mut party = picking(BAD, 5, &[&["basic"], &["long"], &["short"]]);
    let both = vec!["bridge".to_string(), "switchback".into()];
    let few = WeaponPicks { often: Often::Few, off: vec![WeaponKind::Pistol, WeaponKind::Blade] };
    party.machines[0].game.set_maps(both.clone());
    party.machines[0].game.set_weapons(few.clone());
    party.machines[1].game.set_maps(vec!["first".into()]);
    party.machines[1].game.set_weapons(WeaponPicks::default());
    party.run(Duration::from_secs(2));
    for machine in &party.machines {
        let Stage::Lobby(lobby) = machine.game.stage() else { panic!("not in the lobby") };
        assert_eq!((&lobby.maps, &lobby.weapons), (&both, &few));
    }
    party.machines[0].game.start();
    party.machines[0].game.set_weapons(WeaponPicks::default());
    party.run(Duration::from_secs(6));
    for machine in &party.machines {
        let config = machine.session().sim().config();
        assert_eq!((&config.maps, &config.weapons), (&both, &few));
    }
    assert!(party.assert_in_sync(&[0, 1, 2]) > 60);
}

/// The opener's word counts, whatever is still on its way.
#[test]
fn a_change_at_the_last_moment_is_the_same_for_everyone() {
    let (mut before, mut after) = (0, 0);
    for seed in 0..24 {
        let mut party = picking(BAD, seed, &[&["basic"], &["basic"], &["basic"]]);
        party.run(ms(400));
        party.machines[1].game.set_players(holding(&["long"]));
        // From nothing at all to longer than a packet needs.
        party.run(ms(seed * 20));
        party.machines[2].game.set_players(holding(&["short"]));
        party.machines[0].game.set_players(holding(&["short"]));
        party.machines[0].game.set_maps(vec!["bridge".into()]);
        party.machines[0].game.start();
        // Too late, for all of them.
        party.machines[0].game.set_players(holding(&["long"]));
        party.machines[0].game.set_maps(vec!["first".into()]);
        party.run(ms(20));
        party.machines[1].game.set_players(holding(&["short"]));
        party.run(Duration::from_secs(4));
        let played = played_by(&party, 0);
        assert_eq!((played.0.as_str(), played.1[0].as_str()), ("bridge", "short"));
        assert_eq!(played.1[2], "basic", "nobody could have known");
        (1..3).for_each(|machine| assert_eq!(played_by(&party, machine), played));
        assert!(party.assert_in_sync(&[0, 1, 2]) > 60);
        match played.1[1].as_str() {
            "basic" => before += 1,
            "long" => after += 1,
            other => panic!("{other}"),
        }
    }
    assert!(before > 2 && after > 2, "both should happen here: {before}, {after}");
}

#[test]
fn nobody_can_change_how_many_they_are_or_send_endless_names() {
    let mut party = picking(GOOD, 1, &[&["basic"], &["long"]]);
    party.machines[1].game.set_players(holding(&["long", "long", "long", "long"]));
    party.machines[0].game.set_players(Vec::new());
    party.run(Duration::from_secs(1));
    assert_eq!(seen_by(&party, 0).1, ["basic", "long"]);
    // The opener doesn't pass this on, so nobody's packets get too big.
    let endless = "x".repeat(500);
    party.machines[1].game.set_players(holding(&[&endless]));
    party.run(Duration::from_secs(1));
    assert_eq!(seen_by(&party, 0).1, ["basic", "long"]);
    for look in [looking(&endless, ""), looking("", &endless)] {
        party.machines[1].game.set_players(vec![look]);
        party.run(Duration::from_secs(1));
        assert_eq!(looks_seen_by(&party, 0), [Look::default(), Look::default()]);
    }
    party.join(me_with("Bo", &[&endless]), sword_data(), Settings::default());
    party.run(Duration::from_secs(1));
    assert_eq!(party.in_lobby(), 2);
}

fn looking(color: &str, head: &str) -> PlayerSetup {
    let look = Look { color: color.into(), head: head.into() };
    PlayerSetup { look, ..PlayerSetup::new("basic") }
}

fn looks_seen_by(party: &Party, machine: usize) -> Vec<Look> {
    let Stage::Lobby(lobby) = party.machines[machine].game.stage() else {
        panic!("{machine} isn't in the lobby");
    };
    lobby.machines.iter().flat_map(|it| &it.players).map(|it| it.look.clone()).collect()
}

/// Colors and heads travel like the swords do. Two can wish for the same one: everybody
/// has the same list, so everybody sees the same one get it.
#[test]
fn everyone_sees_what_the_others_look_like() {
    let mut party = picking(BAD, 3, &[&["basic"], &["basic", "basic"]]);
    party.machines[0].game.set_players(vec![looking("violet", "")]);
    let guests = vec![looking("violet", "skull"), looking("mint", "alien")];
    party.machines[1].game.set_players(guests);
    party.run(Duration::from_secs(2));
    let last = [looking("violet", ""), looking("violet", "skull"), looking("mint", "alien")];
    let looks = last.each_ref().map(|it| it.look.clone());
    (0..2).for_each(|machine| assert_eq!(looks_seen_by(&party, machine), looks));
    party.machines[0].game.start();
    party.run(Duration::from_secs(5));
    for machine in &party.machines {
        assert_eq!(machine.session().sim().config().players, last);
    }
    party.assert_in_sync(&[0, 1]);
}

#[test]
fn a_match_starts_on_a_terrible_connection() {
    let terrible = Conditions { loss: 0.4, repeats: 0.3, ..BAD };
    for seed in 0..5 {
        let party = Party::playing_with(&[1; 4], seed, terrible, |_| Settings::default());
        assert!(party.machines.iter().all(|it| is_playing(&it.game)));
    }
}

#[test]
fn a_full_match_says_so() {
    let mut party = opened(GOOD);
    party.join(me("Ann", 2), data(), Settings::default());
    party.run(Duration::from_secs(1));
    party.join(me("Two more", 2), data(), Settings::default());
    party.run(Duration::from_secs(1));
    assert_eq!(party.end_of(2), "The match is full. It has 4 places.");
    assert_eq!(party.in_lobby(), 2);
}

#[test]
fn leaving_the_lobby_makes_room() {
    let mut party = opened(GOOD);
    join(&mut party, "Ann");
    party.run(Duration::from_secs(1));
    assert_eq!(party.in_lobby(), 2);
    party.machines[1].game.leave(true);
    party.run(ms(200));
    assert_eq!(party.in_lobby(), 1);
    // Someone who just vanishes takes a little longer.
    join(&mut party, "Bo");
    party.run(Duration::from_secs(1));
    party.machines[2].on = false;
    party.run(Duration::from_secs(6));
    assert_eq!(party.in_lobby(), 1);
}

#[test]
fn a_closed_lobby_and_a_wrong_address_have_their_own_messages() {
    let mut party = opened(GOOD);
    join(&mut party, "Ann");
    party.run(Duration::from_secs(1));
    party.machines[0].game.leave(true);
    party.run(Duration::from_secs(1));
    assert_eq!(party.end_of(1), "The player who opened the match is gone.");

    let mut party = opened(GOOD);
    party.machines[0].on = false;
    join(&mut party, "Ann");
    party.run(Duration::from_secs(6));
    assert!(party.end_of(1).starts_with("Nobody answers at 10.0.0.1:7777."));
}

#[test]
fn another_build_is_refused() {
    let mut party = opened(GOOD);
    party.join(Me { build: "old".into(), ..me("Ann", 1) }, data(), Settings::default());
    party.run(Duration::from_secs(1));
    let message = "Opener has another version of the game: test build. Everyone needs the same.";
    assert_eq!(party.end_of(1), message);
    assert_eq!(party.in_lobby(), 1);
}

/// The same data with a stronger pull.
fn other_data() -> GameData {
    let map = "name = \"Empty\"\nroom = [20.0, 20.0]\nspawns = [[0.0, 0.0]]";
    sim_tests::data(map, "[feel.web]\npull = 9.0")
}

#[test]
fn other_data_files_are_refused() {
    let mut party = opened(GOOD);
    party.join(me("Ann", 1), other_data(), Settings::default());
    party.run(Duration::from_secs(1));
    assert!(party.end_of(1).starts_with("Your data files differ from the ones Opener has."));
    assert_eq!(party.in_lobby(), 1);
}

/// A connection that changes packets on the way out.
struct Tampering {
    inner: FakeTransport,
    change: fn(&mut Packet),
}

impl Transport for Tampering {
    fn send(&mut self, to: SocketAddr, bytes: &[u8]) {
        let mut packet = Packet::from_bytes(bytes).unwrap();
        (self.change)(&mut packet);
        self.inner.send(to, &packet.to_bytes());
    }

    fn receive(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        self.inner.receive()
    }
}

/// Lets Ann and Bo join, changes what Bo says, and returns what everyone sees
/// when the match should start.
fn with_a_different_bo(change: fn(&mut Packet)) -> Vec<String> {
    let mut party = opened(GOOD);
    join(&mut party, "Ann");
    party.run(ms(500));
    let inner = party.network.connect(address(2));
    let bo = Box::new(Tampering { inner, change });
    party.join_through(bo, me("Bo", 1), data(), Settings::default());
    party.run(Duration::from_secs(1));
    assert_eq!(party.in_lobby(), 3);
    start_and_wait(&mut party);
    (0..3).map(|machine| party.end_of(machine)).collect()
}

/// Everyone hears that it was Bo, and what differs.
fn assert_blames_bo(messages: &[String], what: &str) {
    for message in messages {
        assert!(message.starts_with("The match didn't start: "), "{message}");
        assert!(message.ends_with(what), "{message}");
    }
    assert!(messages[0].contains("Bo") && messages[1].contains("Bo"), "{messages:?}");
    assert!(messages[2].contains("you"), "{messages:?}");
}

/// The opener compares when someone joins, and everyone compares again with
/// everyone right before the match.
#[test]
fn the_last_check_finds_every_difference_and_says_whose_it_is() {
    let messages = with_a_different_bo(|packet| {
        if let Packet::Check { check, .. } = packet {
            check.build = "newer".into();
        }
    });
    assert_blames_bo(&messages, "have different versions of the game.");

    let messages = with_a_different_bo(|packet| {
        if let Packet::Check { check, .. } = packet {
            check.data ^= 1;
        }
    });
    assert_blames_bo(&messages, "have different data files.");

    let messages = with_a_different_bo(|packet| {
        if let Packet::Check { check, .. } = packet {
            check.setup ^= 1;
        }
    });
    assert_blames_bo(&messages, "have different match setups.");

    let messages = with_a_different_bo(|packet| {
        if let Packet::Check { check, .. } = packet {
            check.rules ^= 1;
        }
    });
    assert_blames_bo(&messages, "results in a short trial match, so their builds differ.");
}

/// The setup itself arrives changed on one machine: the same as above, but for real.
#[test]
fn a_different_setup_is_refused() {
    let mut party = Party::new(1, GOOD);
    let opener = Box::new(Tampering {
        inner: party.network.connect(address(0)),
        change: |packet| {
            if let Packet::Lobby(LobbyMessage::Start {
                plan: MatchPlan { you: 2, config, .. },
                ..
            }) = packet
            {
                config.seed += 1;
            }
        },
    });
    let game =
        OnlineGame::open(opener, data(), me("Opener", 1), common::table(4), Settings::default());
    party.machines.push(common::Machine::new(game, 0, 1));
    join(&mut party, "Ann");
    party.run(ms(500));
    join(&mut party, "Bo");
    party.run(Duration::from_secs(1));
    start_and_wait(&mut party);
    let messages: Vec<_> = (0..3).map(|machine| party.end_of(machine)).collect();
    assert_blames_bo(&messages, "have different match setups.");
}

#[test]
fn a_map_that_does_not_exist_is_an_error() {
    let mut party = Party::new(1, GOOD);
    let transport = Box::new(party.network.connect(address(0)));
    let table = net::Table { maps: vec!["nowhere".into()], ..common::table(4) };
    let game = OnlineGame::open(transport, data(), me("Opener", 1), table, Settings::default());
    party.machines.push(common::Machine::new(game, 0, 1));
    party.machines[0].game.start();
    assert_eq!(party.end_of(0), "The match can't start: there's no map called \"nowhere\".");
}

/// Both reach the opener, but not each other.
#[test]
fn two_guests_who_cannot_reach_each_other_are_named() {
    let mut party = opened(GOOD);
    join(&mut party, "Ann");
    party.run(ms(500));
    join(&mut party, "Bo");
    party.network.block(address(1), address(2));
    party.network.block(address(2), address(1));
    party.run(Duration::from_secs(1));
    assert_eq!(party.in_lobby(), 3);
    start_and_wait(&mut party);
    assert!(party.end_of(0).contains("no connection between Ann and Bo."), "{}", party.end_of(0));
    assert!(party.end_of(1).contains("no connection between you and Bo."), "{}", party.end_of(1));
    assert!(party.end_of(2).contains("no connection between Ann and you."), "{}", party.end_of(2));
}

/// The opener sees Bo at an address that Ann can't use. But Bo can reach Ann,
/// and that's enough for Ann to learn the right one.
#[test]
fn an_address_that_only_works_for_the_opener_is_corrected() {
    let mut party = Party::new(1, GOOD);
    let opener = Box::new(Tampering {
        inner: party.network.connect(address(0)),
        change: |packet| {
            if let Packet::Lobby(LobbyMessage::Start { plan, .. }) = packet
                && plan.you == 1
            {
                plan.machines[2].address = Some(address(99));
            }
        },
    });
    let game =
        OnlineGame::open(opener, data(), me("Opener", 1), common::table(4), Settings::default());
    party.machines.push(common::Machine::new(game, 0, 1));
    join(&mut party, "Ann");
    party.run(ms(500));
    join(&mut party, "Bo");
    party.run(Duration::from_secs(1));
    start_and_wait(&mut party);
    assert!(party.assert_in_sync(&[0, 1, 2]) > 300);
}

#[test]
fn leaving_during_the_check_tells_the_others() {
    let mut party = opened(BAD);
    join(&mut party, "Ann");
    party.run(Duration::from_secs(1));
    join(&mut party, "Bo");
    party.run(Duration::from_secs(1));
    party.machines[0].game.start();
    party
        .run_until("Ann checks", |party| matches!(party.machines[1].game.stage(), Stage::Checking));
    party.machines[1].game.leave(true);
    party.run(Duration::from_secs(2));
    assert_eq!(party.end_of(0), "The match didn't start: Ann left.");
    assert_eq!(party.end_of(2), "The match didn't start: Ann left.");
}

/// Alone in the lobby, a match is still possible. It's practice.
#[test]
fn a_match_with_one_player_works() {
    let mut party = opened(GOOD);
    party.machines[0].game.start();
    party.run(Duration::from_secs(2));
    let frame = party.machines[0].session().final_frame();
    assert!((115..=121).contains(&frame), "{frame} frames in 2 seconds");
}

/// The caller may keep the game somewhere that other threads can reach, which
/// Bevy asks for.
#[test]
fn the_game_can_move_between_threads() {
    fn check<T: Send + Sync>(_: &T) {}
    let party = opened(GOOD);
    check(&party.machines[0].game);
    let _: fn(&mut OnlineGame, Duration, &[Input]) -> net::Update = OnlineGame::update;
}
