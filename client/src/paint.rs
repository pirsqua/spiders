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

pub struct Painter {
    pub corners: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    /// How much a corner needs light from outside, and which way it faces.
    pub lit: Vec<[f32; 2]>,
    pub triangles: Vec<u32>,
    /// Goes to every corner from now on.
    now_lit: [f32; 2],
}

/// Shines by itself.
const NEON: [f32; 2] = [0.0, 9.0];

impl Default for Painter {
    fn default() -> Self {
        Painter {
            corners: Vec::new(),
            colors: Vec::new(),
            lit: Vec::new(),
            triangles: Vec::new(),
            now_lit: NEON,
        }
    }
}

impl Painter {
    pub fn clear(&mut self) {
        self.corners.clear();
        self.colors.clear();
        self.lit.clear();
        self.triangles.clear();
        self.now_lit = NEON;
    }

    /// From here on, shapes shine by themselves.
    pub fn neon(&mut self) {
        self.now_lit = NEON;
    }

    /// From here on, shapes only show as far as light falls on them. `out` is
    /// the way they face, for things with a side towards the light.
    pub fn needs_light(&mut self, out: Option<Vec2>) {
        self.now_lit = [1.0, out.map_or(9.0, |out| out.y.atan2(out.x))];
    }

    fn corner(&mut self, at: Vec2, ink: Ink) {
        self.corners.push([at.x, at.y, 0.0]);
        self.colors.push([ink.0, ink.1, ink.2, ink.3]);
        self.lit.push(self.now_lit);
    }

    /// Light on its way to the light picture: a fan around the lamp. `rays` go
    /// from the lamp to where its light ends.
    pub fn lamp(&mut self, at: Vec2, reach: f32, ink: Ink, rays: &[Vec2]) {
        let first = self.corners.len() as u32;
        self.now_lit = [0.0, 0.0];
        self.corner(at, ink);
        for ray in rays {
            self.now_lit = [ray.x / reach, ray.y / reach];
            self.corner(at + *ray, ink);
        }
        let count = rays.len() as u32;
        for i in 0..count {
            self.triangles.extend([first, first + 1 + i, first + 1 + (i + 1) % count]);
        }
    }

    /// A strip of light with the same strength everywhere, as a share of the
    /// strongest from 0 to 1.
    pub fn sunbeam(&mut self, corners: [(Vec2, f32); 4], ink: Ink) {
        let first = self.corners.len() as u32;
        for (at, weaker) in corners {
            self.now_lit = [weaker, 0.0];
            self.corner(at, ink);
        }
        self.triangles.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }

    /// A shape without dents, as a fan of triangles around its first corner.
    /// Colors blend from corner to corner.
    pub fn blend(&mut self, corners: impl IntoIterator<Item = (Vec2, Ink)>) {
        let first = self.corners.len() as u32;
        for (at, ink) in corners {
            self.corner(at, ink);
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
            self.corner(at, ink);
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

    /// The opposite of `glow`: darkness that's strongest in the middle and has a
    /// soft rim.
    pub fn shade(&mut self, center: Vec2, radius: f32, ink: Ink) {
        let sides = sides(radius);
        for (near, far, strong, weak) in [(0.0, 0.5, 1.0, 0.8), (0.5, 1.0, 0.8, 0.0)] {
            self.band((0..=sides).map(|i| {
                let spoke = spoke(i, sides) * radius;
                [
                    (center + spoke * near, ink.faded(strong)),
                    (center + spoke * far, ink.faded(weak)),
                ]
            }));
        }
    }

    /// The same along a line: a place, a width and a color for each point.
    pub fn ribbon_shade(&mut self, points: &[(Vec2, f32, Ink)]) {
        self.ribbon(points, true);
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

    /// Part of a leg: thick at one end, thin at the other, and it can change
    /// its color on the way.
    pub fn limb(&mut self, from: Vec2, to: Vec2, sizes: [f32; 2], inks: [Ink; 2]) {
        let side = side(from, to) / 2.0;
        self.blend([
            (from + side * sizes[0], inks[0]),
            (from - side * sizes[0], inks[0]),
            (to - side * sizes[1], inks[1]),
            (to + side * sizes[1], inks[1]),
        ]);
    }

    /// Light along a bent line without gaps: a place, a width and a color for
    /// each point. A soft one fades out to both sides.
    pub fn ribbon(&mut self, points: &[(Vec2, f32, Ink)], soft: bool) {
        let across = |i: usize| {
            let (before, after) = (i.saturating_sub(1), (i + 1).min(points.len() - 1));
            side(points[before].0, points[after].0) * points[i].1 / 2.0
        };
        let strips: &[(f32, f32)] = if soft {
            &[(0.0, 0.4), (0.4, 1.0), (0.0, -0.4), (-0.4, -1.0)]
        } else {
            &[(1.0, -1.0)]
        };
        let shade = |out: f32| if soft { (1.0 - out.abs()).powi(2) } else { 1.0 };
        for (near, far) in strips {
            self.band((0..points.len()).map(|i| {
                let (at, _, ink) = points[i];
                [near, far].map(|out| (at + across(i) * *out, ink.faded(shade(*out))))
            }));
        }
        let [first, .., last] = points else { return };
        if soft {
            for (end, across) in [(first, -across(0)), (last, across(points.len() - 1))] {
                self.half_glow(end.0, across, end.2);
            }
        }
    }

    /// The round end of a soft ribbon.
    fn half_glow(&mut self, center: Vec2, across: Vec2, ink: Ink) {
        const SIDES: u32 = 8;
        let ahead = Vec2::new(across.y, -across.x);
        for (near, far) in [(0.0, 0.4), (0.4, 1.0f32)] {
            self.band((0..=SIDES).map(|i| {
                let turn = towards(std::f32::consts::PI * i as f32 / SIDES as f32);
                let spoke = across * turn.x + ahead * turn.y;
                [near, far].map(|out| (center + spoke * out, ink.faded((1.0 - out).powi(2))))
            }));
        }
    }

    /// An egg shape. `right` is the direction of its first radius.
    pub fn orb(&mut self, center: Vec2, radii: Vec2, right: Vec2, middle: Ink, rim: Ink) {
        let up = Vec2::new(-right.y, right.x);
        let sides = sides(radii.max_element()).max(14);
        let edge = (0..=sides).map(|i| {
            let spoke = spoke(i, sides) * radii;
            (center + right * spoke.x + up * spoke.y, rim)
        });
        self.blend(std::iter::once((center, middle)).chain(edge));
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
    towards(i as f32 / sides as f32 * std::f32::consts::TAU)
}

/// Length 1 in the direction of an angle.
pub fn towards(angle: f32) -> Vec2 {
    let (sin, cos) = angle.sin_cos();
    Vec2::new(cos, sin)
}

/// A number from 0 to 1 that looks random but is always the same for the same
/// `n`. Good enough for uneven edges, and never used by the sim.
pub fn chance(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32
}

/// A smooth curve between random heights from -1 to 1, one for each whole step.
pub fn wander(at: f32, seed: u32) -> f32 {
    let step = at.floor();
    let share = at - step;
    let height =
        |i: f32| chance((i as i32 as u32).wrapping_add(seed.wrapping_mul(7919))) * 2.0 - 1.0;
    let ease = share * share * (3.0 - 2.0 * share);
    height(step) + (height(step + 1.0) - height(step)) * ease
}

/// The direction to the left of a line.
pub fn side(from: Vec2, to: Vec2) -> Vec2 {
    let along = (to - from).normalize_or_zero();
    Vec2::new(-along.y, along.x)
}
