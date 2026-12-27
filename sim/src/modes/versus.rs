//! Versus, for 2 to 4 players: the last one standing wins the round.

use super::Outcome;

/// Alone there's nobody to beat, so the round just goes on. That's how you
/// practice.
pub fn decide(standing: &[usize], players: usize) -> Option<Outcome> {
    match standing {
        [] => Some(Outcome::Draw),
        [last] if players > 1 => Some(Outcome::Won(*last)),
        _ => None,
    }
}
