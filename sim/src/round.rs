//! Who is in the match, and what the match is doing right now.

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
