//! Someone drops out in the middle of a match. Their spider goes limp in the
//! same frame for everyone else, and the others play on together.

mod common;

use common::{BAD, FAIR, GOOD, Party, address, ms};
use net::Conditions;
use sim::EventKind;
use std::time::Duration;

/// Checks that these machines went on together after the others were gone.
fn assert_went_on(party: &Party, left: &[usize], gone: &[usize]) {
    let limit = party.assert_in_sync(left);
    let first = &party.machines[left[0]].departures;
    assert_eq!(first.len(), gone.len(), "{first:?}");
    for machine in left {
        let machine = &party.machines[*machine];
        let mut departures = machine.departures.clone();
        departures.sort_by_key(|it| it.players.start);
        let mut expected = first.clone();
        expected.sort_by_key(|it| it.players.start);
        assert_eq!(departures, expected, "everyone has to agree on the frame");
        let last = departures.iter().map(|it| it.frame).max().unwrap();
        assert!(limit > last + 60, "{limit} frames, but they left in {last}");
        // Exactly their players are marked as gone.
        for (i, player) in machine.session().sim().view().players.iter().enumerate() {
            let left = departures.iter().any(|it| it.players.contains(&i));
            assert_eq!(player.gone, left, "player {i}");
        }
    }
}

#[test]
fn one_of_four_loses_the_connection() {
    let mut party = Party::playing(&[1; 4], GOOD);
    party.run(Duration::from_secs(5));
    party.machines[2].on = false;
    let before = party.machines[0].session().final_frame();
    party.run(Duration::from_secs(6));
    assert_went_on(&party, &[0, 1, 3], &[2]);
    assert!(!party.machines[0].departures[0].said_bye);
    // Two seconds of silence, and then four seconds of play.
    let after = party.machines[0].session().final_frame();
    assert!(after - before > 200, "only {} frames in 6 seconds", after - before);
}

#[test]
fn someone_leaves_on_purpose() {
    let mut party = Party::playing(&[1; 3], GOOD);
    party.run(Duration::from_secs(3));
    party.machines[1].game.leave();
    party.machines[1].on = false;
    let before = party.machines[0].session().final_frame();
    party.run(Duration::from_secs(3));
    assert_went_on(&party, &[0, 2], &[1]);
    assert!(party.machines[0].departures[0].said_bye);
    // Nobody waits for someone who said goodbye.
    let after = party.machines[0].session().final_frame();
    assert!(after - before > 160, "only {} frames in 3 seconds", after - before);
}

/// Going away in a bad moment, many times over: on a bad connection the last
/// packets reach some and not others, and everyone is in the middle of guessing.
#[test]
fn dropping_out_while_everyone_is_guessing() {
    let mut different = 0;
    for seed in 0..12 {
        let mut party = Party::playing_with(&[1; 4], seed, BAD, |_| Default::default());
        party.run(ms(1000 + 37 * seed));
        // The last things they say only get to one of the others.
        for other in 1..3 {
            party.network.block(address(3), address(other));
        }
        party.run(ms(20 * seed));
        party.machines[3].on = false;
        // What each of them has when the last packet is in.
        party.run(ms(400));
        let known: Vec<u32> = (0..3).map(|i| party.machines[i].session().final_frame()).collect();
        different += u32::from(known.iter().any(|frame| *frame != known[0]));
        party.run(Duration::from_secs(5));
        assert_went_on(&party, &[0, 1, 2], &[3]);
    }
    assert!(different > 6, "the last packets reached everyone, so this tested nothing");
}

#[test]
fn two_drop_out_at_once() {
    for seed in 0..8 {
        let mut party = Party::playing_with(&[1; 4], seed, FAIR, |_| Default::default());
        party.run(ms(2000 + 13 * seed));
        party.machines[1].on = false;
        party.run(ms(25 * seed));
        party.machines[2].on = false;
        party.run(Duration::from_secs(6));
        assert_went_on(&party, &[0, 3], &[1, 2]);
    }
}

#[test]
fn a_couch_drops_out_together() {
    let mut party = Party::playing(&[1, 2, 1], GOOD);
    party.run(Duration::from_secs(2));
    party.machines[1].on = false;
    party.run(Duration::from_secs(5));
    assert_went_on(&party, &[0, 2], &[1]);
    assert_eq!(party.machines[0].departures[0].players, 1..3);
}

/// Two machines lose each other, but the third one still reaches both. One of
/// them has to go, and it's told so.
#[test]
fn when_two_lose_each_other_the_rest_agrees_on_who_goes() {
    let mut party = Party::playing(&[1; 3], GOOD);
    party.run(Duration::from_secs(2));
    party.network.block(address(1), address(2));
    party.network.block(address(2), address(1));
    party.run(Duration::from_secs(6));
    let out: Vec<usize> = (0..3).filter(|i| party.machines[*i].end().is_some()).collect();
    assert_eq!(out.len(), 1, "exactly one goes");
    assert_ne!(out[0], 0);
    assert!(party.end_of(out[0]).contains("The others lost the connection to you"));
    let left: Vec<usize> = (0..3).filter(|i| *i != out[0]).collect();
    assert_went_on(&party, &left, &out);
}

#[test]
fn the_last_one_plays_on_alone() {
    let mut party = Party::playing(&[1, 1], Conditions::default());
    party.run(Duration::from_secs(1));
    party.machines[0].on = false;
    party.run(Duration::from_secs(4));
    assert_went_on(&party, &[1], &[0]);
}

/// A hiccup that's shorter than the limit is no reason to throw anyone out.
#[test]
fn a_short_hiccup_is_forgiven() {
    let mut party = Party::playing(&[1; 3], GOOD);
    party.run(Duration::from_secs(2));
    party.machines[1].on = false;
    party.run(ms(1500));
    party.machines[1].on = true;
    party.run(Duration::from_secs(4));
    party.assert_in_sync(&[0, 1, 2]);
    assert!(party.machines.iter().all(|it| it.departures.is_empty() && it.end().is_none()));
}

/// Knockouts, round results and match results are the same for everyone, in
/// the same order, although each machine guessed other things along the way.
#[test]
fn everyone_hears_the_same_results() {
    let decisive = |kind: &EventKind| {
        use EventKind::*;
        matches!(kind, KnockedOut { .. } | RoundOver { .. } | MatchOver { .. })
    };
    let mut party = Party::playing(&[1; 4], FAIR);
    party.run(Duration::from_secs(12));
    // Leaving also knocks out a spider.
    party.machines[1].game.leave();
    party.run(Duration::from_secs(4));
    let end = party.assert_in_sync(&[0, 2, 3]);
    let results = |machine: usize| {
        let events = party.machines[machine].events.iter();
        let results = events.filter(|it| it.frame <= end && decisive(&it.kind));
        results.copied().collect::<Vec<_>>()
    };
    let expected = results(0);
    assert!(!expected.is_empty(), "nothing was decided");
    for machine in [2, 3] {
        assert_eq!(results(machine), expected);
    }
    // Sounds come right away, so each machine hears slightly different ones.
    // But a round starts once, however often its first frame is played.
    for machine in [0, 2, 3] {
        let events = &party.machines[machine].events;
        let round = |event: &sim::Event| match event.kind {
            EventKind::RoundStarted { round } => Some(round),
            _ => None,
        };
        let rounds: Vec<u32> = events.iter().filter_map(round).collect();
        assert_eq!(rounds, (1..=rounds.len() as u32).collect::<Vec<_>>());
    }
}

/// A sound is played once, although most frames are played several times.
#[test]
fn going_back_does_not_repeat_the_sounds() {
    let mut party = Party::playing(&[1; 4], FAIR);
    party.run(Duration::from_secs(15));
    let sounds = |machine: usize| {
        let events = party.machines[machine].events.iter();
        events.filter(|it| matches!(it.kind, EventKind::Jumped { .. })).count() as f64
    };
    let session = party.machines[0].session();
    assert!(session.longest_rollback() > 4, "nothing was played again");
    // Nobody plays without guessing. But a bot jumps when it presses the
    // button, so everyone should hear about the same number of jumps.
    let own = |machine: usize| {
        let events = party.machines[machine].events.iter();
        events.filter(|it| it.kind == EventKind::Jumped { spider: machine }).count() as f64
    };
    let expected: f64 = (0..4).map(own).sum();
    for machine in 0..4 {
        let share = sounds(machine) / expected;
        assert!((0.9..1.15).contains(&share), "{share} of the {expected} jumps");
    }
}
