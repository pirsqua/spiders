//! The rule that online play stands on: the same inputs give the same match,
//! down to the last bit, also after going back in time.

mod common;

use common::{Bot, bots, next_inputs, real_match};
use sim::{Input, Sim};

const PLAYER_COUNTS: [usize; 4] = [1, 2, 4, 8];

/// Every input of a match, so that it can be played more than once.
fn recording(players: usize, seed: u64, frames: usize) -> Vec<Vec<Input>> {
    let mut bots = bots(players, seed);
    (0..frames).map(|_| next_inputs(&mut bots)).collect()
}

/// Plays the inputs and returns the hash after every frame.
fn hashes(sim: &mut Sim, inputs: &[Vec<Input>]) -> Vec<u64> {
    let step = |frame: &Vec<Input>| {
        sim.step(frame);
        sim.hash()
    };
    inputs.iter().map(step).collect()
}

/// Compares and says which frame was the first to differ.
fn assert_same(expected: &[u64], got: &[u64], first_frame: usize) {
    let differs = expected.iter().zip(got).position(|(a, b)| a != b);
    if let Some(i) = differs {
        panic!("the matches drift apart at frame {}", first_frame + i + 1);
    }
    assert_eq!(expected.len(), got.len());
}

#[test]
fn the_same_inputs_give_the_same_match() {
    for players in PLAYER_COUNTS {
        let inputs = recording(players, 7, 1500);
        let first = hashes(&mut real_match(players, 7), &inputs);
        let second = hashes(&mut real_match(players, 7), &inputs);
        assert_same(&first, &second, 0);
    }
}

#[test]
fn the_seed_and_the_inputs_matter() {
    let inputs = recording(4, 7, 200);
    let mut others = inputs.clone();
    // Everyone, because somebody who's out can press what they want.
    others[150].iter_mut().for_each(|input| input.aim ^= 512);
    let expected = hashes(&mut real_match(4, 7), &inputs);
    let other_input = hashes(&mut real_match(4, 7), &others);
    assert_eq!(expected[149], other_input[149]);
    assert_ne!(expected[150], other_input[150]);
    let other_seed = hashes(&mut real_match(4, 8), &inputs);
    assert_ne!(expected[0], other_seed[0]);
}

/// The "roll back every frame" test. On every frame: play it with a wrong
/// guess about the inputs, go back, and play it again with the right ones.
#[test]
fn going_back_every_frame_changes_nothing() {
    for players in PLAYER_COUNTS {
        let inputs = recording(players, 21, 1200);
        let expected = hashes(&mut real_match(players, 21), &inputs);

        let mut sim = real_match(players, 21);
        let mut wrong = bots(players, 99);
        let mut got = Vec::new();
        for frame in &inputs {
            let moment = sim.save();
            sim.step(&next_inputs(&mut wrong));
            sim.load(&moment);
            sim.step(frame);
            got.push(sim.hash());
        }
        assert_same(&expected, &got, 0);
    }
}

/// What online play does: guess for up to 8 frames, then go back to the first
/// wrong guess and play all of them again.
#[test]
fn going_back_several_frames_changes_nothing() {
    let players = 4;
    let inputs = recording(players, 5, 1200);
    let expected = hashes(&mut real_match(players, 5), &inputs);

    let mut sim = real_match(players, 5);
    let mut random = Bot::new(3);
    let mut wrong = bots(players, 98);
    let mut got = Vec::new();
    let mut at = 0;
    while at < inputs.len() {
        let depth = (1 + random.number() as usize % 8).min(inputs.len() - at);
        let moment = sim.save();
        for _ in 0..depth {
            sim.step(&next_inputs(&mut wrong));
        }
        sim.load(&moment);
        got.extend(hashes(&mut sim, &inputs[at..at + depth]));
        at += depth;
    }
    assert_same(&expected, &got, 0);
}

/// A snapshot that was written to bytes and read back is as good as the
/// original. Replays and rejoining will need that.
#[test]
fn a_snapshot_survives_being_written_down() {
    let inputs = recording(4, 11, 900);
    let (before, after) = inputs.split_at(450);
    let mut original = real_match(4, 11);
    hashes(&mut original, before);

    let bytes = original.save().to_bytes();
    let mut copy = real_match(4, 11);
    copy.load(&sim::Snapshot::from_bytes(&bytes).unwrap());
    assert_eq!(original.hash(), copy.hash());
    assert_same(&hashes(&mut original, after), &hashes(&mut copy, after), 450);
}

#[test]
fn broken_snapshot_bytes_are_an_error() {
    let mut bytes = real_match(2, 1).save().to_bytes();
    bytes.truncate(bytes.len() / 2);
    assert!(sim::Snapshot::from_bytes(&bytes).is_err());
}

/// The same numbers on every computer. They were made on Linux x86-64, and CI
/// compares them on Windows and macOS.
///
/// If this fails after a change to the rules, that's expected: check that the
/// change was meant to alter matches, then put in the new numbers and say so in
/// the commit. If it fails on one kind of computer only, that's a real desync.
#[test]
fn matches_the_known_numbers() {
    let mut got = Vec::new();
    for players in PLAYER_COUNTS {
        let inputs = recording(players, 1, 1800);
        let hashes = hashes(&mut real_match(players, 1), &inputs);
        let all = hashes.iter().fold(0u64, |sum, hash| sum.rotate_left(5) ^ hash);
        got.push((players, format!("{all:016x}")));
    }
    let known = [
        (1, "92eba4697dd4ba13"),
        (2, "3c82108e42418138"),
        (4, "0eba3894f3f4776e"),
        (8, "2dd6c6980d927faf"),
    ];
    let known: Vec<_> = known.iter().map(|(n, hash)| (*n, hash.to_string())).collect();
    assert_eq!(got, known);
}
