//! The match itself, as GGRS wants it: save this frame, go back to that one,
//! play one with these inputs. It also remembers the last few seconds, to
//! compare them with the other machines and to explain what went wrong.

use crate::events::EventLog;
use crate::rollback::Request;
use ggrs::InputStatus;
use sim::{
    Buttons, Event, GameData, Input, MatchConfig, SetupError, Sim, Snapshot, Standing, View,
};
use std::collections::BTreeMap;

/// How many frames of hashes and inputs are remembered: about four seconds.
const REMEMBERED: u32 = 256;

pub struct Timeline {
    sim: Sim,
    events: EventLog,
    /// The last two frames, to draw something in between.
    views: [View; 2],
    /// Hash of every frame. Frames that aren't final get replaced when they're
    /// played again.
    hashes: BTreeMap<u32, u64>,
    /// Copies of every so many frames, for a report when the games drift apart.
    copies: BTreeMap<u32, Snapshot>,
    copy_every: u32,
    /// Copies of every frame before a round. Somebody can come back into the match there.
    breaks: BTreeMap<u32, Snapshot>,
    /// The frame that this machine began in, when it has come back. Its map is still
    /// empty there, so nobody else has the same hash.
    came_back: Option<u32>,
    /// The inputs that each frame was played with.
    inputs: BTreeMap<u32, Vec<Input>>,
    /// Nothing up to this frame can change anymore.
    final_frame: u32,
    longest_rollback: u32,
    /// For tests: gets one bit of the inputs wrong in this frame.
    nudge_at: Option<u32>,
}

impl Timeline {
    pub fn new(
        config: &MatchConfig,
        data: &GameData,
        copy_every: u32,
        nudge_at: Option<u32>,
    ) -> Result<Self, SetupError> {
        Ok(Self::from(Sim::new(config, data)?, copy_every, nudge_at))
    }

    /// Goes on with a match that the others have played up to here.
    pub fn resume(
        config: &MatchConfig,
        data: &GameData,
        standing: &Standing,
        copy_every: u32,
    ) -> Result<Self, SetupError> {
        let sim = Sim::resume(config, data, standing)?;
        let (final_frame, came_back) = (sim.frame(), Some(sim.frame()));
        Ok(Timeline { final_frame, came_back, ..Self::from(sim, copy_every, None) })
    }

    fn from(sim: Sim, copy_every: u32, nudge_at: Option<u32>) -> Self {
        let mut events = EventLog::default();
        events.add(sim.events());
        let view = sim.view();
        Timeline {
            sim,
            events,
            views: [view.clone(), view],
            hashes: BTreeMap::new(),
            copies: BTreeMap::new(),
            copy_every: copy_every.max(1),
            breaks: BTreeMap::new(),
            came_back: None,
            inputs: BTreeMap::new(),
            final_frame: 0,
            longest_rollback: 0,
            nudge_at,
        }
    }

    /// Does what GGRS asks for, in that order.
    pub fn carry_out(&mut self, requests: Vec<Request>) {
        let before = self.sim.frame();
        // Only the last frame gets drawn, so the others don't need a view.
        let is_step = |request: &Request| matches!(request, Request::AdvanceFrame { .. });
        let last_step = requests.iter().rposition(is_step);
        for (i, request) in requests.into_iter().enumerate() {
            match request {
                Request::SaveGameState { cell, frame } => {
                    let (hash, copy) = self.save();
                    cell.save(frame, Some(copy), Some(hash.into()));
                }
                Request::LoadGameState { cell, .. } => {
                    // GGRS only ever goes back to a frame that was saved.
                    if let Some(copy) = cell.load() {
                        self.sim.load(&copy);
                        self.events.go_back_to(self.sim.frame());
                        let back = before.saturating_sub(self.sim.frame());
                        self.longest_rollback = self.longest_rollback.max(back);
                    }
                }
                Request::AdvanceFrame { inputs } => {
                    if last_step == Some(i) {
                        self.views[0] = self.sim.view();
                    }
                    self.play(inputs.into_iter().map(|(input, status)| match status {
                        // A player who's gone keeps this button pressed for good.
                        InputStatus::Disconnected => {
                            Input { buttons: Buttons::LEFT, ..Input::default() }
                        }
                        InputStatus::Confirmed | InputStatus::Predicted => input,
                    }));
                    if last_step == Some(i) {
                        self.views[1] = self.sim.view();
                    }
                }
            }
        }
    }

    fn save(&mut self) -> (u64, Snapshot) {
        let (frame, hash, copy) = (self.sim.frame(), self.sim.hash(), self.sim.save());
        if self.came_back == Some(frame) {
            return (hash, copy);
        }
        // A wrong guess may have put the end of a round somewhere else.
        self.breaks.remove(&frame);
        if self.sim.is_before_a_round() {
            self.breaks.insert(frame, copy.clone());
        }
        self.hashes.insert(frame, hash);
        if frame.is_multiple_of(self.copy_every) {
            self.copies.insert(frame, copy.clone());
        }
        (hash, copy)
    }

    fn play(&mut self, inputs: impl Iterator<Item = Input>) {
        let frame = self.sim.frame();
        let mut inputs: Vec<Input> = inputs.collect();
        self.inputs.insert(frame, inputs.clone());
        if self.nudge_at == Some(frame) {
            inputs.iter_mut().for_each(|input| input.aim ^= 1);
        }
        self.sim.step(&inputs);
        self.events.add(self.sim.events());
    }

    /// Nothing up to this frame can change anymore.
    pub fn finish(&mut self, final_frame: u32) {
        self.final_frame = final_frame.min(self.sim.frame());
        self.events.finish(self.final_frame);
        let oldest = self.final_frame.saturating_sub(REMEMBERED);
        self.hashes = self.hashes.split_off(&oldest);
        self.copies = self.copies.split_off(&oldest);
        self.inputs = self.inputs.split_off(&oldest);
        self.breaks = self.breaks.split_off(&oldest);
    }

    /// The next frame before a round, if it has been played already.
    pub fn next_break(&self, after: u32) -> Option<u32> {
        self.breaks.range(after + 1..).next().map(|(frame, _)| *frame)
    }

    /// Goes back to the frame before a round, which is final, to play on from there with
    /// other players.
    pub fn go_back_to_break(&mut self, frame: u32) -> Option<Standing> {
        if self.sim.frame() != frame {
            self.sim.load(self.breaks.get(&frame)?);
            self.events.go_back_to(frame);
        }
        self.sim.standing()
    }

    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    pub fn views(&self) -> &[View; 2] {
        &self.views
    }

    /// The first frame that there is here.
    pub fn began(&self) -> u32 {
        self.came_back.unwrap_or_default()
    }

    pub fn final_frame(&self) -> u32 {
        self.final_frame
    }

    pub fn longest_rollback(&self) -> u32 {
        self.longest_rollback
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        self.events.take()
    }

    /// The hash of a frame that's final and not too long ago.
    pub fn final_hash(&self, frame: u32) -> Option<u64> {
        (frame <= self.final_frame).then(|| self.hashes.get(&frame).copied())?
    }

    /// The inputs that led to this frame, and its hash, once both are final. Not
    /// too long ago, as well.
    pub fn final_step(&self, frame: u32) -> Option<(&[Input], u64)> {
        let inputs = self.inputs.get(&frame.checked_sub(1)?)?;
        Some((inputs, self.final_hash(frame)?))
    }

    pub fn copy(&self, frame: u32) -> Option<&Snapshot> {
        self.copies.get(&frame)
    }

    /// The latest copy that isn't from after this frame, or the oldest one there is.
    /// Only of a frame that's final.
    pub fn final_copy(&self, frame: u32) -> Option<&Snapshot> {
        let mut earlier = self.copies.range(..=frame.min(self.final_frame));
        let oldest = || self.copies.range(..=self.final_frame).next();
        earlier.next_back().or_else(oldest).map(|(_, copy)| copy)
    }

    /// The inputs of the final frames from this one on.
    pub fn inputs_since(&self, frame: u32) -> Vec<Vec<Input>> {
        self.inputs.range(frame..self.final_frame.max(frame)).map(|(_, it)| it.clone()).collect()
    }
}
