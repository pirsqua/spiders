//! The blade: a real object on a hinge in the middle of the spider. It turns
//! towards the aim with limited strength, so another blade can block it or
//! knock it aside. Near a wall it leans over instead of getting jammed.

use super::{Before, Hit, Weapon};
use crate::data::Feel;
use crate::event::EventKind;
use crate::spider::Spider;
use crate::world::{World, group};
use crate::{STEP, Vec2, joints, math};
use alloc::vec::Vec;
use core::f32::consts::TAU;
use rapier2d::prelude::*;
use serde::{Deserialize, Serialize};

/// Frames before the same blade can clash again. Without a pause, two blades
/// that lean on each other would clash on every frame.
const CLASH_PAUSE: u16 = 8;

#[derive(Clone, Serialize, Deserialize)]
pub struct Blade {
    body: RigidBodyHandle,
    collider: ColliderHandle,
    hinge: ImpulseJointHandle,
    clash_pause: u16,
    /// From 0 to 1, while the attack button is held. It pulls the blade in.
    charge: f32,
    /// How much of the charge is still to snap out after letting go.
    snap: f32,
    /// How long the blade is right now, and before this physics step.
    length: f32,
    length_before: f32,
}

/// Both ends of a blade and how fast each was going.
pub struct Motion {
    handle: Vec2,
    tip: Vec2,
    handle_velocity: Vec2,
    tip_velocity: Vec2,
}

impl Blade {
    pub fn new(
        world: &mut World,
        owner: RigidBodyHandle,
        at: Vec2,
        aim: Vec2,
        feel: &Feel,
    ) -> Self {
        let body = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(at, math::rotation_to(aim)))
            .can_sleep(false)
            .ccd_enabled(true)
            // Looks this far ahead, in meters, so that two fast blades stop
            // each other instead of ending up crossed.
            .soft_ccd_prediction(0.6);
        let body = world.bodies.insert(body);
        let length = feel.blade.length;
        let shape = ColliderBuilder::new(shape(feel, length))
            .mass(feel.blade.weight)
            .friction(0.1)
            .restitution(feel.blade.bounce)
            .collision_groups(groups(feel));
        let collider = world.colliders.insert_with_parent(shape, body, &mut world.bodies);
        let hinge = joints::hinge(&mut world.joints, owner, body);
        Blade {
            body,
            collider,
            hinge,
            clash_pause: 0,
            charge: 0.0,
            snap: 0.0,
            length,
            length_before: length,
        }
    }

    pub fn start_frame(&mut self) {
        self.clash_pause = self.clash_pause.saturating_sub(1);
    }

    pub fn charge(&mut self, held: bool, feel: &Feel) -> Option<f32> {
        // It has to be all the way out before the next charge.
        if self.snap > 0.0 {
            return None;
        }
        if held {
            let step = 1.0 / f32::from(math::frames(feel.blade.charge_time).max(1));
            self.charge = (self.charge + step).min(1.0);
            return None;
        }
        self.snap = core::mem::take(&mut self.charge);
        (self.snap > 0.0).then_some(self.snap)
    }

    pub fn charged(&self) -> f32 {
        self.charge.max(self.snap)
    }

    pub fn pointing(&self, world: &World) -> Vec2 {
        let turn = world.bodies[self.body].rotation();
        Vec2::new(turn.re, turn.im)
    }

    /// Before every physics step: a charge pulls the blade in, and letting go
    /// snaps it out.
    fn change_length(&mut self, world: &mut World, feel: &Feel) {
        self.snap = (self.snap - STEP / feel.blade.snap_time).max(0.0);
        let pulled_in = self.charged() * (1.0 - feel.blade.charge_length);
        self.length_before = self.length;
        self.length = feel.blade.length * (1.0 - pulled_in);
        if self.length != self.length_before
            && let Some(collider) = world.colliders.get_mut(self.collider)
        {
            collider.set_shape(shape(feel, self.length));
        }
    }

    pub fn retune(&self, world: &mut World, feel: &Feel) {
        let Some(collider) = world.colliders.get_mut(self.collider) else { return };
        collider.set_shape(shape(feel, self.length));
        collider.set_mass(feel.blade.weight);
        collider.set_restitution(feel.blade.bounce);
        if collider.collision_groups() != group::LIMP_THING {
            collider.set_collision_groups(groups(feel));
        }
    }

    pub fn push(
        &mut self,
        world: &mut World,
        owner: RigidBodyHandle,
        aim: Vec2,
        grip: Option<Vec2>,
        feel: &Feel,
    ) {
        self.change_length(world, feel);
        let owner_weight = world.bodies[owner].mass();
        let pointing = self.pointing(world);
        let from = world.bodies[owner].translation();
        let reach = feel.blade.hold + self.length + 0.15;
        let aim = aim_with_room(world, from, aim, grip, reach);
        let missing = turn_with_room(world, from, pointing, aim, reach);
        let body = &mut world.bodies[self.body];

        // How hard the blade is to turn around the hinge. The spider moves a
        // little too, which makes it easier than around a fixed point.
        let weight = body.mass();
        let both = weight * owner_weight / (weight + owner_weight);
        let middle = feel.blade.hold + self.length / 2.0;
        let inertia = body.mass_properties().local_mprops.principal_inertia();
        let inertia = inertia + both * middle * middle;

        // Never turn faster than it can still brake, or it would swing past.
        let brake = 0.7 * feel.blade.strength / inertia;
        let most = feel.blade.turn_speed.min(libm::sqrtf(2.0 * brake * missing.abs()));
        let wanted = (missing * feel.blade.turn_snap).clamp(-most, most);
        let strongest = feel.blade.strength * STEP;
        let push = ((wanted - body.angvel()) * inertia).clamp(-strongest, strongest);
        body.apply_torque_impulse(push, true);
    }

    pub fn carry(&self, world: &mut World, change: Vec2) {
        let body = &mut world.bodies[self.body];
        body.set_linvel(body.linvel() + change, true);
    }

    pub fn fall(&mut self, world: &mut World) {
        world.joints.remove(self.hinge, true);
        if let Some(collider) = world.colliders.get_mut(self.collider) {
            collider.set_collision_groups(group::LIMP_THING);
            collider.set_friction(0.8);
        }
    }

    /// The handle and the tip.
    pub fn ends(&self, world: &World, feel: &Feel) -> [Vec2; 2] {
        self.ends_at(world, feel, self.length)
    }

    fn ends_at(&self, world: &World, feel: &Feel, length: f32) -> [Vec2; 2] {
        let along = self.pointing(world);
        let handle = world.bodies[self.body].translation() + along * feel.blade.hold;
        [handle, handle + along * length]
    }

    /// Where it was before the step and how fast it goes in it. A blade that
    /// snaps out stabs, so the tip gets that speed on top.
    pub fn motion(&self, world: &World, feel: &Feel) -> Motion {
        let body = &world.bodies[self.body];
        let [handle, tip] = self.ends_at(world, feel, self.length_before);
        let snap = self.pointing(world) * ((self.length - self.length_before) / STEP);
        Motion {
            handle,
            tip,
            handle_velocity: body.velocity_at_point(handle),
            tip_velocity: body.velocity_at_point(tip) + snap,
        }
    }
}

impl Motion {
    /// How fast the blade was going at a point between its ends.
    fn velocity_at(&self, share: f32) -> Vec2 {
        self.handle_velocity + (self.tip_velocity - self.handle_velocity) * share
    }
}

/// The direction closest to `aim` where the blade has room. Straight at a wall
/// that's closer than the blade is long, it would only get jammed, so it leans
/// aside. When both sides are equally far it leans away from the surface that
/// the spider holds.
fn aim_with_room(world: &World, from: Vec2, aim: Vec2, grip: Option<Vec2>, reach: f32) -> Vec2 {
    // Turn away from one wall after another, until nothing is in the way.
    let lean = |side: f32| {
        let mut direction = aim;
        for _ in 0..4 {
            let Some(wall) = world.first_solid(from, direction, reach * 0.98) else {
                return Some(direction);
            };
            let height = (from - wall.point).dot(wall.normal);
            let angle = libm::acosf((height / reach).clamp(-1.0, 1.0));
            direction = math::turned(-wall.normal, math::direction(side * angle));
        }
        None
    };
    match (lean(1.0), lean(-1.0)) {
        (Some(left), Some(right)) => {
            let bias = grip.map_or(0.0, |grip| 0.1 * (left - right).dot(grip));
            if left.dot(aim) + bias >= right.dot(aim) { left } else { right }
        }
        (Some(only), None) | (None, Some(only)) => only,
        (None, None) => aim,
    }
}

/// How far to turn, and which way round. Normally the short way, but not
/// through a floor or a wall when the long way is free.
fn turn_with_room(world: &World, from: Vec2, pointing: Vec2, aim: Vec2, reach: f32) -> f32 {
    let short = math::angle_between(pointing, aim);
    // A small turn has no long way that's worth it.
    if short.abs() < 1.0 {
        return short;
    }
    // The tightest spot on the way there.
    let room = |turn: f32| {
        const LOOKS: u8 = 8;
        let mut least = reach * 0.9;
        for look in 1..LOOKS {
            let part = turn * f32::from(look) / f32::from(LOOKS);
            let direction = math::turned(pointing, math::direction(part));
            if let Some(wall) = world.first_solid(from, direction, least) {
                least = wall.distance;
            }
        }
        least
    };
    let long = if short > 0.0 { short - TAU } else { short + TAU };
    if room(long) > room(short) { long } else { short }
}

/// A capsule that starts at the handle and points right, seen from the hinge.
fn shape(feel: &Feel, length: f32) -> SharedShape {
    let round = (feel.blade.width / 2.0).min(length / 2.0);
    let handle = Vec2::X * (feel.blade.hold + round);
    let tip = Vec2::X * (feel.blade.hold + length - round);
    SharedShape::capsule(handle, tip, round)
}

fn groups(feel: &Feel) -> InteractionGroups {
    if feel.blade.hits_walls { group::SOLID_BLADE } else { group::PASSING_BLADE }
}

/// How far along the line from `handle` to `tip` a point is, from 0 to 1.
fn share(handle: Vec2, tip: Vec2, point: Vec2) -> f32 {
    let along = tip - handle;
    ((point - handle).dot(along) / along.dot(along).max(1.0e-8)).clamp(0.0, 1.0)
}

pub fn clashes(
    world: &mut World,
    spiders: &mut [Spider],
    before: &Before,
    events: &mut Vec<EventKind>,
) {
    for a in 0..spiders.len() {
        for b in a + 1..spiders.len() {
            let (Weapon::Blade(blade_a), Weapon::Blade(blade_b)) =
                (&spiders[a].weapon, &spiders[b].weapon);
            let resting = blade_a.clash_pause > 0 || blade_b.clash_pause > 0;
            let limp = spiders[a].limp || spiders[b].limp;
            if limp || resting {
                continue;
            }
            let ends_a = blade_a.ends(world, &spiders[a].feel);
            let ends_b = blade_b.ends(world, &spiders[b].feel);
            let (at, gap) = closest(ends_a, ends_b);
            let widths = spiders[a].feel.blade.width + spiders[b].feel.blade.width;
            if gap > widths / 2.0 + 0.05 {
                continue;
            }
            let velocity = |i: usize, ends: [Vec2; 2]| {
                before.spiders[i].blade.velocity_at(share(ends[0], ends[1], at))
            };
            let speed = math::length(velocity(a, ends_a) - velocity(b, ends_b));
            if speed < spiders[a].feel.blade.clash_min.min(spiders[b].feel.blade.clash_min) {
                continue;
            }
            let apart = spiders[b].position(world) - spiders[a].position(world);
            let apart = math::unit_or(apart, Vec2::X);
            for (spider, away) in [(a, -apart), (b, apart)] {
                let spider = &mut spiders[spider];
                let pushed = spider.velocity(world) + away * spider.feel.blade.clash_push;
                spider.set_velocity(world, pushed);
                let Weapon::Blade(blade) = &mut spider.weapon;
                blade.clash_pause = CLASH_PAUSE;
            }
            events.push(EventKind::Clash { spiders: [a, b], at, speed });
        }
    }
}

/// Where two lines are closest to each other: the point halfway between them,
/// and how far apart they are there.
fn closest(a: [Vec2; 2], b: [Vec2; 2]) -> (Vec2, f32) {
    let (da, db) = (a[1] - a[0], b[1] - b[0]);
    let cross = da.x * db.y - da.y * db.x;
    if cross.abs() > 1.0e-6 {
        let gap = b[0] - a[0];
        let on_a = (gap.x * db.y - gap.y * db.x) / cross;
        let on_b = (gap.x * da.y - gap.y * da.x) / cross;
        if (0.0..=1.0).contains(&on_a) && (0.0..=1.0).contains(&on_b) {
            return (a[0] + da * on_a, 0.0);
        }
    }
    // They don't cross, so one of the four ends is the closest point.
    let pairs = [
        (a[0], math::closest_on_segment(b[0], b[1], a[0])),
        (a[1], math::closest_on_segment(b[0], b[1], a[1])),
        (b[0], math::closest_on_segment(a[0], a[1], b[0])),
        (b[1], math::closest_on_segment(a[0], a[1], b[1])),
    ];
    let mut best = pairs[0];
    for pair in pairs {
        if math::length(pair.0 - pair.1) < math::length(best.0 - best.1) {
            best = pair;
        }
    }
    ((best.0 + best.1) / 2.0, math::length(best.0 - best.1))
}

pub fn hits(world: &World, spiders: &[Spider], before: &Before) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (by, attacker) in spiders.iter().enumerate() {
        if attacker.limp {
            continue;
        }
        let Weapon::Blade(blade) = &attacker.weapon;
        let was = &before.spiders[by].blade;
        let [handle, tip] = blade.ends(world, &attacker.feel);
        for (target, victim) in spiders.iter().enumerate() {
            if target == by || !victim.can_be_hit() {
                continue;
            }
            let victim_was = &before.spiders[target];
            let victim_at = victim.position(world);
            // A little extra, because the physics keeps things from overlapping.
            let reach = victim.feel.body.radius + attacker.feel.blade.width / 2.0 + 0.03;

            // Look at a few moments during the step, so that nothing fast
            // slips through between the start and the end.
            let moved = math::length(tip - was.tip) + math::length(victim_at - victim_was.at);
            let looks = libm::ceilf(moved / 0.2).clamp(1.0, 16.0) as u32;
            let fastest = (1..=looks)
                .filter_map(|look| {
                    let time = look as f32 / looks as f32;
                    let handle = was.handle.lerp(handle, time);
                    let tip = was.tip.lerp(tip, time);
                    let victim_at = victim_was.at.lerp(victim_at, time);
                    let share = share(handle, tip, victim_at);
                    let at = handle + (tip - handle) * share;
                    let towards = victim_at - at;
                    if math::length(towards) > reach {
                        return None;
                    }
                    // Only speed towards the victim counts, so a blade that
                    // moves away or slides past does nothing.
                    let speed = (was.velocity_at(share) - victim_was.velocity)
                        .dot(math::unit_or(towards, Vec2::ZERO));
                    Some(Hit { by, target, at, speed })
                })
                .reduce(|best, hit| if hit.speed > best.speed { hit } else { best });
            if let Some(hit) = fastest
                && hit.speed >= attacker.feel.blade.knockout_speed
            {
                // Not through a wall.
                let way = hit.at - attacker.position(world);
                let distance = math::length(way);
                let way = math::unit_or(way, Vec2::X);
                if world.first_solid(attacker.position(world), way, distance).is_none() {
                    hits.push(hit);
                }
            }
        }
    }
    hits
}
