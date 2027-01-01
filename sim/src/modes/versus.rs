//! Versus, for 2 to 4 players: the last one standing wins the round.

use super::Outcome;

/// Alone there's nobody to beat, so the round just goes on. That's how you
/// practice.
///
/// When everybody else has left the match, nobody wins the round. A lost connection
/// isn't a knockout, and whoever lost it may come back.
pub fn decide(standing: &[usize], here: usize, players: usize) -> Option<Outcome> {
    match standing {
        [] => Some(Outcome::Draw),
        [_] if players > 1 && here < 2 => Some(Outcome::Draw),
        [last] if players > 1 => Some(Outcome::Won(*last)),
        _ => None,
    }
}
