//! Light that falls on things and is stopped by walls.

use crate::paint::{Ink, Painter, towards};
use crate::walls::Walls;
use sim::Vec2;
use std::f32::consts::{PI, TAU};

/// A big lamp is made of this many.
const PARTS: u32 = 3;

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
        self.in_parts(walls, size, |at, rays| {
            painter.lamp(at, self.reach, self.ink.light().faded(1.0 / PARTS as f32), rays);
        });
    }

    /// Fills the air around it with its color, right on the screen and with the same
    /// shadows. That's for lights that everybody has to notice: in the light picture
    /// they'd mix with all others, and the air would turn white.
    pub fn fill(&self, painter: &mut Painter, walls: &Walls, size: f32) {
        self.in_parts(walls, size, |at, rays| {
            painter.fill(at, self.reach, self.ink.faded(1.0 / PARTS as f32), rays);
        });
    }

    fn in_parts(&self, walls: &Walls, size: f32, mut paint: impl FnMut(Vec2, &[Vec2])) {
        let mut rays = Vec::new();
        for part in 0..PARTS {
            let step = towards(part as f32 / PARTS as f32 * TAU + 0.5) * size;
            let at = self.at + step * walls.distance(self.at, step / size, size) / size;
            self.look_around(at, walls, &mut rays);
            paint(at, &rays);
        }
    }

    /// The same for one point of a longer lamp, whose other points already make
    /// the shadows soft.
    pub fn paint_point(&self, painter: &mut Painter, walls: &Walls) {
        let mut rays = Vec::new();
        self.look_around(self.at, walls, &mut rays);
        painter.lamp(self.at, self.reach, self.ink.light(), &rays);
    }

    /// `fill` for one point of a longer lamp.
    pub fn fill_point(&self, painter: &mut Painter, walls: &Walls) {
        let mut rays = Vec::new();
        self.look_around(self.at, walls, &mut rays);
        painter.fill(self.at, self.reach, self.ink, &rays);
    }

    /// How bright that air is at a place. `neon.wgsl` does the same.
    pub fn fills(&self, at: Vec2, walls: &Walls) -> f32 {
        let far = self.at.distance(at);
        let way = (at - self.at) / far.max(1.0e-3);
        let left = 1.0 - (far / self.reach).powi(2).min(1.0);
        if left <= 0.0 || walls.distance(self.at, way, far) < far - 0.05 {
            return 0.0;
        }
        let Ink(red, green, blue, _) = self.ink;
        left * left * red.max(green).max(blue)
    }

    /// What's left of it at a distance, as a share. `light.wgsl` does the same.
    pub fn strength_at(&self, far: f32) -> f32 {
        let far = (far / self.reach).powi(2).min(1.0);
        (1.0 - far).powi(2) / (1.0 + 9.0 * far)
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
        let solids = walls.around(at, self.reach);
        rays.clear();
        rays.extend(angles.iter().map(|angle| {
            let direction = towards(*angle);
            // A little further, so that light also reaches the wall itself.
            direction * Walls::distance_among(&solids, at, direction, self.reach)
        }));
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
