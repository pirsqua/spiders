//! Things that just happened, for sounds, sparks and messages.
//!
//! Online, a frame can be played again with corrected inputs. An event is the
//! same one if its frame, number and kind match, so a sound isn't played twice.

use crate::Vec2;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Event {
    pub frame: u32,
    /// Counts the events within one frame.
    pub number: u16,
    pub kind: EventKind,
}

/// Spiders and players are named by their place in the list, starting at 0.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum EventKind {
    RoundStarted {
        round: u32,
    },
    Jumped {
        spider: usize,
    },
    /// A charged weapon snapped out and threw its owner forward. `power` is how
    /// long it was charged, from 0 to 1.
    Leapt {
        spider: usize,
        power: f32,
    },
    /// The legs grabbed a surface after being in the air.
    Landed {
        spider: usize,
        speed: f32,
    },
    WebStuck {
        spider: usize,
        at: Vec2,
    },
    WebMissed {
        spider: usize,
        towards: Vec2,
    },
    WebReleased {
        spider: usize,
    },
    Clash {
        spiders: [usize; 2],
        at: Vec2,
        speed: f32,
    },
    Hit {
        by: usize,
        target: usize,
        at: Vec2,
        speed: f32,
    },
    /// A spider fell or slid into lava. It only comes once, and not again while it
    /// bobs up and down there.
    TouchedLava {
        spider: usize,
        at: Vec2,
        speed: f32,
    },
    KnockedOut {
        spider: usize,
        by: Option<usize>,
        /// It stayed in lava for too long.
        burnt: bool,
    },
    /// A spider picked up a weapon. Items are named by their place in the list of
    /// the round, like in `View::items`.
    Grabbed {
        spider: usize,
        item: usize,
    },
    Thrown {
        spider: usize,
        item: usize,
        at: Vec2,
    },
    /// The grab button called the last weapon back. It's on its way.
    Recalled {
        spider: usize,
        item: usize,
    },
    /// A grenade was armed. It blows up when its fuse runs out.
    Armed {
        spider: usize,
        item: usize,
    },
    /// A grenade stuck to a blade, the item `on`.
    Stuck {
        item: usize,
        on: usize,
    },
    /// A grenade blew up. `by` armed it.
    Blast {
        item: usize,
        at: Vec2,
        by: Option<usize>,
        /// How far it knocks out.
        reach: f32,
    },
    /// A weapon was worn out and broke.
    Broke {
        item: usize,
        at: Vec2,
    },
    /// A new weapon appeared, high above a place where spiders start.
    Spawned {
        item: usize,
        at: Vec2,
    },
    /// A gun went off.
    Shot {
        spider: usize,
        at: Vec2,
        towards: Vec2,
        /// How many pellets flew out: 1 from a pistol, more from a shotgun.
        pellets: u8,
    },
    /// A shot bounced off a wall, or off a held sword.
    ShotBounced {
        at: Vec2,
        off_sword: bool,
    },
    /// A shot hit a wall it can't bounce off anymore, or flew as far as it can.
    ShotEnded {
        at: Vec2,
    },
    /// Nobody wins when the last spiders go down together.
    RoundOver {
        winner: Option<usize>,
    },
    MatchOver {
        winner: usize,
    },
}
