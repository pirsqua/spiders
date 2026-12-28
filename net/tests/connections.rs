//! Matches on good and bad connections. Everybody has to end up with the same
//! game, and it has to keep moving.

mod common;

use common::{BAD, FAIR, GOOD, Party};
use net::Conditions;
use std::time::Duration;

/// Plays for a while and prints how it went. Returns the speed, where 1 is
/// real time.
fn play(name: &str, players: &[usize], conditions: Conditions, seconds: u64) -> f64 {
    let mut party = Party::playing(players, conditions);
    // The first second is for finding the right pace.
    party.run(Duration::from_secs(1));
    let before: Vec<u32> = party.machines.iter().map(|it| it.session().final_frame()).collect();
    let (packets, bytes) = party.network.traffic();
    party.run(Duration::from_secs(seconds));

    let all: Vec<usize> = (0..players.len()).collect();
    let frames = party.assert_in_sync(&all);
    let speed = |(machine, before): (&common::Machine, &u32)| {
        f64::from(machine.session().final_frame() - before) / (seconds as f64 * 60.0)
    };
    let speeds: Vec<f64> = party.machines.iter().zip(&before).map(speed).collect();
    let slowest = speeds.iter().copied().fold(f64::MAX, f64::min);
    let rollback = party.machines.iter().map(|it| it.session().longest_rollback()).max().unwrap();
    let connections: Vec<_> =
        party.machines.iter().flat_map(|it| it.session().connections()).collect();
    let ping = connections.iter().map(|it| it.ping.unwrap().as_millis()).max().unwrap();
    let shares = seconds * players.len() as u64;
    let (packets, bytes) = (
        (party.network.traffic().0 - packets) / shares,
        (party.network.traffic().1 - bytes) / shares,
    );
    // One packet per frame to everyone else, and nothing that keeps growing.
    assert!(packets <= 62 * (players.len() as u64 - 1), "{packets} packets per second");
    println!(
        "{name}: {} machines, ping {ping} ms, {frames} equal frames, {:.0}% of full speed, \
         longest rollback {rollback} frames, each sends {packets} packets and {} KB per second",
        players.len(),
        slowest * 100.0,
        bytes / 1000
    );
    slowest
}

#[test]
fn two_machines() {
    assert!(play("100 ms, 3% lost", &[1, 1], GOOD, 15) > 0.97);
}

#[test]
fn three_machines() {
    assert!(play("100 ms, 3% lost", &[1, 1, 1], GOOD, 15) > 0.97);
}

#[test]
fn four_machines_at_100_ms() {
    assert!(play("100 ms, 3% lost", &[1, 1, 1, 1], GOOD, 20) > 0.97);
}

#[test]
fn four_machines_at_175_ms() {
    assert!(play("175 ms, 8% lost", &[1, 1, 1, 1], FAIR, 20) > 0.9);
}

#[test]
fn four_machines_at_270_ms() {
    assert!(play("270 ms, 10% lost", &[1, 1, 1, 1], BAD, 20) > 0.7);
}

#[test]
fn eight_machines() {
    assert!(play("100 ms, 3% lost", &[1; 8], GOOD, 6) > 0.9);
}

#[test]
fn two_on_a_couch_and_two_friends_online() {
    assert!(play("couch, 100 ms, 3% lost", &[2, 1, 1], GOOD, 15) > 0.97);
}

#[test]
fn a_perfect_connection() {
    assert!(play("no delay", &[1, 1], Conditions::default(), 10) > 0.98);
}

/// Whoever is ahead slows down a little, instead of making the others guess
/// more and more. Nobody ever jumps.
#[test]
fn a_clock_that_runs_fast_does_not_run_away() {
    let mut party = Party::playing(&[1, 1, 1], GOOD);
    party.machines[1].clock = 1.03;
    party.run(Duration::from_secs(30));
    party.assert_in_sync(&[0, 1, 2]);
    let frames: Vec<u32> = party.machines.iter().map(|it| it.frames).collect();
    let apart = frames.iter().max().unwrap() - frames.iter().min().unwrap();
    assert!(apart <= 5, "{frames:?}");
    // 30 seconds of real time, and the slowest one decides.
    assert!(frames[1] <= 1860, "{frames:?}");
    for machine in &party.machines {
        assert!(machine.most_at_once <= 2, "{} frames in one picture", machine.most_at_once);
    }
}
