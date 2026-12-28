//! Weapons. Each kind is one file here plus a data file. The blade is the only
//! one so far, but spiders only know about [`Weapon`], so a gun fits in later
//! without changing them.

mod blade;

pub use blade::Blade;

use crate::data::Feel;
use crate::event::EventKind;
use crate::spider::Spider;
use crate::world::World;
use crate::{Vec2, WeaponKind};
use alloc::vec::Vec;
use rapier2d::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub enum Weapon {
    Blade(Blade),
}

/// One spider hurting another.
pub struct Hit {
    pub by: usize,
    pub target: usize,
    pub at: Vec2,
    pub speed: f32,
}

impl Weapon {
    pub fn new(
        kind: WeaponKind,
        world: &mut World,
        owner: RigidBodyHandle,
        at: Vec2,
        aim: Vec2,
        feel: &Feel,
    ) -> Self {
        match kind {
            WeaponKind::Blade => Weapon::Blade(Blade::new(world, owner, at, aim, feel)),
        }
    }

    /// Once per frame, before the physics.
    pub fn start_frame(&mut self) {
        match self {
            Weapon::Blade(blade) => blade.start_frame(),
        }
    }

    /// Once per frame, with whether the attack button is held. When a charge is
    /// let go, it says how full it was, from 0 to 1.
    pub fn charge(&mut self, held: bool, feel: &Feel) -> Option<f32> {
        match self {
            Weapon::Blade(blade) => blade.charge(held, feel),
        }
    }

    /// Which way it really points, not where the player wants it to.
    pub fn pointing(&self, world: &World) -> Vec2 {
        match self {
            Weapon::Blade(blade) => blade.pointing(world),
        }
    }

    pub fn retune(&self, world: &mut World, feel: &Feel) {
        match self {
            Weapon::Blade(blade) => blade.retune(world, feel),
        }
    }

    /// Before every physics step: turn towards where the player aims. `grip` is
    /// the direction away from the surface that the owner holds, if any.
    pub fn push(
        &mut self,
        world: &mut World,
        owner: RigidBodyHandle,
        aim: Vec2,
        grip: Option<Vec2>,
        feel: &Feel,
    ) {
        match self {
            Weapon::Blade(blade) => blade.push(world, owner, aim, grip, feel),
        }
    }

    /// The owner changed speed by itself, like when it falls, jumps or gets
    /// pulled by a web. What it holds comes along.
    pub fn carry(&self, world: &mut World, change: Vec2) {
        match self {
            Weapon::Blade(blade) => blade.carry(world, change),
        }
    }

    /// The owner is out: let go, and stop being dangerous.
    pub fn fall(&mut self, world: &mut World) {
        match self {
            Weapon::Blade(blade) => blade.fall(world),
        }
    }
}

/// What everything was doing just before a physics step. Comparing it with the
/// result afterwards shows what a fast blade passed through in between, and how
/// fast things were going before they bumped into each other.
pub struct Before {
    spiders: Vec<SpiderBefore>,
}

struct SpiderBefore {
    at: Vec2,
    velocity: Vec2,
    blade: blade::Motion,
}

impl Before {
    pub fn new(world: &World, spiders: &[Spider]) -> Self {
        let look = |spider: &Spider| {
            let Weapon::Blade(blade) = &spider.weapon;
            SpiderBefore {
                at: spider.position(world),
                velocity: spider.velocity(world),
                blade: blade.motion(world, &spider.feel),
            }
        };
        Before { spiders: spiders.iter().map(look).collect() }
    }
}

/// After every physics step: blades that clashed push both spiders back.
pub fn clashes(
    world: &mut World,
    spiders: &mut [Spider],
    before: &Before,
    events: &mut Vec<EventKind>,
) {
    blade::clashes(world, spiders, before, events);
}

/// After every physics step: who got hurt. Nothing is applied yet, so two
/// spiders can knock each other out at the same moment.
pub fn hits(world: &World, spiders: &[Spider], before: &Before) -> Vec<Hit> {
    blade::hits(world, spiders, before)
}
