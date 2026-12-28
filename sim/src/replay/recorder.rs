//! Writes a match down while it's played.

use super::inputs::pack;
use super::parts::{self, End, Part, Play, Reload, Start};
use super::{About, FORMAT, FRAMES_PER_HASH, MARK, MOST_FRAMES, MOST_REPLAY_BYTES};
use crate::{FRAMES_PER_SECOND, GameData, Input, MatchConfig, SetupError, trial_match};
use alloc::vec::Vec;

/// How long a recording goes on after somebody has won the match.
const AFTER_THE_MATCH: u32 = FRAMES_PER_SECOND;

/// Gets every frame of a match and hands out bytes. Joined together, they're the
/// replay, so a file can be written bit by bit. A copy goes on by itself, for a
/// match that goes back in time.
#[derive(Clone)]
pub struct Recorder {
    players: usize,
    /// How many frames have been recorded.
    frame: u32,
    /// The hash after the last one.
    hash: u64,
    /// Inputs that aren't in a part yet.
    waiting: Vec<Input>,
    /// Bytes that nobody has taken yet.
    ready: Vec<u8>,
    /// How many bytes there were before those.
    taken: usize,
    /// Who won, and the last frame to record because of that.
    decided: Option<(usize, u32)>,
    finished: bool,
}

impl Recorder {
    /// Has to begin together with the match, before its first frame.
    pub fn new(about: About, config: &MatchConfig, data: &GameData) -> Result<Self, SetupError> {
        let trial = trial_match(config, data)?;
        let mut recorder = Recorder {
            players: config.players.len(),
            frame: 0,
            hash: 0,
            waiting: Vec::new(),
            ready: MARK.to_vec(),
            taken: 0,
            decided: None,
            finished: false,
        };
        recorder.ready.extend(FORMAT.to_le_bytes());
        let (config, files) = (config.clone(), data.files.clone());
        recorder.write(Part::Start(Start { about, config, files, trial }));
        Ok(recorder)
    }

    /// One more frame was played: with these inputs, and with this hash
    /// afterwards. Online that's only certain once the frame is final.
    pub fn add(&mut self, inputs: &[Input], hash: u64) {
        if self.finished {
            return;
        }
        // The sim also takes a missing input for "touches nothing".
        let all = (0..self.players).map(|i| inputs.get(i).copied().unwrap_or_default());
        self.waiting.extend(all);
        self.frame += 1;
        self.hash = hash;
        if self.frame.is_multiple_of(FRAMES_PER_HASH) {
            self.complete_part();
        }
        let is_over = self.decided.is_some_and(|(_, last)| self.frame >= last);
        // Far away from what can't be read anymore.
        let is_full =
            self.frame >= MOST_FRAMES || self.taken + self.ready.len() > MOST_REPLAY_BYTES / 2;
        if is_over || is_full {
            self.finish();
        }
    }

    /// The data files changed, and the frames from here on use the new ones.
    pub fn reload(&mut self, data: &GameData) {
        if !self.finished {
            self.complete_part();
            self.write(Part::Reload(Reload { after: self.frame, files: data.files.clone() }));
        }
    }

    /// Somebody has won the match in this frame. The recording ends by itself a
    /// second later. Everyone in an online match has at least that much of it,
    /// so all of their replays end in the same frame.
    pub fn decided(&mut self, winner: usize, frame: u32) {
        self.decided = Some((winner, frame + AFTER_THE_MATCH));
    }

    /// The match is over, or somebody has left it. Does nothing the second time.
    pub fn finish(&mut self) {
        if !self.finished {
            self.complete_part();
            let winner = self.decided.map(|(winner, _)| winner);
            self.write(Part::End(End { frames: self.frame, winner }));
            self.finished = true;
        }
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// How many frames have been recorded.
    pub fn frame(&self) -> u32 {
        self.frame
    }

    /// The bytes that are new since the last call. The latest second may still
    /// be missing.
    pub fn take(&mut self) -> Vec<u8> {
        self.taken += self.ready.len();
        core::mem::take(&mut self.ready)
    }

    fn complete_part(&mut self) {
        let frames = (self.waiting.len() / self.players) as u32;
        if frames > 0 {
            let inputs = pack(&self.waiting, self.players);
            self.waiting.clear();
            let after = self.frame - frames;
            self.write(Part::Play(Play { after, frames, inputs, hash: self.hash }));
        }
    }

    fn write(&mut self, part: Part) {
        parts::write(&part, &mut self.ready);
    }
}
