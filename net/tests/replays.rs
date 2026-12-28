//! Every machine writes its own replay of an online match, and all of them have
//! to tell the same story, whatever each of them had to guess on the way.

mod common;

use common::{BAD, GOOD, Party, ms};
use net::Settings;
use sim::{Difference, EventKind, Playback, Replay};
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
    party.machines[1].game.leave();
    party.run(Duration::from_secs(3));
    let replays: Vec<Replay> = party.machines.iter_mut().map(|it| it.take_replay()).collect();
    assert!(replays[0].winner().is_some());
    assert_eq!(replays[0].winner(), replays[1].winner());
    assert_eq!(replays[0].frames(), replays[1].frames());
    assert_same(&replays);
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
