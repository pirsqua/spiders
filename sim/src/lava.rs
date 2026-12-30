//! Lava: pools that a map puts between its rocks. A touch is survivable, staying
//! isn't.
//!
//! Lava isn't a body for the physics. It never moves, so there's nothing to save
//! about it, and webs and blades simply pass through. A spider floats on it, but
//! its legs find nothing to hold on to, so it slides. All the while it gets
//! hotter, and when it's as hot as it can get, it's out.

use crate::data::{GameData, LavaRules, Map, Pool};
use crate::{STEP, Vec2, math};
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// The pools of a map and what they do. It's part of the rules, so it doesn't
/// change during a match.
#[derive(Clone)]
pub struct Lava {
    pools: Vec<Pool>,
    rules: LavaRules,
}

/// What a spider remembers of the lava. A map without any has none of these, so
/// that matches from before there was lava keep their numbers.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Burn {
    /// From 0 to 1. At 1 it's out.
    pub heat: f32,
    /// Frames since it touched lava, up to `FORGETS`. 0 means that it does now.
    dry: u16,
}

/// A spider that bobs up and down on lava touches it only once. After this many
/// frames without a touch, the next one counts as a new one.
const FORGETS: u16 = 15;

impl Lava {
    pub fn new(map: &Map, data: &GameData) -> Self {
        // A map with lava can't be loaded without the rules for it.
        Lava { pools: map.lava.clone(), rules: data.lava.clone().unwrap_or_default() }
    }

    pub fn is_empty(&self) -> bool {
        self.pools.is_empty()
    }

    pub fn pools(&self) -> &[Pool] {
        &self.pools
    }

    /// Whether this place is too deep in lava for legs to hold on to. At a shore they
    /// can reach a bit below the surface, or nobody could climb out on a slope.
    pub fn covers(&self, at: Vec2) -> bool {
        self.pools.iter().any(|pool| pool.depth(at) > self.rules.wade)
    }

    /// How deep the lowest point of a body is in lava. 0 means that it's dry.
    pub fn depth(&self, at: Vec2, radius: f32) -> f32 {
        let lowest = at - Vec2::Y * radius;
        self.pools.iter().map(|pool| pool.depth(lowest)).fold(0.0, f32::max)
    }

    /// The new velocity of a body that's this deep in lava: it floats up, and what
    /// falls in is slowed down. Along the surface nothing slows it.
    pub fn float(&self, mut velocity: Vec2, depth: f32) -> Vec2 {
        if depth > 0.0 {
            let up = self.rules.float * depth - self.rules.damp * velocity.y;
            // It pushes, but never pulls anyone back in.
            velocity.y += up.max(0.0) * STEP;
        }
        velocity
    }

    /// Once per frame, for a spider that's this deep in lava. Says whether that's
    /// a new touch.
    pub fn burn(&self, burn: &mut Burn, depth: f32) -> bool {
        let share = |seconds: f32| 1.0 / f32::from(math::frames(seconds).max(1));
        if depth > 0.0 {
            burn.heat = (burn.heat + share(self.rules.burns_out)).min(1.0);
            return core::mem::take(&mut burn.dry) >= FORGETS;
        }
        burn.heat = (burn.heat - share(self.rules.cools)).max(0.0);
        burn.dry = (burn.dry + 1).min(FORGETS);
        false
    }
}

impl Burn {
    /// At the start of a round, when the first touch is always a new one.
    pub fn cold() -> Self {
        Burn { heat: 0.0, dry: FORGETS }
    }

    pub fn touches(&self) -> bool {
        self.dry == 0
    }

    /// Rounding adds up over many frames, so it's not exactly 1.
    pub fn is_out(&self) -> bool {
        self.heat > 0.999
    }
}

impl Pool {
    /// How far below its surface this place is. 0 or less means outside of it.
    pub fn depth(&self, at: Vec2) -> f32 {
        let half = self.size / 2.0;
        let below = self.at.y + half.y - at.y;
        let is_beside = (at.x - self.at.x).abs() > half.x || below > self.size.y;
        if is_beside { 0.0 } else { below }
    }
}
