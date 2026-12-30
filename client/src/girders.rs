//! What the islands of a map hang on: old girders, up to the next wall above.
//! They're only a picture behind the fight. Nobody can stand on them and no web
//! sticks to them, so they stay darker than any edge that counts.

use crate::paint::{Ink, Painter};
use crate::scenery::Tie;
use crate::tunnel::Tunnels;
use crate::walls::Walls;
use sim::{SolidView, Vec2};

/// Only boxes this long hang on something, in meters.
const LONG: f32 = 4.0;
/// How long a girder can be. Nobody would believe a shorter or a longer one.
const REACH: std::ops::Range<f32> = 2.5..26.0;
/// They hang at least this far apart.
const APART: f32 = 5.0;
/// Half its width.
const HALF: f32 = 0.26;

/// Where each girder begins, on top of an island, and where it ends.
pub fn hang(walls: &Walls, tunnels: &Tunnels, room: Vec2) -> Vec<[Vec2; 2]> {
    let mut girders: Vec<[Vec2; 2]> = Vec::new();
    for solid in &walls.solids {
        let inside = solid.at.abs().cmplt(room / 2.0).all();
        if !inside || solid.half_size.x * 2.0 < LONG || solid.right.y.abs() > 0.4 {
            continue;
        }
        let out = if solid.at.x.abs() < 1.0 { 0.0 } else { solid.at.x.signum() };
        for (place, lean) in [(-0.45, -0.10), (0.45, 0.10)] {
            let start = top(solid, place);
            // The box may be hidden inside its island, or its neighbor hangs already.
            let is_taken = girders.iter().any(|[from, _]| from.distance(start) < APART);
            let is_free = |at: Vec2| walls.surface_around(at).is_none() && !tunnels.holds(at);
            if is_taken || !is_free(start + Vec2::Y * 0.1) {
                continue;
            }
            let way = Vec2::new(lean + out * 0.06, 1.0).normalize();
            let far = walls.distance(start + way * 0.1, way, REACH.end);
            if REACH.contains(&far) && far < REACH.end - 0.1 {
                girders.push([start - way * 0.1, start + way * (far + 0.15)]);
            }
        }
    }
    girders
}

fn top(solid: &SolidView, place: f32) -> Vec2 {
    let up = Vec2::new(-solid.right.y, solid.right.x);
    solid.at + solid.right * place * solid.half_size.x + up * solid.half_size.y
}

pub fn paint(ties: &[[Vec2; 2]], tie: Tie, painter: &mut Painter) {
    match tie {
        Tie::Girder(steel) => paint_girders(ties, steel.pure(), painter),
        Tie::Rope(steel) => paint_ropes(ties, steel.pure(), painter),
    }
}

/// Two thin ropes with a clamp around them now and then, and a wheel at the top.
fn paint_ropes(ropes: &[[Vec2; 2]], ink: Ink, painter: &mut Painter) {
    for [from, to] in ropes {
        let along = (*to - *from).normalize_or_zero();
        let side = Vec2::new(along.y, -along.x);
        for side in [side * 0.10, side * -0.10] {
            painter.taper(*from + side * 2.2, *to + side, 0.05, 0.05, ink);
        }
        let clamps = (from.distance(*to) / 3.4) as i32;
        for i in 1..=clamps {
            painter.block(*from + along * 3.4 * i as f32, Vec2::new(0.20, 0.07), side, ink);
        }
        painter.circle(*to - along * 0.45, 0.34, ink);
        painter.block(*from + along * 0.12, Vec2::new(0.42, 0.14), side, ink);
    }
}

/// Two bars, and a zigzag between them.
fn paint_girders(girders: &[[Vec2; 2]], ink: Ink, painter: &mut Painter) {
    for [from, to] in girders {
        let far = from.distance(*to);
        let along = (*to - *from) / far;
        let side = Vec2::new(along.y, -along.x) * HALF;
        for side in [side, -side] {
            painter.taper(*from + side, *to + side, 0.09, 0.09, ink);
        }
        let steps = (far / (HALF * 3.4)).round().max(2.0) as i32;
        let point = |i: i32| {
            let side = if i % 2 == 0 { side } else { -side };
            from.lerp(*to, i as f32 / steps as f32) + side
        };
        for i in 0..steps {
            painter.taper(point(i), point(i + 1), 0.06, 0.06, ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_island_hangs_from_what_is_above_it() {
        let solid = |at: Vec2, half_size: Vec2| SolidView { at, half_size, right: Vec2::X };
        let room = Vec2::new(40.0, 20.0);
        let ceiling = solid(Vec2::new(0.0, 11.0), Vec2::new(20.0, 1.0));
        let island = solid(Vec2::ZERO, Vec2::new(6.0, 1.0));
        let small = solid(Vec2::new(12.0, 0.0), Vec2::new(1.0, 1.0));
        let girders = hang(&Walls::new(&[ceiling, island, small], room), &Tunnels::default(), room);
        assert_eq!(girders.len(), 2, "{girders:?}");
        for [from, to] in girders {
            assert!((0.8..1.0).contains(&from.y) && (10.0..10.4).contains(&to.y), "{from} {to}");
        }
        // With nothing above, nothing hangs.
        assert!(hang(&Walls::new(&[island], room), &Tunnels::default(), room).is_empty());
    }
}
