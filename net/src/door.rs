//! Everybody in a running match has a door, where somebody knocks who was in it and wants
//! back in. This finds out whether they have the same game, and whether we and they can
//! hear each other. What happens then is up to `session/comeback.rs`.

use crate::packet::{BackMessage, MatchPlan, Refusal};
use crate::session::Session;
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

/// They knock ten times a second. After this long without one, they're gone again.
const FRESH: Duration = Duration::from_secs(1);

struct Visitor {
    /// A random number for this try. It tells late packets from an earlier one apart.
    visit: u64,
    address: SocketAddr,
    last_heard: Duration,
    /// Our answers reach them, and they have the same rules.
    is_ready: bool,
}

/// What somebody at the door says about themselves.
pub struct Knock {
    pub build: String,
    pub data: u64,
    pub rules: Option<u64>,
    pub heard: Vec<bool>,
}

pub struct Door {
    plan: MatchPlan,
    build: String,
    data: u64,
    rules: u64,
    visitors: BTreeMap<usize, Visitor>,
    /// The ones who were let in. A late knock from them means nothing.
    let_in: Vec<u64>,
}

impl Door {
    pub fn new(plan: MatchPlan, build: String, data: u64, rules: u64) -> Self {
        Door { plan, build, data, rules, visitors: BTreeMap::new(), let_in: Vec::new() }
    }

    fn name(&self) -> String {
        self.plan.machines.get(self.plan.you).map_or_else(String::new, |it| it.name.clone())
    }

    /// Somebody knocks. Returns what to answer, if they can come in at all.
    pub fn hear(
        &mut self,
        (from, visit, address): (usize, u64, SocketAddr),
        knock: Knock,
        session: &mut Session,
        addresses: &[Option<SocketAddr>],
        now: Duration,
    ) -> Option<BackMessage> {
        if from == self.plan.you || from >= self.plan.machines.len() {
            return None;
        }
        self.forget_if_it_failed((from, visit), session);
        if self.let_in.contains(&visit) {
            session.hear_newcomer(from, now);
            return None;
        }
        let (name, build) = (self.name(), self.build.clone());
        let refusal = if knock.build != self.build {
            Some(Refusal::Build { name, build })
        } else if knock.data != self.data {
            Some(Refusal::Data { name })
        } else if knock.rules.is_some_and(|rules| rules != self.rules) {
            Some(Refusal::Rules { name })
        } else {
            None
        };
        if let Some(why) = refusal {
            self.visitors.remove(&from);
            return Some(BackMessage::Refused(why));
        }
        // We thought that they're still playing.
        session.has_restarted(from);
        let hears_us = knock.heard.get(self.plan.you).is_some_and(|heard| *heard);
        let is_ready = hears_us && knock.rules.is_some();
        self.visitors.insert(from, Visitor { visit, address, last_heard: now, is_ready });
        Some(self.answer(from, session, addresses))
    }

    fn answer(
        &self,
        to: usize,
        session: &Session,
        addresses: &[Option<SocketAddr>],
    ) -> BackMessage {
        let mut plan = self.plan.clone();
        plan.you = to;
        for (machine, planned) in plan.machines.iter_mut().enumerate() {
            let visitor = self.visitors.get(&machine).map(|visitor| visitor.address);
            planned.address = visitor.or(addresses.get(machine).copied().flatten());
        }
        BackMessage::Answer { plan, here: session.who_is_here() }
    }

    /// Somebody else in the match hears them, and we don't. So we speak first, which opens
    /// the way for them through a router on our side.
    pub fn hear_of(
        &mut self,
        (machine, visit): (usize, u64),
        session: &Session,
        addresses: &[Option<SocketAddr>],
        now: Duration,
    ) -> Option<BackMessage> {
        self.forget_if_it_failed((machine, visit), session);
        let is_known = self.is_fresh(machine, now) || self.let_in.contains(&visit);
        let is_possible = machine < self.plan.machines.len() && machine != self.plan.you;
        (is_possible && !is_known).then(|| self.answer(machine, session, addresses))
    }

    /// Somebody we've let in never began, because one of us dropped out in that moment or
    /// too many packets got lost. They still knock with the same number, and now it counts
    /// again.
    fn forget_if_it_failed(&mut self, (machine, visit): (usize, u64), session: &Session) {
        if session.never_began(machine) {
            self.let_in.retain(|it| *it != visit);
        }
    }

    fn is_fresh(&self, machine: usize, now: Duration) -> bool {
        let visitor = self.visitors.get(&machine);
        visitor.is_some_and(|visitor| now.saturating_sub(visitor.last_heard) <= FRESH)
    }

    /// Who could begin with the next round.
    pub fn ready(&self, now: Duration) -> Vec<usize> {
        let ready = self
            .visitors
            .iter()
            .filter(|(machine, visitor)| visitor.is_ready && self.is_fresh(**machine, now));
        ready.map(|(machine, _)| *machine).collect()
    }

    /// Everyone at the door right now, with the number of their visit and where they are.
    pub fn visitors(&self, now: Duration) -> Vec<(usize, u64, SocketAddr)> {
        let fresh = self.visitors.iter().filter(|(machine, _)| self.is_fresh(**machine, now));
        fresh.map(|(machine, visitor)| (*machine, visitor.visit, visitor.address)).collect()
    }

    /// They're in the match now. Returns the number of their visit and where they are.
    /// Nothing if only the others have heard them so far.
    pub fn let_in(&mut self, machine: usize) -> Option<(u64, SocketAddr)> {
        let visitor = self.visitors.remove(&machine)?;
        self.let_in.push(visitor.visit);
        Some((visitor.visit, visitor.address))
    }

    pub fn goes_away(&mut self, machine: usize, visit: u64) -> bool {
        let is_this = self.visitors.get(&machine).is_some_and(|visitor| visitor.visit == visit);
        if is_this {
            self.visitors.remove(&machine);
        }
        is_this
    }
}
