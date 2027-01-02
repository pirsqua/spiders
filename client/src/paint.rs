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

    /// The eye sees far less in a blue or red light than in a yellow one of the
    /// same strength. This makes up for half of that, so that every player's
    /// blade lights the room about as well.
    pub fn even(self) -> Self {
        let seen = 0.21 * self.0 + 0.72 * self.1 + 0.07 * self.2;
        self.bright((0.75 / seen.max(0.05)).sqrt())
    }

    /// The color that its light takes on in the air: deeper than the lamp itself.
    /// The weaker parts fade first, so yellow gets warm and not greenish.
    pub fn deep(self) -> Self {
        let most = self.0.max(self.1).max(self.2).max(1.0e-3);
        let part = |part: f32| part * (part.max(0.0) / most).sqrt();
        Ink(part(self.0), part(self.1), part(self.2), self.3)
    }

    /// The light that ends up as exactly this color on the screen. The curve that
    /// tames bright light on the way there turns strong colors pale, and this is
    /// the way back through it (the ACES curve that Bevy uses, solved for its
    /// input). Pure greens and blues need a little less than no red, and that's
    /// fine: the screen counts it as none.
    pub fn pure(self) -> Self {
        let Ink(red, green, blue, cover) = self;
        let turn = |rows: [[f32; 3]; 3], [a, b, c]: [f32; 3]| {
            rows.map(|row| row[0] * a + row[1] * b + row[2] * c)
        };
        const BACK_IN: [[f32; 3]; 3] = [
            [0.643_04, 0.311_19, 0.045_78],
            [0.059_27, 0.931_44, 0.009_29],
            [0.005_96, 0.063_93, 0.930_12],
        ];
        const BACK_OUT: [[f32; 3]; 3] = [
            [1.764_74, -0.675_78, -0.088_97],
            [-0.147_03, 1.160_24, -0.013_22],
            [-0.036_34, -0.162_44, 1.198_77],
        ];
        // It never gets quite as bright as 1, so stop a little below.
        let share = [red, green, blue].map(|part| part.clamp(0.0, 1.0) * 0.93);
        let [red, green, blue] = turn(
            BACK_OUT,
            turn(BACK_IN, share).map(|y| {
                let (a, b) = (1.0 - 0.983_729 * y, 0.024_578_6 - 0.432_951 * y);
                let c = -0.000_090_537 - 0.238_081 * y;
                (-b + (b * b - 4.0 * a * c).max(0.0).sqrt()) / (2.0 * a)
            }),
        );
        Ink(red, green, blue, cover)
    }

    pub const fn mix(self, other: Ink, share: f32) -> Self {
        let cover = self.3 + (other.3 - self.3) * share;
        let mixed = self.faded(1.0 - share).plus(other.faded(share));
        Ink(mixed.0, mixed.1, mixed.2, cover)
    }
}

#[derive(Clone)]
pub struct Painter {
    pub corners: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    /// How much a corner needs light from outside, and which way it faces.
    pub lit: Vec<[f32; 2]>,
    pub triangles: Vec<u32>,
    /// Goes to every corner from now on.
    now_lit: [f32; 2],
}

/// In place of how much it covers: the other two numbers of this corner are its distance
/// from a lamp.
const FILLS: f32 = -1.0;
/// The same for paint on a wall, and below that a share of 1 that says which pattern its
/// torn edge has.
const STAINS: f32 = -2.0;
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

    /// Everything that another one painted, on top.
    pub fn add(&mut self, other: &Painter) {
        let first = self.corners.len() as u32;
        self.corners.extend(&other.corners);
        self.colors.extend(&other.colors);
        self.lit.extend(&other.lit);
        self.triangles.extend(other.triangles.iter().map(|corner| first + corner));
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

    /// Colored air around a lamp, up to where its rays end. It's strongest at the lamp
    /// and fades out softly (`neon.wgsl`).
    pub fn fill(&mut self, at: Vec2, reach: f32, ink: Ink, rays: &[Vec2]) {
        let before = self.now_lit;
        self.lamp(at, reach, Ink(ink.0, ink.1, ink.2, FILLS), rays);
        self.now_lit = before;
    }

    /// A piece of a patch of paint: one flat color with a torn edge (`neon.wgsl`). Every
    /// corner comes with its place in the patch, where 1 is about as far as it gets.
    pub fn stain(
        &mut self,
        corners: impl IntoIterator<Item = (Vec2, Vec2)>,
        ink: Ink,
        pattern: f32,
    ) {
        let (before, first) = (self.now_lit, self.corners.len() as u32);
        for (at, place) in corners {
            self.now_lit = [place.x, place.y];
            self.corner(at, Ink(ink.0, ink.1, ink.2, STAINS - pattern));
        }
        for i in first + 2..self.corners.len() as u32 {
            self.triangles.extend([first, i - 1, i]);
        }
        self.now_lit = before;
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
        self.weave(pairs);
    }

    /// The same with any number of rows, so that a band can have another color in its
    /// middle than at its edges.
    pub fn weave<const N: usize>(&mut self, rows: impl IntoIterator<Item = [(Vec2, Ink); N]>) {
        let first = self.corners.len() as u32;
        for (at, ink) in rows.into_iter().flatten() {
            self.corner(at, ink);
        }
        let (end, wide) = (self.corners.len() as u32, N as u32);
        for row in (first..end.saturating_sub(2 * wide - 1)).step_by(N) {
            for i in row..row + wide - 1 {
                self.triangles.extend([i, i + 1, i + 1 + wide, i, i + 1 + wide, i + wide]);
            }
        }
    }

    pub fn circle(&mut self, center: Vec2, radius: f32, ink: Ink) {
        let sides = sides(radius);
        self.blend((0..sides).map(|i| (center + spoke(i, sides) * radius, ink)));
    }

    /// Light that fades out towards the rim. The steps are close enough that you
    /// can't see where it ends.
    pub fn glow(&mut self, center: Vec2, radius: f32, ink: Ink) {
        let ink = ink.light();
        let sides = sides(radius);
        const STEPS: [f32; 5] = [0.0, 0.2, 0.42, 0.68, 1.0];
        for step in STEPS.windows(2) {
            self.band((0..=sides).map(|i| {
                let spoke = spoke(i, sides) * radius;
                [step[0], step[1]]
                    .map(|out: f32| (center + spoke * out, ink.faded((1.0 - out).powi(2))))
            }));
        }
    }

    /// The light around a glowing tube: strong right next to it, with a long soft
    /// tail. `line` has places along the tube and how bright it is there.
    pub fn halo(&mut self, line: &[(Vec2, f32)], reach: f32, ink: Ink) {
        let ink = ink.light();
        let rim = around(line);
        // How far out, as a share of the reach, and how much light is left there.
        // Close to what a real light does: twice as far is a quarter as bright.
        const TAIL: [(f32, f32); 7] = [
            (0.0, 1.0),
            (0.055, 0.67),
            (0.11, 0.33),
            (0.19, 0.145),
            (0.33, 0.053),
            (0.58, 0.016),
            (1.0, 0.0),
        ];
        for step in TAIL.windows(2) {
            self.band(rim.iter().map(|(at, out, power)| {
                [step[0], step[1]]
                    .map(|(far, left)| (*at + *out * far * reach, ink.faded(left * power)))
            }));
        }
    }

    /// The light around something short that burns, like the end of a leg. It has a
    /// place, a reach and a color at each end, and nobody can see where it stops.
    pub fn flame(&mut self, start: (Vec2, f32, Ink), end: (Vec2, f32, Ink)) {
        const TAIL: [(f32, f32); 5] =
            [(0.0, 1.0), (0.2, 0.60), (0.42, 0.28), (0.68, 0.08), (1.0, 0.0)];
        let rim = around(&[(start.0, 0.0), (end.0, 1.0)]);
        self.weave(rim.iter().map(|(at, out, share)| {
            let reach = start.1 + (end.1 - start.1) * share;
            let ink = start.2.mix(end.2, *share).light();
            TAIL.map(|(far, left)| (*at + *out * far * reach, ink.faded(left)))
        }));
    }

    /// A soft skin of color around a bar: all of it up to `solid` meters from the
    /// line, and then less and less until it's gone after another `fade` meters.
    pub fn sheath(&mut self, line: &[(Vec2, f32)], solid: f32, fade: f32, ink: Ink) {
        const FADE: [(f32, f32); 5] =
            [(0.0, 0.88), (0.13, 0.52), (0.30, 0.21), (0.58, 0.05), (1.0, 0.0)];
        let rim = around(line);
        self.band(rim.iter().map(|(at, out, power)| {
            [0.0, solid].map(|far| (*at + *out * far, ink.faded(FADE[0].1 * power)))
        }));
        for step in FADE.windows(2) {
            self.band(rim.iter().map(|(at, out, power)| {
                [step[0], step[1]]
                    .map(|(far, left)| (*at + *out * (solid + far * fade), ink.faded(left * power)))
            }));
        }
    }

    /// A short bright dash with a little light around it. `half` is half its
    /// length and half its width.
    pub fn dash(&mut self, middle: Vec2, along: Vec2, half: Vec2, ink: Ink, glow: Ink) {
        const REACH: f32 = 0.26;
        let across = Vec2::new(-along.y, along.x);
        let spot = |x: f32, y: f32| middle + along * x + across * y;
        let glow = glow.light();
        // Two rings around it, so that the light has no edge. There can be hundreds
        // of these, so neighbors share their corners.
        let first = self.corners.len() as u32;
        self.corner(middle, glow.faded(0.50));
        for (far, left) in [(REACH * 0.30, 0.07), (REACH, 0.0)] {
            let (slant, wide) = (half.x + far * 0.5, (half.y + far) * 0.85);
            for turn in [1.0, -1.0f32] {
                for (x, y) in [(half.x + far, 0.0), (slant, wide), (-slant, wide)] {
                    self.corner(spot(x * turn, y * turn), glow.faded(left));
                }
            }
        }
        for i in 0..6 {
            let [near, next] = [i, (i + 1) % 6].map(|i| first + 1 + i);
            self.triangles.extend([first, near, next]);
            self.triangles.extend([near, near + 6, next + 6, near, next + 6, next]);
        }
        let blunt = (half.x - half.y * 0.8).max(0.0);
        let corners = [(half.x, 0.0), (blunt, 1.0), (-blunt, 1.0)];
        self.shape(
            &[1.0, -1.0].map(|s: f32| corners.map(|(x, y)| spot(x * s, y * s * half.y))).concat(),
            ink,
        );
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

/// Once around a line: up one side, around the end, back, and around the start.
/// Gives places on the line, which way is out there, and the number of that place.
fn around(line: &[(Vec2, f32)]) -> Vec<(Vec2, Vec2, f32)> {
    let [(from, start), .., (to, end)] = *line else { return Vec::new() };
    let across = side(from, to);
    let ahead = Vec2::new(across.y, -across.x);
    const TURNS: u32 = 8;
    let round = |i: u32| towards(std::f32::consts::PI * i as f32 / TURNS as f32);
    let mut rim = Vec::new();
    rim.extend(line.iter().map(|(at, power)| (*at, across, *power)));
    rim.extend((1..TURNS).map(|i| (to, across * round(i).x + ahead * round(i).y, end)));
    rim.extend(line.iter().rev().map(|(at, power)| (*at, -across, *power)));
    rim.extend((1..=TURNS).map(|i| (from, -across * round(i).x - ahead * round(i).y, start)));
    rim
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

#[cfg(test)]
mod tests {
    use super::*;

    /// What `finish.wgsl` does to the light on its way to the screen.
    fn tame(Ink(red, green, blue, _): Ink) -> [f32; 3] {
        let dot = |[a, b, c]: [f32; 3], [x, y, z]: [f32; 3]| a * x + b * y + c * z;
        let light = [red, green, blue];
        let film = [
            [0.597_19, 0.354_58, 0.048_23],
            [0.076_00, 0.908_34, 0.015_66],
            [0.028_40, 0.133_83, 0.837_77],
        ]
        .map(|row| {
            let v = dot(row, light).max(0.0);
            (v * (v + 0.024_578_6) - 0.000_090_537) / (v * (0.983_729 * v + 0.432_951) + 0.238_081)
        });
        [
            [1.604_75, -0.531_08, -0.073_67],
            [-0.102_08, 1.108_13, -0.006_05],
            [-0.003_27, -0.072_76, 1.076_02],
        ]
        .map(|row| dot(row, film).clamp(0.0, 1.0))
    }

    #[test]
    fn pure_colors_reach_the_screen_as_they_are() {
        for ink in [0x14e0ff, 0x9dff2e, 0xff2430, 0x2f62ff, 0x0f182e].map(Ink::hex) {
            let seen = tame(ink.pure());
            for (seen, wanted) in seen.into_iter().zip([ink.0, ink.1, ink.2]) {
                assert!((seen - wanted * 0.93).abs() < 0.004, "{seen} and {wanted}");
            }
        }
    }
}
