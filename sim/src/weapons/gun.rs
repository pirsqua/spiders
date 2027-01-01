//! Shots from a gun. A shot is a point that flies straight, so that it can be seen
//! coming. It goes through every spider in its way, bounces off walls a few times
//! and off a held sword always, and that sword's spider owns it from then on.

use super::{Arms, Item, Kind};
use crate::event::EventKind;
use crate::spider::Spider;
use crate::world::World;
use crate::{STEP, Vec2, math};
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct Shot {
    pub at: Vec2,
    pub velocity: Vec2,
    /// Who it belongs to: who shot it, or whose sword sent it back. It never hurts them.
    pub by: usize,
    /// How much further it may fly, in meters.
    pub left: f32,
    pub bounces: u8,
    /// The sword it last bounced off, so it doesn't meet it again at once.
    off: Option<usize>,
}

/// One spider hit by a shot.
pub struct ShotHit {
    pub by: usize,
    pub target: usize,
    pub at: Vec2,
    pub speed: f32,
}

/// Fires the gun in the hand of `me`, if it may. The spider flies back, and an
/// empty gun is gone.
pub fn fire(
    me: usize,
    item: usize,
    spiders: &mut [Spider],
    items: &mut [Item],
    arms: Arms,
    world: &mut World,
    events: &mut Vec<EventKind>,
) {
    let Arms { arsenal, shots } = arms;
    let rules = match items[item].kind {
        Kind::Shotgun { .. } => &arsenal.shotgun,
        _ => &arsenal.pistol,
    };
    let Some((shots_left, wait)) = items[item].kind.gun_mut() else { return };
    if *wait > 0 || *shots_left == 0 {
        return;
    }
    *shots_left -= 1;
    *wait = math::frames(rules.wait);
    let empty = *shots_left == 0;
    let blade = items[item].blade();
    let towards = blade.pointing(world);
    let muzzle = blade.ends(world)[1];
    let at = spiders[me].position(world);
    // Spread evenly over the cone, the middle ones a little faster, so that a
    // blast flies as a blob that widens and not as a thin arc.
    let count = rules.pellets.max(1);
    for i in 0..count {
        let share = if count == 1 { 0.5 } else { f32::from(i) / f32::from(count - 1) };
        let turn = (share - 0.5) * rules.spread.to_radians();
        let way = math::turned(towards, math::direction(turn));
        let middle = 1.0 - (share - 0.5).abs();
        let speed = rules.speed * (0.85 + 0.15 * middle);
        shots.push(Shot {
            at: muzzle,
            velocity: way * speed,
            by: me,
            left: rules.range,
            bounces: rules.bounces,
            off: None,
        });
    }
    let kicked = spiders[me].velocity(world) - towards * rules.kick;
    spiders[me].change_velocity(world, items, kicked);
    events.push(EventKind::Shot { spider: me, at: muzzle, towards, pellets: count });
    if empty {
        super::vanish(item, at, spiders, items, world, events);
    }
}

/// Moves every shot along by one physics step. Says whom they hit.
pub fn fly(
    world: &World,
    spiders: &[Spider],
    items: &mut [Item],
    shots: &mut Vec<Shot>,
    events: &mut Vec<EventKind>,
) -> Vec<ShotHit> {
    let mut hits = Vec::new();
    for shot in shots.iter_mut() {
        let step = shot.velocity * STEP;
        let far = math::length(step).min(shot.left);
        let towards = math::unit_or(step, Vec2::X);
        let wall = world.first_solid(shot.at, towards, far);
        let sword = first_sword(shot, towards, far, items, world);
        let stop = match (wall, sword) {
            (Some(wall), Some((_, distance, _))) => wall.distance.min(distance),
            (Some(wall), None) => wall.distance,
            (None, Some((_, distance, _))) => distance,
            (None, None) => far,
        };
        // A shot sets off every grenade it passes, at once, as in SpiderHeck.
        for item in items.iter_mut() {
            if item.gone {
                continue;
            }
            let center = super::grenade::middle(item, world);
            let reach = super::grenade::radius(item);
            if let Kind::Grenade { fuse, by, .. } = &mut item.kind {
                let along = (center - shot.at).dot(towards).clamp(0.0, stop);
                if math::length(center - (shot.at + towards * along)) <= reach {
                    *fuse = Some(1);
                    *by = Some(shot.by);
                }
            }
        }
        for (target, spider) in spiders.iter().enumerate() {
            if target == shot.by || !spider.can_be_hit() {
                continue;
            }
            let center = spider.position(world);
            let along = (center - shot.at).dot(towards).clamp(0.0, stop);
            let nearest = shot.at + towards * along;
            if math::length(center - nearest) <= spider.feel.body.radius {
                let speed = math::length(shot.velocity);
                hits.push(ShotHit { by: shot.by, target, at: nearest, speed });
            }
        }
        match (wall, sword) {
            (_, Some((item, distance, normal)))
                if wall.is_none_or(|it| distance <= it.distance) =>
            {
                shot.at += towards * distance;
                shot.velocity = mirrored(shot.velocity, normal);
                shot.by = items[item].holder.unwrap_or(shot.by);
                shot.off = Some(item);
                events.push(EventKind::ShotBounced { at: shot.at, off_sword: true });
            }
            (Some(wall), _) => {
                shot.at += towards * wall.distance + wall.normal * 0.01;
                if shot.bounces == 0 {
                    shot.left = 0.0;
                    events.push(EventKind::ShotEnded { at: shot.at });
                } else {
                    shot.bounces -= 1;
                    shot.velocity = mirrored(shot.velocity, wall.normal);
                    shot.off = None;
                    events.push(EventKind::ShotBounced { at: shot.at, off_sword: false });
                }
            }
            _ => {
                shot.at += towards * far;
                shot.left -= far;
                if shot.left <= 0.0 {
                    events.push(EventKind::ShotEnded { at: shot.at });
                }
            }
        }
    }
    shots.retain(|shot| shot.left > 0.0);
    hits
}

/// The nearest held sword on the way: which item, how far, and which way its side
/// faces the shot.
fn first_sword(
    shot: &Shot,
    towards: Vec2,
    far: f32,
    items: &[Item],
    world: &World,
) -> Option<(usize, f32, Vec2)> {
    let mut nearest: Option<(usize, f32, Vec2)> = None;
    for (i, item) in items.iter().enumerate() {
        let blade = item.blade();
        if item.holder.is_none() || item.gone || !blade.cuts || shot.off == Some(i) {
            continue;
        }
        let [handle, tip] = blade.ends(world);
        let along = tip - handle;
        let side = math::unit_or(Vec2::new(-along.y, along.x), Vec2::Y);
        // Where the line of the shot crosses the line of the sword.
        let across = towards.dot(side);
        if across.abs() < 1.0e-4 {
            continue;
        }
        let distance = (handle - shot.at).dot(side) / across;
        let crossing = shot.at + towards * distance;
        let share = (crossing - handle).dot(along) / along.dot(along).max(1.0e-6);
        let is_closer = nearest.is_none_or(|(_, best, _)| distance < best);
        if (0.0..=far).contains(&distance) && (0.0..=1.0).contains(&share) && is_closer {
            let normal = if across > 0.0 { -side } else { side };
            nearest = Some((i, distance, normal));
        }
    }
    nearest
}

fn mirrored(velocity: Vec2, normal: Vec2) -> Vec2 {
    velocity - normal * (2.0 * velocity.dot(normal))
}
