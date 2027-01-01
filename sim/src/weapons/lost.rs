//! Weapons that ended up where nobody can get them. A held weapon goes through rock,
//! so it can be in the middle of it when somebody drops or throws it, and one that was
//! called back may be there when nobody waits for it anymore. The physics then
//! sometimes pushed it out on the wrong side of the outer walls.

use super::Item;
use crate::data::Map;
use crate::world::World;
use crate::{Vec2, math};
use rapier2d::math::Pose;

/// Deeper in the rock than this, in meters, the physics can't be trusted with it.
const TOO_DEEP: f32 = 0.2;

/// Before every physics step: a loose weapon with its middle in the rock comes out at
/// the nearest place, and lies along the surface there. One that fell out of the map
/// falls down once more where weapons appear.
pub fn bring_back(world: &mut World, items: &mut [Item], map: &Map) {
    for item in items {
        // One that's called back goes through everything on purpose.
        if !item.is_loose() || item.called_by.is_some() {
            continue;
        }
        let [handle, tip] = item.blade().ends(world);
        let middle = (handle + tip) * 0.5;
        let along = math::unit_or(tip - handle, Vec2::X);
        let (at, along) = if world.depth(middle) > TOO_DEEP {
            let gap = item.values().width / 2.0 + 0.05;
            let Some((at, normal)) = world.way_out(middle, map.room / 2.0, gap) else {
                continue;
            };
            let side = math::quarter_turn(normal);
            (at, if side.dot(along) < 0.0 { -side } else { side })
        } else if world.is_outside(middle) {
            (nearest_start(map, middle) + Vec2::Y * 2.5, along)
        } else {
            continue;
        };
        item.flight = None;
        // Its middle lands right there.
        let blade = item.blade();
        let from = at - along * (blade.values.hold + blade.length() / 2.0);
        let body = &mut world.bodies[blade.body];
        body.set_position(Pose::from_parts(from, math::rotation_to(along)), true);
        body.set_linvel(Vec2::ZERO, true);
        body.set_angvel(0.0, true);
    }
}

fn nearest_start(map: &Map, to: Vec2) -> Vec2 {
    let far = |at: &Vec2| math::length(*at - to);
    let nearer = |a, b| if far(&b) < far(&a) { b } else { a };
    map.spawns.iter().copied().reduce(nearer).unwrap_or(Vec2::ZERO)
}
