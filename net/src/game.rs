//! An online game from the lobby to the end, for a program that draws pictures:
//! call [`OnlineGame::update`] once per picture. It never waits for anything.

use crate::check::Checking;
use crate::lobby::{JoinedLobby, Me, Next, OpenLobby, Outgoing, Table};
use crate::packet::{
    BadPacket, Lobby, LobbyMessage, MatchPlan, Packet, Problem, Refusal, readable,
};
use crate::reason::EndReason;
use crate::session::{Session, Update};
use crate::settings::Settings;
use crate::{MatchMessage, Transport};
use sim::{GameData, Input, ModifierPick, PlayerSetup};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::net::SocketAddr;
use std::time::Duration;

/// A flood of packets must not stop the picture.
const PACKETS_PER_UPDATE: usize = 1000;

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
    Ended(EndReason),
}

struct Playing {
    session: Session,
    match_id: u64,
    addresses: Vec<Option<SocketAddr>>,
}

/// Where the game stands.
pub enum Stage<'a> {
    /// People are coming in and pick what they want. For someone who joined, nobody
    /// is there until the opener answers.
    Lobby(Lobby),
    /// Everyone is making sure that they can reach everyone and play the same game.
    Checking,
    Playing(&'a Session),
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
        opener: SocketAddr,
        settings: Settings,
    ) -> Self {
        let me = Me { name: readable(&me.name), ..me };
        let build = me.build.clone();
        let lobby =
            JoinedLobby::new(me, data.hash(), opener, random_number(), settings.lobby_limit);
        let (now, state) = (Duration::ZERO, State::Joined(lobby));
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
        update
    }

    fn send(&mut self, packets: Outgoing) {
        for (to, packet) in packets {
            self.transport.send(to, &packet.to_bytes());
        }
    }

    fn hear(&mut self, from: SocketAddr, packet: Packet, out: &mut Outgoing) {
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
            (State::Playing(playing), packet) => playing.hear(from, packet, now),
            _ => {}
        }
    }

    /// Someone has a version of the game with other packets. Tell them, since
    /// all they can read from us is the same.
    fn hear_other_version(&mut self, from: SocketAddr, out: &mut Outgoing) {
        match &self.state {
            State::Open(_) => {
                let refused = LobbyMessage::Refused { visit: 0, why: Refusal::OtherFormat };
                out.push((from, Packet::Lobby(refused)));
            }
            State::Joined(lobby) if lobby.opener == from => {
                self.state = State::Ended(EndReason::Refused(Refusal::OtherFormat));
            }
            _ => {}
        }
    }

    fn go_to(&mut self, next: Next, opener: SocketAddr) {
        match next {
            Next::Wait => {}
            Next::End(reason) => self.state = State::Ended(reason),
            Next::Start(plan) => self.check(plan, Some(opener), Outgoing::new()),
        }
    }

    fn check(&mut self, plan: MatchPlan, opener: Option<SocketAddr>, starts: Outgoing) {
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
                    self.play();
                }
            }
            State::Playing(playing) => return playing.update(self.now, elapsed, inputs, out),
            State::Ended(_) => {}
        }
        Update::default()
    }

    fn play(&mut self) {
        let State::Checking(checking) = &self.state else { return };
        let plan = &checking.plan;
        let settings = self.settings.clone();
        self.state = match Session::new(plan, &self.data, &self.build, settings, self.now) {
            Ok(session) => State::Playing(Box::new(Playing {
                session,
                match_id: plan.match_id,
                addresses: checking.addresses.clone(),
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

    /// Another map, in the lobby. Only for the one who opened it.
    pub fn set_map(&mut self, map: String) {
        if let State::Open(lobby) = &mut self.state {
            lobby.set_map(map);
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

    /// Leaves, wherever the game stands. The others hear about it.
    pub fn leave(&mut self) {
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
                playing.session.leave();
                playing.collect(&mut out);
                return self.send(out);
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
            State::Ended(reason) => Stage::Ended(reason),
        }
    }

    /// The match, also after it has ended, so that there's still something to draw.
    pub fn session(&self) -> Option<&Session> {
        match &self.state {
            State::Playing(playing) => Some(&playing.session),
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
    fn hear(&mut self, from: SocketAddr, packet: Packet, now: Duration) {
        let sender = self.addresses.iter().position(|address| *address == Some(from));
        let Some(sender) = sender else { return };
        match packet {
            Packet::Match { match_id, message } if match_id == self.match_id => {
                self.session.hear(sender, message, now);
            }
            // They're still checking, but they're there.
            Packet::Check { match_id, .. } if match_id == self.match_id => {
                self.session.hear_life(sender, now);
            }
            // They gave up just when we had started.
            Packet::Stop { match_id, .. } if match_id == self.match_id => {
                self.session.hear(sender, MatchMessage::Bye, now);
            }
            _ => {}
        }
    }

    fn update(
        &mut self,
        now: Duration,
        elapsed: Duration,
        inputs: &[Input],
        out: &mut Outgoing,
    ) -> Update {
        let update = self.session.update(now, elapsed, inputs);
        self.collect(out);
        update
    }

    /// What the session wants to say, with addresses.
    fn collect(&mut self, out: &mut Outgoing) {
        for (machine, message) in self.session.take_outgoing() {
            if let Some(Some(to)) = self.addresses.get(machine) {
                out.push((*to, Packet::Match { match_id: self.match_id, message }));
            }
        }
    }
}

fn hear_while_checking(
    checking: &mut Checking,
    from: SocketAddr,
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
