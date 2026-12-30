//! Small lamps under the platforms. Each one throws a soft cone of colored light
//! into the dusk behind the fight, and lights up the edges near it.

use crate::light::Light;
use crate::paint::{Ink, Painter, towards};
use crate::tunnel::Tunnels;
use crate::walls::Walls;
use sim::Vec2;

/// How far a cone gets, in meters, and how wide it opens to each side.
const REACH: f32 = 9.5;
const OPEN: f32 = 0.66;
/// Only platforms with this much room below them get one, in meters of length.
const LONG: f32 = 5.0;

pub struct Lamp {
    at: Vec2,
    /// The angle in which it shines.
    angle: f32,
    ink: Ink,
}

impl Lamp {
    /// One lamp for a short platform and two for a long one. Slopes and the
    /// outer walls have none, and a tunnel has its own. `inks` are for a short platform
    /// and for a long one.
    pub fn under_platforms(
        walls: &Walls,
        tunnels: &Tunnels,
        room: Vec2,
        inks: [Ink; 2],
    ) -> Vec<Lamp> {
        let mut lamps = Vec::new();
        for solid in &walls.solids {
            let inside = solid.at.abs().cmplt(room / 2.0).all();
            let long = solid.half_size.x * 2.0;
            if !inside || long < LONG || solid.right.y.abs() > 0.2 {
                continue;
            }
            // They lean away from the middle of the room, or of a long platform.
            let two: &[f32] = &[-0.62, 0.62];
            let one: &[f32] = if solid.at.x < 0.0 { &[0.30] } else { &[-0.30] };
            let (places, ink) = if long > 7.0 { (two, inks[1]) } else { (one, inks[0]) };
            for place in places {
                let up = Vec2::new(-solid.right.y, solid.right.x);
                let below = solid.right * place * solid.half_size.x - up * solid.half_size.y;
                let at = solid.at + below;
                // Some boxes stick in the floor, or in the next box of their island.
                let front = at - up * 0.1;
                let is_free = front.abs().cmplt(room / 2.0).all()
                    && walls.surface_around(front).is_none()
                    && !tunnels.holds(front);
                if is_free {
                    let lean = 0.32 * place.signum();
                    lamps.push(Lamp { at, angle: lean - 1.571, ink });
                }
            }
        }
        lamps
    }

    /// One that hangs right here and shines straight down.
    pub fn down(at: Vec2, ink: Ink) -> Lamp {
        Lamp { at, angle: -1.571, ink }
    }

    pub fn light(&self) -> Light {
        let at = self.at + towards(self.angle) * 0.35;
        Light { at, ink: self.ink.bright(1.1), reach: 7.0 }
    }

    /// The cone, stopped by whatever stands in it, and the lamp itself.
    pub fn paint_cone(&self, painter: &mut Painter, walls: &Walls) {
        const RAYS: i32 = 56;
        const RINGS: i32 = 10;
        let start = self.at + towards(self.angle) * 0.05;
        let ray = |i: i32| {
            let share = i as f32 / RAYS as f32 * 2.0 - 1.0;
            let way = towards(self.angle + share * OPEN);
            (way, walls.distance(start, way, REACH), (1.0 - share * share).powf(2.6))
        };
        let spot = |(way, far, strong): (Vec2, f32, f32), ring: i32| {
            let out = far * (ring as f32 / RINGS as f32).powf(1.5);
            let left = 1.0 - out / REACH;
            (start + way * out, self.ink.light().faded(0.32 * strong * left * left))
        };
        for i in 0..RAYS {
            let (one, other) = (ray(i), ray(i + 1));
            painter.band((0..=RINGS).map(|ring| [spot(one, ring), spot(other, ring)]));
        }
        painter.glow(self.at, 0.5, self.ink.bright(0.8));
        let bulb = Ink(0.8, 0.8, 1.0, 1.0).mix(self.ink, 0.3).bright(1.6);
        painter.orb(self.at, Vec2::new(0.11, 0.06), Vec2::X, bulb, bulb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::SolidView;

    #[test]
    fn lamps_hang_under_level_platforms_inside_the_room() {
        let solid = |at: Vec2, half_size: Vec2, right: Vec2| SolidView { at, half_size, right };
        let solids = [
            solid(Vec2::ZERO, Vec2::new(4.0, 0.35), Vec2::X),
            solid(Vec2::new(-9.0, 2.0), Vec2::new(2.75, 0.35), Vec2::X),
            solid(Vec2::new(9.0, 2.0), Vec2::new(2.75, 0.35), towards(0.5)),
            solid(Vec2::new(0.0, 11.0), Vec2::new(18.0, 1.0), Vec2::X),
        ];
        let room = Vec2::new(36.0, 20.0);
        let lamps = Lamp::under_platforms(
            &Walls::new(&solids, room),
            &Tunnels::default(),
            room,
            [Ink::default(); 2],
        );
        let places: Vec<Vec2> = lamps.iter().map(|lamp| lamp.at).collect();
        assert_eq!(places.len(), 3, "{places:?}");
        assert!(places[..2].iter().all(|at| at.y == -0.35));
        assert_eq!(places[2].y, 1.65);
    }
}
