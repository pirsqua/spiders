//! All the rules of the game, and nothing else.
//!
//! The same data, setup and inputs give the same result on every machine, down
//! to the last bit. Online play depends on it. `no_std` is what enforces most
//! of that: without the standard library there's no clock, no file access, no
//! unordered `HashMap` and no `f32::sin` to reach for by accident. Math that
//! the language doesn't offer comes from the `libm` crate.
#![no_std]

extern crate alloc;

mod appearing;
mod data;
mod event;
mod hash;
mod input;
mod joints;
mod lava;
mod map_order;
mod math;
mod modes;
mod modifiers;
mod replay;
mod rng;
mod round;
mod sim;
mod spider;
mod standing;
mod trial;
mod view;
mod weapons;
mod world;

pub use appearing::{Often, WeaponPicks};
pub use data::{
    AimFeel, AirFeel, BladeFeel, BodyFeel, CameraFeel, CrawlFeel, DataError, DataFiles, Feel,
    Floor, GameData, HandsFeel, HumFeel, JumpFeel, LastKnockoutFeel, LavaRules, Map, PaintFeel,
    Pool, REGULAR_SWORD, RoundRules, Solid, SoundFeel, SpiderType, Tunnel, WeaponKind, WeaponType,
    WebFeel,
};
pub use event::{Event, EventKind};
pub use input::{AIM_STEPS, Buttons, Input};
pub use modes::Mode;
pub use modifiers::{Level, Modifier, ModifierPick};
pub use replay::{
    About, Difference, Knockout, MOST_REPLAY_BYTES, Origin, Playback, Recorder, Replay, ReplayError,
};
pub use round::Phase;
pub use sim::{Look, MOST_WINS, MatchConfig, PlayerSetup, SetupError, Sim, Snapshot};
pub use standing::Standing;
pub use trial::trial_match;
pub use view::{BladeView, ItemKind, ItemView, PlayerView, ShotView, SolidView, SpiderView, View};

/// A position, a direction or a speed: `x` to the right, `y` up.
pub type Vec2 = rapier2d::math::Vector;

/// Frames per second. Time in `sim` is counted in frames, never in clock time.
pub const FRAMES_PER_SECOND: u32 = 60;

/// Physics steps in each frame. Two small steps instead of a big one keep fast
/// blades from passing through each other and make the web steadier.
pub(crate) const STEPS_PER_FRAME: u32 = 2;

/// Length of one physics step in seconds.
pub(crate) const STEP: f32 = 1.0 / (FRAMES_PER_SECOND * STEPS_PER_FRAME) as f32;
