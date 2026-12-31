//! The blade: a real object on a hinge in the middle of the spider. It turns
//! towards the aim with limited strength, so another blade can block it or
//! knock it aside. Near a wall it leans over instead of getting jammed.
//!
//! Every weapon is held this way, so a pistol is a blade that doesn't cut: it
//! turns, flies and lies around the same, and only touches the map.

use super::{Before, Hit, Item};
use crate::data::BladeFeel;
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
    pub(crate) body: RigidBodyHandle,
    collider: ColliderHandle,
    /// To the spider that holds it.
    hinge: Option<ImpulseJointHandle>,
    /// How it handles. They're the values of the sword it was, whoever holds it.
    pub values: BladeFeel,
    /// How much is left of it, from 1 to 0. Clashes and knockouts wear it down, and
    /// it gets shorter with it.
    pub wear: f32,
    /// A sword cuts and clashes. A gun only touches the map when nobody holds it.
    pub cuts: bool,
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
    /// In the hand of `owner`, or lying around without one.
    pub fn new(
        world: &mut World,
        owner: Option<RigidBodyHandle>,
        at: Vec2,
        aim: Vec2,
        values: &BladeFeel,
        cuts: bool,
    ) -> Self {
        let body = RigidBodyBuilder::dynamic()
            .pose(Pose::from_parts(at, math::rotation_to(aim)))
            .can_sleep(false)
            .ccd_enabled(true)
            // Looks this far ahead, in meters, so that two fast blades stop
            // each other instead of ending up crossed.
            .soft_ccd_prediction(0.6);
        let body = world.bodies.insert(body);
        let length = values.length;
        let shape = ColliderBuilder::new(shape(values, length))
            .mass(values.weight)
            .restitution(values.bounce)
            .friction(if owner.is_some() { 0.1 } else { 0.8 })
            .collision_groups(if owner.is_some() {
                groups(values, cuts)
            } else {
                group::LIMP_THING
            });
        let collider = world.colliders.insert_with_parent(shape, body, &mut world.bodies);
        let hinge = owner.map(|owner| joints::hinge(&mut world.joints, owner, body));
        Blade {
            body,
            collider,
            hinge,
            values: values.clone(),
            wear: 1.0,
            cuts,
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

    pub fn charge(&mut self, held: bool) -> Option<f32> {
        // It has to be all the way out before the next charge.
        if self.snap > 0.0 {
            return None;
        }
        if held {
            let step = 1.0 / f32::from(math::frames(self.values.charge_time).max(1));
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
    fn change_length(&mut self, world: &mut World) {
        let values = &self.values;
        self.snap = (self.snap - STEP / values.snap_time).max(0.0);
        let pulled_in = self.charged() * (1.0 - values.charge_length);
        self.length_before = self.length;
        self.length = values.length * self.wear * (1.0 - pulled_in);
        if self.length != self.length_before
            && let Some(collider) = world.colliders.get_mut(self.collider)
        {
            collider.set_shape(shape(values, self.length));
        }
    }

    pub fn retune(&mut self, world: &mut World, values: &BladeFeel) {
        self.values = values.clone();
        let Some(collider) = world.colliders.get_mut(self.collider) else { return };
        collider.set_shape(shape(values, self.length));
        collider.set_mass(values.weight);
        collider.set_restitution(values.bounce);
        if self.hinge.is_some() {
            collider.set_collision_groups(groups(values, self.cuts));
        }
    }

    pub fn push(
        &mut self,
        world: &mut World,
        owner: RigidBodyHandle,
        aim: Vec2,
        grip: Option<Vec2>,
    ) {
        self.change_length(world);
        let feel = &self.values;
        let owner_weight = world.bodies[owner].mass();
        let pointing = self.pointing(world);
        let from = world.bodies[owner].translation();
        let reach = feel.hold + self.length + 0.15;
        let aim = aim_with_room(world, from, aim, grip, reach);
        let missing = turn_with_room(world, from, pointing, aim, reach);
        let body = &mut world.bodies[self.body];

        // How hard the blade is to turn around the hinge. The spider moves a
        // little too, which makes it easier than around a fixed point.
        let weight = body.mass();
        let both = weight * owner_weight / (weight + owner_weight);
        let middle = feel.hold + self.length / 2.0;
        let inertia = body.mass_properties().local_mprops.principal_inertia();
        let inertia = inertia + both * middle * middle;

        // Never turn faster than it can still brake, or it would swing past.
        let brake = 0.7 * feel.strength / inertia;
        let most = feel.turn_speed.min(libm::sqrtf(2.0 * brake * missing.abs()));
        let wanted = (missing * feel.turn_snap).clamp(-most, most);
        let strongest = feel.strength * STEP;
        let push = ((wanted - body.angvel()) * inertia).clamp(-strongest, strongest);
        body.apply_torque_impulse(push, true);
    }

    pub fn carry(&self, world: &mut World, change: Vec2) {
        let body = &mut world.bodies[self.body];
        body.set_linvel(body.linvel() + change, true);
    }

    /// Off the hinge: it falls or flies, and only the map stops it. A charge that
    /// pulled it in is over, so it's as long as it can be.
    pub fn let_go(&mut self, world: &mut World) {
        if let Some(hinge) = self.hinge.take() {
            world.take_apart(hinge);
        }
        (self.charge, self.snap) = (0.0, 0.0);
        self.length = self.values.length * self.wear;
        self.length_before = self.length;
        if let Some(collider) = world.colliders.get_mut(self.collider) {
            collider.set_shape(shape(&self.values, self.length));
            collider.set_collision_groups(group::LIMP_THING);
            collider.set_friction(0.8);
        }
    }

    /// In the hand of a spider, pointing where it aims.
    pub fn take_hold(
        &mut self,
        world: &mut World,
        owner: RigidBodyHandle,
        at: Vec2,
        aim: Vec2,
        velocity: Vec2,
    ) {
        let body = &mut world.bodies[self.body];
        body.set_position(Pose::from_parts(at, math::rotation_to(aim)), true);
        body.set_linvel(velocity, true);
        body.set_angvel(0.0, true);
        if let Some(collider) = world.colliders.get_mut(self.collider) {
            collider.set_collision_groups(groups(&self.values, self.cuts));
            collider.set_friction(0.1);
        }
        self.hinge = Some(joints::hinge(&mut world.joints, owner, self.body));
        self.length_before = self.length;
    }

    /// Thrown: it leaves from where it is, spinning.
    pub fn fly(&mut self, world: &mut World, velocity: Vec2, spin: f32) {
        let body = &mut world.bodies[self.body];
        body.set_linvel(velocity, true);
        body.set_angvel(spin, true);
    }

    /// Touches nothing, not even the map: stuck to something that moves it, or
    /// called back straight home.
    pub fn stick(&mut self, world: &mut World) {
        if let Some(collider) = world.colliders.get_mut(self.collider) {
            collider.set_collision_groups(InteractionGroups::none());
        }
    }

    /// Touches the map again: it falls, and the map stops it.
    pub fn unstick(&mut self, world: &mut World) {
        if let Some(collider) = world.colliders.get_mut(self.collider) {
            collider.set_collision_groups(group::LIMP_THING);
        }
    }

    /// How long it is now.
    pub fn length(&self) -> f32 {
        self.length
    }

    /// Takes this share of it away. Says whether that broke it.
    pub fn wear(&mut self, share: f32) -> bool {
        self.wear = (self.wear - share).max(0.0);
        self.wear < self.values.breaks
    }

    /// Broken: it touches nothing anymore and stays where it is.
    pub fn vanish(&mut self, world: &mut World) {
        if let Some(hinge) = self.hinge.take() {
            world.take_apart(hinge);
        }
        if let Some(collider) = world.colliders.get_mut(self.collider) {
            collider.set_collision_groups(InteractionGroups::none());
        }
        let body = &mut world.bodies[self.body];
        body.set_linvel(Vec2::ZERO, false);
        body.set_angvel(0.0, false);
        body.set_body_type(RigidBodyType::Fixed, false);
    }

    /// The handle and the tip.
    pub fn ends(&self, world: &World) -> [Vec2; 2] {
        self.ends_at(world, self.length)
    }

    fn ends_at(&self, world: &World, length: f32) -> [Vec2; 2] {
        let along = self.pointing(world);
        let handle = world.bodies[self.body].translation() + along * self.values.hold;
        [handle, handle + along * length]
    }

    /// Where it was before the step and how fast it goes in it. A blade that
    /// snaps out stabs, so the tip gets that speed on top.
    pub fn motion(&self, world: &World) -> Motion {
        let body = &world.bodies[self.body];
        let [handle, tip] = self.ends_at(world, self.length_before);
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
fn shape(feel: &BladeFeel, length: f32) -> SharedShape {
    let round = (feel.width / 2.0).min(length / 2.0);
    let handle = Vec2::X * (feel.hold + round);
    let tip = Vec2::X * (feel.hold + length - round);
    SharedShape::capsule(handle, tip, round)
}

fn groups(feel: &BladeFeel, cuts: bool) -> InteractionGroups {
    if !cuts {
        InteractionGroups::none()
    } else if feel.hits_walls {
        group::SOLID_BLADE
    } else {
        group::PASSING_BLADE
    }
}

/// How far along the line from `handle` to `tip` a point is, from 0 to 1.
fn share(handle: Vec2, tip: Vec2, point: Vec2) -> f32 {
    let along = tip - handle;
    ((point - handle).dot(along) / along.dot(along).max(1.0e-8)).clamp(0.0, 1.0)
}

/// Which spider swings an item and can hurt somebody with it: the one that holds
/// it, or the one that threw it while it flies.
fn wielder(item: &Item, spiders: &[Spider]) -> Option<usize> {
    if item.gone || !item.blade().cuts {
        return None;
    }
    match (item.holder, item.flight) {
        (Some(holder), _) => (!spiders[holder].limp).then_some(holder),
        (None, Some(flight)) => Some(flight.by),
        (None, None) => None,
    }
}

/// Two held blades that meet push their spiders apart. A held blade that meets
/// a thrown one stops it and bats it away. Says which items met.
pub fn clashes(
    world: &mut World,
    spiders: &mut [Spider],
    items: &mut [Item],
    before: &Before,
    events: &mut Vec<EventKind>,
) -> Vec<[usize; 2]> {
    let mut met = Vec::new();
    for a in 0..items.len() {
        for b in a + 1..items.len() {
            let (Some(by_a), Some(by_b)) =
                (wielder(&items[a], spiders), wielder(&items[b], spiders))
            else {
                continue;
            };
            let (blade_a, blade_b) = (items[a].blade(), items[b].blade());
            let held = (items[a].holder.is_some(), items[b].holder.is_some());
            let resting = blade_a.clash_pause > 0 || blade_b.clash_pause > 0;
            // Nobody fights their own sword, and two thrown ones fly through each other.
            if by_a == by_b || resting || held == (false, false) {
                continue;
            }
            let ends_a = blade_a.ends(world);
            let ends_b = blade_b.ends(world);
            let (at, gap) = closest(ends_a, ends_b);
            let widths = blade_a.values.width + blade_b.values.width;
            if gap > widths / 2.0 + 0.05 {
                continue;
            }
            let velocity = |i: usize, ends: [Vec2; 2]| {
                before.items[i].velocity_at(share(ends[0], ends[1], at))
            };
            let speed = math::length(velocity(a, ends_a) - velocity(b, ends_b));
            if speed < blade_a.values.clash_min.min(blade_b.values.clash_min) {
                continue;
            }
            if held == (true, true) {
                let apart = spiders[by_b].position(world) - spiders[by_a].position(world);
                let apart = math::unit_or(apart, Vec2::X);
                for (spider, away, item) in [(by_a, -apart, a), (by_b, apart, b)] {
                    let spider = &mut spiders[spider];
                    let pushed = spider.velocity(world) + away * items[item].values().clash_push;
                    spider.set_velocity(world, pushed);
                }
            } else {
                // The thrown one bounces off, back the way it came, and is harmless.
                let (thrown, holder) = if held.0 { (b, by_a) } else { (a, by_b) };
                items[thrown].flight = None;
                let body = items[thrown].blade().body;
                let away = math::unit_or(at - spiders[holder].position(world), Vec2::X);
                let speed = math::length(world.bodies[body].linvel()) * 0.4;
                world.bodies[body].set_linvel(away * speed, true);
            }
            for item in [a, b] {
                items[item].blade_mut().clash_pause = CLASH_PAUSE;
            }
            events.push(EventKind::Clash { spiders: [by_a, by_b], at, speed });
            met.push([a, b]);
        }
    }
    met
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

pub fn hits(world: &World, spiders: &[Spider], items: &[Item], before: &Before) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let Some(by) = wielder(item, spiders) else { continue };
        let blade = item.blade();
        let was = &before.items[i];
        let [handle, tip] = blade.ends(world);
        for (target, victim) in spiders.iter().enumerate() {
            if target == by || !victim.can_be_hit() {
                continue;
            }
            let victim_was = &before.spiders[target];
            let victim_at = victim.position(world);
            // A little extra, because the physics keeps things from overlapping.
            let reach = victim.feel.body.radius + blade.values.width / 2.0 + 0.03;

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
                    Some(Hit { by, target, at, speed, item: i })
                })
                .reduce(|best, hit| if hit.speed > best.speed { hit } else { best });
            let Some(hit) = fastest.filter(|hit| hit.speed >= blade.values.knockout_speed) else {
                continue;
            };
            // Not through a wall. A thrown one can't be behind one, because the map
            // stops it.
            let from = if item.holder.is_some() { spiders[by].position(world) } else { was.handle };
            let way = hit.at - from;
            let distance = math::length(way);
            let way = math::unit_or(way, Vec2::X);
            if item.holder.is_none() || world.first_solid(from, way, distance).is_none() {
                hits.push(hit);
            }
        }
    }
    hits
}
