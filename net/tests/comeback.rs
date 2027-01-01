//! Somebody who dropped out gets back into the same match when the next round begins, with
//! their seat and their wins. Everybody has to have the same game in every frame, whatever
//! else goes wrong in that moment.

mod common;

use common::together::{all_are_here, assert_same_game, states, until_all_are_here};
use common::{BAD, BUILD, Conditions, FAIR, GOOD, Party, address, data, ms};
use net::{Session, Settings, Stage};
use sim::{Phase, Playback};
use std::collections::BTreeMap;
use std::time::Duration;

/// Long enough that nobody wins while a test runs.
fn party(players: &[usize], seed: u64, conditions: Conditions) -> Party {
    Party::playing_to(Some(10), players, seed, conditions, |_| Settings::default())
}

fn is_playing(party: &Party, machine: usize) -> bool {
    matches!(party.machines[machine].game.stage(), Stage::Playing(_))
}

fn how_many_are_here(session: &Session) -> usize {
    session.who_is_here().iter().filter(|here| **here).count()
}

/// Plays on together for a while, and then everybody has to have the same score too.
fn assert_goes_on(party: &mut Party) {
    let before = party.machines[0].session().final_frame();
    party.run(Duration::from_secs(5));
    assert!(all_are_here(party), "{}", states(party));
    assert_same_game(party);
    let after = party.machines[0].session().final_frame();
    assert!(after - before > 200, "only {} frames in 5 seconds", after - before);
}

#[test]
fn a_lost_connection_comes_back() {
    for (players, conditions) in [
        (&[1, 1][..], GOOD),
        (&[1, 1, 1], FAIR),
        (&[1, 1, 1, 1], GOOD),
        (&[1, 2, 1], FAIR),
        (&[1, 1, 1, 1], BAD),
    ] {
        for lost in [0, players.len() - 1] {
            let mut party = party(players, 3, conditions);
            party.run(Duration::from_secs(4));
            let others: Vec<usize> = (0..players.len()).filter(|it| *it != lost).collect();
            others.iter().for_each(|other| party.connect(lost, *other, false));
            party.run(Duration::from_secs(5));
            assert!(!all_are_here(&party));
            others.iter().for_each(|other| party.connect(lost, *other, true));
            until_all_are_here(&mut party, Duration::from_secs(40));
            assert_goes_on(&mut party);
            // Everybody who stayed has seen the same.
            let stayed = party.machines.iter().filter(|machine| !machine.arrivals.is_empty());
            let stayed: Vec<_> = stayed.collect();
            assert_eq!(stayed.len(), players.len() - 1);
            for machine in &stayed {
                assert_eq!(machine.arrivals, stayed[0].arrivals);
                assert_eq!(machine.departures, stayed[0].departures);
            }
        }
    }
}

/// The game crashed or was closed. Guests get another address when they open it again, and
/// the opener keeps the one that everybody typed.
#[test]
fn a_closed_game_comes_back() {
    for (players, closed, new_address) in
        [(2, 1, 9), (3, 2, 9), (3, 0, 0), (4, 1, 9), (2, 0, 0), (4, 0, 9)]
    {
        let mut party = party(&vec![1; players], 8, FAIR);
        party.run(Duration::from_secs(3));
        let wins = |party: &Party, by: usize| -> Vec<u32> {
            let view = party.machines[by].session().sim().view();
            view.players.iter().map(|player| player.wins).collect()
        };
        party.machines[closed].on = false;
        party.run(Duration::from_secs(4));
        let other = usize::from(closed == 0);
        let before = wins(&party, other);
        party.restart(closed, address(new_address), BUILD, data());
        party.run(ms(500));
        until_all_are_here(&mut party, Duration::from_secs(40));
        let after = wins(&party, closed);
        assert!(after.iter().zip(&before).all(|(after, before)| after >= before));
        assert_goes_on(&mut party);
    }
}

/// Faster than the two seconds after which the others notice that somebody is gone.
#[test]
fn a_game_that_is_opened_again_at_once_comes_back_too() {
    for players in [2, 3] {
        let mut party = party(&vec![1; players], 4, GOOD);
        party.run(Duration::from_secs(3));
        party.machines[1].on = false;
        party.run(ms(300));
        party.restart(1, address(9), BUILD, data());
        party.run(ms(500));
        until_all_are_here(&mut party, Duration::from_secs(40));
        assert_goes_on(&mut party);
    }
}

#[test]
fn somebody_drops_out_again_and_again() {
    for seed in 0..4 {
        let mut party = party(&[1; 3], seed, FAIR);
        for time in 0..5 {
            let lost = (seed as usize + time) % 3;
            party.run(ms(1500 + 170 * time as u64));
            party.machines[lost].on = false;
            party.run(ms(2500 + 400 * time as u64));
            party.machines[lost].on = true;
            party.run(ms(500));
            until_all_are_here(&mut party, Duration::from_secs(40));
            assert_same_game(&party);
        }
        assert_goes_on(&mut party);
    }
}

#[test]
fn two_drop_out_at_once_and_both_come_back() {
    for seed in 0..6 {
        let mut party = party(&[1; 4], seed, if seed % 2 == 0 { FAIR } else { BAD });
        party.run(ms(2000 + 130 * seed));
        for lost in [1, 3] {
            party.machines[lost].on = false;
            party.run(ms(40 * seed));
        }
        party.run(Duration::from_secs(3));
        party.restart(1, address(9), BUILD, data());
        party.run(ms(300 * seed));
        party.machines[3].on = true;
        party.run(ms(500));
        until_all_are_here(&mut party, Duration::from_secs(60));
        assert_goes_on(&mut party);
    }
}

/// Three of four are gone, so the last one waits.
#[test]
fn everybody_else_drops_out_and_comes_back() {
    for seed in 0..3 {
        let mut party = party(&[1; 4], seed, FAIR);
        party.run(Duration::from_secs(3));
        party.machines[1..].iter_mut().for_each(|machine| machine.on = false);
        party.run(Duration::from_secs(12));
        let session = party.machines[0].session();
        assert!(session.waits_for_others().is_some(), "{}", states(&party));
        let wins: u32 = session.sim().view().players.iter().map(|it| it.wins).sum();
        let frame = session.sim().frame();
        party.run(Duration::from_secs(5));
        assert_eq!(party.machines[0].session().sim().frame(), frame, "the match stands still");
        for lost in 1..4 {
            party.machines[lost].on = true;
            party.run(ms(700 * seed));
        }
        party.run(ms(500));
        until_all_are_here(&mut party, Duration::from_secs(60));
        let now = party.machines[0].session().sim().view().players;
        assert!(now.iter().map(|it| it.wins).sum::<u32>() >= wins);
        assert_goes_on(&mut party);
    }
}

/// The worst moment: somebody drops out while the others take somebody else back. That's
/// tried for every moment around it, a few milliseconds apart.
/// Returns how often the others had taken somebody back already, at least one of them.
fn drop_out_while_another_one_comes_back(steps: std::ops::Range<u64>) -> u32 {
    let mut caught = 0;
    for step in steps {
        let mut party = party(&[1; 4], 20 + step % 3, if step % 2 == 0 { GOOD } else { BAD });
        party.run(Duration::from_secs(2));
        party.machines[3].on = false;
        party.run(Duration::from_secs(3));
        party.machines[3].on = true;
        // Right before the round in which they come back.
        party.run(ms(400));
        party.run_until("a round is over", |party| {
            let session = party.machines[0].session();
            matches!(session.sim().phase(), Phase::RoundOver { frames_left, .. } if frames_left < 12)
        });
        party.run(ms(25 * step));
        let who = 1 + step as usize % 2;
        party.machines[who].on = false;
        let legs: Vec<u32> = [0, 3 - who]
            .iter()
            .filter(|it| is_playing(&party, **it))
            .map(|it| party.machines[*it].session().leg())
            .collect();
        caught += u32::from(legs.iter().any(|leg| *leg != legs[0]) || legs[0] == 1);
        party.run(Duration::from_secs(4));
        party.machines[who].on = true;
        party.run(ms(500));
        until_all_are_here(&mut party, Duration::from_secs(60));
        assert_goes_on(&mut party);
    }
    caught
}

#[test]
fn somebody_drops_out_right_before_another_one_comes_back() {
    let caught = drop_out_while_another_one_comes_back(0..8);
    assert!(caught < 5, "{caught} were later than that");
}

#[test]
fn somebody_drops_out_while_another_one_comes_back() {
    let caught = drop_out_while_another_one_comes_back(8..16);
    assert!(caught > 3, "only {caught} were late enough");
}

#[test]
fn somebody_drops_out_right_after_another_one_came_back() {
    let caught = drop_out_while_another_one_comes_back(16..24);
    assert!(caught > 6, "only {caught} were late enough");
}

/// The one who has just been let in is gone before they begin.
#[test]
fn whoever_comes_back_drops_out_in_that_moment() {
    for step in 0..8 {
        let mut party = party(&[1; 3], 30 + step, FAIR);
        party.run(Duration::from_secs(2));
        party.machines[2].on = false;
        party.run(Duration::from_secs(3));
        party.machines[2].on = true;
        party.run(ms(400));
        party.run_until("they're let in", |party| party.machines[0].session().leg() == 1);
        party.run(ms(16 * step));
        party.machines[2].on = false;
        party.run(Duration::from_secs(4));
        assert!(party.machines[0].session().final_frame() > 0);
        party.machines[2].on = true;
        party.run(ms(500));
        until_all_are_here(&mut party, Duration::from_secs(60));
        assert_goes_on(&mut party);
    }
}

/// They're let in, but nothing reaches them until the others have given up on them again.
/// They still knock, so the next round is theirs.
#[test]
fn whoever_was_let_in_and_never_heard_of_it_gets_another_try() {
    for seed in 0..3 {
        let mut party = party(&[1; 3], 50 + seed, GOOD);
        let connect = |party: &Party, on| (0..2).for_each(|other| party.connect(2, other, on));
        party.run(Duration::from_secs(2));
        connect(&party, false);
        party.run(Duration::from_secs(3));
        connect(&party, true);
        party.run_until("they're let in", |party| party.machines[0].session().leg() == 1);
        connect(&party, false);
        party.run(Duration::from_secs(8));
        assert_eq!(how_many_are_here(party.machines[0].session()), 2, "{}", states(&party));
        connect(&party, true);
        until_all_are_here(&mut party, Duration::from_secs(20));
        assert_goes_on(&mut party);
    }
}

/// While somebody is away, both of the others close their game and come back from another
/// address. The one who was away only knows the old ones.
#[test]
fn everybody_else_has_moved_while_somebody_was_away() {
    for seed in 0..3 {
        let mut party = party(&[1; 3], 60 + seed, GOOD);
        party.run(Duration::from_secs(2));
        party.machines[2].on = false;
        party.run(Duration::from_secs(3));
        for (moves, stays) in [(1, 0), (0, 1)] {
            party.restart(moves, address(9 + moves), BUILD, data());
            party.run_until("they're back", |party| {
                let is_back = |it: usize| match party.machines[it].game.stage() {
                    Stage::Playing(session) => how_many_are_here(session) == 2,
                    _ => false,
                };
                is_back(moves) && is_back(stays)
            });
            party.run(Duration::from_secs(1));
        }
        party.machines[2].on = true;
        party.run(Duration::from_secs(3));
        until_all_are_here(&mut party, Duration::from_secs(20));
        assert_goes_on(&mut party);
    }
}

/// The connection between two homes breaks, with two computers in each. Each pair goes on by
/// itself, and when they find each other again, only one match can stay.
#[test]
fn two_groups_find_each_other_again() {
    for seed in 0..4 {
        let mut party = party(&[1; 4], 40 + seed, GOOD);
        party.run(Duration::from_secs(3));
        for (a, b) in [(0, 2), (0, 3), (1, 2), (1, 3)] {
            party.connect(a, b, false);
        }
        party.run(ms(7000 + 900 * seed));
        assert!((0..4).all(|it| is_playing(&party, it)), "{}", states(&party));
        let split = party.machines[0].departures.iter().map(|it| it.frame).min().unwrap();
        for (a, b) in [(0, 2), (0, 3), (1, 2), (1, 3)] {
            party.connect(a, b, true);
        }
        party.run_until("the second pair gives way", |party| {
            (0..2).all(|it| is_playing(party, it)) && (2..4).all(|it| !is_playing(party, it))
        });
        until_all_are_here(&mut party, Duration::from_secs(60));
        // What the second pair has played alone doesn't count.
        for machine in &mut party.machines[2..] {
            let began = machine.session().began();
            machine.hashes.retain(|frame, _| *frame < split || *frame > began);
        }
        assert_goes_on(&mut party);
    }
}

#[test]
fn the_last_one_waits_for_a_while_and_can_leave_at_once() {
    let settings = || Settings { wait_limit: Duration::from_secs(10), ..Settings::default() };
    let mut party = Party::playing_to(Some(10), &[1, 1], 1, GOOD, |_| settings());
    let wins = |party: &Party| {
        let players = party.machines[0].session().sim().view().players;
        players.iter().map(|it| it.wins).sum::<u32>()
    };
    party.run(Duration::from_secs(1));
    party.machines[1].on = false;
    let before = wins(&party);
    party.run_until("it waits", |party| party.machines[0].session().waits_for_others().is_some());
    // The round counted for nobody.
    assert_eq!(wins(&party), before);
    party.run(Duration::from_secs(5));
    let left = party.machines[0].session().waits_for_others().unwrap();
    assert!(left > Duration::from_secs(4) && left < Duration::from_secs(6), "{left:?}");
    party.run(Duration::from_secs(6));
    assert_eq!(party.end_of(0), "Nobody else is in the match anymore.");
    // Whoever comes too late hears that.
    party.restart(1, address(9), BUILD, data());
    party.run(Duration::from_secs(2));
    assert_eq!(party.end_of(1), "That match is over.");

    let mut party = Party::playing_to(Some(10), &[1, 1], 1, GOOD, |_| settings());
    party.run(Duration::from_secs(1));
    party.machines[1].on = false;
    party.run(Duration::from_secs(4));
    party.machines[0].game.leave(true);
    party.run(ms(100));
    assert_eq!(party.end_of(0), "You left the match.");
}

/// Nobody waits for somebody who won't come back.
#[test]
fn leaving_for_good_ends_a_match_of_two() {
    let mut party = party(&[1, 1], 1, GOOD);
    party.run(Duration::from_secs(1));
    party.machines[1].game.leave(true);
    party.run(Duration::from_secs(1));
    assert_eq!(party.end_of(0), "Nobody else is in the match anymore.");

    // Only the window was closed. And then they don't want to come back after all.
    let mut party = self::party(&[1, 1], 1, GOOD);
    party.run(Duration::from_secs(1));
    let ticket = party.machines[1].game.ticket();
    party.machines[1].game.leave(false);
    party.run(Duration::from_secs(4));
    assert!(party.machines[0].session().waits_for_others().is_some());
    assert!(party.machines[1].game.ticket() == ticket || ticket.is_some());
}

#[test]
fn another_version_does_not_get_back_in() {
    let other_data = || {
        let files = common::sim_tests::files(common::CLOSET, "[feel.web]\npull = 1.0");
        sim::GameData::from_files(&files).unwrap()
    };
    let cases = [
        ("another build", data(), "has another version of the game"),
        (BUILD, other_data(), "Your data files differ"),
    ];
    for (build, data, why) in cases {
        let mut party = party(&[1; 3], 1, GOOD);
        party.run(Duration::from_secs(1));
        party.machines[2].on = false;
        party.run(Duration::from_secs(1));
        party.restart(2, address(9), build, data);
        party.run(Duration::from_secs(1));
        assert!(party.end_of(2).contains(why), "{}", party.end_of(2));
        // And the others don't notice any of it.
        party.run(Duration::from_secs(4));
        assert!(is_playing(&party, 0) && is_playing(&party, 1));
        assert_eq!(party.machines[0].session().leg(), 0);
    }
}

/// Whoever was there all the time has the whole match, and whoever was away has it up to the
/// frame where they dropped out.
#[test]
fn replays_of_such_a_match_are_right() {
    let mut party = Party::playing_to(Some(2), &[1; 3], 11, FAIR, |_| Settings::default());
    party.run(Duration::from_secs(1));
    party.machines[1].on = false;
    party.run(Duration::from_secs(3));
    party.restart(1, address(9), BUILD, data());
    party.run(ms(500));
    until_all_are_here(&mut party, Duration::from_secs(40));
    for _ in 0..120_000 {
        let over = |it: &common::Machine| {
            it.events.iter().any(|it| matches!(it.kind, sim::EventKind::MatchOver { .. }))
        };
        if party.machines.iter().all(over) {
            break;
        }
        party.tick();
    }
    party.run(Duration::from_secs(2));
    let replays: Vec<_> = (0..3).map(|it| party.machines[it].take_replay()).collect();
    for replay in &replays {
        let mut playback = Playback::new(replay.clone()).unwrap();
        assert_eq!(playback.verify(), Ok(()));
    }
    assert_eq!(replays[0].frames(), replays[2].frames());
    assert!(replays[0].winner().is_some() && replays[1].winner().is_none());
    assert!(replays[1].frames() < 200, "{}", replays[1].frames());
}

/// Somebody comes back in the same moment in which the map changes, for every round has
/// another one. They were on an older map themselves, and a closed game has never seen any.
#[test]
fn whoever_comes_back_is_on_the_next_map_with_everybody() {
    let map_of = |party: &Party, machine: usize| {
        party.machines[machine].session().sim().map_file().to_string()
    };
    for (seed, is_closed) in [(1, false), (2, true), (3, false), (4, true)] {
        let mut party = party(&[1, 1, 1], seed, if is_closed { FAIR } else { BAD });
        party.run(Duration::from_secs(3));
        let mut arrived_on = Vec::new();
        for time in 0..3 {
            if is_closed {
                party.machines[2].on = false;
            } else {
                (0..2).for_each(|other| party.connect(2, other, false));
            }
            party.run(Duration::from_secs(3));
            if is_closed {
                party.restart(2, address(9 + time), BUILD, data());
            } else {
                (0..2).for_each(|other| party.connect(2, other, true));
            }
            // Which map the first machine had in each frame.
            let (mut maps, end) = (BTreeMap::new(), party.now + Duration::from_secs(40));
            let arrivals = party.machines[0].arrivals.len();
            while party.machines[0].arrivals.len() == arrivals || !all_are_here(&party) {
                assert!(party.now < end, "{}", states(&party));
                party.tick();
                let frame = party.machines[0].session().sim().frame();
                maps.insert(frame, map_of(&party, 0));
            }
            party.run(ms(200));
            let now = [0, 1, 2].map(|machine| map_of(&party, machine));
            assert!(now.iter().all(|map| *map == now[0]), "{now:?}");
            let back = party.machines[0].arrivals[arrivals].frame;
            let before = maps.range(..back).next_back().map(|(_, map)| map.clone());
            arrived_on.push((before, now[0].clone()));
            assert_goes_on(&mut party);
        }
        let changed =
            arrived_on.iter().filter(|(before, after)| before.as_ref() != Some(after)).count();
        assert!(changed >= 2, "{arrived_on:?}");
    }
}
