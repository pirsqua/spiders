//! How a blade looks: a fat bar, white-hot, with a torn edge that never holds
//! still, on a short banded grip. The sim says where it begins and ends.

use crate::paint::{Ink, Painter, chance, towards, wander};
use sim::{BladeView, Vec2};
use std::collections::VecDeque;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
const DARK: Ink = Ink(0.010, 0.008, 0.020, 1.0);

/// The white bar is so much wider than the blade that hits, in meters. It's the same
/// for a giant sword, so that its edge doesn't lie either. This is the middle between
/// its thin and its fat spots.
const WIDER: f32 = 0.1625;
/// Its color shows right next to the white, and fades out over this many meters.
const EDGE: f32 = 0.24;
/// The edge gets a new corner this often, in meters.
const STEP: f32 = 0.028;
/// How fast the flakes that make up the edge stream towards the tip, in meters per
/// second.
const STREAM: f32 = 3.5;
/// Not even the deepest notch gets thinner than this share of the blade.
const THIN: f32 = 0.42;
/// The grip, in meters. It sticks out of both sides of the hand.
const GRIP: [f32; 2] = [-0.56, 0.09];
/// A fast swing leaves a fan of light that's made of this many streaks, for this
/// many seconds.
const STREAKS: u32 = 30;
const TRAIL: f32 = 0.052;
/// How fast it has to turn before the fan shows up, and before it's all there,
/// in radians per second.
const SWING: [f32; 2] = [5.0, 9.0];

/// Where the blade was a moment ago.
#[derive(Clone)]
struct Past {
    age: f32,
    handle: Vec2,
    tip: Vec2,
}

/// What the drawing remembers about one blade.
#[derive(Clone)]
pub struct Blade {
    past: VecDeque<Past>,
    time: f32,
}

impl Blade {
    pub fn new(seed: u32) -> Self {
        Blade { past: VecDeque::new(), time: chance(seed) * 10.0 }
    }

    pub fn update(&mut self, blade: &BladeView, seconds: f32) {
        self.time += seconds;
        self.past.iter_mut().for_each(|past| past.age += seconds);
        // One more than what's shown, so that the last piece has an end.
        let old = self.past.iter().take_while(|past| past.age < TRAIL).count();
        self.past.truncate(old + 1);
        self.past.push_front(Past { age: 0.0, handle: blade.handle, tip: blade.tip });
    }

    /// How fast its end moves.
    pub fn tip_speed(&self) -> Vec2 {
        match (self.past.front(), self.past.get(1)) {
            (Some(now), Some(before)) if before.age > 1.0e-3 => (now.tip - before.tip) / before.age,
            _ => Vec2::ZERO,
        }
    }

    /// The light around it and what a swing leaves behind. This lies below every
    /// spider. `power` goes from 0 to 1 while it swings.
    pub fn paint_glow(&self, painter: &mut Painter, blade: &BladeView, ink: Ink, power: f32) {
        let hot = (1.0 + 0.8 * blade.charge) * (1.0 + 0.7 * power);
        const POINTS: u32 = 7;
        let line: Vec<_> = (0..POINTS)
            .map(|i| {
                let share = 0.04 + 0.96 * i as f32 / (POINTS - 1) as f32;
                // It hums: brighter spots run towards the tip.
                let hum = 1.0 + 0.22 * wander(share * 4.0 - self.time * 7.0, 5);
                (blade.handle.lerp(blade.tip, share), hum)
            })
            .collect();
        painter.halo(&line, 1.9 + 0.5 * power, ink.deep().even().bright(hot));
        self.paint_swing(painter, ink);
    }

    /// One solid fan of light where a fast swing just was: white at the blade,
    /// then its color. Its old end fades away and frays a little.
    fn paint_swing(&self, painter: &mut Painter, ink: Ink) {
        // Between two pictures the blade can turn a lot, so follow the curve.
        let mut poses = Vec::new();
        for (now, before) in self.past.iter().zip(self.past.iter().skip(1)) {
            let (from, to) = (now.tip - now.handle, before.tip - before.handle);
            let turn = from.perp_dot(to).atan2(from.dot(to));
            // Only turning counts. A spider that flies fast isn't swinging.
            let speed = turn.abs() / (before.age - now.age).max(1.0e-3);
            let fast = ((speed - SWING[0]) / (SWING[1] - SWING[0])).clamp(0.0, 1.0);
            let steps = (turn.abs() / 0.07).ceil().max(1.0);
            for step in 0..steps as u32 {
                let part = step as f32 / steps;
                let age = now.age + (before.age - now.age) * part;
                let handle = now.handle.lerp(before.handle, part);
                poses.push((age / TRAIL, handle, towards(turn * part).rotate(from), fast));
            }
        }
        let pure = ink.pure();
        for streak in 0..STREAKS {
            let [inner, outer] = [0.0, 1.0].map(|side| (streak as f32 + side) / STREAKS as f32);
            let middle = (inner + outer) / 2.0;
            // Every streak ends somewhere else.
            let lasts = 0.74 + 0.26 * chance(streak * 7 + 3);
            let grain = 0.88 + 0.20 * chance(streak * 5 + 11);
            let shown = poses.iter().take_while(|(age, ..)| *age < lasts);
            painter.band(shown.map(|(age, handle, along, fast)| {
                let left = 1.0 - age / lasts;
                // At first they touch each other, and then each gets thinner.
                let wide = 0.25 + 0.75 * (left / 0.28).min(1.0);
                let hot = left * left;
                let light = pure.mix(WHITE, 0.10 + 0.85 * hot).bright(grain * (0.70 + 1.6 * hot));
                let solid = (left / 0.85).min(1.0);
                let light = light.faded(fast * solid * solid * (3.0 - 2.0 * solid) * 0.88);
                [inner, outer]
                    .map(|edge| (*handle + *along * (middle + (edge - middle) * wide), light))
            }));
        }
    }

    /// How far the edge sticks out at a place along the blade, around 1.
    ///
    /// It's the outline of a heap of flakes: each is steep at both ends, and where
    /// two of them meet there's a sharp notch. Small teeth sit on top.
    fn torn(&self, x: f32, side: u32) -> f32 {
        let x = x - self.time * STREAM;
        let big = self.flakes(x / 0.50, side + 10, 9.0, [0.72, 1.12], 0.22);
        let small = self.flakes(x / 0.135, side + 20, 15.0, [0.0, 0.34], 0.60);
        big.max(THIN) + small
    }

    /// The highest flake at a place. There's about one for each step of `x`, and
    /// each is torn anew `pace` times a second, at a moment of its own. `steep` is
    /// how much of it is slope.
    fn flakes(&self, x: f32, seed: u32, pace: f32, [low, high]: [f32; 2], steep: f32) -> f32 {
        let here = x.floor();
        let flake = |step: f32| {
            let number = ((here + step) as i32 as u32).wrapping_mul(31).wrapping_add(seed * 977);
            let life = (self.time * pace + chance(number)) as u32;
            let roll = |n: u32| chance(number.wrapping_add(life.wrapping_mul(7919) + n * 104_729));
            let middle = here + step + 0.15 + 0.70 * roll(1);
            // From -1 at one end to 1 at the other.
            let far = (x - middle) / (0.42 + 0.38 * roll(2));
            let slope = 1.0 + 0.24 * (roll(3) - 0.5) * far;
            let end = ((1.0 - far.abs()) / steep).clamp(0.0, 1.0);
            (low + (high - low) * roll(4)) * slope * end
        };
        [-1.0, 0.0, 1.0].map(flake).into_iter().fold(0.0, f32::max)
    }

    pub fn paint(&self, painter: &mut Painter, blade: &BladeView, ink: Ink) {
        let along = (blade.tip - blade.handle).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let long = blade.handle.distance(blade.tip);
        let spot = |x: f32, y: f32| blade.handle + along * x + across * y;
        // The shorter a charge makes it, the fatter it gets.
        let half = (blade.width * (1.0 + 0.45 * blade.charge) + WIDER) / 2.0;
        let ink = ink.pure();
        // A worn blade still shows, faintly, how long it was, so that everybody sees
        // how much of it the clashes took.
        if blade.wear < 0.98 && blade.charge < 0.01 && blade.kind == sim::ItemKind::Sword {
            let whole = spot(long / blade.wear.max(0.1), 0.0);
            let ghost = ink.mix(WHITE, 0.6).faded(0.45);
            painter.taper(blade.tip, whole, half * 0.45, half * 0.25, ghost);
        }
        // Its color: strong at the white, and soft on the way out. It lies on top of
        // other blades, so that two of them close together never become one.
        let fade = EDGE * (1.0 + blade.charge);
        let line = [0.04, 0.35, 0.65, 1.0].map(|share| (spot((long - half) * share, 0.0), 1.0));
        painter.sheath(&line, half * 0.75, fade, ink.bright(1.25));
        let steps = ((long / STEP).ceil() as u32).max(2);
        // Every end is slanted in its own way, and never cut off straight.
        let tick = (self.time * 9.0) as u32;
        let slant = [0, 1].map(|side| 0.05 + 0.22 * chance(tick * 2 + side));
        painter.band((0..=steps).map(|i| {
            let x = 0.05 + (long - 0.05) * i as f32 / steps as f32;
            let wide = |side: u32| {
                let tip = (long - x) / slant[side as usize];
                let end = tip.min((x + 0.10) / 0.16).clamp(0.0, 1.0);
                half * self.torn(x, side) * (0.42 + 0.58 * end)
            };
            let white = ink.mix(WHITE, 0.95).bright(5.0);
            [(spot(x, wide(0)), white), (spot(x, -wide(1)), white)]
        }));
        paint_grip(painter, blade, ink, 0.8);
    }
}

/// The part to hold: short and solid, with dark slanted bands.
pub fn paint_grip(painter: &mut Painter, blade: &BladeView, ink: Ink, power: f32) {
    let along = (blade.tip - blade.handle).normalize_or_zero();
    let across = Vec2::new(-along.y, along.x);
    let half = blade.width * 0.72;
    let spot = |x: f32, y: f32| blade.handle + along * x + across * y * half;
    let metal = Ink(0.30, 0.27, 0.36, 1.0).mix(ink, 0.35).bright(power);
    let [from, to] = GRIP;
    painter.shape(&[spot(from, -0.85), spot(to, -1.0), spot(to, 1.0), spot(from, 0.85)], metal);
    for x in [-0.38, -0.27, -0.03] {
        painter.shape(
            &[spot(x, -1.02), spot(x + 0.055, -1.02), spot(x + 0.085, 1.02), spot(x + 0.03, 1.02)],
            DARK,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corners of the white part of a blade that lies on the x axis.
    fn white(blade: &Blade, view: &BladeView) -> Vec<[f32; 2]> {
        let mut painter = Painter::default();
        blade.paint(&mut painter, view, Ink::hex(0x38ff7a));
        let corners = painter.corners.iter().zip(&painter.colors);
        let is_white = |ink: &[f32; 4]| ink[..3].iter().all(|part| *part > 4.0);
        corners.filter(|(_, ink)| is_white(ink)).map(|(at, _)| [at[0], at[1]]).collect()
    }

    #[test]
    fn the_drawn_blade_ends_where_the_real_one_does_and_is_never_much_wider() {
        let view = BladeView {
            handle: Vec2::X,
            tip: Vec2::X * 4.9,
            width: 0.13,
            charge: 0.0,
            armed: true,
            sword: 0,
            wear: 1.0,
            item: 0,
            kind: sim::ItemKind::Sword,
            shots_left: 0,
            butt: Vec2::ZERO,
            fuse: None,
        };
        let mut blade = Blade::new(3);
        let (mut sum, mut count) = (0.0, 0.0);
        for _ in 0..600 {
            blade.update(&view, 1.0 / 60.0);
            let white = white(&blade, &view);
            let far = white.iter().map(|at| at[0]).fold(0.0, f32::max);
            assert!((far - 4.9).abs() < 1.0e-3, "{far}");
            let wide = white.iter().map(|at| at[1].abs()).fold(0.0, f32::max);
            assert!((0.15..0.25).contains(&wide), "{wide}");
            // Away from the ends, which are thinner on purpose.
            for at in white.iter().filter(|at| (1.3..4.5).contains(&at[0])) {
                assert!(at[1].abs() > 0.05, "a hole at {at:?}");
                sum += at[1].abs();
                count += 1.0;
            }
        }
        let share = sum / count / ((view.width + WIDER) / 2.0);
        assert!((0.95..1.05).contains(&share), "WIDER is off by {share}");
    }

    #[test]
    fn the_edge_is_torn_and_never_the_same_on_both_sides() {
        let blade = Blade::new(5);
        let edge = |side| (0..140).map(move |i| (i as f32 * STEP, side));
        let [up, down] =
            [0, 1].map(|side| edge(side).map(|(x, side)| blade.torn(x, side)).collect::<Vec<_>>());
        let steep = up.windows(2).filter(|pair| (pair[1] - pair[0]).abs() > 0.08).count();
        assert!((15..90).contains(&steep), "{steep} steep places: a wave has none, noise has all");
        let apart = up.iter().zip(&down).filter(|(up, down)| (**up - **down).abs() > 0.05).count();
        assert!(apart > 70, "{apart}");
    }
}
