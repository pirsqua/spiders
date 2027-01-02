//! Plays a replay, jumps around in it, and compares it with what happened when
//! it was recorded.
//!
//! Two copies of the match do that. One is what you watch. The other one, the
//! scout, runs ahead once from the beginning to the end. It leaves a snapshot
//! every five seconds, so that a jump is never long, compares the hashes and
//! remembers the knockouts.

use super::Origin;
use super::read::{Replay, ReplayError};
use crate::sim::Rules;
use crate::{EventKind, FRAMES_PER_SECOND, GameData, Input, Sim, Snapshot, Vec2, trial_match};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

/// Frames between two snapshots.
const FRAMES_PER_COPY: u32 = 5 * FRAMES_PER_SECOND;

pub struct Playback {
    replay: Replay,
    rules: RulesOverTime,
    watched: Run,
    scout: Run,
    /// The first one is from before the first frame.
    copies: Vec<Snapshot>,
    knockouts: Vec<Knockout>,
    /// The last frame with a hash that was the same.
    same: u32,
    /// The first one that wasn't.
    differs: Option<u32>,
    other_rules: bool,
}

/// Someone went down in this frame.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Knockout {
    pub frame: u32,
    pub player: usize,
    /// Whose blade it was. Nobody's if that player left the match.
    pub by: Option<usize>,
    /// The place of the map in the setup of the match, and where on it that was. It's only
    /// for the drawing, like where whoever did it was.
    pub map: usize,
    pub at: Vec2,
    pub from: Option<Vec2>,
}

/// Where playing it again gives another match than the one that was recorded.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The last frame that was compared and was the same.
    pub same: u32,
    /// The first frame that was compared and wasn't.
    pub differs: u32,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Difference { same, differs } = self;
        write!(f, "still the same in frame {same}, and not anymore in frame {differs}")
    }
}

/// The rules at the beginning, and every change with the number of frames that
/// were played before it.
struct RulesOverTime {
    first: Rules,
    changes: Vec<(u32, Rules)>,
}

impl RulesOverTime {
    /// Reads all data files in the replay, so that a mistake in one of them
    /// shows up now and not in the middle of the match.
    fn read(replay: &Replay) -> Result<(Self, GameData), ReplayError> {
        // Whoever recorded this match could play it with these files. So if they don't
        // work here, this program is another one, with settings of its own.
        let wrong = |error: &dyn fmt::Display| {
            ReplayError(format!(
                "This replay is from another version of the game, so this one can't play it.\n({error})"
            ))
        };
        let read = |files| {
            let data = GameData::from_files(files).map_err(|error| wrong(&error))?;
            let rules = Rules::new(replay.config(), &data).map_err(|error| wrong(&error))?;
            Ok((rules, data))
        };
        let (first, data) = read(&replay.start.files)?;
        let changes = replay.reloads.iter().map(|it| Ok((it.after, read(&it.files)?.0)));
        Ok((RulesOverTime { first, changes: changes.collect::<Result<_, _>>()? }, data))
    }

    /// The rules that this frame was played with.
    fn of_frame(&self, frame: u32) -> &Rules {
        let earlier = self.changes.partition_point(|(after, _)| *after < frame);
        earlier.checked_sub(1).map_or(&self.first, |i| &self.changes[i].1)
    }

    /// Everything that changed right after this frame, in that order.
    fn changes_after(&self, frame: u32) -> impl Iterator<Item = &Rules> {
        let first = self.changes.partition_point(|(after, _)| *after < frame);
        let here = self.changes[first..].iter().take_while(move |(after, _)| *after == frame);
        here.map(|(_, rules)| rules)
    }
}

/// A match that takes its inputs from the replay.
struct Run {
    sim: Sim,
    /// The unpacked inputs of one part, and how many frames there are before it.
    inputs: Vec<Input>,
    after: Option<u32>,
}

impl Run {
    fn new(sim: Sim) -> Self {
        Run { sim, inputs: Vec::new(), after: None }
    }

    /// Plays one frame. Returns false at the end.
    fn step(&mut self, replay: &Replay, rules: &RulesOverTime) -> bool {
        let frame = self.sim.frame();
        let Some(play) = replay.play_after(frame) else { return false };
        if self.after != Some(play.after) {
            // Reading the replay has shown that this works.
            self.inputs = replay.inputs(play).unwrap_or_default();
            self.after = Some(play.after);
        }
        for rules in rules.changes_after(frame) {
            self.sim.adopt(rules.clone());
        }
        let players = replay.players();
        let inputs = self.inputs.chunks_exact(players).nth((frame - play.after) as usize);
        self.sim.step(inputs.unwrap_or_default());
        true
    }
}

impl Playback {
    pub fn new(replay: Replay) -> Result<Self, ReplayError> {
        let (rules, data) = RulesOverTime::read(&replay)?;
        let wrong = |error: crate::SetupError| ReplayError(error.to_string());
        let sim = || Sim::new(replay.config(), &data).map_err(wrong);
        let trial = trial_match(replay.config(), &data).map_err(wrong)?;
        let (watched, scout) = (Run::new(sim()?), Run::new(sim()?));
        Ok(Playback {
            other_rules: trial != replay.start.trial,
            copies: alloc::vec![scout.sim.save()],
            replay,
            rules,
            watched,
            scout,
            knockouts: Vec::new(),
            same: 0,
            differs: None,
        })
    }

    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    /// The match as it is in the current frame.
    pub fn sim(&self) -> &Sim {
        &self.watched.sim
    }

    pub fn frame(&self) -> u32 {
        self.watched.sim.frame()
    }

    /// Plays the next frame. Returns false if there's none.
    pub fn step(&mut self) -> bool {
        self.watched.step(&self.replay, &self.rules)
    }

    /// Goes to any frame, as if everything up to it had just been played. One
    /// that's too late means the last one.
    pub fn seek(&mut self, frame: u32) {
        let frame = frame.min(self.replay.frames());
        let copy = (frame / FRAMES_PER_COPY) as usize;
        while self.copies.len() <= copy && !self.look_ahead(1) {}
        let copy = &self.copies[copy.min(self.copies.len() - 1)];
        // From here it may be closer than from the snapshot.
        if !(copy.frame()..=frame).contains(&self.frame()) {
            self.watched.sim.adopt(self.rules.of_frame(copy.frame()).clone());
            self.watched.sim.load(copy);
        }
        while self.frame() < frame && self.step() {}
    }

    /// Lets the scout play this many frames, or up to the end. Returns whether
    /// it has arrived there. Do this a bit at a time and it's never noticed.
    pub fn look_ahead(&mut self, frames: u32) -> bool {
        for _ in 0..frames {
            if !self.scout.step(&self.replay, &self.rules) {
                break;
            }
            self.take_notes();
        }
        self.known() == self.replay.frames()
    }

    fn take_notes(&mut self) {
        let sim = &self.scout.sim;
        let frame = sim.frame();
        if frame.is_multiple_of(FRAMES_PER_COPY) {
            self.copies.push(sim.save());
        }
        let owner = |spider: usize| {
            sim.state.players.iter().position(|player| player.spider == Some(spider))
        };
        for event in sim.events() {
            if let EventKind::KnockedOut { spider, by, .. } = event.kind
                && let Some(player) = owner(spider)
            {
                let place = |spider: usize| sim.state.spiders[spider].position(&sim.state.world);
                self.knockouts.push(Knockout {
                    frame,
                    player,
                    by: by.and_then(owner),
                    map: sim.map_place(),
                    at: place(spider),
                    from: by.map(place),
                });
            }
        }
        if self.differs.is_none()
            && let Some(hash) = self.replay.hash_after(frame)
        {
            if hash == sim.hash() {
                self.same = frame;
            } else {
                self.differs = Some(frame);
            }
        }
    }

    /// How far the scout is. Up to there, a jump takes no time, and the
    /// knockouts are known.
    pub fn known(&self) -> u32 {
        self.scout.sim.frame()
    }

    /// Every knockout up to where the scout is.
    pub fn knockouts(&self) -> &[Knockout] {
        &self.knockouts
    }

    /// What the comparison of the hashes gave, up to where the scout is.
    pub fn difference(&self) -> Option<Difference> {
        self.differs.map(|differs| Difference { same: self.same, differs })
    }

    /// Plays all of it and compares every hash.
    pub fn verify(&mut self) -> Result<(), Difference> {
        while !self.look_ahead(FRAMES_PER_COPY) {}
        self.difference().map_or(Ok(()), Err)
    }

    /// Whether this program plays by other rules than the one that made the
    /// replay. It notices most changes, but only `verify` is sure.
    pub fn has_other_rules(&self) -> bool {
        self.other_rules
    }

    /// What to know before believing what you see, if the replay comes from
    /// another build.
    pub fn warning(&self) -> Option<String> {
        let (there, here) = (&self.replay.about().origin, Origin::here());
        let end = match self.other_rules {
            true => "It has other rules, so the match goes differently here.",
            false => "The rules seem to be the same.",
        };
        // Another system is fine: all of them have to give the same match.
        let is_other =
            self.other_rules || (&there.build, &there.compiler) != (&here.build, &here.compiler);
        is_other.then(|| {
            format!("This replay comes from another build: {there}. This one is {here}. {end}")
        })
    }
}
