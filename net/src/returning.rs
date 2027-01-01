//! We've dropped out of a match and want back in. Everybody who's still in it has to hear
//! us and has to be heard by us. Then they let us in when the next round begins.

use crate::door::Knock;
use crate::lobby::Outgoing;
use crate::packet::{BackMessage, Begin, MatchPlan, Packet, readable};
use crate::reason::EndReason;
use crate::session::Session;
use serde::{Deserialize, Serialize};
use sim::{GameData, trial_match};
use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;
use std::time::Duration;

const REPEAT: Duration = Duration::from_millis(100);
/// Somebody who hasn't answered for this long can't hear us.
const FRESH: Duration = Duration::from_secs(1);
/// No match has more machines than this. A ticket can claim anything.
const MOST_MACHINES: usize = 64;

/// What it takes to get back into a match, even if the game was closed in between. As
/// text, it fits into one line of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    /// The secret number of the match.
    pub match_id: u64,
    /// Which machine we were.
    pub you: usize,
    /// Where everybody was. Nothing for ourselves.
    pub addresses: Vec<Option<SocketAddr>>,
}

impl fmt::Display for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:016x} {}", self.match_id, self.you)?;
        for address in &self.addresses {
            match address {
                Some(address) => write!(f, " {address}")?,
                None => write!(f, " -")?,
            }
        }
        Ok(())
    }
}

impl FromStr for Ticket {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("\"{text}\" is no way back into a match");
        let mut words = text.split_whitespace();
        let match_id = words.next().and_then(|word| u64::from_str_radix(word, 16).ok());
        let you = words.next().and_then(|word| word.parse().ok());
        let address = |word: &str| match word {
            "-" => Ok(None),
            word => word.parse().map(Some).map_err(|_| wrong()),
        };
        let addresses = words.map(address).collect::<Result<Vec<_>, _>>()?;
        let (match_id, you) = match_id.zip(you).ok_or_else(wrong)?;
        let others = addresses.iter().flatten().count();
        if you >= addresses.len() || others == 0 || addresses.len() > MOST_MACHINES {
            return Err(wrong());
        }
        Ok(Ticket { match_id, you, addresses })
    }
}

/// What somebody in the match has told us.
#[derive(Clone, Default)]
struct Host {
    last_heard: Option<Duration>,
    begin: Option<Begin>,
}

pub struct Returning {
    ticket: Ticket,
    /// The number of this try.
    visit: u64,
    /// What's being played, and the result of a short trial match with it.
    plan: Option<(MatchPlan, u64)>,
    hosts: Vec<Host>,
    /// Who's in the match, as the latest answer has it.
    here: Vec<bool>,
    last_heard: Duration,
    /// Since when somebody says that the match is over. They may just have left it.
    over_since: Option<Duration>,
    last_sent: Option<Duration>,
    now: Duration,
    limit: Duration,
    /// The match as we knew it, if the game wasn't closed.
    pub(crate) old: Option<Box<Session>>,
}

/// What a message leads to.
pub(crate) enum Next {
    Wait,
    /// We're in, from this round on.
    Start(Box<(MatchPlan, Begin)>),
    End(EndReason),
}

impl Returning {
    pub(crate) fn new(ticket: Ticket, visit: u64, now: Duration, limit: Duration) -> Self {
        let machines = ticket.addresses.len();
        Returning {
            ticket,
            visit,
            plan: None,
            hosts: vec![Host::default(); machines],
            here: vec![false; machines],
            last_heard: now,
            over_since: None,
            last_sent: None,
            now,
            limit,
            old: None,
        }
    }

    pub fn ticket(&self) -> &Ticket {
        &self.ticket
    }

    /// The match that we want back into, once somebody has answered.
    pub fn plan(&self) -> Option<&MatchPlan> {
        self.plan.as_ref().map(|(plan, _)| plan)
    }

    /// Everyone in the match has answered, so we're in when the next round begins.
    pub fn is_in_line(&self) -> bool {
        let mut playing = (0..self.here.len()).filter(|machine| self.here[*machine]).peekable();
        playing.peek().is_some() && playing.all(|machine| self.hears(machine))
    }

    /// How long we'll still try if nobody answers.
    pub fn time_left(&self) -> Duration {
        self.limit.saturating_sub(self.now.saturating_sub(self.last_heard))
    }

    fn hears(&self, machine: usize) -> bool {
        let last_heard = self.hosts[machine].last_heard;
        last_heard.is_some_and(|last| self.now.saturating_sub(last) <= FRESH)
    }

    fn packet(&self, message: BackMessage) -> Packet {
        let Ticket { match_id, you, .. } = self.ticket;
        Packet::Back { match_id, from: you, visit: self.visit, message }
    }

    pub(crate) fn hear(
        &mut self,
        (from, visit, address): (usize, u64, SocketAddr),
        message: BackMessage,
        data: &GameData,
        now: Duration,
    ) -> Next {
        self.now = now;
        if from >= self.hosts.len() || from == self.ticket.you {
            return Next::Wait;
        }
        // Somebody else who wants back in. They'll need to find us as well.
        if let BackMessage::Knock { .. } = message {
            self.ticket.addresses[from] = Some(address);
            return Next::Wait;
        }
        if visit != self.visit {
            return Next::Wait;
        }
        self.ticket.addresses[from] = Some(address);
        self.last_heard = now;
        match message {
            BackMessage::Answer { plan, here } => {
                if here.len() != self.hosts.len() || !self.makes_sense(&plan) {
                    return Next::Wait;
                }
                self.hosts[from].last_heard = Some(now);
                self.here = here;
                self.learn_addresses(&plan, from);
                if self.plan.as_ref().is_none_or(|(known, _)| known.config != plan.config) {
                    match trial_match(&plan.config, data) {
                        Ok(rules) => self.plan = Some((with_readable_names(plan), rules)),
                        Err(error) => {
                            return Next::End(EndReason::BadSetup(error.to_string()));
                        }
                    }
                }
                Next::Wait
            }
            BackMessage::Begin(begin) => {
                self.hosts[from].last_heard = Some(now);
                self.hosts[from].begin = Some(begin);
                self.start()
            }
            BackMessage::Refused(why) => Next::End(EndReason::Refused(why)),
            BackMessage::Over => {
                self.over_since.get_or_insert(now);
                Next::Wait
            }
            BackMessage::Knock { .. } | BackMessage::GiveUp => Next::Wait,
        }
    }

    fn makes_sense(&self, plan: &MatchPlan) -> bool {
        let players = plan.machines.iter().map(|machine| machine.players);
        let seats = players.clone().try_fold(0usize, |sum, it| sum.checked_add(it));
        plan.machines.len() == self.hosts.len()
            && plan.match_id == self.ticket.match_id
            && plan.you == self.ticket.you
            && seats == Some(plan.config.players.len())
            && players.clone().all(|players| players > 0)
    }

    /// Somebody in the match is at this address, and hasn't heard us yet.
    pub(crate) fn learn_address(&mut self, machine: usize, address: SocketAddr) {
        if machine < self.hosts.len() && machine != self.ticket.you && !self.hears(machine) {
            self.ticket.addresses[machine] = Some(address);
        }
    }

    /// Where the others are, if they haven't told us themselves.
    fn learn_addresses(&mut self, plan: &MatchPlan, from: usize) {
        for (machine, planned) in plan.machines.iter().enumerate() {
            let is_known = machine == from || machine == self.ticket.you || self.hears(machine);
            if !is_known && planned.address.is_some() {
                self.ticket.addresses[machine] = planned.address;
            }
        }
    }

    /// Everybody who stayed has to begin with the same people and in the same frame. If one
    /// of them drops out in this very moment, the others find another answer without them,
    /// and we wait for that one.
    fn start(&self) -> Next {
        let Some((plan, _)) = &self.plan else { return Next::Wait };
        let begins = self.hosts.iter().filter_map(|host| host.begin.as_ref());
        for begin in begins {
            let Begin { here, back, .. } = begin;
            let fits = here.len() == self.hosts.len() && back.len() == self.hosts.len();
            if !fits || !here[self.ticket.you] || !back[self.ticket.you] {
                continue;
            }
            let stayed = (0..here.len()).filter(|machine| here[*machine] && !back[*machine]);
            let stayed: Vec<usize> = stayed.collect();
            let says_it = |machine: &usize| self.hosts[*machine].begin.as_ref() == Some(begin);
            if !stayed.is_empty() && stayed.iter().all(says_it) {
                return Next::Start(Box::new((plan.clone(), begin.clone())));
            }
        }
        Next::Wait
    }

    pub(crate) fn update(
        &mut self,
        build: &str,
        data: u64,
        now: Duration,
        out: &mut Outgoing,
    ) -> Next {
        self.now = now;
        if self.time_left().is_zero() {
            return Next::End(EndReason::NobodyThere);
        }
        if (0..self.hosts.len()).any(|machine| self.hears(machine)) {
            self.over_since = None;
        } else if self.over_since.is_some_and(|since| now.saturating_sub(since) > FRESH) {
            return Next::End(EndReason::MatchIsOver);
        }
        if self.last_sent.is_none_or(|sent| now.saturating_sub(sent) >= REPEAT) {
            self.last_sent = Some(now);
            let heard = (0..self.hosts.len()).map(|machine| self.hears(machine)).collect();
            let rules = self.plan.as_ref().map(|(_, rules)| *rules);
            let Knock { build, data, rules, heard } =
                Knock { build: build.into(), data, rules, heard };
            self.say_to_all(BackMessage::Knock { build, data, rules, heard }, out);
        }
        Next::Wait
    }

    pub(crate) fn say_to_all(&self, message: BackMessage, out: &mut Outgoing) {
        let packet = self.packet(message);
        out.extend(self.ticket.addresses.iter().flatten().map(|to| (*to, packet.clone())));
    }
}

fn with_readable_names(mut plan: MatchPlan) -> MatchPlan {
    for machine in &mut plan.machines {
        machine.name = readable(&machine.name);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_survives_as_text() {
        let text = "00000000000000ff 1 10.0.0.1:7777 - [::1]:80";
        let ticket: Ticket = text.parse().unwrap();
        assert_eq!((ticket.match_id, ticket.you, ticket.addresses.len()), (255, 1, 3));
        assert_eq!(ticket.to_string(), text);
        for wrong in
            ["", "ff", "ff 0", "ff 0 -", "ff 2 1.2.3.4:5 -", "xyz 0 - 1.2.3.4:5", "ff 0 - there"]
        {
            assert!(wrong.parse::<Ticket>().is_err(), "{wrong}");
        }
    }
}
