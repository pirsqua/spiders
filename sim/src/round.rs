//! Who is in the match, who is still standing, and who won.

use serde::{Deserialize, Serialize};

/// What the match is doing right now.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Everyone is in place and can aim, but not move yet.
    GetReady {
        frames_left: u16,
    },
    Fight,
    /// The round is decided. Play goes on for a moment, but nothing counts.
    RoundOver {
        winner: Option<usize>,
        frames_left: u16,
    },
    MatchOver {
        winner: usize,
    },
}

/// A person, as opposed to the spider they control. In co-op, enemies will be
/// spiders without a player.
#[derive(Clone, Serialize, Deserialize)]
pub struct Player {
    /// Their spider in this round. A player who has left doesn't get one.
    pub spider: Option<usize>,
    pub wins: u32,
    pub gone: bool,
}

/// Whether the last knockouts decided the round, and who won it. With a single
/// player there's nobody to beat, so a round lasts until they're out.
pub fn decide(standing: impl Iterator<Item = usize>, players: usize) -> Option<Option<usize>> {
    let mut standing = standing.fuse();
    match (standing.next(), standing.next()) {
        (None, _) => Some(None),
        (Some(last), None) if players > 1 => Some(Some(last)),
        _ => None,
    }
}
