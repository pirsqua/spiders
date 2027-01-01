//! The physical world: the map and every moving body.

use crate::data::{Floor, Map};
use crate::{STEP, Vec2, math};
use alloc::vec::Vec;
use core::f32::consts::TAU;
use rapier2d::prelude::*;
use serde::{Deserialize, Serialize};

/// Which kinds of things collide with which.
pub mod group {
    use rapier2d::prelude::{Group, InteractionGroups, InteractionTestMode};

    const MAP: Group = Group::GROUP_1;
    const BODY: Group = Group::GROUP_2;
    const BLADE: Group = Group::GROUP_3;
    const LIMP: Group = Group::GROUP_4;

    const fn groups(is: Group, touches: Group) -> InteractionGroups {
        InteractionGroups::new(is, touches, InteractionTestMode::And)
    }
    pub const MAP_SOLID: InteractionGroups = groups(MAP, Group::ALL);
    pub const SPIDER_BODY: InteractionGroups = groups(BODY, MAP.union(BODY).union(BLADE));
    pub const SOLID_BLADE: InteractionGroups = groups(BLADE, MAP.union(BODY).union(BLADE));
    pub const PASSING_BLADE: InteractionGroups = groups(BLADE, BODY.union(BLADE));
    /// A knocked out spider and its blade fall through everyone else.
    pub const LIMP_THING: InteractionGroups = groups(LIMP, MAP);
}

/// Everything Rapier needs to know to carry on from here. All of it is saved,
/// hashed and rolled back.
#[derive(Clone, Serialize, Deserialize)]
pub struct World {
    islands: IslandManager,
    broad_phase: BroadPhaseBvh,
    narrow_phase: NarrowPhase,
    pub bodies: RigidBodySet,
    pub colliders: ColliderSet,
    pub joints: ImpulseJointSet,
    // We never use the next two, but Rapier asks for them.
    multibody_joints: MultibodyJointSet,
    soft_bodies: SoftBodySet,
    /// The boxes of the map, outer walls included.
    solids: Vec<ColliderHandle>,
    /// Further out than this from the middle means out of the map.
    limit: Vec2,
}

/// Rapier's scratch memory. It remembers work from the last step to save time,
/// so it has to be replaced whenever the world jumps to another point in time.
pub struct Scratch {
    pipeline: PhysicsPipeline,
    ccd: CCDSolver,
    settings: IntegrationParameters,
}

impl Scratch {
    pub fn new() -> Self {
        let settings = IntegrationParameters { dt: STEP, ..Default::default() };
        Scratch { pipeline: PhysicsPipeline::new(), ccd: CCDSolver::new(), settings }
    }
}

/// The nearest point of one solid.
#[derive(Copy, Clone, Debug)]
pub struct Surface {
    pub point: Vec2,
    /// Points away from the solid.
    pub normal: Vec2,
    pub distance: f32,
}

const WALL: f32 = 2.0;

impl World {
    pub fn new(map: &Map) -> Self {
        let mut world = World {
            islands: IslandManager::new(),
            broad_phase: BroadPhaseBvh::default(),
            narrow_phase: NarrowPhase::new(),
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            soft_bodies: SoftBodySet::new(),
            solids: Vec::new(),
            limit: map.room / 2.0 + Vec2::splat(WALL),
        };
        let (w, h) = (map.room.x / 2.0, map.room.y / 2.0);
        let half = WALL / 2.0;
        if map.floor == Floor::Solid {
            world.add_solid(Vec2::new(0.0, -h - half), Vec2::new(w + WALL, half), 0.0);
        }
        world.add_solid(Vec2::new(0.0, h + half), Vec2::new(w + WALL, half), 0.0);
        world.add_solid(Vec2::new(-w - half, 0.0), Vec2::new(half, h + WALL), 0.0);
        world.add_solid(Vec2::new(w + half, 0.0), Vec2::new(half, h + WALL), 0.0);
        for solid in &map.solids {
            world.add_solid(solid.at, solid.size / 2.0, solid.angle.to_radians());
        }
        world
    }

    fn add_solid(&mut self, at: Vec2, half: Vec2, radians: f32) {
        let turn = math::rotation_to(math::direction(radians));
        let solid = ColliderBuilder::cuboid(half.x, half.y)
            .position(Pose::from_parts(at, turn))
            .friction(0.0)
            .collision_groups(group::MAP_SOLID);
        self.solids.push(self.colliders.insert(solid));
    }

    /// The boxes of the map as middle, half size and direction.
    pub fn solids(&self) -> impl Iterator<Item = (Vec2, Vec2, Vec2)> + '_ {
        self.solids.iter().filter_map(|&handle| {
            let solid = &self.colliders[handle];
            let half = solid.shape().as_cuboid()?.half_extents;
            let turn = solid.position().rotation;
            Some((solid.position().translation, half, Vec2::new(turn.re, turn.im)))
        })
    }

    /// Every solid within `reach` of a point, in map order.
    pub fn surfaces_near(&self, from: Vec2, reach: f32) -> impl Iterator<Item = Surface> + '_ {
        self.solids.iter().filter_map(move |&handle| {
            let solid = &self.colliders[handle];
            let nearest = solid.shape().project_point(solid.position(), from, false);
            let mut away = from - nearest.point;
            let mut distance = math::length(away);
            if nearest.is_inside {
                away = -away;
                distance = -distance;
            }
            let normal = math::unit_or(away, Vec2::Y);
            (distance < reach).then_some(Surface { point: nearest.point, normal, distance })
        })
    }

    /// How far inside the rock a point is, and 0 in the open.
    pub fn depth(&self, at: Vec2) -> f32 {
        self.surfaces_near(at, 0.0).fold(0.0, |deepest, it| deepest.max(-it.distance))
    }

    /// The nearest open place to a point inside the rock, at least `gap` away from every
    /// surface, and which way the closest surface faces there. `half` is half the room,
    /// and it's never outside of it. None if everything around is rock.
    pub fn way_out(&self, from: Vec2, half: Vec2, gap: f32) -> Option<(Vec2, Vec2)> {
        // The rock is made of boxes that overlap, so the nearest side of one is often
        // inside the next. That's why this looks around in rings that get wider.
        const WAYS: u8 = 16;
        const RINGS: u8 = 60;
        let inside = half - Vec2::splat(gap);
        let from = from.clamp(-inside, inside);
        for ring in 0..RINGS {
            for way in 0..WAYS {
                let way = f32::from(way) / f32::from(WAYS) * TAU;
                let at = from + math::direction(way) * (f32::from(ring) * 0.2);
                let in_room = at.x.abs() <= inside.x && at.y.abs() <= inside.y;
                if in_room && self.surfaces_near(at, gap).next().is_none() {
                    let nearer =
                        |a: Surface, b: Surface| if b.distance < a.distance { b } else { a };
                    let wall = self.surfaces_near(at, 2.0).reduce(nearer);
                    return Some((at, wall.map_or(Vec2::Y, |wall| wall.normal)));
                }
            }
        }
        None
    }

    /// The first point of the map in this direction, up to `range` away.
    pub fn first_solid(&self, from: Vec2, direction: Vec2, range: f32) -> Option<Surface> {
        let ray = Ray::new(from, direction);
        let mut nearest: Option<RayIntersection> = None;
        for &handle in &self.solids {
            let solid = &self.colliders[handle];
            let limit = nearest.map_or(range, |hit| hit.time_of_impact);
            let place = solid.position();
            if let Some(hit) = solid.shape().cast_ray_and_get_normal(place, &ray, limit, true) {
                nearest = Some(hit);
            }
        }
        nearest.map(|hit| Surface {
            point: from + direction * hit.time_of_impact,
            normal: hit.normal,
            distance: hit.time_of_impact,
        })
    }

    pub fn is_outside(&self, at: Vec2) -> bool {
        // Written this way round so that "not a number" counts as outside.
        !(at.x.abs() < self.limit.x && at.y.abs() < self.limit.y)
    }

    /// Takes a joint apart, like the hinge of a blade when its spider is knocked out.
    ///
    /// Rapier keeps a few notes about a removed joint until its next step, and those
    /// notes aren't in a snapshot that goes through bytes, so a copy from bytes went
    /// another way than the match. Here the joint is only switched off. It comes out
    /// right before the next step, which uses up Rapier's notes at once, so between
    /// two frames there's nothing that bytes could lose.
    pub fn take_apart(&mut self, joint: ImpulseJointHandle) {
        if let Some(joint) = self.joints.get_mut(joint, false) {
            joint.data.set_enabled(false);
        }
    }

    /// Removes the joints that `take_apart` switched off, in the order of the set.
    fn remove_switched_off(&mut self) {
        let off = self.joints.iter().filter(|(_, joint)| !joint.data.is_enabled());
        let off: Vec<ImpulseJointHandle> = off.map(|(handle, _)| handle).collect();
        for handle in off {
            self.joints.remove(handle, true);
        }
    }

    pub fn step(&mut self, scratch: &mut Scratch) {
        self.remove_switched_off();
        scratch.pipeline.step(
            Vec2::ZERO, // gravity is part of each spider's feel, not of the world
            &scratch.settings,
            &mut self.islands,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.joints,
            &mut self.multibody_joints,
            &mut self.soft_bodies,
            &mut scratch.ccd,
            &(),
            &(),
        );
    }
}
