//! What to look at when two machines played the same match differently.

use serde::{Deserialize, Serialize};
use sim::{Input, MatchConfig};
use std::fmt;

const MARK: [u8; 8] = *b"SPDRIFT1";

/// Everything needed to find the cause. Every machine writes its own: load
/// `agreed_state` into a match with this setup, play `inputs`, and compare with
/// the `differs_state` of both.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriftReport {
    pub build: String,
    /// Hash of the data files.
    pub data: u64,
    pub config: MatchConfig,
    /// The first seat of each machine, and how many it has. No names or
    /// addresses, so the file can be passed around.
    pub seats: Vec<(usize, usize)>,
    /// The machine that wrote this.
    pub written_by: usize,
    /// The two machines that disagree, and their hashes for frame `differs`.
    pub machines: [usize; 2],
    pub hashes: [u64; 2],
    /// The last frame that was compared and was the same.
    pub agreed: u32,
    /// The first frame that was compared and wasn't.
    pub differs: u32,
    /// What this machine has for those two frames, as written by
    /// `Snapshot::to_bytes`. Missing if it was too long ago.
    pub agreed_state: Option<Vec<u8>>,
    pub differs_state: Option<Vec<u8>>,
    /// Everyone's inputs, one list per frame, starting at frame `agreed`.
    pub inputs: Vec<Vec<Input>>,
}

impl DriftReport {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = MARK.to_vec();
        bytes.extend(postcard::to_allocvec(self).unwrap_or_default());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let body = bytes.strip_prefix(&MARK).ok_or("this isn't a drift report")?;
        postcard::from_bytes(body).map_err(|error| format!("the drift report is broken: {error}"))
    }
}

impl fmt::Display for DriftReport {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let players = |machine: usize| match self.seats.get(machine) {
            Some((first, 1)) => format!("player {}", first + 1),
            Some((first, count)) => format!("players {} to {}", first + 1, first + count),
            None => "somebody".into(),
        };
        let [a, b] = self.machines.map(players);
        write!(
            f,
            "The match stopped, because it went differently for {a} than for {b}. It was still \
             the same in frame {}, and not anymore in frame {}.",
            self.agreed, self.differs
        )
    }
}
