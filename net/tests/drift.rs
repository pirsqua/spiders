//! When two machines get different results, somebody has to notice, stop the
//! match and say where it happened.

mod common;

use common::{GOOD, Party, data};
use net::{DriftReport, EndReason, Settings};
use sim::{Sim, Snapshot};
use std::time::Duration;

/// The last frame before a comparison. One wrong bit in the aim can come to
/// nothing a frame later, because the next input replaces it.
const NUDGE: u32 = 309;

/// Plays with three machines, of which one gets a single bit wrong.
fn play_with_a_nudge(compare_every: Option<u32>) -> Party {
    let settings = |machine| Settings {
        compare_every,
        nudge_at: (machine == 1).then_some(NUDGE),
        ..Settings::default()
    };
    let mut party = Party::playing_with(&[1; 3], 1, GOOD, settings);
    party.run(Duration::from_secs(10));
    party
}

fn report(party: &Party, machine: usize) -> &DriftReport {
    match party.machines[machine].end() {
        Some(EndReason::Drifted(report)) => report,
        Some(other) => panic!("machine {machine} stopped for another reason: {other}"),
        None => panic!("machine {machine} didn't notice anything"),
    }
}

#[test]
fn a_single_wrong_bit_stops_the_match() {
    let party = play_with_a_nudge(Some(10));
    for machine in 0..3 {
        let report = report(&party, machine);
        assert_eq!((report.agreed, report.differs), (300, 310), "machine {machine}");
        assert!(report.machines.contains(&1), "machine 1 did it, not {:?}", report.machines);
        let message = party.end_of(machine);
        assert!(message.contains("frame 300") && message.contains("frame 310"), "{message}");
        assert!(message.contains("player 2"), "{message}");
    }
}

/// The report is enough to play the piece again where it went wrong.
#[test]
fn the_report_shows_what_happened() {
    let party = play_with_a_nudge(Some(10));
    let mut results = Vec::new();
    for machine in 0..3 {
        let bytes = report(&party, machine).to_bytes();
        let report = DriftReport::from_bytes(&bytes).unwrap();
        assert_eq!(&report, self::report(&party, machine));

        let state = |bytes: &Option<Vec<u8>>| Snapshot::from_bytes(bytes.as_ref().unwrap());
        let mut sim = Sim::new(&report.config, &data()).unwrap();
        sim.load(&state(&report.differs_state).unwrap());
        let theirs = sim.hash();
        sim.load(&state(&report.agreed_state).unwrap());
        for inputs in &report.inputs[..10] {
            sim.step(inputs);
        }
        assert_eq!(sim.frame(), report.differs);
        results.push((theirs, sim.hash()));
    }
    let right = results[0].1;
    assert!(results.iter().all(|(_, replayed)| *replayed == right));
    let was_right: Vec<bool> = results.iter().map(|(played, _)| *played == right).collect();
    assert_eq!(was_right, [true, false, true]);
}

/// Shows that it's really the comparison that notices.
#[test]
fn without_the_comparison_nobody_notices() {
    let party = play_with_a_nudge(None);
    assert!(party.machines.iter().all(|it| it.end().is_none()));
    let hash = |machine: usize| party.machines[machine].hashes[&(NUDGE + 1)];
    assert_ne!(hash(0), hash(1));
    assert_eq!(hash(0), hash(2));
}

#[test]
fn a_broken_report_is_an_error() {
    let party = play_with_a_nudge(Some(10));
    let bytes = report(&party, 0).to_bytes();
    assert!(DriftReport::from_bytes(&bytes[..bytes.len() / 2]).is_err());
    assert!(DriftReport::from_bytes(b"something else").is_err());
}
