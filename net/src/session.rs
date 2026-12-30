//! A running match: the game, the inputs from everyone, and the clock.
//!
//! It never touches the network itself. Messages from the others go in through
//! [`Session::hear`], and what they should get comes out of
//! [`Session::take_outgoing`]. It doesn't look at the clock either: whoever
//! calls it says how much time has passed.

use crate::inputs::InputLog;
use crate::packet::{Drift, MatchMessage, MatchPlan, Play};
use crate::peer::{FRAMES_PER_SECOND, Peer, Presence, milliseconds};
use crate::reason::EndReason;
use crate::report::DriftReport;
use crate::rollback::Rollback;
use crate::settings::{MOST_DELAY, Settings};
use crate::timeline::Timeline;
use ggrs::GgrsError;
use sim::{Buttons, Event, GameData, Input, Recorder, Sim, Snapshot, View};
use std::ops::Range;
use std::time::Duration;

/// Length of a frame in seconds.
const FRAME: f64 = 1.0 / FRAMES_PER_SECOND;

/// After a long hiccup the game slows down instead of racing to catch up.
const MOST_WAITING: f64 = 5.0 * FRAME;

/// When nothing new has to be said, the latest packet goes out again this often.
const REPEAT: Duration = Duration::from_millis(33);

/// For messages that are sent once and that nobody confirms.
const COPIES: usize = 3;

/// What happened during one call of `update`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update {
    /// How many new frames were played.
    pub frames: u32,
    /// Sounds and sparks come right away. Knockouts, round results and match
    /// results come once they're certain.
    pub events: Vec<Event>,
    /// Who dropped out.
    pub departures: Vec<Departure>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Departure {
    pub name: String,
    pub players: Range<usize>,
    /// Left on purpose. Otherwise the connection was lost.
    pub said_bye: bool,
    /// The first frame that was played without them, the same for everyone.
    pub frame: u32,
}

/// How well another machine can be reached, to show next to its players' names.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub name: String,
    pub players: Range<usize>,
    /// There and back. Nothing until the first answer.
    pub ping: Option<Duration>,
    /// How many frames they are behind us. Negative if they're ahead.
    pub frames_behind: i32,
    /// How long nothing has come from there.
    pub silent_for: Duration,
    pub gone: bool,
}

pub struct Session {
    settings: Settings,
    build: String,
    data: u64,
    me: usize,
    seats: Vec<Range<usize>>,
    timeline: Timeline,
    rollback: Rollback,
    /// The inputs of the players here, by the frame they take effect in.
    ours: InputLog,
    /// One per machine, nothing for ourselves.
    peers: Vec<Option<Peer>>,
    now: Duration,
    /// Time that has passed but hasn't been played yet, in seconds.
    waiting: f64,
    delay: u32,
    /// The latest frame that GGRS got our inputs in.
    asked_in: Option<u32>,
    /// Buttons pressed since the last frame, so that a quick tap isn't missed.
    taps: Vec<u16>,
    outgoing: Vec<(usize, MatchMessage)>,
    departures: Vec<Departure>,
    end: Option<EndReason>,
}

impl Session {
    /// `now` is the time on the caller's clock, the same one as in [`Session::hear`].
    pub fn new(
        plan: &MatchPlan,
        data: &GameData,
        build: &str,
        settings: Settings,
        now: Duration,
    ) -> Result<Self, EndReason> {
        let me = plan.you;
        let seats = seats(plan);
        if seats.iter().any(Range::is_empty) {
            return Err(EndReason::BadSetup("every machine needs a player".into()));
        }
        let ours = seats.get(me).cloned().unwrap_or_default();
        let compare_every = settings.compare_every.filter(|every| *every > 0);
        let settings = Settings { compare_every, ..settings };
        let copy_every = compare_every.unwrap_or(10);
        let timeline = Timeline::new(&plan.config, data, copy_every, settings.nudge_at)
            .map_err(|error| EndReason::BadSetup(error.to_string()))?;
        let delay = settings.input_delay.min(MOST_DELAY);
        let rollback = Rollback::new(&seats, me, delay, settings.prediction_window).map_err(bug)?;
        let peer = |(i, seats): (usize, &Range<usize>)| {
            (i != me).then(|| Peer::new(plan.machines[i].name.clone(), seats.clone(), now))
        };
        Ok(Session {
            build: build.into(),
            data: data.hash(),
            me,
            peers: seats.iter().enumerate().map(peer).collect(),
            seats,
            timeline,
            rollback,
            taps: vec![0; ours.len()],
            ours: InputLog::new(ours.len()),
            now,
            waiting: 0.0,
            delay,
            asked_in: None,
            outgoing: Vec::new(),
            departures: Vec::new(),
            end: None,
            settings,
        })
    }

    /// Takes in a message from another machine.
    pub fn hear(&mut self, from: usize, message: MatchMessage, now: Duration) {
        self.now = now;
        if self.end.is_some() {
            return self.explain_end(from);
        }
        let Some(peer) = self.peers.get_mut(from).and_then(Option::as_mut) else { return };
        if !peer.is_here() {
            // They may not know yet that we gave up on them.
            if !matches!(message, MatchMessage::Dropped | MatchMessage::Bye) {
                self.outgoing.push((from, MatchMessage::Dropped));
            }
            return;
        }
        match message {
            MatchMessage::Play(play) => {
                peer.hear(&play, now, self.rollback.frame() as f64 + self.waiting / FRAME);
                for (machine, have) in play.missing {
                    self.hear_missing(from, machine, have);
                }
            }
            MatchMessage::Relay { machine, first, frames } => {
                self.mark_leaving(machine);
                let at = self.rollback.frame() as f64;
                if let Some(Some(lost)) = self.peers.get_mut(machine)
                    && lost.presence == Presence::Leaving
                {
                    lost.add_inputs(first, &frames, at);
                }
            }
            MatchMessage::Bye => {
                peer.said_bye = true;
                self.mark_leaving(from);
            }
            MatchMessage::Dropped => self.end = Some(EndReason::Dropped),
            MatchMessage::Drift(drift) => self.stop_for(drift),
        }
    }

    /// Something came from another machine, although not about the match.
    pub fn hear_life(&mut self, from: usize, now: Duration) {
        if let Some(Some(peer)) = self.peers.get_mut(from) {
            peer.last_heard = now;
        }
    }

    /// Plays as many frames as fit into the time that passed. `inputs` has one
    /// entry per player on this machine.
    pub fn update(&mut self, now: Duration, elapsed: Duration, inputs: &[Input]) -> Update {
        self.now = now;
        if self.end.is_some() {
            return Update::default();
        }
        for (tap, input) in self.taps.iter_mut().zip(inputs) {
            *tap |= input.buttons;
        }
        let mut frames = 0;
        if let Err(error) = self.play(elapsed, inputs, &mut frames) {
            self.end = Some(bug(error));
        }
        self.compare_hashes();
        self.send(frames > 0);
        Update {
            frames,
            events: self.timeline.take_events(),
            departures: std::mem::take(&mut self.departures),
        }
    }

    fn play(
        &mut self,
        elapsed: Duration,
        inputs: &[Input],
        frames: &mut u32,
    ) -> Result<(), GgrsError> {
        self.notice_silence();
        self.settle_departures()?;
        self.waiting = (self.waiting + elapsed.as_secs_f64() * self.pace()).min(MOST_WAITING);
        while self.waiting >= FRAME {
            if !self.play_frame(inputs)? {
                // Too far ahead of what we know. The time spent waiting for the
                // others is gone: catching up later would look like a jump.
                self.waiting = FRAME;
                break;
            }
            self.waiting -= FRAME;
            *frames += 1;
        }
        Ok(())
    }

    /// Plays the next frame, and older ones again if we guessed wrong. Returns
    /// false if we have to wait for the others instead.
    fn play_frame(&mut self, inputs: &[Input]) -> Result<bool, GgrsError> {
        let frame = self.rollback.frame();
        for (machine, peer) in self.peers.iter().enumerate() {
            if let Some(peer) = peer
                && peer.presence != Presence::Gone
            {
                self.rollback.give(machine, &peer.inputs);
            }
        }
        // GGRS takes one input per frame. While we're waiting it ignores the
        // rest, and also after the delay got shorter. The taps are kept until
        // it does take one.
        let takes_effect = frame + self.delay;
        if self.asked_in != Some(frame) && takes_effect >= self.ours.next() {
            let inputs = self.read_inputs(inputs);
            self.ours.push_at(takes_effect, inputs);
        }
        self.asked_in = Some(frame);
        let latest = self.ours.get(self.ours.next() - 1).cloned().unwrap_or_default();
        let requests = self.rollback.advance(&latest, self.ours.next())?;
        self.timeline.carry_out(requests);
        self.timeline.finish(self.rollback.complete_until());
        Ok(self.rollback.frame() > frame)
    }

    fn read_inputs(&mut self, inputs: &[Input]) -> Vec<Input> {
        let read = |(i, tap): (usize, &mut u16)| {
            let mut input = inputs.get(i).copied().unwrap_or_default();
            input.buttons |= std::mem::take(tap);
            // Only the others can say that someone has left.
            input.buttons &= !Buttons::LEFT;
            input
        };
        self.taps.iter_mut().enumerate().map(read).collect()
    }

    /// How fast to play. Whoever is ahead of the others makes them guess more,
    /// so that one goes up to 10% slower until they've caught up.
    fn pace(&self) -> f64 {
        let ahead = self.here().map(|(_, peer)| peer.lead).fold(0.0, f64::max);
        1.0 - ((ahead - 1.0) * 0.02).clamp(0.0, 0.1)
    }

    fn here(&self) -> impl Iterator<Item = (usize, &Peer)> {
        let peers = self.peers.iter().enumerate();
        peers.filter_map(|(i, peer)| Some((i, peer.as_ref().filter(|peer| peer.is_here())?)))
    }

    /// Sends our inputs to everyone, and whatever they haven't confirmed yet.
    fn send(&mut self, played: bool) {
        let final_frame = self.timeline.final_frame();
        let hashes: Vec<(u32, u64)> = self.settings.compare_every.map_or(Vec::new(), |every| {
            let latest = final_frame - final_frame % every;
            let frames = (0..3).filter_map(|i| latest.checked_sub(i * every));
            frames.filter_map(|frame| Some((frame, self.timeline.final_hash(frame)?))).collect()
        });
        let missing = self.missing();
        let most = fitting(self.ours.players());
        for (machine, peer) in self.peers.iter_mut().enumerate() {
            let Some(peer) = peer.as_mut().filter(|peer| peer.is_here()) else { continue };
            if !played && self.now.saturating_sub(peer.last_sent) < REPEAT {
                continue;
            }
            peer.last_sent = self.now;
            let play = Play {
                first: peer.wants,
                frames: self.ours.since(peer.wants, most),
                wants: peer.inputs.next(),
                now_at: self.rollback.frame(),
                sent: milliseconds(self.now),
                echo: peer.echo(self.now),
                hashes: hashes.clone(),
                missing: missing.clone(),
            };
            self.outgoing.push((machine, MatchMessage::Play(play)));
        }
    }

    // When someone drops out, everyone else has to go on without them from the
    // same frame. But their last packets may have reached one of us and not
    // another. So everybody stops listening to them, tells the others how many
    // frames of their inputs they have, and passes on what someone lacks. Once
    // all lists are equal, nobody can have more than that, and they're gone.
    // Because the longest list counts, nothing that was final ever changes.

    /// Who dropped out so far, and how many frames of their inputs we have.
    fn missing(&self) -> Vec<(usize, u32)> {
        let peers = self.peers.iter().enumerate();
        let missing = |(machine, peer): (usize, &Option<Peer>)| {
            let peer = peer.as_ref().filter(|peer| !peer.is_here())?;
            Some((machine, peer.inputs.next()))
        };
        peers.filter_map(missing).collect()
    }

    fn notice_silence(&mut self) {
        let limit = self.settings.silence_limit;
        let silent = |(_, peer): &(usize, &Peer)| self.now.saturating_sub(peer.last_heard) > limit;
        let machines: Vec<usize> = self.here().filter(silent).map(|(i, _)| i).collect();
        for machine in machines {
            self.mark_leaving(machine);
        }
    }

    fn mark_leaving(&mut self, machine: usize) {
        if let Some(Some(peer)) = self.peers.get_mut(machine)
            && peer.is_here()
        {
            peer.presence = Presence::Leaving;
        }
    }

    /// Someone says that a machine is missing, and how much of it they have.
    fn hear_missing(&mut self, from: usize, machine: usize, have: u32) {
        if machine == self.me {
            self.end = Some(EndReason::Dropped);
            return;
        }
        self.mark_leaving(machine);
        if let Some(Some(lost)) = self.peers.get(machine) {
            let frames = lost.inputs.since(have, fitting(lost.seats.len()));
            if !frames.is_empty() {
                self.outgoing.push((from, MatchMessage::Relay { machine, first: have, frames }));
            }
        }
    }

    fn settle_departures(&mut self) -> Result<(), GgrsError> {
        let missing = self.missing();
        if !self.here().all(|(_, peer)| peer.missing == missing) {
            return Ok(());
        }
        for (machine, peer) in self.peers.iter_mut().enumerate() {
            let Some(peer) = peer.as_mut().filter(|peer| peer.presence == Presence::Leaving) else {
                continue;
            };
            self.rollback.give(machine, &peer.inputs);
            if self.rollback.drop_machine(machine)? {
                peer.presence = Presence::Gone;
                self.departures.push(Departure {
                    name: peer.name.clone(),
                    players: peer.seats.clone(),
                    said_bye: peer.said_bye,
                    frame: peer.inputs.next(),
                });
            }
        }
        Ok(())
    }

    fn compare_hashes(&mut self) {
        let timeline = &self.timeline;
        let differs = |(machine, peer): (usize, &mut Option<Peer>)| {
            let peer = peer.as_mut().filter(|peer| peer.is_here())?;
            let (differs, theirs, ours) = peer.compare(|frame| timeline.final_hash(frame))?;
            let agreed = peer.agreed;
            Some(Drift { machines: [self.me, machine], hashes: [ours, theirs], agreed, differs })
        };
        // The earliest one says the most.
        let drifts = self.peers.iter_mut().enumerate().filter_map(differs);
        if let Some(drift) = drifts.min_by_key(|drift| drift.differs) {
            self.say_to_all(MatchMessage::Drift(drift));
            self.stop_for(drift);
        }
    }

    fn stop_for(&mut self, drift: Drift) {
        let copy = |frame| self.timeline.copy(frame).map(|copy| copy.to_bytes());
        let seats = self.seats.iter().map(|seats| (seats.start, seats.len()));
        self.end = Some(EndReason::Drifted(Box::new(DriftReport {
            build: self.build.clone(),
            data: self.data,
            config: self.timeline.sim().config().clone(),
            seats: seats.collect(),
            written_by: self.me,
            machines: drift.machines,
            hashes: drift.hashes,
            agreed: drift.agreed,
            differs: drift.differs,
            agreed_state: copy(drift.agreed),
            differs_state: copy(drift.differs),
            inputs: self.timeline.inputs_since(drift.agreed),
        })));
    }

    /// Leaves the match. The others notice at once and play on.
    pub fn leave(&mut self) {
        if self.end.is_none() {
            self.say_to_all(MatchMessage::Bye);
            self.end = Some(EndReason::YouLeft);
        }
    }

    fn say_to_all(&mut self, message: MatchMessage) {
        let here: Vec<usize> = self.here().map(|(i, _)| i).collect();
        for _ in 0..COPIES {
            self.outgoing.extend(here.iter().map(|i| (*i, message.clone())));
        }
    }

    /// Someone still plays, so our last words to them got lost.
    fn explain_end(&mut self, to: usize) {
        match &self.end {
            Some(EndReason::YouLeft) => self.outgoing.push((to, MatchMessage::Bye)),
            Some(EndReason::Drifted(report)) => {
                let DriftReport { machines, hashes, agreed, differs, .. } = **report;
                let drift = Drift { machines, hashes, agreed, differs };
                self.outgoing.push((to, MatchMessage::Drift(drift)));
            }
            _ => {}
        }
    }

    /// Messages to send, and to which machine.
    pub fn take_outgoing(&mut self) -> Vec<(usize, MatchMessage)> {
        std::mem::take(&mut self.outgoing)
    }

    /// Changes how many frames the inputs of the players here are held back.
    /// More delay hides a slower connection. Works in the middle of a match.
    pub fn set_input_delay(&mut self, frames: u32) {
        let frames = frames.min(MOST_DELAY);
        match self.rollback.set_delay(frames) {
            Ok(()) => self.delay = frames,
            Err(error) => self.end = Some(bug(error)),
        }
    }

    pub fn input_delay(&self) -> u32 {
        self.delay
    }

    /// Why the match is over for this machine, once it is.
    pub fn end(&self) -> Option<&EndReason> {
        self.end.as_ref()
    }

    /// The game as it looks right now. The latest frames may still change a little.
    pub fn sim(&self) -> &Sim {
        self.timeline.sim()
    }

    /// The last two frames, and how far time has moved from the first to the
    /// second one, from 0 to 1. Draw something in between.
    pub fn views(&self) -> (&View, &View, f32) {
        let [before, now] = self.timeline.views();
        (before, now, (self.waiting / FRAME).clamp(0.0, 1.0) as f32)
    }

    /// The seats of the players on this machine.
    pub fn my_players(&self) -> Range<usize> {
        self.seats[self.me].clone()
    }

    pub fn connections(&self) -> Vec<Connection> {
        let connection = |peer: &Peer| Connection {
            name: peer.name.clone(),
            players: peer.seats.clone(),
            ping: peer.ping.map(Duration::from_secs_f64),
            frames_behind: peer.lead.round() as i32,
            silent_for: self.now.saturating_sub(peer.last_heard),
            gone: !peer.is_here(),
        };
        self.peers.iter().flatten().map(connection).collect()
    }

    /// Nothing up to this frame can change anymore.
    pub fn final_frame(&self) -> u32 {
        self.timeline.final_frame()
    }

    /// The hash of a frame from the last few seconds, once it's final.
    pub fn final_hash(&self, frame: u32) -> Option<u64> {
        self.timeline.final_hash(frame)
    }

    /// A copy of a final frame from the last four seconds: the latest one up to this
    /// frame, or else the oldest one there is. Together with [`Session::final_inputs`]
    /// one can play from there again.
    pub fn final_copy(&self, frame: u32) -> Option<&Snapshot> {
        self.timeline.final_copy(frame)
    }

    /// The inputs that every final frame after this one was played with. Goes back
    /// as far as [`Session::final_copy`].
    pub fn final_inputs(&self, after: u32) -> Vec<Vec<Input>> {
        self.timeline.inputs_since(after)
    }

    /// Gives a replay all frames that have become final since the last call. Call
    /// it after every `update`, because older ones are only kept for a few
    /// seconds. Guesses never get in, so everyone's replays are the same.
    pub fn record(&self, recorder: &mut Recorder) {
        while !recorder.is_finished()
            && let Some((inputs, hash)) = self.timeline.final_step(recorder.frame() + 1)
        {
            recorder.add(inputs, hash);
        }
    }

    /// The most frames that were ever played again at once.
    pub fn longest_rollback(&self) -> u32 {
        self.timeline.longest_rollback()
    }
}

/// How many frames fit into a packet, next to everything else in there. An
/// input takes up to 11 bytes.
fn fitting(players: usize) -> usize {
    900 / (1 + 11 * players)
}

/// Which players sit at which machine.
pub(crate) fn seats(plan: &MatchPlan) -> Vec<Range<usize>> {
    let mut next = 0;
    let mut seats = |machine: &crate::packet::PlannedMachine| {
        let first = next;
        next += machine.players;
        first..next
    };
    plan.machines.iter().map(&mut seats).collect()
}

fn bug(error: GgrsError) -> EndReason {
    EndReason::Bug(error.to_string())
}
