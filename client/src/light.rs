//! Light that falls on things and is stopped by walls.

use crate::paint::{Ink, Painter};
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
    /// What's left of it at a distance, from 1 down to 0.
    fn share(&self, distance: f32) -> f32 {
        let far = (distance / self.reach).min(1.0);
        (1.0 - far * far).powi(2)
    }

    /// Paints the light in the air around it, with real shadows: it only gets
    /// as far as the walls let it.
    pub fn paint(&self, painter: &mut Painter, walls: &Walls, strength: f32) {
        // Look in every direction, and closely to both sides of each corner,
        // so that the edges of a shadow are sharp and don't jump around.
        let mut angles: Vec<f32> = (0..48).map(|i| i as f32 / 48.0 * TAU - PI).collect();
        for corner in &walls.corners {
            let apart = *corner - self.at;
            if apart.length() < self.reach {
                let angle = apart.y.atan2(apart.x);
                angles.extend([angle - 0.0008, angle, angle + 0.0008]);
            }
        }
        angles.sort_by(f32::total_cmp);
        let rays: Vec<Vec2> = angles
            .iter()
            .map(|angle| {
                let direction = Vec2::new(angle.cos(), angle.sin());
                direction * walls.distance(self.at, direction, self.reach)
            })
            .collect();
        let ink = self.ink.light().faded(strength);
        for (near, far) in [(0.0, 0.25), (0.25, 0.6), (0.6, 1.0)] {
            painter.band(rays.iter().chain(rays.first()).map(|ray| {
                [near, far].map(|out| {
                    let ray = *ray * out;
                    (self.at + ray, ink.faded(self.share(ray.length())))
                })
            }));
        }
    }
}

/// All light that reaches a point. `out` is which way a surface there faces.
pub fn falling_on(lights: &[Light], walls: &Walls, at: Vec2, out: Option<Vec2>) -> Ink {
    let mut sum = Ink::default();
    for light in lights {
        let apart = light.at - at;
        let distance = apart.length();
        if distance >= light.reach {
            continue;
        }
        // A surface gets the most from straight ahead, and nothing from behind.
        let facing = out.map_or(1.0, |out| {
            let straight = (apart.dot(out) / distance.max(0.05)).clamp(0.0, 1.0);
            if apart.dot(out) > 0.0 { 0.35 + 0.65 * straight } else { 0.0 }
        });
        let start = at + out.unwrap_or(Vec2::ZERO) * 0.03;
        if facing > 0.0 && walls.is_clear(start, light.at) {
            sum = sum.plus(light.ink.faded(light.share(distance) * facing));
        }
    }
    sum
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
        let light = [Light { at: Vec2::new(-3.0, 0.0), ink: Ink(1.0, 0.0, 0.0, 1.0), reach: 8.0 }];
        let red = |x, out| falling_on(&light, &walls, Vec2::new(x, 0.0), out).0;
        assert!(red(-2.0, None) > 0.8);
        assert!(red(-0.5, Some(-Vec2::X)) > 0.5);
        // Behind the wall, and on its far side.
        assert_eq!(red(2.0, None), 0.0);
        assert_eq!(red(0.5, Some(Vec2::X)), 0.0);
        // Too far away.
        assert_eq!(red(-12.0, None), 0.0);
    }
}
