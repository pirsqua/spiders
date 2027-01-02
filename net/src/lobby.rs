//! Getting together before a match. One player opens it and hands out the
//! seats, the others only type that player's address. Once the match starts,
//! nobody is special anymore.

use crate::address::Address;
use crate::packet::{
    Lobby, LobbyEntry, LobbyMessage, MatchPlan, Packet, PlannedMachine, Refusal, readable,
};
use crate::reason::EndReason;
use sim::{Look, MatchConfig, Mode, ModifierPick, PlayerSetup, WeaponPicks};
use std::time::Duration;

/// How often everything in the lobby is said again.
const REPEAT: Duration = Duration::from_millis(200);

/// No spider, color or head has a longer name than this. A packet that repeats longer
/// ones could get too big for everybody.
const NAME_LENGTH: usize = 40;

/// Packets to send, and where to.
pub type Outgoing = Vec<(Address, Packet)>;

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
    /// More than one means another one each round.
    pub maps: Vec<String>,
    pub modifiers: Vec<ModifierPick>,
    /// Rounds that win. Nothing for the number in the feel file.
    pub wins_needed: Option<u32>,
    /// Which weapons appear, and how often.
    pub weapons: WeaponPicks,
    /// The most players that fit, including the ones on this machine.
    pub seats: usize,
}

struct Guest {
    address: Address,
    visit: u64,
    name: String,
    players: Vec<PlayerSetup>,
    /// The number of the last change that arrived.
    change: u32,
    last_heard: Duration,
}

/// The lobby on the machine of the player who opened the match.
pub struct OpenLobby {
    me: Me,
    data: u64,
    table: Table,
    guests: Vec<Guest>,
    limit: Duration,
    /// How often anything about the lobby has changed.
    change: u32,
    last_sent: Option<Duration>,
}

impl OpenLobby {
    pub fn new(me: Me, data: u64, table: Table, limit: Duration) -> Self {
        OpenLobby { me, data, table, guests: Vec::new(), limit, change: 0, last_sent: None }
    }

    /// Other spiders or another look for the players on this machine.
    pub fn set_players(&mut self, players: Vec<PlayerSetup>) {
        if players.len() == self.me.players.len() && players != self.me.players {
            self.me.players = players;
            self.has_changed();
        }
    }

    pub fn set_maps(&mut self, maps: Vec<String>) {
        if maps != self.table.maps {
            self.table.maps = maps;
            self.has_changed();
        }
    }

    pub fn set_modifiers(&mut self, modifiers: Vec<ModifierPick>) {
        if modifiers != self.table.modifiers {
            self.table.modifiers = modifiers;
            self.has_changed();
        }
    }

    pub fn set_wins_needed(&mut self, wins_needed: Option<u32>) {
        if wins_needed != self.table.wins_needed {
            self.table.wins_needed = wins_needed;
            self.has_changed();
        }
    }

    pub fn set_weapons(&mut self, weapons: WeaponPicks) {
        if weapons != self.table.weapons {
            self.table.weapons = weapons;
            self.has_changed();
        }
    }

    /// Everyone hears about it with the next update.
    fn has_changed(&mut self) {
        self.change += 1;
        self.last_sent = None;
    }

    pub fn hear(
        &mut self,
        from: Address,
        message: LobbyMessage,
        now: Duration,
        out: &mut Outgoing,
    ) {
        match message {
            LobbyMessage::Join { visit, name, build, data, players, change } => {
                let guest = Guest { address: from, visit, name, players, change, last_heard: now };
                match self.seat(guest, build, data) {
                    // Everyone gets the same news at the same time.
                    Ok(()) => {}
                    Err(why) => {
                        let refused = LobbyMessage::Refused { visit, why };
                        out.push((from, Packet::Lobby(refused)));
                    }
                }
            }
            LobbyMessage::Leave { visit } => {
                self.keep(|guest| guest.address != from || guest.visit != visit);
            }
            _ => {}
        }
    }

    fn keep(&mut self, stays: impl Fn(&Guest) -> bool) {
        let before = self.guests.len();
        self.guests.retain(stays);
        if self.guests.len() != before {
            self.has_changed();
        }
    }

    /// Finds a place for somebody new, or takes in what somebody has changed.
    fn seat(&mut self, new: Guest, build: String, data: u64) -> Result<(), Refusal> {
        let names = |it: &PlayerSetup| {
            let PlayerSetup { spider, look: Look { color, head } } = it;
            [spider, color, head].iter().all(|name| name.len() <= NAME_LENGTH)
        };
        let is_readable = new.players.iter().all(names);
        if let Some(guest) = self.guests.iter_mut().find(|guest| guest.address == new.address) {
            if guest.visit == new.visit {
                guest.last_heard = new.last_heard;
                // As many as before, or the seats of the others wouldn't fit anymore.
                let fits = is_readable && guest.players.len() == new.players.len();
                if fits && new.change > guest.change {
                    (guest.players, guest.change) = (new.players, new.change);
                    self.has_changed();
                }
                return Ok(());
            }
            // They closed the game and joined again.
            self.keep(|guest| guest.address != new.address);
        }
        if build != self.me.build {
            let (name, build) = (self.me.name.clone(), self.me.build.clone());
            return Err(Refusal::Build { name, build });
        }
        if data != self.data || !is_readable {
            return Err(Refusal::Data { name: self.me.name.clone() });
        }
        if new.players.is_empty() || self.lobby(0).players() + new.players.len() > self.table.seats
        {
            return Err(Refusal::Full { seats: self.table.seats });
        }
        self.guests.push(Guest { name: readable(&new.name), ..new });
        self.has_changed();
        Ok(())
    }

    pub fn update(&mut self, now: Duration, out: &mut Outgoing) {
        let limit = self.limit;
        self.keep(|guest| now.saturating_sub(guest.last_heard) <= limit);
        if self.last_sent.is_none_or(|sent| now.saturating_sub(sent) >= REPEAT) {
            self.last_sent = Some(now);
            let welcome = |(i, guest): (usize, &Guest)| {
                let (visit, lobby, change) = (guest.visit, self.lobby(i + 1), self.change);
                (guest.address, Packet::Lobby(LobbyMessage::Welcome { visit, lobby, change }))
            };
            out.extend(self.guests.iter().enumerate().map(welcome));
        }
    }

    /// `you` is the machine that it's for. The first one is ours.
    pub fn lobby(&self, you: usize) -> Lobby {
        let entry = |name: &String, players: &Vec<PlayerSetup>, address| LobbyEntry {
            name: name.clone(),
            players: players.clone(),
            address,
        };
        let me = entry(&self.me.name, &self.me.players, None);
        let guest = |it: &Guest| entry(&it.name, &it.players, Some(it.address));
        let machines = std::iter::once(me).chain(self.guests.iter().map(guest)).collect();
        let Table { maps, modifiers, wins_needed, weapons, .. } = self.table.clone();
        Lobby { machines, maps, modifiers, wins_needed, weapons, you }
    }

    /// Nothing for ourselves.
    pub fn address_of(&self, machine: usize) -> Option<Address> {
        Some(self.guests.get(machine.checked_sub(1)?)?.address)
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
                maps: self.table.maps.clone(),
                players: self.me.players.iter().chain(players).cloned().collect(),
                modifiers: self.table.modifiers.clone(),
                wins_needed: self.table.wins_needed,
                weapons: self.table.weapons.clone(),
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
    pub opener: Address,
    visit: u64,
    /// How often our own players have changed something.
    change: u32,
    /// Who's there, once the opener has answered, and the number of that news.
    lobby: Option<(Lobby, u32)>,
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
    pub fn new(me: Me, data: u64, opener: Address, visit: u64, limit: Duration) -> Self {
        let (lobby, last_heard, last_sent) = (None, Duration::ZERO, None);
        JoinedLobby { me, data, opener, visit, change: 0, lobby, limit, last_heard, last_sent }
    }

    /// Other spiders or another look for the players on this machine. The opener hears about it with
    /// the next update.
    pub fn set_players(&mut self, players: Vec<PlayerSetup>) {
        if players.len() == self.me.players.len() && players != self.me.players {
            self.me.players = players;
            self.change += 1;
            self.last_sent = None;
        }
    }

    pub fn hear(&mut self, from: Address, message: LobbyMessage, now: Duration) -> Next {
        if from != self.opener {
            return Next::Wait;
        }
        match message {
            LobbyMessage::Welcome { visit, mut lobby, change } if visit == self.visit => {
                self.last_heard = now;
                if self.lobby.as_ref().is_none_or(|(_, last)| change >= *last) {
                    for machine in &mut lobby.machines {
                        machine.name = readable(&machine.name);
                    }
                    self.lobby = Some((lobby, change));
                }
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
                change: self.change,
            };
            out.push((self.opener, Packet::Lobby(join)));
        }
        Next::Wait
    }

    /// What the opener said last, but with what our own players have right now.
    pub fn lobby(&self) -> Lobby {
        let mut lobby = self.lobby.as_ref().map(|(lobby, _)| lobby.clone()).unwrap_or_default();
        if let Some(machine) = lobby.machines.get_mut(lobby.you) {
            machine.players.clone_from(&self.me.players);
        }
        lobby
    }

    /// Nothing for ourselves. The opener is where we look for them, even before they answer.
    pub fn address_of(&self, machine: usize) -> Option<Address> {
        if machine == 0 {
            return Some(self.opener);
        }
        let (lobby, _) = self.lobby.as_ref()?;
        lobby.machines.get(machine).filter(|_| machine != lobby.you)?.address
    }

    pub fn other_guests(&self) -> impl Iterator<Item = Address> {
        let machines = self.lobby.as_ref().map_or(0, |(lobby, _)| lobby.machines.len());
        (1..machines).filter_map(|machine| self.address_of(machine))
    }

    pub fn leave(&self, out: &mut Outgoing) {
        let leave = LobbyMessage::Leave { visit: self.visit };
        out.push((self.opener, Packet::Lobby(leave)));
    }
}
