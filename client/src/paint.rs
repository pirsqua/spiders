//! A tiny drawing kit: it turns shapes into colored triangles. Everything on
//! screen except text goes through here, in the order it's painted.

use sim::Vec2;

/// Red, green and blue light, and how much it covers what's behind it.
///
/// 1 is as bright as a plain white. Anything above that glows. A cover of 1
/// hides what's behind, and a cover of 0 only adds light to it.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Ink(pub f32, pub f32, pub f32, pub f32);

impl Ink {
    /// A color like 0xffa62b, the way art programs write it.
    pub const fn hex(rgb: u32) -> Self {
        // Screens don't count light evenly. A square is close enough to that.
        const fn light(byte: u8) -> f32 {
            let share = byte as f32 / 255.0;
            share * share
        }
        let [_, red, green, blue] = rgb.to_be_bytes();
        Ink(light(red), light(green), light(blue), 1.0)
    }

    /// The same color, but this many times as bright.
    pub const fn bright(self, times: f32) -> Self {
        Ink(self.0 * times, self.1 * times, self.2 * times, self.3)
    }

    /// Pure light, which hides nothing.
    pub const fn light(self) -> Self {
        Ink(self.0, self.1, self.2, 0.0)
    }

    /// Weaker, both as light and as cover.
    pub const fn faded(self, share: f32) -> Self {
        Ink(self.0 * share, self.1 * share, self.2 * share, self.3 * share)
    }

    pub const fn plus(self, other: Ink) -> Self {
        Ink(self.0 + other.0, self.1 + other.1, self.2 + other.2, self.3)
    }

    pub const fn mix(self, other: Ink, share: f32) -> Self {
        let cover = self.3 + (other.3 - self.3) * share;
        let mixed = self.faded(1.0 - share).plus(other.faded(share));
        Ink(mixed.0, mixed.1, mixed.2, cover)
    }
}

#[derive(Default)]
pub struct Painter {
    pub corners: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    pub triangles: Vec<u32>,
}

impl Painter {
    pub fn clear(&mut self) {
        self.corners.clear();
        self.colors.clear();
        self.triangles.clear();
    }

    /// A shape without dents, as a fan of triangles around its first corner.
    /// Colors blend from corner to corner.
    pub fn blend(&mut self, corners: impl IntoIterator<Item = (Vec2, Ink)>) {
        let first = self.corners.len() as u32;
        for (at, ink) in corners {
            self.corners.push([at.x, at.y, 0.0]);
            self.colors.push([ink.0, ink.1, ink.2, ink.3]);
        }
        for i in first + 2..self.corners.len() as u32 {
            self.triangles.extend([first, i - 1, i]);
        }
    }

    pub fn shape(&mut self, corners: &[Vec2], ink: Ink) {
        self.blend(corners.iter().map(|corner| (*corner, ink)));
    }

    /// Two rows of corners, joined into a band.
    pub fn band(&mut self, pairs: impl IntoIterator<Item = [(Vec2, Ink); 2]>) {
        let first = self.corners.len() as u32;
        for (at, ink) in pairs.into_iter().flatten() {
            self.corners.push([at.x, at.y, 0.0]);
            self.colors.push([ink.0, ink.1, ink.2, ink.3]);
        }
        let end = self.corners.len() as u32;
        for i in (first..end.saturating_sub(3)).step_by(2) {
            self.triangles.extend([i, i + 1, i + 3, i, i + 3, i + 2]);
        }
    }

    pub fn circle(&mut self, center: Vec2, radius: f32, ink: Ink) {
        let sides = sides(radius);
        self.blend((0..sides).map(|i| (center + spoke(i, sides) * radius, ink)));
    }

    /// Light that fades out towards the rim.
    pub fn glow(&mut self, center: Vec2, radius: f32, ink: Ink) {
        let ink = ink.light();
        let sides = sides(radius);
        for (near, far) in [(0.0, 0.4), (0.4, 1.0)] {
            self.band((0..=sides).map(|i| {
                let spoke = spoke(i, sides) * radius;
                [near, far].map(|out: f32| (center + spoke * out, ink.faded((1.0 - out).powi(2))))
            }));
        }
    }

    /// A shockwave: a ring with a sharp front and a long fading tail inside.
    pub fn ring(&mut self, center: Vec2, radius: f32, thickness: f32, ink: Ink) {
        let ink = ink.light();
        let sides = sides(radius);
        for (near, far) in [(-0.85 * thickness, 0.0), (0.0, 0.15 * thickness)] {
            self.band((0..=sides).map(|i| {
                let spoke = spoke(i, sides);
                [near, far].map(|out: f32| {
                    let ink = if out == 0.0 { ink } else { Ink::default() };
                    (center + spoke * (radius + out).max(0.0), ink)
                })
            }));
        }
    }

    /// A straight line whose thickness can change from one end to the other.
    pub fn taper(&mut self, from: Vec2, to: Vec2, start: f32, end: f32, ink: Ink) {
        let side = side(from, to) / 2.0;
        self.shape(
            &[from + side * start, from - side * start, to - side * end, to + side * end],
            ink,
        );
    }

    /// A line with round ends.
    pub fn line(&mut self, from: Vec2, to: Vec2, thickness: f32, ink: Ink) {
        self.taper(from, to, thickness, thickness, ink);
        self.circle(from, thickness / 2.0, ink);
        self.circle(to, thickness / 2.0, ink);
    }

    /// Light along a line that fades out to both sides, and can have another
    /// brightness at each end.
    pub fn beam(&mut self, from: Vec2, to: Vec2, thickness: f32, start: Ink, end: Ink) {
        let side = side(from, to) * thickness / 2.0;
        for side in [side, -side] {
            let dark = Ink::default();
            self.band([
                [(from, start.light()), (from + side, dark)],
                [(to, end.light()), (to + side, dark)],
            ]);
        }
    }

    /// Like `beam`, with round ends.
    pub fn tube(&mut self, from: Vec2, to: Vec2, thickness: f32, start: Ink, end: Ink) {
        self.beam(from, to, thickness, start, end);
        let side = side(from, to) * thickness / 2.0;
        for (at, side, ink) in [(from, side, start), (to, -side, end)] {
            // Half a circle around the end, away from the line.
            let rim = (0..=8).map(|i| (at + spoke(i, 16).rotate(side), Ink::default()));
            self.blend(std::iter::once((at, ink.light())).chain(rim));
        }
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

/// Bigger circles need more corners to look round.
fn sides(radius: f32) -> u32 {
    (8.0 + 14.0 * radius.max(0.0).sqrt()).min(64.0) as u32
}

fn spoke(i: u32, sides: u32) -> Vec2 {
    let (sin, cos) = (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
    Vec2::new(cos, sin)
}

/// The direction to the left of a line.
fn side(from: Vec2, to: Vec2) -> Vec2 {
    let along = (to - from).normalize_or_zero();
    Vec2::new(-along.y, along.x)
}
