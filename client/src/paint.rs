//! A tiny drawing kit: it turns shapes into colored triangles. Everything on
//! screen except text goes through here, in the order it's painted.

use sim::Vec2;

/// Red, green, blue and how solid it is, each from 0 to 1.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Ink(pub f32, pub f32, pub f32, pub f32);

impl Ink {
    /// A color like 0xffa62b.
    pub const fn hex(rgb: u32) -> Self {
        let [_, red, green, blue] = rgb.to_be_bytes();
        Ink(red as f32 / 255.0, green as f32 / 255.0, blue as f32 / 255.0, 1.0)
    }

    pub const fn see_through(self, solid: f32) -> Self {
        Ink(self.0, self.1, self.2, self.3 * solid)
    }

    pub fn mix(self, other: Ink, share: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * share;
        Ink(mix(self.0, other.0), mix(self.1, other.1), mix(self.2, other.2), mix(self.3, other.3))
    }
}

#[derive(Default)]
pub struct Painter {
    pub corners: Vec<[f32; 3]>,
    pub colors: Vec<Ink>,
    pub triangles: Vec<u32>,
}

impl Painter {
    pub fn clear(&mut self) {
        self.corners.clear();
        self.colors.clear();
        self.triangles.clear();
    }

    /// A shape without dents, as a fan of triangles.
    pub fn shape(&mut self, corners: &[Vec2], ink: Ink) {
        let first = self.corners.len() as u32;
        for corner in corners {
            self.corners.push([corner.x, corner.y, 0.0]);
            self.colors.push(ink);
        }
        for i in 2..corners.len() as u32 {
            self.triangles.extend([first, first + i - 1, first + i]);
        }
    }

    pub fn circle(&mut self, center: Vec2, radius: f32, ink: Ink) {
        const SIDES: usize = 20;
        let corners: [Vec2; SIDES] = std::array::from_fn(|i| {
            let (sin, cos) = (i as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            center + Vec2::new(cos, sin) * radius
        });
        self.shape(&corners, ink);
    }

    /// A straight line whose thickness can change from one end to the other.
    pub fn taper(&mut self, from: Vec2, to: Vec2, start: f32, end: f32, ink: Ink) {
        let along = (to - from).normalize_or_zero();
        let side = Vec2::new(-along.y, along.x) / 2.0;
        let corners = [from + side * start, from - side * start, to - side * end, to + side * end];
        self.shape(&corners, ink);
    }

    /// A line with round ends.
    pub fn line(&mut self, from: Vec2, to: Vec2, thickness: f32, ink: Ink) {
        self.taper(from, to, thickness, thickness, ink);
        self.circle(from, thickness / 2.0, ink);
        self.circle(to, thickness / 2.0, ink);
    }

    /// A box around a middle point. `right` says which way its right side points.
    pub fn block(&mut self, middle: Vec2, half: Vec2, right: Vec2, ink: Ink) {
        let across = right * half.x;
        let up = Vec2::new(-right.y, right.x) * half.y;
        let corners = [
            middle - across - up,
            middle + across - up,
            middle + across + up,
            middle - across + up,
        ];
        self.shape(&corners, ink);
    }
}
