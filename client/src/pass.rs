//! Behind Switchback: a mountain pass on a clear, cold night. A road climbs a huge
//! mountain in hairpin bends, and only its lamps show where it goes. In front hangs
//! the last cabin of an old cable car. Like the valley, few big flat shapes that stay
//! out of the way of the fight.

use crate::paint::{Ink, Painter, chance, side, wander};
use crate::valley::{Backdrop, paint_sky, pure};
use sim::Vec2;

/// From the bottom to the top. All of it is cold, and it's lightest where the other
/// valley is darkest: in the mist behind the mountains.
const SKY: [(f32, Ink); 7] = [
    (-1.30, Ink::hex(0x0a1c26)),
    (-0.70, Ink::hex(0x123844)),
    (-0.30, Ink::hex(0x1f5558)),
    (0.02, Ink::hex(0x16434f)),
    (0.36, Ink::hex(0x0e2b3e)),
    (0.72, Ink::hex(0x0b1f36)),
    (1.30, Ink::hex(0x081226)),
];
const ASIDE: Ink = Ink::hex(0x0f2c38);
const NORTHERN_LIGHT: Ink = Ink::hex(0x277865);
const FAR: Ink = Ink::hex(0x123845);
const FAR_SNOW: Ink = Ink::hex(0x1a4955);
const MOUNTAIN: Ink = Ink::hex(0x0d2836);
const SNOW: Ink = Ink::hex(0x1b4452);
const ROAD: Ink = Ink::hex(0x16394a);
const LAMP: Ink = Ink::hex(0xffc25c);
const NEAR: Ink = Ink::hex(0x07141e);
const TREES: Ink = Ink::hex(0x040c13);

pub fn paint(room: Vec2) -> Backdrop {
    let mut layers: [Painter; 3] = Default::default();
    let half = room / 2.0;
    let at = |x: f32, y: f32| Vec2::new(x, y) * half;
    let [far, middle, near] = &mut layers;

    paint_sky(far, half, &SKY, ASIDE);
    northern_lights(far, half);
    peaks(
        far,
        half,
        &[
            (-1.35, 0.05),
            (-1.02, 0.30),
            (-0.74, -0.02),
            (-0.50, 0.16),
            (-0.22, -0.16),
            (0.12, 0.10),
            (0.34, -0.08),
            (0.62, 0.34),
            (0.88, 0.02),
            (1.10, 0.18),
            (1.35, -0.05),
        ],
        [FAR, FAR_SNOW],
    );

    // The mountain with the road. Its top is left of the middle, where the level has
    // the most air in front of it.
    let slope = [
        (-1.35, -0.62),
        (-0.98, -0.30),
        (-0.70, 0.12),
        (-0.46, 0.44),
        (-0.33, 0.66),
        (-0.20, 0.50),
        (0.02, 0.20),
        (0.30, -0.12),
        (0.62, -0.38),
        (1.35, -0.58),
    ];
    peaks(middle, half, &slope, [MOUNTAIN, SNOW]);
    road(middle, half);

    // The cable car, right in front of the mist.
    let (tower, wheel) = (at(0.70, -1.2), at(0.72, 0.10));
    pylon(near, tower, wheel, half.y);
    let far_end = at(-1.35, 0.98);
    let cabin = cable(near, wheel, far_end, 0.16 * half.y, 0.36, half.y);
    paint_cabin(near, cabin, 0.12 * half.y);
    cable(near, wheel, at(1.35, 0.42), 0.05 * half.y, 0.5, half.y);
    forest(near, half);

    for painter in &mut layers {
        pure(painter);
    }
    Backdrop { layers }
}

/// Curtains of green light, high up and very faint.
fn northern_lights(painter: &mut Painter, half: Vec2) {
    for (seed, y, high, strong) in [(3, 0.52, 0.42, 0.55), (8, 0.68, 0.34, 0.38)] {
        const STEPS: i32 = 60;
        let edge = |i: i32| {
            let x = i as f32 / STEPS as f32 * 2.7 - 1.35;
            let fold = 0.10 * wander(x * 2.2, seed) + 0.05 * wander(x * 6.0, seed + 1);
            let bright = (0.5 + 0.5 * wander(x * 3.1 + 9.0, seed + 2)) * strong;
            (Vec2::new(x, y + fold) * half, NORTHERN_LIGHT.bright(bright).light())
        };
        // Sharp at the bottom, and it fades out upwards.
        let row = |low: f32, top: f32, inks: [f32; 2]| {
            (0..=STEPS).map(move |i| {
                let (at, ink) = edge(i);
                [(low, inks[0]), (top, inks[1])]
                    .map(|(up, share)| (at + Vec2::Y * up * high * half.y, ink.faded(share)))
            })
        };
        painter.band(row(-0.10, 0.0, [0.0, 1.0]));
        painter.band(row(0.0, 0.35, [1.0, 0.45]));
        painter.band(row(0.35, 1.0, [0.45, 0.0]));
    }
}

/// Mountains from left to right, with snow on the side of each that faces the light.
fn peaks(painter: &mut Painter, half: Vec2, points: &[(f32, f32)], [rock, snow]: [Ink; 2]) {
    painter.band(points.iter().map(|(x, y)| {
        let top = Vec2::new(*x, *y) * half;
        [(top, rock), (Vec2::new(top.x, -half.y * 1.3), rock)]
    }));
    for three in points.windows(3) {
        let [left, top, right] =
            [three[0], three[1], three[2]].map(|(x, y)| Vec2::new(x, y) * half);
        if top.y <= left.y || top.y <= right.y {
            continue;
        }
        let down = |to: Vec2, share: f32| top.lerp(to, share);
        painter.shape(
            &[
                top,
                down(left, 0.10),
                down(left, 0.16) + (right - left) * 0.05,
                down(right, 0.22) - (right - left) * 0.04,
                down(right, 0.34) - (right - left) * 0.02,
                down(right, 0.52),
            ],
            snow,
        );
    }
}

/// Hairpin bends down the mountain, with a lamp every few steps. The lamps are what
/// you see, and further down they're further apart.
fn road(painter: &mut Painter, half: Vec2) {
    const BENDS: [(f32, f32); 9] = [
        (-0.36, 0.42),
        (-0.20, 0.33),
        (-0.52, 0.20),
        (-0.10, 0.08),
        (-0.68, -0.08),
        (0.10, -0.24),
        (-0.86, -0.42),
        (0.34, -0.58),
        (-0.40, -0.80),
    ];
    let bends = BENDS.map(|(x, y)| Vec2::new(x, y) * half);
    let count = bends.len() as f32;
    for (i, two) in bends.windows(2).enumerate() {
        let wide = (0.010 + 0.016 * i as f32 / count) * half.y;
        painter.taper(two[0], two[1], wide, wide * 1.25, ROAD);
        painter.circle(two[1], wide * 0.8, ROAD);
        let apart = (0.055 + 0.075 * i as f32 / count) * half.y;
        let lamps = (two[0].distance(two[1]) / apart).round().max(1.0) as i32;
        for lamp in 0..lamps {
            let place = two[0].lerp(two[1], (lamp as f32 + 0.5) / lamps as f32);
            let up = side(two[0], two[1]);
            let up = up * up.y.signum() * wide * 1.4;
            // Every now and then one is broken.
            if chance((i * 31) as u32 + lamp as u32) > 0.86 {
                continue;
            }
            let size = (0.0032 + 0.0036 * i as f32 / count) * half.y;
            painter.glow(place + up, size * 5.0, LAMP.bright(0.035));
            painter.circle(place + up, size * 0.8, LAMP.bright(0.20));
        }
    }
}

fn pylon(painter: &mut Painter, foot: Vec2, top: Vec2, grow: f32) {
    let wide = 0.10 * grow;
    for side in [-1.0, 1.0] {
        let low = foot + Vec2::X * wide * side;
        painter.taper(low, top + Vec2::X * 0.018 * grow * side, 0.022 * grow, 0.014 * grow, NEAR);
    }
    for i in 0..7 {
        let share = i as f32 / 7.0;
        let half = |share: f32| Vec2::X * (wide * (1.0 - share) + 0.018 * grow * share);
        let (one, next) = (foot.lerp(top, share), foot.lerp(top, share + 1.0 / 7.0));
        let (from, to) = (one - half(share), next + half(share + 1.0 / 7.0));
        painter.taper(from, to, 0.009 * grow, 0.009 * grow, NEAR);
    }
    let arm = Vec2::X * 0.085 * grow;
    painter.taper(top - arm, top + arm, 0.024 * grow, 0.024 * grow, NEAR);
}

/// A rope that sags. Returns the place this far along it.
fn cable(painter: &mut Painter, from: Vec2, to: Vec2, sag: f32, share: f32, grow: f32) -> Vec2 {
    let spot = |share: f32| from.lerp(to, share) - Vec2::Y * 4.0 * share * (1.0 - share) * sag;
    let points: Vec<_> = (0..=30).map(|i| (spot(i as f32 / 30.0), 0.007 * grow, NEAR)).collect();
    painter.ribbon(&points, false);
    spot(share)
}

fn paint_cabin(painter: &mut Painter, at: Vec2, size: f32) {
    // It has hung there for years, a little crooked.
    let right = Vec2::new(1.0, 0.07).normalize();
    let up = right.perp();
    let spot = |x: f32, y: f32| at + (right * x + up * y) * size;
    painter.taper(at, spot(0.0, -0.75), 0.09 * size, 0.09 * size, NEAR);
    let body = [
        (-0.80, -0.80),
        (-0.92, -1.05),
        (-0.86, -1.75),
        (0.86, -1.75),
        (0.92, -1.05),
        (0.80, -0.80),
    ];
    painter.shape(&body.map(|(x, y)| spot(x, y)), NEAR);
    for x in [-0.56, 0.0, 0.56] {
        painter.block(spot(x, -1.12), Vec2::new(0.21, 0.19) * size, right, ROAD);
    }
}

/// Fir trees along the lower edge.
fn forest(painter: &mut Painter, half: Vec2) {
    let ground = |x: f32| -0.86 + 0.07 * wander(x * 2.0 + 3.0, 21) + 0.10 * x * x;
    painter.band((0..=30).map(|i| {
        let x = i as f32 / 30.0 * 2.7 - 1.35;
        let top = Vec2::new(x, ground(x)) * half;
        [(top, TREES), (Vec2::new(top.x, -half.y * 1.3), TREES)]
    }));
    for i in 0..58u32 {
        let x = (i as f32 + 0.8 * chance(i + 300)) / 58.0 * 2.7 - 1.35;
        let high = (0.09 + 0.15 * chance(i + 500).powi(2)) * half.y;
        let foot = Vec2::new(x, ground(x) - 0.02) * half;
        for (low, top, wide) in [(0.0, 0.55, 0.25), (0.25, 0.78, 0.19), (0.5, 1.0, 0.13)] {
            let [low, top] = [low, top].map(|up| foot + Vec2::Y * up * high);
            painter.shape(&[low - Vec2::X * wide * high, low + Vec2::X * wide * high, top], TREES);
        }
    }
}
