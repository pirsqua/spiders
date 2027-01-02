//! An online game from the lobby to the end, for a program that draws pictures:
//! call [`OnlineGame::update`] once per picture. It never waits for anything.

use crate::address::Address;
use crate::check::Checking;
use crate::door::{Door, Knock};
use crate::lobby::{JoinedLobby, Me, Next, OpenLobby, Outgoing, Table};
use crate::packet::{
    BackMessage, BadPacket, Begin, Lobby, LobbyMessage, MatchPlan, Packet, Problem, Refusal,
    readable,
};
use crate::reason::EndReason;
use crate::returning::{self, Returning, Ticket};
use crate::session::{Session, Update};
use crate::settings::Settings;
use crate::transport::{Route, Signal};
use crate::{MatchMessage, Transport};
use sim::{EventKind, GameData, Input, ModifierPick, PlayerSetup, WeaponPicks};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Duration;

/// A flood of packets must not stop the picture.
const PACKETS_PER_UPDATE: usize = 1000;
/// How often somebody new hears that they're in, until they begin.
const SAY_BEGIN: Duration = Duration::from_millis(50);
/// How often the others hear who's at the door.
const SAY_WHO_KNOCKS: Duration = Duration::from_millis(200);

pub struct OnlineGame {
    transport: Box<dyn Transport>,
    data: GameData,
    build: String,
    settings: Settings,
    now: Duration,
    state: State,
}

enum State {
    Open(OpenLobby),
    Joined(JoinedLobby),
    Checking(Box<Checking>),
    Playing(Box<Playing>),
    Returning(Box<Returning>),
    Ended(EndReason),
}

struct Playing {
    session: Session,
    match_id: u64,
    addresses: Vec<Option<Address>>,
    you: usize,
    door: Door,
    /// The numbers of the visits of those we've let in, for the packets that tell them.
    visits: Vec<Option<u64>>,
    /// Somebody has won, and nothing can change that anymore.
    is_won: bool,
    said_begin: Duration,
    said_who_knocks: Duration,
}

/// Where the game stands.
pub enum Stage<'a> {
    /// People are coming in and pick what they want. For someone who joined, nobody
    /// is there until the opener answers.
    Lobby(Lobby),
    /// Everyone is making sure that they can reach everyone and play the same game.
    Checking,
    Playing(&'a Session),
    /// We've dropped out and want back in.
    Returning(&'a Returning),
    Ended(&'a EndReason),
}

impl OnlineGame {
    /// Opens a match. The others join it, and then [`OnlineGame::start`] begins it.
    pub fn open(
        transport: Box<dyn Transport>,
        data: GameData,
        me: Me,
        table: Table,
        settings: Settings,
    ) -> Self {
        let me = Me { name: readable(&me.name), ..me };
        let build = me.build.clone();
        let lobby = OpenLobby::new(me, data.hash(), table, settings.lobby_limit);
        let (now, state) = (Duration::ZERO, State::Open(lobby));
        OnlineGame { transport, data, build, settings, now, state }
    }

    /// Joins the match that someone opened at this address.
    pub fn join(
        transport: Box<dyn Transport>,
        data: GameData,
        me: Me,
        opener: Address,
        settings: Settings,
    ) -> Self {
        let me = Me { name: readable(&me.name), ..me };
        let build = me.build.clone();
        let lobby =
            JoinedLobby::new(me, data.hash(), opener, random_number(), settings.lobby_limit);
        let (now, state) = (Duration::ZERO, State::Joined(lobby));
        OnlineGame { transport, data, build, settings, now, state }
    }

    /// Goes back into a match that goes on without us. That works until somebody has won,
    /// also after the game was closed. The address doesn't have to be the same as before.
    pub fn come_back(
        transport: Box<dyn Transport>,
        data: GameData,
        build: &str,
        ticket: Ticket,
        settings: Settings,
    ) -> Self {
        let (now, limit) = (Duration::ZERO, settings.wait_limit);
        let returning = Returning::new(ticket, random_number(), now, limit);
        let (build, state) = (build.into(), State::Returning(Box::new(returning)));
        OnlineGame { transport, data, build, settings, now, state }
    }

    /// Reads what has arrived, plays the frames that are due and sends what the
    /// others need. `elapsed` is the time since the last call, and `inputs` has
    /// one entry per player on this machine.
    pub fn update(&mut self, elapsed: Duration, inputs: &[Input]) -> Update {
        self.now += elapsed;
        let mut out = Outgoing::new();
        for _ in 0..PACKETS_PER_UPDATE {
            let Some((from, bytes)) = self.transport.receive() else { break };
            match Packet::from_bytes(&bytes) {
                Ok(packet) => self.hear(from, packet, &mut out),
                Err(BadPacket::OtherFormat) => self.hear_other_version(from, &mut out),
                Err(BadPacket::Broken) => {}
            }
        }
        let update = self.move_on(elapsed, inputs, &mut out);
        self.send(out);
        if let State::Joined(lobby) = &self.state {
            // Everybody has to reach everybody, and the match may begin any moment.
            lobby.other_guests().for_each(|guest| self.transport.prepare(guest));
        }
        update
    }

    fn send(&mut self, packets: Outgoing) {
        for (to, packet) in packets {
            self.transport.send(to, &packet.to_bytes());
        }
    }

    fn hear(&mut self, from: Address, packet: Packet, out: &mut Outgoing) {
        let now = self.now;
        match (&mut self.state, packet) {
            (State::Open(lobby), Packet::Lobby(message)) => lobby.hear(from, message, now, out),
            (State::Joined(lobby), Packet::Lobby(message)) => {
                let opener = lobby.opener;
                let next = lobby.hear(from, message, now);
                self.go_to(next, opener);
            }
            (State::Checking(checking), packet) => {
                if let Err(problem) = hear_while_checking(checking, from, packet) {
                    self.cancel(problem, out);
                }
            }
            (State::Returning(returning), Packet::Back { match_id, from: who, visit, message })
                if match_id == returning.ticket().match_id =>
            {
                let next = returning.hear((who, visit, from), message, &self.data, now);
                self.go_back_in(next);
            }
            // Everybody else may have moved while we were away. Then this is the first thing
            // that we hear from where they are now.
            (
                State::Returning(returning),
                Packet::Match {
                    match_id, message: MatchMessage::Dropped { from: who, .. }, ..
                },
            ) if match_id == returning.ticket().match_id => returning.learn_address(who, from),
            (State::Playing(playing), packet) => playing.hear(from, packet, now, out),
            (_, Packet::Back { match_id, from: who, visit, message }) => {
                answer_that_its_over(from, (match_id, who, visit), &message, out);
            }
            _ => {}
        }
    }

    fn go_back_in(&mut self, next: returning::Next) {
        let State::Returning(returning) = &mut self.state else { return };
        let (plan, begin) = match next {
            returning::Next::Wait => return,
            returning::Next::End(reason) => return self.state = State::Ended(reason),
            returning::Next::Start(start) => *start,
        };
        let addresses = returning.ticket().addresses.clone();
        self.play(&plan, addresses, Some(&begin));
    }

    /// Someone has a version of the game with other packets. Tell them, since
    /// all they can read from us is the same.
    fn hear_other_version(&mut self, from: Address, out: &mut Outgoing) {
        match &self.state {
            State::Open(_) => {
                let refused = LobbyMessage::Refused { visit: 0, why: Refusal::OtherFormat };
                out.push((from, Packet::Lobby(refused)));
            }
            State::Joined(lobby) if lobby.opener == from => {
                self.state = State::Ended(EndReason::Refused(Refusal::OtherFormat));
            }
            State::Returning(returning) if returning.ticket().addresses.contains(&Some(from)) => {
                self.state = State::Ended(EndReason::Refused(Refusal::OtherFormat));
            }
            // Nobody we play with, so they want in. All they can read is that they can't.
            State::Playing(playing) if !playing.addresses.contains(&Some(from)) => {
                let refused = LobbyMessage::Refused { visit: 0, why: Refusal::OtherFormat };
                out.push((from, Packet::Lobby(refused)));
            }
            _ => {}
        }
    }

    fn go_to(&mut self, next: Next, opener: Address) {
        match next {
            Next::Wait => {}
            Next::End(EndReason::NoAnswer(address)) => {
                self.state = State::Ended(match (address, self.transport.route(address)) {
                    (Address::Key(_), Route::None(why)) => EndReason::CodeLeadsNowhere(why),
                    _ => EndReason::NoAnswer(address),
                });
            }
            Next::End(reason) => self.state = State::Ended(reason),
            Next::Start(plan) => self.check(plan, Some(opener), Outgoing::new()),
        }
    }

    fn check(&mut self, plan: MatchPlan, opener: Option<Address>, starts: Outgoing) {
        let limit = self.settings.check_limit;
        let checking =
            Checking::new(plan, opener, starts, &self.build, &self.data, self.now, limit);
        self.state = match checking {
            Ok(checking) => State::Checking(Box::new(checking)),
            Err(error) => State::Ended(EndReason::BadSetup(error.to_string())),
        };
    }

    /// The match won't start, and everyone should know why.
    fn cancel(&mut self, problem: Problem, out: &mut Outgoing) {
        let State::Checking(checking) = &self.state else { return };
        let match_id = checking.plan.match_id;
        for to in checking.addresses.iter().flatten() {
            for _ in 0..3 {
                out.push((*to, Packet::Stop { match_id, problem: problem.clone() }));
            }
        }
        let reason = not_started(&checking.plan, problem);
        self.state = State::Ended(reason);
    }

    fn move_on(&mut self, elapsed: Duration, inputs: &[Input], out: &mut Outgoing) -> Update {
        match &mut self.state {
            State::Open(lobby) => lobby.update(self.now, out),
            State::Joined(lobby) => {
                let opener = lobby.opener;
                let next = lobby.update(self.now, out);
                self.go_to(next, opener);
            }
            State::Checking(checking) => {
                if let Err(problem) = checking.update(self.now, out) {
                    self.cancel(problem, out);
                } else if checking.is_done() {
                    let (plan, addresses) = (checking.plan.clone(), checking.addresses.clone());
                    self.play(&plan, addresses, None);
                }
            }
            State::Playing(playing) => {
                let update = playing.update(self.now, elapsed, inputs, out);
                self.want_back_in();
                return update;
            }
            State::Returning(returning) => {
                let next = returning.update(&self.build, self.data.hash(), self.now, out);
                self.go_back_in(next);
            }
            State::Ended(_) => {}
        }
        Update::default()
    }

    /// The others have lost us. That's no reason to give up, unless the match is over anyway.
    fn want_back_in(&mut self) {
        let State::Playing(playing) = &mut self.state else { return };
        if playing.is_won || playing.session.end() != Some(&EndReason::Dropped) {
            return;
        }
        let (ticket, limit) = (playing.ticket(), self.settings.wait_limit);
        let returning = Returning::new(ticket, random_number(), self.now, limit);
        let old = std::mem::replace(&mut self.state, State::Returning(Box::new(returning)));
        if let (State::Returning(returning), State::Playing(playing)) = (&mut self.state, old) {
            returning.old = Some(Box::new(playing.session));
        }
    }

    /// From the first frame, or from where somebody lets us in again.
    fn play(&mut self, plan: &MatchPlan, addresses: Vec<Option<Address>>, begin: Option<&Begin>) {
        let (settings, build, data) = (self.settings.clone(), &self.build, &self.data);
        let session = match begin {
            None => Session::new(plan, data, build, settings, self.now),
            Some(begin) => Session::resume(plan, begin, data, build, settings, self.now),
        };
        let rules = sim::trial_match(&plan.config, data);
        let rules = rules.map_err(|error| EndReason::BadSetup(error.to_string()));
        self.state = match session.and_then(|session| Ok((session, rules?))) {
            Ok((session, rules)) => State::Playing(Box::new(Playing {
                session,
                match_id: plan.match_id,
                visits: vec![None; addresses.len()],
                addresses,
                you: plan.you,
                door: Door::new(plan.clone(), build.clone(), data.hash(), rules),
                is_won: false,
                said_begin: Duration::ZERO,
                said_who_knocks: Duration::ZERO,
            })),
            Err(reason) => State::Ended(reason),
        };
    }

    /// Begins the match with everyone who's in the lobby. Only for the one who
    /// opened it. Does nothing at other times.
    pub fn start(&mut self) {
        if let State::Open(lobby) = &self.state {
            let (plan, starts) = lobby.start(random_number());
            let mut closed = Outgoing::new();
            lobby.close(&mut closed);
            self.check(plan, None, starts);
            // The plan can't be played, on no machine.
            if matches!(self.state, State::Ended(_)) {
                self.send(closed);
            }
        }
    }

    /// Other spiders for the players on this machine, in the lobby. From the start
    /// on, what the opener knew last counts for everyone, and this does nothing.
    pub fn set_players(&mut self, players: Vec<PlayerSetup>) {
        match &mut self.state {
            State::Open(lobby) => lobby.set_players(players),
            State::Joined(lobby) => lobby.set_players(players),
            _ => {}
        }
    }

    /// Another map, or several, in the lobby. Only for the one who opened it.
    pub fn set_maps(&mut self, maps: Vec<String>) {
        if let State::Open(lobby) = &mut self.state {
            lobby.set_maps(maps);
        }
    }

    /// The same for what's switched on.
    pub fn set_modifiers(&mut self, modifiers: Vec<ModifierPick>) {
        if let State::Open(lobby) = &mut self.state {
            lobby.set_modifiers(modifiers);
        }
    }

    /// And for the rounds that win.
    pub fn set_wins_needed(&mut self, wins_needed: Option<u32>) {
        if let State::Open(lobby) = &mut self.state {
            lobby.set_wins_needed(wins_needed);
        }
    }

    /// And for the weapons that appear.
    pub fn set_weapons(&mut self, weapons: WeaponPicks) {
        if let State::Open(lobby) = &mut self.state {
            lobby.set_weapons(weapons);
        }
    }

    /// Leaves, wherever the game stands. The others hear about it. Somebody who leaves a
    /// match, but not for good, can come back later with [`OnlineGame::ticket`].
    pub fn leave(&mut self, for_good: bool) {
        let mut out = Outgoing::new();
        match &mut self.state {
            State::Open(lobby) => lobby.close(&mut out),
            State::Joined(lobby) => lobby.leave(&mut out),
            State::Checking(checking) => {
                let machine = checking.plan.you;
                self.cancel(Problem::Left { machine }, &mut out);
            }
            State::Playing(playing) => {
                // The session stays, so that late packets get an answer.
                playing.session.leave(for_good);
                playing.collect(&mut out);
                return self.send(out);
            }
            State::Returning(returning) => {
                if for_good {
                    returning.say_to_all(BackMessage::GiveUp, &mut out);
                }
            }
            State::Ended(_) => return,
        }
        // Nobody answers these, so they go out more than once.
        for _ in 0..3 {
            self.send(out.clone());
        }
        self.state = State::Ended(EndReason::YouLeft);
    }

    pub fn stage(&self) -> Stage<'_> {
        match &self.state {
            State::Open(lobby) => Stage::Lobby(lobby.lobby(0)),
            State::Joined(lobby) => Stage::Lobby(lobby.lobby()),
            State::Checking(_) => Stage::Checking,
            State::Playing(playing) => match playing.session.end() {
                Some(reason) => Stage::Ended(reason),
                None => Stage::Playing(&playing.session),
            },
            State::Returning(returning) => Stage::Returning(returning),
            State::Ended(reason) => Stage::Ended(reason),
        }
    }

    /// What it takes to get back into this match, as long as nobody has won it.
    pub fn ticket(&self) -> Option<Ticket> {
        match &self.state {
            State::Playing(playing) => (!playing.is_won).then(|| playing.ticket()),
            State::Returning(returning) => Some(returning.ticket().clone()),
            _ => None,
        }
    }

    /// How packets get to another machine, in the lobby and in the match. Nothing for
    /// ourselves.
    pub fn route(&self, machine: usize) -> Option<Route> {
        let address = match &self.state {
            State::Open(lobby) => lobby.address_of(machine),
            State::Joined(lobby) => lobby.address_of(machine),
            State::Checking(checking) => *checking.addresses.get(machine)?,
            State::Playing(playing) => *playing.addresses.get(machine)?,
            State::Returning(returning) => *returning.ticket().addresses.get(machine)?,
            State::Ended(_) => None,
        };
        address.map(|address| self.transport.route(address))
    }

    /// Whether others can find us.
    pub fn signal(&self) -> Signal {
        self.transport.signal()
    }

    /// For another lobby with the same people, who are still connected through this.
    pub fn into_transport(self) -> Box<dyn Transport> {
        self.transport
    }

    /// Waits until everything that was said is on its way. Only for the moment before the
    /// program ends.
    pub fn finish(&mut self) {
        self.transport.finish();
    }

    /// The match, also after it has ended, so that there's still something to draw.
    pub fn session(&self) -> Option<&Session> {
        match &self.state {
            State::Playing(playing) => Some(&playing.session),
            State::Returning(returning) => returning.old.as_deref(),
            _ => None,
        }
    }

    /// Changes how many frames the inputs of the players here are held back,
    /// now or once the match starts.
    pub fn set_input_delay(&mut self, frames: u32) {
        self.settings.input_delay = frames;
        if let State::Playing(playing) = &mut self.state {
            playing.session.set_input_delay(frames);
        }
    }
}

impl Playing {
    fn hear(&mut self, from: Address, packet: Packet, now: Duration, out: &mut Outgoing) {
        let packet = match packet {
            Packet::Back { match_id, from: who, visit, message } if match_id == self.match_id => {
                return self.hear_knock((who, visit, from), message, now, out);
            }
            Packet::Back { match_id, from: who, visit, message } => {
                return answer_that_its_over(from, (match_id, who, visit), &message, out);
            }
            // Somebody who has never been in this match.
            Packet::Lobby(LobbyMessage::Join { visit, .. }) if self.session.end().is_none() => {
                let refused = LobbyMessage::Refused { visit, why: Refusal::Running };
                return out.push((from, Packet::Lobby(refused)));
            }
            packet => packet,
        };
        let mut sender = self.addresses.iter().position(|address| *address == Some(from));
        if sender.is_none()
            && let Packet::Match {
                match_id, message: MatchMessage::Dropped { from: who, .. }, ..
            } = &packet
            && *match_id == self.match_id
            && *who < self.addresses.len()
            && !self.session.is_here(*who)
        {
            // Somebody we've lost is at another address now, and has lost us as well.
            self.addresses[*who] = Some(from);
            sender = Some(*who);
        }
        let Some(sender) = sender else { return };
        match packet {
            Packet::Match { match_id, leg, message } if match_id == self.match_id => {
                if let MatchMessage::Knocking { machine, visit, address } = message
                    && self.session.is_here(sender)
                {
                    let (session, addresses) = (&self.session, &self.addresses);
                    let answer = self.door.hear_of((machine, visit), session, addresses, now);
                    if let Some(message) = answer {
                        out.push((address, self.back(visit, message)));
                    }
                }
                self.session.hear(sender, leg, message, now);
            }
            // They're still checking, but they're there.
            Packet::Check { match_id, .. } if match_id == self.match_id => {
                self.session.hear_life(sender, now);
            }
            // They gave up just when we had started.
            Packet::Stop { match_id, .. } if match_id == self.match_id => {
                let message = MatchMessage::Bye { for_good: true };
                self.session.hear(sender, self.session.leg(), message, now);
            }
            _ => {}
        }
    }

    fn back(&self, visit: u64, message: BackMessage) -> Packet {
        Packet::Back { match_id: self.match_id, from: self.you, visit, message }
    }

    /// Somebody wants back into this match.
    fn hear_knock(
        &mut self,
        (who, visit, address): (usize, u64, Address),
        message: BackMessage,
        now: Duration,
        out: &mut Outgoing,
    ) {
        match message {
            BackMessage::Knock { build, data, rules, heard } => {
                let answer = match self.session.end() {
                    // The others play on without us as well.
                    Some(EndReason::Dropped) if !self.is_won => None,
                    Some(_) => Some(BackMessage::Over),
                    None if self.is_won => Some(BackMessage::Over),
                    None => {
                        let knock = Knock { build, data, rules, heard };
                        let (session, addresses) = (&mut self.session, &self.addresses);
                        self.door.hear((who, visit, address), knock, session, addresses, now)
                    }
                };
                out.extend(answer.map(|message| (address, self.back(visit, message))));
            }
            BackMessage::GiveUp if self.door.goes_away(who, visit) => self.session.stays_away(who),
            _ => {}
        }
    }

    fn ticket(&self) -> Ticket {
        let (match_id, you, addresses) = (self.match_id, self.you, self.addresses.clone());
        Ticket { match_id, you, addresses }
    }

    fn update(
        &mut self,
        now: Duration,
        elapsed: Duration,
        inputs: &[Input],
        out: &mut Outgoing,
    ) -> Update {
        self.session.set_ready(self.door.ready(now));
        let update = self.session.update(now, elapsed, inputs);
        self.is_won |=
            update.events.iter().any(|it| matches!(it.kind, EventKind::MatchOver { .. }));
        self.look_after_newcomers(now, out);
        self.collect(out);
        update
    }

    /// Whoever was just let in hears about it until they begin. And whoever knocks at our
    /// door may not be heard by the others yet.
    fn look_after_newcomers(&mut self, now: Duration, out: &mut Outgoing) {
        if let Some((begin, machines)) = self.session.newcomers() {
            for machine in &machines {
                if let Some((visit, address)) = self.door.let_in(*machine) {
                    self.visits[*machine] = Some(visit);
                    self.addresses[*machine] = Some(address);
                }
            }
            if now.saturating_sub(self.said_begin) >= SAY_BEGIN {
                self.said_begin = now;
                for machine in machines {
                    if let (Some(visit), Some(to)) = (self.visits[machine], self.addresses[machine])
                    {
                        out.push((to, self.back(visit, BackMessage::Begin(begin.clone()))));
                    }
                }
            }
        }
        if now.saturating_sub(self.said_who_knocks) >= SAY_WHO_KNOCKS {
            self.said_who_knocks = now;
            let (match_id, leg) = (self.match_id, self.session.leg());
            for (machine, visit, address) in self.door.visitors(now) {
                for (other, to) in self.addresses.iter().enumerate() {
                    if let Some(to) = to
                        && other != machine
                        && self.session.is_here(other)
                    {
                        let message = MatchMessage::Knocking { machine, visit, address };
                        out.push((*to, Packet::Match { match_id, leg, message }));
                    }
                }
            }
        }
    }

    /// What the session wants to say, with addresses.
    fn collect(&mut self, out: &mut Outgoing) {
        let (match_id, leg) = (self.match_id, self.session.leg());
        for (machine, message) in self.session.take_outgoing() {
            if let Some(Some(to)) = self.addresses.get(machine) {
                out.push((*to, Packet::Match { match_id, leg, message }));
            }
        }
    }
}

/// Somebody wants back into a match that we aren't in anymore.
fn answer_that_its_over(
    to: Address,
    (match_id, who, visit): (u64, usize, u64),
    message: &BackMessage,
    out: &mut Outgoing,
) {
    if matches!(message, BackMessage::Knock { .. }) {
        // Any number but theirs, or they'd take it for their own voice.
        let from = usize::from(who == 0);
        out.push((to, Packet::Back { match_id, from, visit, message: BackMessage::Over }));
    }
}

fn hear_while_checking(
    checking: &mut Checking,
    from: Address,
    packet: Packet,
) -> Result<(), Problem> {
    let ours = checking.plan.match_id;
    match packet {
        Packet::Check { match_id, from: sender, check } if match_id == ours => {
            checking.hear(from, sender, check)
        }
        Packet::Stop { match_id, problem } if match_id == ours => Err(problem),
        Packet::Match { match_id, .. } if match_id == ours => {
            let sender = checking.addresses.iter().position(|address| *address == Some(from));
            if let Some(sender) = sender {
                checking.hear_playing(sender);
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn not_started(plan: &MatchPlan, problem: Problem) -> EndReason {
    let machines = plan.machines.iter().map(|machine| machine.name.clone()).collect();
    EndReason::NotStarted { problem, machines, you: plan.you }
}

/// Only used to tell matches and visits apart, never in the game itself.
/// Rust's own hash maps get their random start from the same place.
fn random_number() -> u64 {
    RandomState::new().build_hasher().finish()
}
