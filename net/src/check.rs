//! The last step before a match: everyone tells everyone directly what they'd
//! play with. That shows whether all of them can reach each other, and whether
//! they'd all play the same game.

use crate::lobby::Outgoing;
use crate::packet::{Check, Difference, MatchPlan, Packet, Problem};
use sim::{GameData, Input, SetupError, Sim};
use std::net::SocketAddr;
use std::time::Duration;

const REPEAT: Duration = Duration::from_millis(100);

/// Long enough to land, crawl and swing. It takes a few milliseconds.
const TRIAL_FRAMES: u32 = 240;

pub struct Checking {
    pub plan: MatchPlan,
    /// Where each machine is. Nothing for ourselves.
    pub addresses: Vec<Option<SocketAddr>>,
    mine: Check,
    /// Who has heard whom, as each machine reports it.
    heard: Vec<Option<Vec<bool>>>,
    /// Only on the opener's machine: the start signal for everyone else, until
    /// they show that they got it.
    starts: Outgoing,
    since: Duration,
    limit: Duration,
    last_sent: Option<Duration>,
}

impl Checking {
    /// `opener` is where the player who opened the match is, or nothing if
    /// that's us. Then `starts` tells the others.
    pub fn new(
        plan: MatchPlan,
        opener: Option<SocketAddr>,
        starts: Outgoing,
        build: &str,
        data: &GameData,
        now: Duration,
        limit: Duration,
    ) -> Result<Self, SetupError> {
        let heard = (0..plan.machines.len()).map(|i| i == plan.you).collect();
        let mine = Check {
            build: build.into(),
            data: data.hash(),
            setup: hash_of(&plan),
            rules: trial_match(&plan, data)?,
            heard,
        };
        let mut addresses: Vec<_> = plan.machines.iter().map(|it| it.address).collect();
        if let (Some(first), Some(_)) = (addresses.first_mut(), opener) {
            *first = opener;
        }
        if let Some(own) = addresses.get_mut(plan.you) {
            *own = None;
        }
        let heard = vec![None; plan.machines.len()];
        Ok(Checking { plan, addresses, mine, heard, starts, since: now, limit, last_sent: None })
    }

    /// Takes in what another machine would play with. An error ends it for everyone.
    pub fn hear(&mut self, from: SocketAddr, sender: usize, check: Check) -> Result<(), Problem> {
        let machines = self.plan.machines.len();
        if sender >= machines || sender == self.plan.you || check.heard.len() != machines {
            return Ok(());
        }
        // The packet has the secret number of this match, so it's really them,
        // even if the opener sees them at another address than we do.
        if !self.mine.heard[sender] {
            self.addresses[sender] = Some(from);
        } else if self.addresses[sender] != Some(from) {
            return Ok(());
        }
        let mine = &self.mine;
        let what = if check.build != mine.build {
            Difference::Build
        } else if check.data != mine.data {
            Difference::Data
        } else if check.setup != mine.setup {
            Difference::Setup
        } else if check.rules != mine.rules {
            Difference::Rules
        } else {
            self.mine.heard[sender] = true;
            self.heard[sender] = Some(check.heard);
            return Ok(());
        };
        Err(Problem::Different { machines: [sender, self.plan.you], what })
    }

    /// Someone already plays, so they've heard from everyone. That's also how
    /// we notice when the last check from them got lost.
    pub fn hear_playing(&mut self, sender: usize) {
        self.mine.heard[sender] = true;
        self.heard[sender] = Some(vec![true; self.plan.machines.len()]);
    }

    /// Whether everyone has heard from everyone.
    pub fn is_done(&self) -> bool {
        let complete = |heard: &[bool]| heard.iter().all(|heard| *heard);
        let everyone_else = self.heard.iter().enumerate().filter(|(i, _)| *i != self.plan.you);
        complete(&self.mine.heard)
            && everyone_else.map(|(_, heard)| heard).all(|it| it.as_deref().is_some_and(complete))
    }

    pub fn update(&mut self, now: Duration, out: &mut Outgoing) -> Result<(), Problem> {
        if now.saturating_sub(self.since) > self.limit {
            return Err(Problem::CantReach { pairs: self.unconnected() });
        }
        if self.last_sent.is_none_or(|sent| now.saturating_sub(sent) >= REPEAT) {
            self.last_sent = Some(now);
            let unheard = |to: &SocketAddr| {
                let i = self.addresses.iter().position(|address| *address == Some(*to));
                i.is_some_and(|i| !self.mine.heard[i])
            };
            out.extend(self.starts.iter().filter(|(to, _)| unheard(to)).cloned());
            let check = self.packet();
            out.extend(self.addresses.iter().flatten().map(|to| (*to, check.clone())));
        }
        Ok(())
    }

    fn packet(&self) -> Packet {
        Packet::Check {
            match_id: self.plan.match_id,
            from: self.plan.you,
            check: self.mine.clone(),
        }
    }

    /// Every pair of machines where one hasn't heard the other. What a silent
    /// machine heard is unknown, so only our own connection to it is listed.
    fn unconnected(&self) -> Vec<[usize; 2]> {
        let mut pairs = Vec::new();
        let reports = self.heard.iter().enumerate();
        let reports = reports.filter_map(|(i, heard)| Some((i, heard.as_ref()?)));
        for (listener, heard) in reports.chain([(self.plan.you, &self.mine.heard)]) {
            for (speaker, _) in heard.iter().enumerate().filter(|(_, heard)| !**heard) {
                pairs.push([listener.min(speaker), listener.max(speaker)]);
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        pairs
    }
}

/// One number for everything in the plan except who the reader is.
fn hash_of(plan: &MatchPlan) -> u64 {
    let players: Vec<usize> = plan.machines.iter().map(|machine| machine.players).collect();
    let bytes = postcard::to_allocvec(&(plan.match_id, &plan.config, players));
    // FNV-1a: short, and the same everywhere.
    bytes.unwrap_or_default().iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Plays a few seconds with made-up inputs and returns the result. Two builds
/// can have the same version number and still differ in the rules. This notices.
fn trial_match(plan: &MatchPlan, data: &GameData) -> Result<u64, SetupError> {
    let mut sim = Sim::new(&plan.config, data)?;
    let mut number = plan.config.seed | 1;
    let mut inputs = vec![Input::default(); plan.config.players.len()];
    for frame in 0..TRIAL_FRAMES {
        for input in &mut inputs {
            if frame.is_multiple_of(12) {
                number = number.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
                *input = Input::from_bytes(number.rotate_left(29).to_le_bytes());
                input.buttons &= sim::Buttons::JUMP | sim::Buttons::WEB;
            }
        }
        sim.step(&inputs);
    }
    Ok(sim.hash())
}
