//! Game modes: how a match is played and won. Each mode is one file here.
//!
//! Versus is the only one for now. Others, like waves of enemies for 1 to 4
//! players, become a new entry in [`Mode`] with their own file. The rest of the
//! sim doesn't need to know which mode is running.

mod versus;

use serde::{Deserialize, Serialize};

/// Part of the match setup, so everyone online plays the same one.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Everyone against everyone. The last one standing wins the round.
    Versus,
}

/// How a round ended.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Won(usize),
    /// The last ones went down together.
    Draw,
}

impl Mode {
    /// Whether the round is decided. `standing` are the players whose spider is
    /// still up, `here` is how many haven't left, and `players` is how many began the
    /// match.
    pub fn decide(self, standing: &[usize], here: usize, players: usize) -> Option<Outcome> {
        match self {
            Mode::Versus => versus::decide(standing, here, players),
        }
    }
}
