//! The match that a script plays in the harness, without a screen.

use crate::control::{Kind, Pad, Table};
use crate::{data, picture};
use sim::{
    Event, GameData, Input, MOST_REPLAY_BYTES, MatchConfig, Playback, Replay, Sim, Snapshot,
};
use std::io::Read;
use std::path::{Path, PathBuf};

pub struct Headless {
    /// The data folder.
    folder: PathBuf,
    running: Running,
    paused: bool,
    /// The script wants to end the program.
    pub has_quit: bool,
}

enum Running {
    Nothing,
    Match(Box<Sim>),
    Replay(Box<Playback>),
}

impl Headless {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        Headless { folder, running: Running::Nothing, paused: true, has_quit: false }
    }
}

impl Table for Headless {
    fn kind(&self) -> Kind {
        match self.running {
            Running::Nothing => Kind::Nothing,
            Running::Match(_) => Kind::Script,
            Running::Replay(_) => Kind::Replay,
        }
    }

    fn sim(&self) -> Option<&Sim> {
        match &self.running {
            Running::Nothing => None,
            Running::Match(sim) => Some(sim),
            Running::Replay(playback) => Some(playback.sim()),
        }
    }

    fn read_data(&mut self) -> Result<GameData, String> {
        data::read(&self.folder)
    }

    fn start(&mut self, config: &MatchConfig, data: GameData) -> Result<(), String> {
        let sim = Sim::new(config, &data).map_err(|error| error.to_string())?;
        (self.running, self.paused) = (Running::Match(Box::new(sim)), true);
        Ok(())
    }

    fn open_replay(&mut self, path: &Path, frame: u32) -> Result<(), String> {
        let bytes = read_replay(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let replay = Replay::from_bytes(&bytes).map_err(|error| error.to_string())?;
        let mut playback = Playback::new(replay).map_err(|error| error.to_string())?;
        seek(&mut playback, frame)?;
        (self.running, self.paused) = (Running::Replay(Box::new(playback)), true);
        Ok(())
    }

    fn play_frame(&mut self, inputs: Option<&[Input]>) -> Option<Vec<Event>> {
        match &mut self.running {
            Running::Nothing => return None,
            Running::Match(sim) => sim.step(inputs.unwrap_or_default()),
            Running::Replay(playback) => {
                if !playback.step() {
                    return None;
                }
            }
        }
        self.sim().map(|sim| sim.events().to_vec())
    }

    fn load(&mut self, snapshot: &Snapshot) {
        if let Running::Match(sim) = &mut self.running {
            sim.load(snapshot);
        }
    }

    fn is_paused(&self) -> bool {
        self.paused
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    fn take_picture(&mut self, path: &Path) -> Result<(), String> {
        let sim = self.sim().ok_or("There's no match to take a picture of.")?;
        std::fs::write(path, picture::of(sim))
            .map_err(|error| format!("I can't write {}: {error}", path.display()))
    }

    /// `take_picture` has done all of it.
    fn picture(&mut self) -> Option<Result<(), String>> {
        Some(Ok(()))
    }

    fn hold_pad(&mut self, _: usize, _: Option<Pad>) -> Result<(), String> {
        Err("Nobody reads gamepads here. The real game does, and here there's input.".into())
    }

    fn quit(&mut self) {
        self.has_quit = true;
    }
}

/// Jumps to a frame, but not past the end: a script that asks for a frame that
/// doesn't exist has made a mistake.
fn seek(playback: &mut Playback, frame: u32) -> Result<(), String> {
    let frames = playback.replay().frames();
    if frame > frames {
        return Err(format!("This replay only has {frames} frames."));
    }
    playback.seek(frame);
    Ok(())
}

/// Doesn't read more than a replay can have, because any file could be meant.
pub fn read_replay(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MOST_REPLAY_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}
