//! How a blade looks: a fat bar, white-hot, with a ragged edge that never holds
//! still, on a short banded grip. The sim says where it begins and ends.

use crate::paint::{Ink, Painter, chance, towards, wander};
use sim::{BladeView, Vec2};
use std::collections::VecDeque;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
const DARK: Ink = Ink(0.010, 0.008, 0.020, 1.0);

/// How wide the white bar is, compared to the blade that hits. The most ragged
/// spots make it about a quarter wider.
const CORE: f32 = 1.80;
/// How far the color shows around the white, in meters.
const RIM: f32 = 0.050;
/// The edge gets a new height this often: along the blade in meters, and in time
/// per second.
const TOOTH: f32 = 0.095;
const FLICKER: f32 = 24.0;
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
struct Past {
    age: f32,
    handle: Vec2,
    tip: Vec2,
}

/// What the drawing remembers about one blade.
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
    fn ragged(&self, x: f32, side: u32) -> f32 {
        let tick = (self.time * FLICKER) as u32;
        let tooth = chance((x / TOOTH) as u32 * 31 + side * 977 + tick * 7919);
        // Slow waves run towards the tip, and teeth sit on them.
        1.0 + 0.14 * wander(x * 4.0 - self.time * 24.0, side + 1) + 0.46 * (tooth - 0.5)
    }

    pub fn paint(&self, painter: &mut Painter, blade: &BladeView, ink: Ink) {
        let along = (blade.tip - blade.handle).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let long = blade.handle.distance(blade.tip);
        let spot = |x: f32, y: f32| blade.handle + along * x + across * y;
        // The shorter a charge makes it, the fatter it gets.
        let half = blade.width * (CORE + 0.45 * blade.charge) / 2.0;
        let bar = |painter: &mut Painter, more: f32, end: f32, ink: Ink| {
            let teeth = ((end / TOOTH).ceil() as u32).max(2);
            // Two corners for each tooth, so that it's torn and not wavy.
            painter.band((0..=teeth * 2).map(|i| {
                let tooth = (i / 2) as f32 + if i % 2 == 0 { 0.0 } else { 0.72 };
                let x = 0.05 + (end - 0.05) * (tooth / teeth as f32).min(1.0);
                // Both ends are blunt, but not cut off.
                let blunt = ((end - x) / 0.13).min((x + 0.12) / 0.16).clamp(0.0, 1.0);
                let wide = |side| (half * self.ragged(x, side) + more) * (0.40 + 0.60 * blunt);
                [(spot(x, wide(0)), ink), (spot(x, -wide(1)), ink)]
            }));
        };
        let ink = ink.pure();
        bar(painter, RIM * (1.0 + blade.charge), long, ink.bright(1.25));
        bar(painter, 0.0, long - 0.05, ink.mix(WHITE, 0.93).bright(5.0));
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

    #[test]
    fn the_drawn_blade_ends_where_the_real_one_does() {
        let view = BladeView { handle: Vec2::X, tip: Vec2::X * 4.0, width: 0.16, charge: 0.0 };
        let mut blade = Blade::new(3);
        for _ in 0..40 {
            blade.update(&view, 1.0 / 60.0);
            let mut painter = Painter::default();
            blade.paint(&mut painter, &view, WHITE);
            let far = painter.corners.iter().map(|corner| corner[0]).fold(0.0, f32::max);
            assert!((far - 4.0).abs() < 1.0e-3, "{far}");
            let wide = painter.corners.iter().map(|corner| corner[1].abs()).fold(0.0, f32::max);
            assert!((0.13..0.28).contains(&wide), "{wide}");
        }
    }
}
