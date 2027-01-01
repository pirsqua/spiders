//! Every machine writes its own replay of an online match, and all of them have
//! to tell the same story, whatever each of them had to guess on the way.

mod common;

use common::{BAD, FAIR, GOOD, Party, me_with, ms, sword_data};
use net::Settings;
use sim::{Difference, EventKind, Playback, Replay, Sim};
use std::time::Duration;

/// Everything up to the last frame that all of them have.
fn assert_same(replays: &[Replay]) -> u32 {
    let last = replays.iter().map(Replay::frames).min().unwrap();
    let hashes = |replay: &Replay| -> Vec<_> {
        replay.hashes().filter(|(frame, _)| frame.is_multiple_of(60) && *frame <= last).collect()
    };
    let inputs = |replay: &Replay| -> Vec<_> {
        replay.all_inputs().take(last as usize * replay.players()).collect()
    };
    for other in replays {
        assert_eq!(hashes(&replays[0]), hashes(other));
        assert!(inputs(&replays[0]) == inputs(other), "the inputs differ");
    }
    last
}

#[test]
fn everyone_has_the_same_replay_although_someone_drops_out() {
    let mut party = Party::playing(&[1, 2, 1], BAD);
    party.run(Duration::from_secs(4));
    party.machines[2].on = false;
    party.run(Duration::from_secs(6));
    let left = party.machines[0].departures[0].frame;
    let replays: Vec<Replay> = party.machines.iter_mut().map(|it| it.take_replay()).collect();
    assert!(assert_same(&replays) > 150);
    assert!(assert_same(&replays[..2]) > left + 60);
    for replay in replays {
        assert_eq!(Playback::new(replay).unwrap().verify(), Ok(()));
    }
}

/// Up to the last frame, although one of them leaves earlier.
#[test]
fn a_match_that_was_won_ends_in_the_same_frame_everywhere() {
    let mut party = Party::playing(&[1, 1], GOOD);
    let is_over = |event: &sim::Event| matches!(event.kind, EventKind::MatchOver { .. });
    for _ in 0..600 {
        party.run(ms(500));
        if party.machines.iter().all(|it| it.events.iter().any(is_over)) {
            break;
        }
    }
    party.run(ms(1000));
    party.machines[1].game.leave(true);
    party.run(Duration::from_secs(3));
    let replays: Vec<Replay> = party.machines.iter_mut().map(|it| it.take_replay()).collect();
    assert!(replays[0].winner().is_some());
    assert_eq!(replays[0].winner(), replays[1].winner());
    assert_eq!(replays[0].frames(), replays[1].frames());
    assert_same(&replays);
}

/// That's how the client shows the last knockout again: from a copy of a frame that's
/// final, with inputs that are final, on a match of its own. Whatever each machine
/// had to guess, all of them see the same, and it's what really happened.
#[test]
fn everyone_can_play_the_end_of_a_match_again() {
    let mut party = Party::playing(&[1, 1], BAD);
    let won = |events: &[sim::Event]| {
        let is_over = |event: &&sim::Event| matches!(event.kind, EventKind::MatchOver { .. });
        events.iter().find(is_over).map(|event| event.frame)
    };
    for _ in 0..3000 {
        party.run(ms(100));
        let has_end = |it: &common::Machine| {
            won(&it.events).is_some_and(|over| it.session().final_frame() >= over + 30)
        };
        if party.machines.iter().all(has_end) {
            break;
        }
    }
    let mut all = Vec::new();
    for machine in &party.machines {
        let (session, over) = (machine.session(), won(&machine.events).unwrap());
        let copy = session.final_copy(over - 60).unwrap();
        assert!((over - 70..=over - 60).contains(&copy.frame()));
        let mut again = Sim::new(session.sim().config(), &machine.data).unwrap();
        again.load(copy);
        let mut hashes = Vec::new();
        for inputs in
            session.final_inputs(copy.frame()).iter().take((over + 30 - copy.frame()) as usize)
        {
            again.step(inputs);
            assert_eq!(Some(again.hash()), session.final_hash(again.frame()));
            hashes.push((again.frame(), again.hash()));
        }
        assert_eq!(hashes.last().unwrap().0, over + 30);
        all.push(hashes.split_off(hashes.len() - 80));
        // Too long ago, so it's the oldest one there is.
        let oldest = session.final_copy(0).unwrap().frame();
        assert!(oldest > 0 && oldest <= over - 60);
    }
    assert!(all[0] == all[1]);
}

/// When two machines get different results, the replays show which one was wrong.
#[test]
fn a_replay_shows_who_drifted_away() {
    let settings =
        |machine| Settings { nudge_at: (machine == 1).then_some(309), ..Settings::default() };
    let mut party = Party::playing_with(&[1; 3], 1, GOOD, settings);
    party.run(Duration::from_secs(10));
    let differences = party.machines.iter_mut().map(|machine| {
        assert!(machine.end().is_some());
        let mut playback = Playback::new(machine.take_replay()).unwrap();
        playback.verify().err()
    });
    let differences: Vec<Option<Difference>> = differences.collect();
    assert!(
        matches!(differences[..], [None, Some(Difference { same: 300, .. }), None]),
        "{differences:?}"
    );
}

/// Three machines, each with its own swords: everyone plays the same match, and
/// every replay knows who held which sword.
#[test]
fn mixed_swords_stay_in_sync() {
    let mut party = Party::new(4, FAIR);
    let data = sword_data();
    let settings = Settings::default;
    party.open_as(me_with("Opener", &["short"]), data.clone(), 4, settings());
    party.join(me_with("Guest 1", &["long", "basic"]), data.clone(), settings());
    party.join(me_with("Guest 2", &["long"]), data, settings());
    party.run_until("everyone is in the lobby", |party| party.in_lobby() == 3);
    party.machines[0].game.start();
    party.run(Duration::from_secs(12));
    assert!(party.assert_in_sync(&[0, 1, 2]) > 300);
    let replays: Vec<Replay> = party.machines.iter_mut().map(|it| it.take_replay()).collect();
    assert!(assert_same(&replays) > 300);
    let order = replays[0].config().players.clone();
    for replay in replays {
        // The seats are in the order that the opener let them in.
        assert_eq!(replay.config().players, order);
        let mut spiders: Vec<_> = order.iter().map(|player| player.spider.as_str()).collect();
        let mut playback = Playback::new(replay).unwrap();
        let swords: Vec<_> =
            spiders.iter().map(|it| if *it == "basic" { "regular" } else { it }).collect();
        assert_eq!(playback.sim().swords(), swords);
        spiders.sort();
        assert_eq!(spiders, ["basic", "long", "long", "short"]);
        assert_eq!(playback.verify(), Ok(()));
    }
}
