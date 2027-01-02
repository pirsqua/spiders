//! The grenade. It's held like a gun and never cuts. The attack button arms it,
//! and throwing it arms it too. Armed, it blows up after `fuse` seconds, wherever
//! it is: in the air, on the ground, still in the hand, or stuck to a blade it
//! touched. One that isn't armed is a weapon like any other: no blade picks it up, so
//! somebody can. A blast knocks out every spider it can reach, pushes everything
//! further away, and sets off other grenades near it. In lava it's simply gone.

use super::{Item, Kind};
use crate::data::{Arsenal, GrenadeRules};
use crate::event::EventKind;
use crate::lava::Lava;
use crate::spider::Spider;
use crate::world::World;
use crate::{Vec2, math};
use alloc::vec::Vec;
use rapier2d::math::Pose;
use serde::{Deserialize, Serialize};

/// Where on a blade a grenade sticks: how far along it, from 0 at the handle to 1
/// at the tip, and on which side.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stuck {
    pub item: usize,
    pub share: f32,
    pub side: f32,
}

/// Arms the grenade in the hand of `me`, if it isn't yet. Anything else stays as
/// it is.
pub fn arm(
    me: usize,
    item: usize,
    items: &mut [Item],
    arsenal: &Arsenal,
    events: &mut Vec<EventKind>,
) {
    if let Kind::Grenade { fuse: fuse @ None, by, .. } = &mut items[item].kind {
        *fuse = Some(math::frames(arsenal.grenade.fuse).max(1));
        *by = Some(me);
        events.push(EventKind::Armed { spider: me, item });
    }
}

/// The middle of a grenade.
pub fn middle(item: &Item, world: &World) -> Vec2 {
    let [handle, tip] = item.blade().ends(world);
    (handle + tip) * 0.5
}

pub fn radius(item: &Item) -> f32 {
    item.blade().values.width / 2.0
}

/// After the physics: an armed grenade that nobody holds sticks to a held blade it
/// touches. Nobody can grab one that's stuck, so one that isn't armed never does.
pub fn stick(world: &mut World, items: &mut [Item], events: &mut Vec<EventKind>) {
    for i in 0..items.len() {
        let item = &items[i];
        if !matches!(item.kind, Kind::Grenade { fuse: Some(_), .. }) || !item.is_loose() {
            continue;
        }
        let at = middle(item, world);
        let reach = radius(item);
        let found = items.iter().enumerate().find_map(|(j, blade)| {
            if j == i || blade.gone || blade.holder.is_none() || !blade.cuts() {
                return None;
            }
            let [handle, tip] = blade.blade().ends(world);
            let touch = reach + blade.blade().values.width / 2.0;
            let nearest = math::closest_on_segment(handle, tip, at);
            if math::length(at - nearest) > touch {
                return None;
            }
            let along = tip - handle;
            let share = (nearest - handle).dot(along) / along.dot(along).max(1.0e-6);
            let side = if along.perp_dot(at - handle) >= 0.0 { 1.0 } else { -1.0 };
            Some(Stuck { item: j, share, side })
        });
        if let Some(stuck) = found {
            let grenade = &mut items[i];
            if let Kind::Grenade { stuck: place, .. } = &mut grenade.kind {
                *place = Some(stuck);
            }
            grenade.flight = None;
            grenade.called_by = None;
            grenade.blade_mut().stick(world);
            events.push(EventKind::Stuck { item: i, on: stuck.item });
            follow(world, items);
        }
    }
}

/// Every stuck grenade goes where its blade is now. One whose blade is gone falls
/// off.
pub fn follow(world: &mut World, items: &mut [Item]) {
    for i in 0..items.len() {
        let Kind::Grenade { stuck: Some(stuck), .. } = items[i].kind else { continue };
        let blade = &items[stuck.item];
        if blade.gone {
            if let Kind::Grenade { stuck: place, .. } = &mut items[i].kind {
                *place = None;
            }
            items[i].blade_mut().unstick(world);
            continue;
        }
        let [handle, tip] = blade.blade().ends(world);
        let along = math::unit_or(tip - handle, Vec2::X);
        let out = math::quarter_turn(along) * stuck.side;
        let touch = radius(&items[i]) + blade.blade().values.width / 2.0;
        let at = handle + (tip - handle) * stuck.share + out * touch;
        let grenade = items[i].blade();
        // Its body turns with the blade, so its middle lands right there.
        let reach = grenade.values.hold + grenade.length() / 2.0;
        let body = &mut world.bodies[grenade.body];
        body.set_position(Pose::from_parts(at - along * reach, math::rotation_to(along)), true);
        body.set_linvel(Vec2::ZERO, true);
        body.set_angvel(0.0, true);
    }
}

/// A grenade that nobody holds and that fell into lava is gone, without a blast.
pub fn sink(
    world: &mut World,
    spiders: &mut [Spider],
    items: &mut [Item],
    lava: &Lava,
    events: &mut Vec<EventKind>,
) {
    for i in 0..items.len() {
        let item = &items[i];
        if !matches!(item.kind, Kind::Grenade { .. }) || item.gone || item.holder.is_some() {
            continue;
        }
        let at = middle(item, world);
        if lava.depth(at, radius(item)) > 0.0 {
            super::vanish(i, at, spiders, items, world, events);
        }
    }
}

/// Every grenade whose fuse ran out blows up. Says who was knocked out, and by
/// whom.
pub fn blasts(
    world: &mut World,
    spiders: &mut [Spider],
    items: &mut [Item],
    rules: &GrenadeRules,
    events: &mut Vec<EventKind>,
) -> Vec<(usize, Option<usize>)> {
    let mut out = Vec::new();
    for i in 0..items.len() {
        let Kind::Grenade { fuse: Some(0), by, .. } = items[i].kind else { continue };
        if items[i].gone {
            continue;
        }
        let at = middle(&items[i], world);
        let holder = items[i].holder;
        items[i].disappear(world);
        super::forget(i, holder, spiders, items);
        events.push(EventKind::Blast { item: i, at, by, reach: rules.reach });
        for (target, spider) in spiders.iter_mut().enumerate() {
            if spider.limp {
                continue;
            }
            let there = spider.position(world);
            let far = math::length(there - at);
            if far > rules.push || !sees(world, at, there) {
                continue;
            }
            if far <= rules.reach && spider.can_be_hit() {
                // Whoever blows themselves up has nobody else to thank.
                out.push((target, by.filter(|&by| by != target)));
            } else {
                let away = math::unit_or(there - at, Vec2::Y);
                let speed = rules.push_speed * (1.0 - far / rules.push);
                let pushed = spider.velocity(world) + away * speed;
                spider.change_velocity(world, &*items, pushed);
            }
        }
        for (j, item) in items.iter_mut().enumerate() {
            if item.gone || j == i {
                continue;
            }
            let there = middle(item, world);
            let far = math::length(there - at);
            if far > rules.push || !sees(world, at, there) {
                continue;
            }
            // Other grenades go off a moment later, so a chain can be seen.
            if far <= rules.reach
                && let Kind::Grenade { fuse, by: theirs, .. } = &mut item.kind
            {
                let soon = math::frames(rules.chain).max(1);
                *fuse = Some(fuse.map_or(soon, |left| left.min(soon)));
                *theirs = theirs.or(by);
            }
            if item.is_loose() {
                let away = math::unit_or(there - at, Vec2::Y);
                let speed = rules.push_speed * (1.0 - far / rules.push);
                item.blade().carry(world, away * speed);
            }
        }
    }
    out
}

/// Nothing solid between a blast and this point.
fn sees(world: &World, at: Vec2, to: Vec2) -> bool {
    let far = math::length(to - at);
    far < 1.0e-3 || world.first_solid(at, (to - at) / far, far).is_none()
}
