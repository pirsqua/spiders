//! Replays: everything it takes to play a match again, as bytes.
//!
//! The setup, the data files and what everyone pressed decide a match. So
//! that's what a replay holds, together with a hash of the state after every
//! second, to notice when playing it again gives something else.
//!
//! The bytes begin with a mark and the number of the format. After that comes
//! one part after the other, so that a file can grow while the match runs:
//!
//! 1. **Start**: who made it and when, the names, the setup, the data files.
//! 2. **Play**: up to 60 frames of inputs, and the hash after the last of them.
//!    Again and again.
//! 3. **Reload**: new data files, somewhere between two of those.
//! 4. **End**: the last frame, and who won. When the game crashes, it's
//!    missing, and everything before it still counts.
//!
//! - `parts.rs` turns parts into bytes and back, and notices damage.
//! - `inputs.rs` stores the inputs so that only changes take up space.
//! - `recorder.rs` writes a replay, `read.rs` reads one.
//! - `playback.rs` plays it, jumps to any frame and compares the hashes.
//!
//! Replays get sent around, so whatever is read here can be broken, or made to
//! do harm. It must never lead to a panic or to a huge piece of memory.

mod inputs;
mod parts;
mod playback;
mod read;
mod recorder;
#[cfg(test)]
mod tests;

pub use playback::{Difference, Knockout, Playback};
pub use read::{Replay, ReplayError};
pub use recorder::Recorder;

use crate::FRAMES_PER_SECOND;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use serde::{Deserialize, Serialize};

/// The first bytes of every replay.
const MARK: [u8; 8] = *b"SPREPLAY";

/// Goes up by one whenever the parts below look different, or something in them
/// like the match setup. Then older replays can't be read anymore, unless somebody
/// writes the code for it, like for format 1, which has no modifiers, format 2,
/// where nobody could pick a color or a head, format 3, where nobody could pick how
/// many rounds win, and format 4, with one map for a whole match and no pick of weapons.
const FORMAT: u32 = 5;
const OLDEST_FORMAT: u32 = 1;

/// After this many frames there's a hash, and a part is complete.
const FRAMES_PER_HASH: u32 = 60;

/// Four hours. A recording ends there.
const MOST_FRAMES: u32 = 4 * 60 * 60 * FRAMES_PER_SECOND;

/// A replay with more bytes than this isn't read at all. Four hours with four
/// players, who all move both sticks all the time, take about 20 MB.
pub const MOST_REPLAY_BYTES: usize = 64 * 1024 * 1024;

/// No match has this many players, but a file can claim anything.
const MOST_PLAYERS: usize = 256;

/// What the sim can't know by itself about a match that begins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub origin: Origin,
    /// Seconds since the beginning of 1970, in UTC.
    pub began: u64,
    /// One per player. Empty for someone who only has a color.
    pub names: Vec<String>,
}

/// Which program made a replay. The same match can go differently in another one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub build: String,
    pub compiler: String,
    pub target: String,
}

impl Origin {
    /// This program.
    pub fn here() -> Self {
        let version = env!("CARGO_PKG_VERSION");
        // A program that was built on GitHub also knows its commit.
        let commit = option_env!("GITHUB_SHA").and_then(|commit| commit.get(..7));
        Origin {
            build: commit.map_or(version.into(), |commit| format!("{version} ({commit})")),
            compiler: env!("COMPILER").into(),
            target: env!("TARGET").into(),
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "build {}, {}, {}", self.build, self.compiler, self.target)
    }
}
