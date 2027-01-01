//! Everything that touches GGRS. It decides when to guess, when to go back and
//! which inputs to play again.
//!
//! GGRS can also talk over the network by itself, but we don't let it, for four
//! reasons. All were tried with version 0.13.0:
//!
//! - One broken packet can crash the part of it that unpacks them.
//! - When a player drops out and the others got a different number of their last
//!   inputs, it crashes.
//! - From a ping of about 270 ms on it throws away packets that it could use,
//!   and the game gets slower.
//! - It watches the real clock, so tests would be slow and never the same.
//!
//! So `session.rs` exchanges the inputs, and what GGRS gets to see are messages
//! that this file writes, with numbers that have been checked.

use crate::inputs::InputLog;
use ggrs::{GgrsError, GgrsRequest, Message, NonBlockingSocket, P2PSession, PlayerType};
use ggrs::{SessionBuilder, SessionState};
use serde::{Deserialize, Serialize};
use sim::{Buttons, Input, Snapshot};
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Tells GGRS which types we use. Machines are named by their place in the plan.
#[derive(Debug)]
pub struct Types;

impl ggrs::Config for Types {
    type Input = Input;
    type InputPredictor = ggrs::PredictRepeatLast;
    type State = Snapshot;
    type Address = usize;
}

pub type Request = GgrsRequest<Types>;

/// GGRS drops silent players after a while. We do that ourselves, so its own
/// limit is far away.
const NEVER: Duration = Duration::from_secs(60 * 60 * 24 * 365);

/// GGRS has no way to let somebody in again, so whenever that happens, a new one of
/// these begins. GGRS counts its frames from 0 each time, and everybody else counts them
/// from the beginning of the match.
pub(crate) struct Rollback {
    session: P2PSession<Types>,
    mailbox: Mailbox,
    seats: Vec<Range<usize>>,
    me: usize,
    /// The frame of the match that is frame 0 here.
    began: u32,
    /// Players who aren't in the match. For GGRS they sit at this machine and keep
    /// pressing "I've left".
    absent: Vec<usize>,
    /// The next frame of each machine's inputs that GGRS needs.
    given: Vec<u32>,
    /// A machine was dropped, and GGRS hasn't gone back for it yet.
    dropping: bool,
}

impl Rollback {
    /// `seats` says which players belong to which machine, and `here` which of them are in
    /// the match.
    pub fn new(
        seats: &[Range<usize>],
        here: &[bool],
        me: usize,
        began: u32,
        window: u32,
    ) -> Result<Self, GgrsError> {
        let mailbox = Mailbox::default();
        let players = seats.iter().map(ExactSizeIterator::len).sum();
        let mut builder = SessionBuilder::<Types>::new()
            .with_num_players(players)?
            .with_fps(sim::FRAMES_PER_SECOND as usize)?
            // The session holds back our inputs itself, so that they can go on when
            // somebody comes back.
            .with_input_delay(0)
            .with_max_prediction_window(window as usize)
            .with_disconnect_timeout(NEVER)
            .with_disconnect_notify_delay(NEVER);
        let is_here = |machine: usize| here.get(machine).copied().unwrap_or_default();
        for (machine, seats) in seats.iter().enumerate() {
            for seat in seats.clone() {
                let is_local = machine == me || !is_here(machine);
                let kind = if is_local { PlayerType::Local } else { PlayerType::Remote(machine) };
                builder = builder.add_player(kind, seat)?;
            }
        }
        let absent = (0..seats.len()).filter(|machine| *machine != me && !is_here(*machine));
        let absent = absent.flat_map(|machine| seats[machine].clone()).collect();
        let mut session = builder.start_p2p_session(mailbox.clone())?;
        // GGRS wants to say hello to everyone five times first. Our own check
        // before the match has done that, so the mailbox answers right away.
        for _ in 0..20 {
            if session.current_state() == SessionState::Running {
                let (seats, given) = (seats.to_vec(), vec![began; seats.len()]);
                let dropping = false;
                return Ok(Rollback {
                    session,
                    mailbox,
                    seats,
                    me,
                    began,
                    absent,
                    given,
                    dropping,
                });
            }
            session.poll_remote_clients();
        }
        Err(GgrsError::NotSynchronized)
    }

    /// The frame that gets played next.
    pub fn frame(&self) -> u32 {
        self.began + self.session.current_frame().max(0) as u32
    }

    /// Up to this frame, everyone's inputs are known.
    pub fn complete_until(&self) -> u32 {
        self.began + (self.session.confirmed_frame() + 1).max(0) as u32
    }

    /// Passes on the inputs of another machine that GGRS doesn't have yet.
    pub fn give(&mut self, machine: usize, log: &InputLog) {
        let first = self.given[machine];
        let new = log.since(first, usize::MAX);
        if new.is_empty() {
            return;
        }
        // Inputs are packed as the difference to the ones before, and GGRS begins with
        // nothing.
        let blank = vec![Input::default(); self.seats[machine].len()];
        let before = first.checked_sub(1).filter(|_| first > self.began);
        let before = before.and_then(|frame| log.get(frame)).unwrap_or(&blank);
        let bytes = pack(before, &new);
        self.given[machine] = first + new.len() as u32;
        self.mailbox.deliver(
            machine,
            Body::Input {
                players: vec![(false, ggrs::NULL_FRAME); self.players()],
                disconnect: false,
                first: (first - self.began) as i32,
                received: ggrs::NULL_FRAME,
                bytes,
            },
        );
    }

    /// Plays one frame, and older ones again if that's needed. `inputs` are the ones of
    /// our own players for this frame. The answer has no new frame in it if it's time to
    /// wait for the others.
    pub fn advance(&mut self, inputs: &[Input]) -> Result<Vec<Request>, GgrsError> {
        for (seat, input) in self.seats[self.me].clone().zip(inputs) {
            self.session.add_local_input(seat, *input)?;
        }
        let left = Input { buttons: Buttons::LEFT, ..Input::default() };
        for seat in &self.absent {
            self.session.add_local_input(*seat, left)?;
        }
        // GGRS keeps our inputs until everyone has them, but that's our job
        // here, so it can let go of them.
        let sent = self.session.current_frame() - 1;
        for machine in (0..self.seats.len()).filter(|machine| *machine != self.me) {
            self.mailbox.deliver(machine, Body::InputAck(sent));
        }
        let requests = self.session.advance_frame();
        self.dropping = false;
        // Nothing in there that we need: the messages about the connection.
        self.session.events().for_each(drop);
        requests
    }

    /// Plays on without a machine, from the first frame on that we have no
    /// inputs for. Returns false when that isn't possible in this moment.
    pub fn drop_machine(&mut self, machine: usize) -> Result<bool, GgrsError> {
        // GGRS goes back to the first frame without inputs, but it only remembers
        // that for one machine at a time. It also can't "go back" to the frame
        // it's at. In both cases, one more frame has to be played first.
        if self.dropping || self.frame() == self.given[machine] {
            return Ok(false);
        }
        // The last inputs may still be in the mailbox. Afterwards it's too late.
        self.session.poll_remote_clients();
        self.dropping = true;
        // This drops everyone on that machine.
        self.session.disconnect_player(self.seats[machine].start)?;
        Ok(true)
    }

    /// A machine was dropped, and the frames since then still have to be played again.
    pub fn is_dropping(&self) -> bool {
        self.dropping
    }

    fn players(&self) -> usize {
        self.seats.last().map_or(0, |seats| seats.end)
    }
}

/// What GGRS takes for the network.
#[derive(Clone, Default)]
struct Mailbox {
    letters: Arc<Mutex<Vec<(usize, Message)>>>,
}

impl Mailbox {
    fn deliver(&self, from: usize, body: Body) {
        if let Some(message) = (Letter { sender: SENDER, body }).to_ggrs() {
            self.letters.lock().unwrap_or_else(PoisonError::into_inner).push((from, message));
        }
    }
}

impl NonBlockingSocket<usize> for Mailbox {
    fn send_to(&mut self, message: &Message, to: &usize) {
        if let Some(Body::SyncRequest(number)) = Letter::from_ggrs(message).map(|it| it.body) {
            self.deliver(*to, Body::SyncReply(number));
        }
    }

    fn receive_all_messages(&mut self) -> Vec<(usize, Message)> {
        std::mem::take(&mut self.letters.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// GGRS only accepts messages that carry the number from the first hello.
const SENDER: u16 = 1;

/// The same shape as a message of GGRS, whose own fields are private. Its
/// messages can be written down and read back, and that's how these become one.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Letter {
    sender: u16,
    body: Body,
}

/// The kinds of messages in the order GGRS has them, as far as we need them.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
enum Body {
    SyncRequest(u32),
    SyncReply(u32),
    Input {
        /// For each player whether they're gone, and their last frame.
        players: Vec<(bool, i32)>,
        disconnect: bool,
        first: i32,
        received: i32,
        bytes: Vec<u8>,
    },
    InputAck(i32),
}

impl Letter {
    fn to_ggrs(&self) -> Option<Message> {
        postcard::from_bytes(&postcard::to_allocvec(self).ok()?).ok()
    }

    /// Nothing for the kinds of messages that we don't need.
    fn from_ggrs(message: &Message) -> Option<Self> {
        postcard::from_bytes(&postcard::to_allocvec(message).ok()?).ok()
    }
}

/// Packs inputs the way GGRS unpacks them: each frame as its length and the
/// difference to the frame before, all of it marked as "not compressed".
fn pack(before: &[Input], frames: &[Vec<Input>]) -> Vec<u8> {
    let bytes_of =
        |inputs: &[Input]| inputs.iter().flat_map(|it| it.to_bytes()).collect::<Vec<u8>>();
    let mut before = bytes_of(before);
    let mut body = Vec::new();
    for frame in frames {
        let frame = bytes_of(frame);
        body.extend((frame.len() as u16).to_le_bytes());
        body.extend(frame.iter().zip(&before).map(|(now, before)| now ^ before));
        before = frame;
    }
    // The length in groups of seven bits, times two for "not compressed".
    let mut packed = Vec::new();
    let mut length = body.len() * 2;
    while length > 127 {
        packed.push(length as u8 | 128);
        length >>= 7;
    }
    packed.push(length as u8);
    packed.extend(body);
    packed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If a new version of GGRS changes its messages, this says so.
    #[test]
    fn ggrs_understands_our_letters() {
        let letter = Letter {
            sender: SENDER,
            body: Body::Input {
                players: vec![(false, 7), (true, 12)],
                disconnect: false,
                first: 300,
                received: -1,
                bytes: vec![1, 2, 3],
            },
        };
        let message = letter.to_ggrs().unwrap();
        assert_eq!(Letter::from_ggrs(&message).unwrap(), letter);
        let text = format!("{message:?}");
        for part in ["start_frame: 300", "ack_frame: -1", "last_frame: 12", "0x010203"] {
            assert!(text.contains(part), "{part} is missing in {text}");
        }
        let ack = Letter { sender: SENDER, body: Body::InputAck(41) }.to_ggrs().unwrap();
        assert!(format!("{ack:?}").contains("InputAck(InputAck { ack_frame: 41 })"));
    }
}
