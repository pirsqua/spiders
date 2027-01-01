//! What one machine knows about another one during a match: its inputs, how
//! good the connection is, and whether it's still there.

use crate::inputs::InputLog;
use crate::packet::Play;
use sim::Input;
use std::collections::BTreeMap;
use std::ops::Range;
use std::time::Duration;

/// How many frames away from ours a number in a packet can possibly be. More
/// than that is nonsense, and GGRS couldn't hold that many inputs.
const FAR_AHEAD: u32 = 64;

/// Hashes that wait for our own result. A few come in per second.
const HASHES_KEPT: usize = 64;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Presence {
    Here,
    /// Dropped out. The others still have to agree on which frame.
    Leaving,
    Gone,
}

pub struct Peer {
    pub name: String,
    pub seats: Range<usize>,
    pub presence: Presence,
    /// How often somebody had come back when they came, and when that was.
    pub since_leg: u32,
    pub since: Duration,
    /// Something has arrived from them since then.
    pub has_spoken: bool,
    /// Said goodbye, as opposed to just going silent.
    pub said_bye: bool,
    /// And won't come back.
    pub for_good: bool,
    /// The program around this has heard that they're gone.
    pub announced: bool,
    pub inputs: InputLog,
    /// The next frame of our inputs that they need.
    pub wants: u32,
    pub last_heard: Duration,
    pub last_sent: Duration,
    /// Their clock, and ours when that arrived.
    clock: Option<(u32, Duration)>,
    /// Round trip in seconds, evened out.
    pub ping: Option<f64>,
    /// How many frames we are ahead of them, evened out.
    pub lead: f64,
    /// Who dropped out, the way they see it.
    pub missing: Vec<(usize, u32)>,
    hashes: BTreeMap<u32, u64>,
    /// The last frame where their hash was the same as ours.
    pub agreed: u32,
}

impl Peer {
    /// Somebody who's in the match from this frame on.
    pub fn new(name: String, seats: Range<usize>, now: Duration, frame: u32, leg: u32) -> Self {
        Peer {
            name,
            presence: Presence::Here,
            since_leg: leg,
            since: now,
            has_spoken: false,
            said_bye: false,
            for_good: false,
            announced: false,
            inputs: InputLog::new(seats.len(), frame),
            seats,
            wants: frame,
            last_heard: now,
            last_sent: Duration::ZERO,
            clock: None,
            ping: None,
            lead: 0.0,
            missing: Vec::new(),
            hashes: BTreeMap::new(),
            agreed: frame,
        }
    }

    pub fn is_here(&self) -> bool {
        self.presence == Presence::Here
    }

    /// Takes in a packet. `our_frame` is where we are, with fractions.
    pub fn hear(&mut self, play: &Play, now: Duration, our_frame: f64) {
        self.last_heard = now;
        self.add_inputs(play.first, &play.frames, our_frame);
        self.wants = self.wants.max(play.wants);
        // Packets overtake each other. An older one has nothing new to say
        // about the present.
        if self.clock.is_some_and(|(sent, _)| play.sent <= sent) {
            return;
        }
        self.clock = Some((play.sent, now));
        self.missing.clone_from(&play.missing);
        if let Some((sent, held)) = play.echo {
            let since = milliseconds(now).saturating_sub(sent).saturating_sub(held);
            let ping = f64::from(since) / 1000.0;
            self.ping = Some(self.ping.map_or(ping, |old| old + (ping - old) / 10.0));
        }
        if let Some(ping) = self.ping {
            // They've moved on while the packet was on its way.
            let their_frame = f64::from(play.now_at) + ping / 2.0 * FRAMES_PER_SECOND;
            self.lead += ((our_frame - their_frame).clamp(-60.0, 60.0) - self.lead) / 20.0;
        }
        for (frame, hash) in &play.hashes {
            let nearby = frame.abs_diff(our_frame as u32) <= FAR_AHEAD;
            if *frame > self.agreed && nearby {
                self.hashes.insert(*frame, *hash);
            }
        }
        while self.hashes.len() > HASHES_KEPT {
            self.hashes.pop_first();
        }
    }

    pub fn add_inputs(&mut self, first: u32, frames: &[Vec<Input>], our_frame: f64) -> bool {
        self.inputs.add(first, frames, our_frame as u32 + FAR_AHEAD)
    }

    /// For their ping: their latest clock, and how long ago it came.
    pub fn echo(&self, now: Duration) -> Option<(u32, u32)> {
        self.clock.map(|(sent, at)| (sent, milliseconds(now.saturating_sub(at))))
    }

    /// Compares their hashes with ours, as far as we have them. The answer is
    /// the first frame that differs, with their hash and ours.
    pub fn compare(&mut self, ours: impl Fn(u32) -> Option<u64>) -> Option<(u32, u64, u64)> {
        while let Some((&frame, &theirs)) = self.hashes.first_key_value() {
            let ours = ours(frame)?;
            if ours != theirs {
                return Some((frame, theirs, ours));
            }
            self.agreed = frame;
            self.hashes.pop_first();
        }
        None
    }
}

pub const FRAMES_PER_SECOND: f64 = sim::FRAMES_PER_SECOND as f64;

/// A clock that fits into a packet. It starts at 0 with the program, and 49
/// days later it's full.
pub fn milliseconds(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}
