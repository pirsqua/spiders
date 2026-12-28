//! Getting together before a match. One player opens it and hands out the
//! seats, the others only type that player's address. Once the match starts,
//! nobody is special anymore.

use crate::packet::{
    LobbyEntry, LobbyMessage, MatchPlan, Packet, PlannedMachine, Refusal, readable,
};
use crate::reason::EndReason;
use sim::{MatchConfig, Mode, PlayerSetup};
use std::net::SocketAddr;
use std::time::Duration;

/// How often everything in the lobby is said again.
const REPEAT: Duration = Duration::from_millis(200);

/// Packets to send, and where to.
pub type Outgoing = Vec<(SocketAddr, Packet)>;

/// Who plays on this machine, and with what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Me {
    /// Shown to the others.
    pub name: String,
    /// The version of the game. Everyone needs the same.
    pub build: String,
    /// One entry per player on this machine.
    pub players: Vec<PlayerSetup>,
}

/// What the player who opens a match decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub seed: u64,
    pub mode: Mode,
    pub map: String,
    /// The most players that fit, including the ones on this machine.
    pub seats: usize,
}

struct Guest {
    address: SocketAddr,
    visit: u64,
    name: String,
    players: Vec<PlayerSetup>,
    last_heard: Duration,
}

/// The lobby on the machine of the player who opened the match.
pub struct OpenLobby {
    me: Me,
    data: u64,
    table: Table,
    guests: Vec<Guest>,
    limit: Duration,
    last_sent: Duration,
}

impl OpenLobby {
    pub fn new(me: Me, data: u64, table: Table, limit: Duration) -> Self {
        OpenLobby { me, data, table, guests: Vec::new(), limit, last_sent: Duration::ZERO }
    }

    pub fn hear(
        &mut self,
        from: SocketAddr,
        message: LobbyMessage,
        now: Duration,
        out: &mut Outgoing,
    ) {
        match message {
            LobbyMessage::Join { visit, name, build, data, players } => {
                match self.seat(from, visit, &name, build, data, players, now) {
                    Ok(()) => out.push((from, self.welcome(visit))),
                    Err(why) => {
                        let refused = LobbyMessage::Refused { visit, why };
                        out.push((from, Packet::Lobby(refused)));
                    }
                }
            }
            LobbyMessage::Leave { visit } => {
                self.guests.retain(|guest| guest.address != from || guest.visit != visit);
            }
            _ => {}
        }
    }

    #[expect(clippy::too_many_arguments, reason = "it's one message, taken apart")]
    fn seat(
        &mut self,
        address: SocketAddr,
        visit: u64,
        name: &str,
        build: String,
        data: u64,
        players: Vec<PlayerSetup>,
        now: Duration,
    ) -> Result<(), Refusal> {
        if let Some(guest) = self.guests.iter_mut().find(|guest| guest.address == address) {
            if guest.visit == visit {
                guest.last_heard = now;
                return Ok(());
            }
            // They closed the game and joined again.
            self.guests.retain(|guest| guest.address != address);
        }
        if build != self.me.build {
            let (name, build) = (self.me.name.clone(), self.me.build.clone());
            return Err(Refusal::Build { name, build });
        }
        if data != self.data {
            return Err(Refusal::Data { name: self.me.name.clone() });
        }
        let taken: usize = self.lobby().iter().map(|entry| entry.players).sum();
        if players.is_empty() || taken + players.len() > self.table.seats {
            return Err(Refusal::Full { seats: self.table.seats });
        }
        let name = readable(name);
        self.guests.push(Guest { address, visit, name, players, last_heard: now });
        Ok(())
    }

    pub fn update(&mut self, now: Duration, out: &mut Outgoing) {
        self.guests.retain(|guest| now.saturating_sub(guest.last_heard) <= self.limit);
        if now.saturating_sub(self.last_sent) >= REPEAT {
            self.last_sent = now;
            let welcomes = self.guests.iter().map(|it| (it.address, self.welcome(it.visit)));
            out.extend(welcomes);
        }
    }

    fn welcome(&self, visit: u64) -> Packet {
        Packet::Lobby(LobbyMessage::Welcome { visit, lobby: self.lobby() })
    }

    pub fn lobby(&self) -> Vec<LobbyEntry> {
        let me = LobbyEntry { name: self.me.name.clone(), players: self.me.players.len() };
        let guest = |it: &Guest| LobbyEntry { name: it.name.clone(), players: it.players.len() };
        std::iter::once(me).chain(self.guests.iter().map(guest)).collect()
    }

    /// Hands out the seats. The answer is the plan from our own point of view,
    /// and the packets that tell the others.
    pub fn start(&self, match_id: u64) -> (MatchPlan, Outgoing) {
        let me = PlannedMachine {
            name: self.me.name.clone(),
            players: self.me.players.len(),
            address: None,
        };
        let guest = |guest: &Guest| PlannedMachine {
            name: guest.name.clone(),
            players: guest.players.len(),
            address: Some(guest.address),
        };
        let players = self.guests.iter().flat_map(|guest| &guest.players);
        let plan = MatchPlan {
            match_id,
            config: MatchConfig {
                seed: self.table.seed,
                mode: self.table.mode,
                map: self.table.map.clone(),
                players: self.me.players.iter().chain(players).cloned().collect(),
            },
            machines: std::iter::once(me).chain(self.guests.iter().map(guest)).collect(),
            you: 0,
        };
        let start = |(i, guest): (usize, &Guest)| {
            let plan = MatchPlan { you: i + 1, ..plan.clone() };
            (guest.address, Packet::Lobby(LobbyMessage::Start { visit: guest.visit, plan }))
        };
        let packets = self.guests.iter().enumerate().map(start).collect();
        (plan, packets)
    }

    pub fn close(&self, out: &mut Outgoing) {
        for guest in &self.guests {
            let closed = LobbyMessage::Closed { visit: guest.visit };
            out.push((guest.address, Packet::Lobby(closed)));
        }
    }
}

/// The lobby on the machine of a player who joins.
pub struct JoinedLobby {
    me: Me,
    data: u64,
    pub opener: SocketAddr,
    visit: u64,
    /// Who's there, once the opener has answered.
    lobby: Option<Vec<LobbyEntry>>,
    limit: Duration,
    last_heard: Duration,
    last_sent: Option<Duration>,
}

/// What a message from the opener leads to.
pub enum Next {
    Wait,
    Start(MatchPlan),
    End(EndReason),
}

impl JoinedLobby {
    pub fn new(me: Me, data: u64, opener: SocketAddr, visit: u64, limit: Duration) -> Self {
        let (lobby, last_heard, last_sent) = (None, Duration::ZERO, None);
        JoinedLobby { me, data, opener, visit, lobby, limit, last_heard, last_sent }
    }

    pub fn hear(&mut self, from: SocketAddr, message: LobbyMessage, now: Duration) -> Next {
        if from != self.opener {
            return Next::Wait;
        }
        match message {
            LobbyMessage::Welcome { visit, lobby } if visit == self.visit => {
                self.last_heard = now;
                let safe = |it: LobbyEntry| LobbyEntry { name: readable(&it.name), ..it };
                self.lobby = Some(lobby.into_iter().map(safe).collect());
                Next::Wait
            }
            LobbyMessage::Start { visit, mut plan } if visit == self.visit => {
                if !self.makes_sense(&plan) {
                    return Next::End(EndReason::BadSetup("the seats don't add up".into()));
                }
                for machine in &mut plan.machines {
                    machine.name = readable(&machine.name);
                }
                Next::Start(plan)
            }
            LobbyMessage::Refused { visit, why } if visit == self.visit => {
                Next::End(EndReason::Refused(why))
            }
            LobbyMessage::Closed { visit } if visit == self.visit => Next::End(EndReason::Closed),
            _ => Next::Wait,
        }
    }

    /// Whether every player has a machine, and ours has our players.
    fn makes_sense(&self, plan: &MatchPlan) -> bool {
        let players = plan.machines.iter().map(|machine| machine.players);
        let seats = players.clone().try_fold(0usize, |sum, it| sum.checked_add(it));
        seats == Some(plan.config.players.len())
            && players.clone().all(|players| players > 0)
            && plan.you > 0
            && players.clone().nth(plan.you) == Some(self.me.players.len())
    }

    pub fn update(&mut self, now: Duration, out: &mut Outgoing) -> Next {
        if now.saturating_sub(self.last_heard) > self.limit {
            let never_answered = self.lobby.is_none();
            return Next::End(if never_answered {
                EndReason::NoAnswer(self.opener)
            } else {
                EndReason::Closed
            });
        }
        if self.last_sent.is_none_or(|sent| now.saturating_sub(sent) >= REPEAT) {
            self.last_sent = Some(now);
            let join = LobbyMessage::Join {
                visit: self.visit,
                name: self.me.name.clone(),
                build: self.me.build.clone(),
                data: self.data,
                players: self.me.players.clone(),
            };
            out.push((self.opener, Packet::Lobby(join)));
        }
        Next::Wait
    }

    pub fn lobby(&self) -> &[LobbyEntry] {
        self.lobby.as_deref().unwrap_or_default()
    }

    pub fn leave(&self, out: &mut Outgoing) {
        let leave = LobbyMessage::Leave { visit: self.visit };
        out.push((self.opener, Packet::Lobby(leave)));
    }
}
