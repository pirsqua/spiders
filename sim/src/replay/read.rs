//! Reads a replay and checks that everything in it fits together. Whether
//! playing it gives the same match is the business of `playback.rs`.

use super::inputs::unpack;
use super::parts::{self, Damaged, End, Part, Play, Reload, Start};
use super::{
    About, FORMAT, FRAMES_PER_HASH, MARK, MOST_FRAMES, MOST_PLAYERS, MOST_REPLAY_BYTES,
    OLDEST_FORMAT,
};
use crate::{FRAMES_PER_SECOND, Input, MatchConfig};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

/// Why a replay can't be read or played, as a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayError(pub String);

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for ReplayError {}

/// A match that was written down.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub(super) start: Start,
    plays: Vec<Play>,
    pub(super) reloads: Vec<Reload>,
    end: Option<End>,
}

impl Replay {
    /// A file whose end is missing still gives everything up to the last
    /// complete part. A file with a wrong byte in it is an error.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ReplayError> {
        if bytes.len() > MOST_REPLAY_BYTES {
            let most = MOST_REPLAY_BYTES / 1024 / 1024;
            return Err(ReplayError(format!("The replay is bigger than {most} MB.")));
        }
        let not_one = || ReplayError("This isn't a replay.".into());
        let rest = bytes.strip_prefix(&MARK).ok_or_else(not_one)?;
        let (format, mut rest) = rest.split_first_chunk().ok_or_else(not_one)?;
        let format = u32::from_le_bytes(*format);
        let first = match format {
            FORMAT => parts::read(&mut rest),
            1 => parts::read_start::<parts::FirstConfig>(&mut rest),
            2 => parts::read_start::<parts::SecondConfig>(&mut rest),
            3 => parts::read_start::<parts::ThirdConfig>(&mut rest),
            4 => parts::read_start::<parts::FourthConfig>(&mut rest),
            _ => {
                return Err(ReplayError(format!(
                    "The replay is written in format {format}, and this version of the game \
                     only reads formats {OLDEST_FORMAT} to {FORMAT}."
                )));
            }
        };
        let start = match first {
            Ok(Some(Part::Start(start))) => start,
            Ok(None) => return Err(ReplayError("The replay ends before the match begins.".into())),
            _ => return Err(damaged(0)),
        };
        let players = start.config.players.len();
        if !(1..=MOST_PLAYERS).contains(&players) || start.about.names.len() != players {
            return Err(damaged(0));
        }
        let mut replay = Replay { start, plays: Vec::new(), reloads: Vec::new(), end: None };
        while !rest.is_empty() {
            let at = replay.frames();
            match parts::read(&mut rest).map_err(|_| damaged(at))? {
                Some(part) => replay.add(part).map_err(|_| damaged(at))?,
                // The end is missing, and that's fine. More after the end isn't.
                None if replay.end.is_none() => break,
                None => return Err(damaged(at)),
            }
        }
        Ok(replay)
    }

    /// Adds the next part, if it fits to the ones before.
    fn add(&mut self, part: Part) -> Result<(), Damaged> {
        let so_far = self.frames();
        match part {
            _ if self.end.is_some() => return Err(Damaged),
            Part::Play(play)
                if play.after == so_far
                    && (1..=FRAMES_PER_HASH).contains(&play.frames)
                    && so_far + play.frames <= MOST_FRAMES
                    && self.inputs(&play).is_some() =>
            {
                self.plays.push(play);
            }
            Part::Reload(reload) if reload.after == so_far => self.reloads.push(reload),
            Part::End(end)
                if end.frames == so_far
                    && end.winner.is_none_or(|winner| winner < self.players()) =>
            {
                self.end = Some(end);
            }
            _ => return Err(Damaged),
        }
        Ok(())
    }

    pub fn about(&self) -> &About {
        &self.start.about
    }

    pub fn config(&self) -> &MatchConfig {
        &self.start.config
    }

    pub fn players(&self) -> usize {
        self.start.config.players.len()
    }

    /// How many frames the match has, as far as it was recorded.
    pub fn frames(&self) -> u32 {
        self.plays.last().map_or(0, |play| play.after + play.frames)
    }

    /// Whether the end is there too. It's missing after a crash.
    pub fn is_finished(&self) -> bool {
        self.end.is_some()
    }

    /// Who won the match, if somebody did.
    pub fn winner(&self) -> Option<usize> {
        self.end.as_ref()?.winner
    }

    /// Every frame with a hash in it: how many frames were played, and the hash.
    pub fn hashes(&self) -> impl Iterator<Item = (u32, u64)> + '_ {
        self.plays.iter().map(|play| (play.after + play.frames, play.hash))
    }

    /// Everyone's inputs, frame after frame, each with one entry per player.
    pub fn all_inputs(&self) -> impl Iterator<Item = Input> + '_ {
        self.plays.iter().filter_map(|play| self.inputs(play)).flatten()
    }

    /// The part that the next frame is in, after this many frames.
    pub(super) fn play_after(&self, frames: u32) -> Option<&Play> {
        self.plays.get(self.plays.partition_point(|play| play.after + play.frames <= frames))
    }

    /// The hash after this many frames, if there's one.
    pub(super) fn hash_after(&self, frames: u32) -> Option<u64> {
        let play = self.play_after(frames.checked_sub(1)?)?;
        (play.after + play.frames == frames).then_some(play.hash)
    }

    pub(super) fn inputs(&self, play: &Play) -> Option<Vec<Input>> {
        unpack(&play.inputs, self.players(), play.frames as usize)
    }
}

fn damaged(frames: u32) -> ReplayError {
    let seconds = frames / FRAMES_PER_SECOND;
    let place = match seconds {
        0 => "right at the beginning".into(),
        _ => format!("after {}:{:02}", seconds / 60, seconds % 60),
    };
    ReplayError(format!("The replay is damaged {place}, so it can't be played."))
}
