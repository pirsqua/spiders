//! Coming back into a running match.
//!
//! Somebody can only get in between two rounds, because that's when almost nothing has to
//! be handed over (`sim/src/standing.rs`). From then on GGRS starts afresh, and the match
//! is in its next *leg*. Everybody has to do that in the same frame and with the same
//! people, even if somebody else drops out in that very moment.
//!
//! So nobody decides it. Each machine that can hear the returning one well says so in its
//! own inputs, in four bits that the game itself ignores. All of us have the same inputs
//! for every final frame, whoever drops out and whenever. So all of us count the same
//! votes: whoever has one from every machine that's still here is in.
//!
//! By the time a frame is final, we may have played a few more on a guess. Then it's like
//! any other wrong guess: go back, and play them again, now with one more spider.

use super::{EndReason, Session};
use crate::inputs::InputLog;
use crate::packet::{Begin, MatchMessage};
use crate::peer::{Peer, Presence};
use crate::rollback::Rollback;
use ggrs::GgrsError;
use sim::{Buttons, Phase};
use std::cmp::Reverse;
use std::ops::Range;
use std::time::Duration;

/// Votes count when they're from the last half second before the round.
const VOTES_COUNT: u32 = 30;
/// With several who want back in, each one gets this many frames in turn.
const FRAMES_PER_VOTE: u32 = 4;
/// How often we tell somebody that we've lost them.
const TELL_THE_LOST: Duration = Duration::from_millis(200);
/// Somebody we've let in has this long until their first inputs.
const TIME_TO_BEGIN: Duration = Duration::from_secs(5);

/// Somebody is in the match again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub name: String,
    pub players: Range<usize>,
    /// The frame before their first one, the same for everyone.
    pub frame: u32,
}

impl Session {
    /// Who wants back in and can be heard well. Only the caller knows, because they aren't
    /// part of the match.
    pub fn set_ready(&mut self, ready: Vec<usize>) {
        self.ready = ready;
    }

    /// How often somebody has come back.
    pub fn leg(&self) -> u32 {
        self.leg
    }

    /// For whoever has just been let in, and who they are, as long as nothing has come from
    /// them. Without it they can't begin.
    pub fn newcomers(&self) -> Option<(&Begin, Vec<usize>)> {
        let begin = self.begin.as_ref().filter(|_| self.end.is_none())?;
        let is_new = |(_, peer): &(usize, &Peer)| !peer.has_spoken && peer.since_leg == self.leg;
        let new: Vec<usize> = self.here().filter(is_new).map(|(machine, _)| machine).collect();
        (!new.is_empty()).then_some((begin, new))
    }

    /// Somebody we've let in is still there, but hasn't begun yet.
    pub fn hear_newcomer(&mut self, machine: usize, now: Duration) {
        if let Some(Some(peer)) = self.peers.get_mut(machine)
            && !peer.has_spoken
            && now.saturating_sub(peer.since) < TIME_TO_BEGIN
        {
            peer.last_heard = now;
        }
    }

    /// They're gone, and nothing has come from them since they were in the match last.
    pub fn never_began(&self, machine: usize) -> bool {
        let peer = self.peers.get(machine).and_then(Option::as_ref);
        peer.is_some_and(|peer| peer.presence == Presence::Gone && !peer.has_spoken)
    }

    /// They've closed the game and want back in, so they can't be in the match anymore.
    pub fn has_restarted(&mut self, machine: usize) {
        self.mark_leaving(machine);
    }

    /// Somebody who's gone doesn't want back in.
    pub fn stays_away(&mut self, machine: usize) {
        if let Some(Some(peer)) = self.peers.get_mut(machine)
            && !peer.is_here()
        {
            peer.for_good = true;
            self.end_if_nobody_can_come_back();
        }
    }

    pub fn is_here(&self, machine: usize) -> bool {
        machine == self.me
            || self.peers.get(machine).and_then(Option::as_ref).is_some_and(Peer::is_here)
    }

    /// One entry per machine.
    pub fn who_is_here(&self) -> Vec<bool> {
        (0..self.peers.len()).map(|machine| self.is_here(machine)).collect()
    }

    /// How long we'll still wait, if everybody else is gone and the next round can't begin.
    pub fn waits_for_others(&self) -> Option<Duration> {
        let waits = self.end.is_none() && self.is_alone_before_a_round();
        waits.then(|| self.settings.wait_limit.saturating_sub(self.alone_for))
    }

    pub(super) fn since_leg_of(&self, machine: usize) -> Option<u32> {
        if machine == self.me {
            return Some(self.since_leg);
        }
        Some(self.peers.get(machine)?.as_ref()?.since_leg)
    }

    // Who comes back.

    /// What we say in this frame about those who want back in: the number of one of them,
    /// counted from 1. More than 15 machines don't fit, and nobody plays with that many.
    pub(super) fn vote(&self, frame: u32) -> u16 {
        let is_gone = |machine: &&usize| !self.is_here(**machine) && **machine < 15;
        let wanted: Vec<&usize> = self.ready.iter().filter(is_gone).collect();
        let turn = (frame / FRAMES_PER_VOTE) as usize;
        match wanted.len() {
            0 => 0,
            count => (*wanted[turn % count] as u16 + 1) << Buttons::ONLINE.trailing_zeros(),
        }
    }

    /// Whether a machine was still in the match when this frame came. Everybody gives the
    /// same answer once the frame is final.
    fn was_here_in(&self, machine: usize, frame: u32) -> bool {
        machine == self.me
            || self.peers[machine]
                .as_ref()
                .is_some_and(|peer| peer.presence != Presence::Gone || peer.inputs.next() >= frame)
    }

    fn inputs_of(&self, machine: usize) -> &InputLog {
        self.peers[machine].as_ref().map_or(&self.ours, |peer| &peer.inputs)
    }

    /// Whoever has a vote from everyone who's here.
    fn who_comes_back(&self, frame: u32) -> Vec<usize> {
        let machines = 0..self.peers.len();
        let (here, gone): (Vec<usize>, Vec<usize>) =
            machines.partition(|machine| self.was_here_in(*machine, frame));
        let has_vote = |from: usize, machine: usize| {
            let vote = (machine as u16 + 1) << Buttons::ONLINE.trailing_zeros();
            let log = self.inputs_of(from);
            (frame.saturating_sub(VOTES_COUNT)..frame).any(|frame| {
                let first = log.get(frame).and_then(|inputs| inputs.first());
                first.is_some_and(|input| input.buttons & Buttons::ONLINE == vote)
            })
        };
        let is_wanted = |machine: &usize| here.iter().all(|from| has_vote(*from, *machine));
        gone.into_iter().filter(|machine| *machine < 15).filter(is_wanted).collect()
    }

    /// What's final. That never goes past a frame before a round until it's settled who
    /// plays in it, because the frames after it may still get more spiders.
    pub(super) fn finish(&mut self) -> Result<(), GgrsError> {
        let complete = self.rollback.complete_until();
        while let Some(frame) = self.timeline.next_break(self.settled_break)
            && frame <= complete
        {
            self.timeline.finish(frame);
            self.settled_break = frame;
            let back = self.who_comes_back(frame);
            if !back.is_empty() {
                return self.take_back(frame, &back);
            }
        }
        self.timeline.finish(complete);
        Ok(())
    }

    /// The next leg begins in this frame, and these machines are in it again.
    fn take_back(&mut self, frame: u32, back: &[usize]) -> Result<(), GgrsError> {
        let (until, machines) = (self.rollback.frame(), 0..self.peers.len());
        let is_back: Vec<bool> = machines.clone().map(|machine| back.contains(&machine)).collect();
        let is_here = |machine: usize| is_back[machine] || self.was_here_in(machine, frame);
        let here: Vec<bool> = machines.map(is_here).collect();
        let Some(standing) = self.timeline.go_back_to_break(frame) else { return Ok(()) };
        self.leg += 1;
        for (machine, peer) in self.peers.iter_mut().enumerate() {
            let Some(peer) = peer else { continue };
            // What they said about somebody who was missing isn't true anymore.
            peer.missing.retain(|(missing, _)| !back.contains(missing));
            if is_back[machine] {
                let (name, seats) = (peer.name.clone(), peer.seats.clone());
                self.arrivals.push(Arrival { name: name.clone(), players: seats.clone(), frame });
                *peer = Peer::new(name, seats, self.now, frame, self.leg);
            } else if here[machine] && peer.presence == Presence::Gone {
                // They dropped out after this frame, so they have to do it once more.
                peer.presence = Presence::Leaving;
            }
        }
        let window = self.settings.prediction_window;
        self.rollback = Rollback::new(&self.seats, &here, self.me, frame, window)?;
        self.begin = Some(Begin { leg: self.leg, standing, here, back: is_back });
        self.settled_break = frame;
        self.alone_for = Duration::ZERO;
        // Back to where we were, or as far as that goes without their inputs.
        while self.rollback.frame() < until {
            let before = self.rollback.frame();
            self.advance()?;
            if self.rollback.frame() == before {
                break;
            }
        }
        Ok(())
    }

    // The last one in the match.

    fn players_here(&self) -> usize {
        let others = self.peers.iter().flatten().filter(|peer| peer.presence != Presence::Gone);
        self.ours.players() + others.map(|peer| peer.seats.len()).sum::<usize>()
    }

    /// There's nobody to play the next round against.
    pub(super) fn is_alone_before_a_round(&self) -> bool {
        self.players_here() < 2
            && self.timeline.sim().is_before_a_round()
            && !self.rollback.is_dropping()
    }

    /// Stops the match until somebody is back, for a while. Nobody else is here, so there's
    /// no need for a vote.
    pub(super) fn has_to_wait_alone(&mut self, elapsed: Duration) -> Result<bool, GgrsError> {
        if !self.is_alone_before_a_round() {
            return Ok(false);
        }
        let back: Vec<usize> =
            self.ready.iter().copied().filter(|machine| !self.is_here(*machine)).collect();
        if !back.is_empty() {
            self.take_back(self.timeline.sim().frame(), &back)?;
            return Ok(false);
        }
        self.alone_for += elapsed;
        if self.alone_for > self.settings.wait_limit {
            self.end = Some(EndReason::Alone);
        }
        self.waiting = 0.0;
        Ok(true)
    }

    /// The last one doesn't wait for people who have said that they won't be back. After
    /// the match everyone goes, and that's no reason to end it in a hurry.
    pub(super) fn end_if_nobody_can_come_back(&mut self) {
        let is_over = matches!(self.timeline.sim().phase(), Phase::MatchOver { .. });
        let mut others = self.peers.iter().flatten();
        if self.end.is_none()
            && !is_over
            && self.players_here() < 2
            && others.all(|peer| peer.presence == Presence::Gone && peer.for_good)
        {
            self.end = Some(EndReason::Alone);
        }
    }

    // Two groups that have lost each other. Each one thinks that the others are gone.

    /// Something came from a machine that isn't in the match, as far as we know.
    pub(super) fn hear_from_outside(&mut self, from: usize, leg: u32, message: &MatchMessage) {
        match message {
            MatchMessage::Dropped { here, .. } if self.gives_way_to(here) => {
                self.end = Some(EndReason::Dropped);
            }
            MatchMessage::Dropped { .. } => {}
            MatchMessage::Bye { for_good: true } => self.stays_away(from),
            MatchMessage::Bye { .. } => {}
            // The others have let them in already, and we'll do it in a moment.
            _ if leg > self.leg => {}
            _ => {
                let dropped = MatchMessage::Dropped { from: self.me, here: self.who_is_here() };
                self.outgoing.push((from, dropped));
            }
        }
    }

    /// The group with more players keeps the match. Between two equal ones it's the one with
    /// the first machine, so usually the player who opened it. Everyone in the other group
    /// comes back one by one.
    fn gives_way_to(&self, theirs: &[bool]) -> bool {
        let ours = self.who_is_here();
        let knows_us = theirs.get(self.me).is_none_or(|here| *here);
        let is_over = matches!(self.timeline.sim().phase(), Phase::MatchOver { .. });
        if theirs.len() != ours.len() || knows_us || is_over {
            return false;
        }
        let strength = |here: &[bool]| {
            let machines = || (0..here.len()).filter(|machine| here[*machine]);
            let players: usize = machines().map(|machine| self.seats[machine].len()).sum();
            (players, Reverse(machines().next()))
        };
        strength(theirs) > strength(&ours)
    }

    /// Whoever we've lost may play on by themselves. They should know that we do as well.
    pub(super) fn tell_the_lost(&mut self) {
        let here = self.who_is_here();
        for (machine, peer) in self.peers.iter_mut().enumerate() {
            if let Some(peer) = peer
                && peer.presence == Presence::Gone
                && !peer.for_good
                && self.now.saturating_sub(peer.last_sent) >= TELL_THE_LOST
            {
                peer.last_sent = self.now;
                let dropped = MatchMessage::Dropped { from: self.me, here: here.clone() };
                self.outgoing.push((machine, dropped));
            }
        }
    }
}
