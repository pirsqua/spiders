//! Everything that goes over the network. Whoever sends it can't be trusted to
//! make sense: a packet that can't be read is dropped, and whoever uses one
//! checks the numbers in it first.

use serde::{Deserialize, Serialize};
use sim::{Input, MatchConfig, ModifierPick, PlayerSetup, Standing, WeaponPicks};
use std::net::SocketAddr;

/// Bigger packets get split up on the way, and then one lost piece loses it all.
pub const MAX_PACKET: usize = 1200;

/// The first bytes of every packet of ours. Anything else is somebody else's.
const MARK: [u8; 3] = *b"SPD";
/// Goes up whenever the packets below change. Old and new versions then know
/// that they can't talk, instead of misreading each other. Also when a rule changes that
/// the short trial match before every match can't notice, like what grenades stick to.
const FORMAT: u8 = 9;

/// The longest name that is shown for a machine.
const NAME_LENGTH: usize = 24;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Packet {
    Lobby(LobbyMessage),
    /// "This is what I'd play with." Goes from everyone to everyone, right
    /// before a match.
    Check {
        match_id: u64,
        from: usize,
        check: Check,
    },
    /// The match can't start.
    Stop {
        match_id: u64,
        problem: Problem,
    },
    Match {
        match_id: u64,
        /// How often somebody had come back when the sender said this. Without it, late
        /// news about somebody who was gone would throw them out again.
        leg: u32,
        message: MatchMessage,
    },
    /// Between somebody who wants back into a running match and everyone in it.
    /// `visit` belongs to one try, the same way as in the lobby.
    Back {
        match_id: u64,
        from: usize,
        visit: u64,
        message: BackMessage,
    },
}

/// How somebody gets back into a match that goes on without them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum BackMessage {
    /// "I was in this match, let me in again." From them to everyone, until they're in.
    Knock {
        build: String,
        data: u64,
        /// The result of a short trial match, once they know what's being played.
        rules: Option<u64>,
        /// One entry per machine: whether its answer has arrived.
        heard: Vec<bool>,
    },
    /// What's being played, and who plays. From everyone in the match.
    Answer {
        plan: MatchPlan,
        here: Vec<bool>,
    },
    Refused(Refusal),
    /// "The next round begins, and you're in it."
    Begin(Begin),
    /// There's no match to come back to anymore.
    Over,
    /// "I don't want back in after all."
    GiveUp,
}

/// Where a match goes on with somebody who has come back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Begin {
    /// How often that has happened now. It gives every packet its place.
    pub leg: u32,
    pub standing: Standing,
    /// One entry per machine: whether it's in the match now.
    pub here: Vec<bool>,
    /// And whether it has only just come back.
    pub back: Vec<bool>,
}

/// Between the player who opened the match and one who joins. `visit` is a
/// random number that belongs to one try to join, so that late packets from an
/// earlier one don't confuse anybody.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LobbyMessage {
    /// Sent again and again until the match starts.
    Join {
        visit: u64,
        name: String,
        build: String,
        data: u64,
        /// They can still pick something else, so this can change.
        players: Vec<PlayerSetup>,
        /// Goes up with every change, because packets overtake each other.
        change: u32,
    },
    /// The answer, also again and again: what the match looks like so far.
    Welcome {
        visit: u64,
        lobby: Lobby,
        /// The same for the lobby.
        change: u32,
    },
    Refused {
        visit: u64,
        why: Refusal,
    },
    Start {
        visit: u64,
        plan: MatchPlan,
    },
    /// The one who joined goes away.
    Leave {
        visit: u64,
    },
    /// The one who opened the match goes away.
    Closed {
        visit: u64,
    },
}

/// The match that would start now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lobby {
    /// In the order of their seats. Empty until the opener has answered.
    pub machines: Vec<LobbyEntry>,
    /// The maps that the opener picked. More than one means another one each round.
    pub maps: Vec<String>,
    /// What the opener has switched on.
    pub modifiers: Vec<ModifierPick>,
    /// Rounds that win, if the opener picked a number.
    pub wins_needed: Option<u32>,
    /// Which weapons appear, and how often.
    pub weapons: WeaponPicks,
    /// Which of the machines the receiver is.
    pub you: usize,
}

impl Lobby {
    pub fn players(&self) -> usize {
        self.machines.iter().map(|machine| machine.players.len()).sum()
    }
}

/// One machine in the lobby.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyEntry {
    pub name: String,
    /// One for everyone who plays on it.
    pub players: Vec<PlayerSetup>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    Full {
        seats: usize,
    },
    Build {
        name: String,
        build: String,
    },
    Data {
        name: String,
    },
    /// The same version, but a short trial match went differently.
    Rules {
        name: String,
    },
    /// The match has begun without them.
    Running,
    OtherFormat,
}

/// Everything about a match that the opener decides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchPlan {
    /// Random, so that packets from an earlier match are never taken for this one.
    pub match_id: u64,
    pub config: MatchConfig,
    /// The players of the first machine get the first seats, and so on.
    pub machines: Vec<PlannedMachine>,
    /// Which one of them the receiver is.
    pub you: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedMachine {
    pub name: String,
    pub players: usize,
    /// As the opener sees it. Nothing for the opener itself: everyone else
    /// already knows how to reach that one.
    pub address: Option<SocketAddr>,
}

/// What has to be the same on every machine, and who has been heard so far.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub build: String,
    pub data: u64,
    /// Stands for the whole match plan.
    pub setup: u64,
    /// The result of a short trial match.
    pub rules: u64,
    /// One entry per machine: whether its check has arrived here.
    pub heard: Vec<bool>,
}

/// What two machines disagree about.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difference {
    Build,
    Data,
    Setup,
    Rules,
}

/// Why a match can't start. Machines are named by their place in the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Problem {
    Different { machines: [usize; 2], what: Difference },
    CantReach { pairs: Vec<[usize; 2]> },
    Left { machine: usize },
}

/// Between two machines during a match.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MatchMessage {
    Play(Play),
    /// Inputs of a machine that dropped out, for someone who didn't get them.
    Relay {
        machine: usize,
        first: u32,
        frames: Vec<Vec<Input>>,
    },
    /// "I'm leaving." Somebody who only closes the game may come back, and the last one
    /// in the match waits for that.
    Bye {
        for_good: bool,
    },
    /// "We lost you and play on without you." With one entry per machine: who that is.
    /// `from` is the sender, because whoever was away may not know this address yet.
    Dropped {
        from: usize,
        here: Vec<bool>,
    },
    /// Somebody wants back in. For those who can't be found by them on their own.
    Knocking {
        machine: usize,
        visit: u64,
        address: SocketAddr,
    },
    Drift(Drift),
}

/// The packet that a match consists of. One goes to every other machine in
/// every frame. It repeats whatever hasn't been confirmed, so a lost one
/// doesn't matter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Play {
    /// Inputs of the sender's players, one list per frame, starting at `first`.
    pub first: u32,
    pub frames: Vec<Vec<Input>>,
    /// The next frame of the receiver's inputs that the sender needs.
    pub wants: u32,
    /// The frame that the sender is at.
    pub now_at: u32,
    /// The sender's clock, in milliseconds.
    pub sent: u32,
    /// The receiver's clock from its latest packet, and how many milliseconds
    /// ago that arrived. That gives the ping.
    pub echo: Option<(u32, u32)>,
    /// Hashes of the latest final frames, to notice when the games drift apart.
    pub hashes: Vec<(u32, u64)>,
    /// Machines that dropped out, and how many frames of their inputs the
    /// sender has.
    pub missing: Vec<(usize, u32)>,
}

/// Two machines got different results for the same frame.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drift {
    pub machines: [usize; 2],
    pub hashes: [u64; 2],
    /// The last frame both agreed on.
    pub agreed: u32,
    /// The first frame that was compared and differs.
    pub differs: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BadPacket {
    /// Damaged, too long, or not from this game at all.
    Broken,
    /// From this game, but from a version that talks differently.
    OtherFormat,
}

impl Packet {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = MARK.to_vec();
        bytes.push(FORMAT);
        // Writing to memory never fails. If it did, nobody could read the
        // packet, and that's the same as a lost one.
        bytes.extend(postcard::to_allocvec(self).unwrap_or_default());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, BadPacket> {
        if bytes.len() > MAX_PACKET {
            return Err(BadPacket::Broken);
        }
        let Some([format, body @ ..]) = bytes.strip_prefix(&MARK) else {
            return Err(BadPacket::Broken);
        };
        if *format != FORMAT {
            return Err(BadPacket::OtherFormat);
        }
        match postcard::take_from_bytes(body) {
            Ok((packet, [])) => Ok(packet),
            _ => Err(BadPacket::Broken),
        }
    }
}

/// A name from another machine, made safe to put on the screen.
pub fn readable(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(NAME_LENGTH).collect();
    if name.trim().is_empty() { "Somebody".into() } else { name.trim().into() }
}
