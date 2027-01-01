//! Whether everybody in a party is in the same match, also after some of them were away.

use super::{Machine, Party};
use net::Stage;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// Everybody plays, nobody is missing anywhere, and nobody has wandered off alone.
pub fn all_are_here(party: &Party) -> bool {
    party.machines.iter().all(|machine| match machine.game.stage() {
        Stage::Playing(session) => {
            session.who_is_here().iter().all(|here| *here)
                && session.newcomers().is_none()
                && session.sim().view().players.iter().all(|player| !player.gone)
        }
        _ => false,
    })
}

pub fn states(party: &Party) -> String {
    let state = |machine: &Machine| match machine.game.stage() {
        Stage::Playing(it) => format!(
            "plays in leg {} at {} (final {}) with {:?}, {:?}",
            it.leg(),
            it.sim().frame(),
            it.final_frame(),
            it.who_is_here(),
            it.sim().phase(),
        ),
        Stage::Returning(it) => format!("wants back in, in line: {}", it.is_in_line()),
        Stage::Ended(why) => format!("ended: {why}"),
        _ => "is in the lobby".into(),
    };
    party.machines.iter().map(|it| state(it) + "\n").collect()
}

pub fn until_all_are_here(party: &mut Party, limit: Duration) {
    let end = party.now + limit;
    while !all_are_here(party) {
        assert!(party.now < end, "not everybody is back after {limit:?}:\n{}", states(party));
        party.tick();
    }
}

/// Where this machine was away, from its first missing frame up to the one before it was
/// back. What it played by itself in between doesn't count. Two groups can lose each other
/// and mix in new ways, so this begins where anybody lost somebody for the first time.
fn away(party: &Party, machine: usize) -> Vec<(u32, u32)> {
    let Stage::Playing(session) = party.machines[machine].game.stage() else { return vec![] };
    let seat = session.my_players().start;
    let arrivals = party.machines.iter().flat_map(|machine| &machine.arrivals);
    let back: BTreeSet<u32> =
        arrivals.filter(|it| it.players.start == seat).map(|it| it.frame).collect();
    let departures: BTreeSet<u32> =
        party.machines.iter().flat_map(|it| &it.departures).map(|it| it.frame).collect();
    let mut before = 0;
    let mut away = Vec::new();
    for back in back {
        away.extend(departures.range(before..back).next().map(|left| (*left, back)));
        before = back;
    }
    away
}

/// Every frame that two machines both have must be the same.
pub fn assert_same_game(party: &Party) {
    let away: Vec<_> = (0..party.machines.len()).map(|it| away(party, it)).collect();
    let was_here = |machine: usize, frame: u32| {
        !away[machine].iter().any(|(from, until)| (*from..=*until).contains(&frame))
    };
    let mut all = BTreeMap::new();
    for (i, machine) in party.machines.iter().enumerate() {
        for (frame, hash) in machine.hashes.iter().filter(|(frame, _)| was_here(i, **frame)) {
            let (first, known) = *all.entry(*frame).or_insert((i, *hash));
            assert_eq!(known, *hash, "frame {frame}: {first} and {i} differ\n{}", states(party));
        }
    }
    // And they really have been playing together until the end.
    let last = |machine: &Machine| *machine.hashes.last_key_value().unwrap().0;
    let latest = party.machines.iter().map(last);
    let (min, max) = (latest.clone().min().unwrap(), latest.max().unwrap());
    assert!(max - min < 120, "one is at {min} and another one at {max}\n{}", states(party));
}
