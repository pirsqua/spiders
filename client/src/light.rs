//! Light that falls on things and is stopped by walls.

use crate::paint::{Ink, Painter, towards};
use crate::walls::Walls;
use sim::Vec2;
use std::f32::consts::{PI, TAU};

#[derive(Copy, Clone, Debug)]
pub struct Light {
    pub at: Vec2,
    /// Color and brightness right next to it.
    pub ink: Ink,
    /// Beyond this it lights nothing, in meters.
    pub reach: f32,
}

impl Light {
    /// Paints it into the light picture, with real shadows: it only gets as far
    /// as the walls let it. `size` is how big the lamp itself is. A big one
    /// throws soft shadows, because each part of it sees around corners a bit
    /// differently.
    pub fn paint(&self, painter: &mut Painter, walls: &Walls, size: f32) {
        const PARTS: u32 = 3;
        let mut rays = Vec::new();
        for part in 0..PARTS {
            let step = towards(part as f32 / PARTS as f32 * TAU + 0.5) * size;
            let at = self.at + step * walls.distance(self.at, step / size, size) / size;
            self.look_around(at, walls, &mut rays);
            painter.lamp(at, self.reach, self.ink.light().faded(1.0 / PARTS as f32), &rays);
        }
    }

    /// Looks in every direction, and closely to both sides of each corner, so
    /// that the edges of a shadow are sharp and don't jump around.
    fn look_around(&self, at: Vec2, walls: &Walls, rays: &mut Vec<Vec2>) {
        let mut angles: Vec<f32> = (0..32).map(|i| i as f32 / 32.0 * TAU - PI).collect();
        for corner in &walls.corners {
            let apart = *corner - at;
            if apart.length() < self.reach {
                let angle = apart.y.atan2(apart.x);
                angles.extend([angle - 0.0008, angle, angle + 0.0008]);
            }
        }
        angles.sort_by(f32::total_cmp);
        rays.clear();
        rays.extend(angles.iter().map(|angle| {
            let direction = towards(*angle);
            // A little further, so that light also reaches the wall itself.
            direction * walls.distance(at, direction, self.reach)
        }));
    }
}

/// Moonlight through a window: a wide beam in one direction, stopped by walls.
pub struct Moonbeam {
    pub from: Vec2,
    pub towards: Vec2,
    pub half_width: f32,
    pub ink: Ink,
}

impl Moonbeam {
    pub fn paint(&self, painter: &mut Painter, walls: &Walls, length: f32) {
        const STRIPS: u32 = 36;
        // Slightly different directions make the edges of shadows softer the
        // further they are from what throws them.
        for lean in [-0.022, 0.0, 0.022f32] {
            let along =
                (self.towards + Vec2::new(-self.towards.y, self.towards.x) * lean).normalize();
            let across = Vec2::new(-along.y, along.x) * self.half_width;
            let ray = |i: u32| {
                let share = i as f32 / STRIPS as f32 * 2.0 - 1.0;
                let start = self.from + across * share;
                let far = if walls.surface_around(start).is_some() {
                    0.0
                } else {
                    walls.distance(start, along, length)
                };
                (start, far, share)
            };
            for i in 0..STRIPS {
                let ((a, far_a, share), (b, far_b, _)) = (ray(i), ray(i + 1));
                // The window has a cross in it.
                if share.abs() < 0.04 || (0.93..).contains(&share.abs()) {
                    continue;
                }
                let fade = |far: f32| 0.30 + 0.55 * (far / length).min(1.0);
                painter.sunbeam(
                    [
                        (a, fade(0.0)),
                        (b, fade(0.0)),
                        (b + along * far_b, fade(far_b)),
                        (a + along * far_a, fade(far_a)),
                    ],
                    self.ink.light().faded(1.0 / 3.0),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::SolidView;

    #[test]
    fn a_wall_throws_a_shadow() {
        let half_size = Vec2::new(0.5, 3.0);
        let solid = SolidView { at: Vec2::ZERO, half_size, right: Vec2::X };
        let walls = Walls::new(&[solid], Vec2::new(20.0, 20.0));
        let light = Light { at: Vec2::new(-3.0, 0.0), ink: Ink(1.0, 0.0, 0.0, 1.0), reach: 8.0 };
        let mut rays = Vec::new();
        light.look_around(light.at, &walls, &mut rays);
        let end = |angle: f32| {
            let near = |ray: &&Vec2| (ray.y.atan2(ray.x) - angle).abs();
            rays.iter().min_by(|a, b| near(a).total_cmp(&near(b))).unwrap().length()
        };
        // Straight at the wall it stops, and past its corner it goes on.
        assert!((end(0.0) - 2.5).abs() < 0.05);
        assert!((end(1.3) - 8.0).abs() < 0.05);
        assert!((end(3.1) - 8.0).abs() < 0.05);
    }
}
