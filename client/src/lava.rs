//! What lava looks like. The sim says where it is and what it does, and all of this
//! is only there to look at.
//!
//! The brightest thing about it is its surface, a thin line that's nearly white,
//! because that's where it gets dangerous. Below it's darker, and above it only a
//! faint light hangs in the air, so that spiders and blades stand out. All of it is
//! behind them.

use crate::light::Light;
use crate::paint::{Ink, Painter, chance, wander};
use crate::walls::Walls;
use sim::{Pool, Vec2};

/// The color of its light, and of what splashes out of it.
pub const GLOW: Ink = Ink::hex(0xff6a14);
/// The same for its brightest parts.
pub const BLAZE: Ink = Ink::hex(0xffc94a);

/// From the surface down: how deep, and which color it has there. They're light, so
/// more than 1 glows.
const DEPTHS: [(f32, Ink); 6] = [
    (0.0, Ink(3.5, 1.85, 0.42, 1.0)),
    (0.07, Ink(2.7, 0.78, 0.055, 1.0)),
    (0.20, Ink(1.65, 0.27, 0.016, 1.0)),
    (0.55, Ink(0.90, 0.090, 0.007, 1.0)),
    (1.20, Ink(0.42, 0.030, 0.004, 1.0)),
    (2.40, Ink(0.15, 0.010, 0.003, 1.0)),
];
/// From the surface up: how high, and how much light hangs in the air there.
const HEIGHTS: [(f32, f32); 5] =
    [(0.0, 0.42), (0.35, 0.21), (1.0, 0.085), (2.2, 0.022), (3.8, 0.0)];
/// One column every so many meters.
const STEP: f32 = 0.16;
/// Never deeper than this into the rock around it, so that no gap shows.
const TUCKED: f32 = 0.05;
/// A lamp every so many meters.
const LAMPS_APART: f32 = 1.7;
/// How many seconds a splash makes waves.
const WAVES: f32 = 1.3;

/// A piece of the surface from shore to shore.
#[derive(Clone)]
struct Lake {
    top: f32,
    /// Places along the surface, each with the height of the rock below it.
    columns: Vec<Vec2>,
    seed: u32,
}

#[derive(Clone)]
struct Splash {
    at: Vec2,
    strong: f32,
    age: f32,
}

#[derive(Clone, Default)]
pub struct Lava {
    pub pools: Vec<Pool>,
    lakes: Vec<Lake>,
    splashes: Vec<Splash>,
    time: f32,
}

impl Lava {
    pub fn new(pools: &[Pool], walls: &Walls) -> Self {
        let lakes = pools.iter().flat_map(|pool| lakes(pool, walls)).collect();
        Lava { pools: pools.to_vec(), lakes, splashes: Vec::new(), time: 0.0 }
    }

    /// Somebody fell in, and it makes waves.
    pub fn splash(&mut self, at: Vec2, speed: f32) {
        let strong = (0.10 + speed * 0.012).min(0.42);
        self.splashes.push(Splash { at, strong, age: 0.0 });
    }

    pub fn update(&mut self, seconds: f32) {
        // It starts over long before the numbers get too big to be smooth.
        self.time = (self.time + seconds) % 7200.0;
        self.splashes.iter_mut().for_each(|splash| splash.age += seconds);
        self.splashes.retain(|splash| splash.age < WAVES);
    }

    /// The place where a blade goes into it.
    pub fn dips(&self, handle: Vec2, tip: Vec2) -> Option<Vec2> {
        self.lakes.iter().find_map(|lake| {
            let share = (handle.y - lake.top) / (handle.y - tip.y).max(0.01);
            let at = handle.lerp(tip, share.clamp(0.0, 1.0));
            let [first, last] = lake.shores();
            (handle.y > lake.top && tip.y < lake.top && at.x > first && at.x < last).then_some(at)
        })
    }

    /// The same place, or right above the surface for one that's in it.
    pub fn out_of(&self, at: Vec2) -> Vec2 {
        let is_in = |lake: &&Lake| {
            let next = lake.columns.partition_point(|column| column.x < at.x);
            let deepest = lake.columns.get(next).filter(|_| next > 0);
            deepest.is_some_and(|column| at.y > column.y && at.y <= lake.top)
        };
        self.lakes.iter().find(is_in).map_or(at, |lake| Vec2::new(at.x, lake.top + 0.05))
    }

    /// Its light on the rocks around it, which is always there.
    pub fn still_lights(&self) -> impl Iterator<Item = Light> + '_ {
        let ink = GLOW.deep().bright(0.50);
        self.lamps(LAMPS_APART).map(move |at| Light { at, ink, reach: 8.0 })
    }

    /// And the part of it that flickers.
    pub fn lights(&self) -> impl Iterator<Item = Light> + '_ {
        self.lamps(5.5).enumerate().map(|(i, at)| {
            let strong = 0.34 + 0.24 * wander(self.time * 1.7, 40 + i as u32);
            Light { at, ink: GLOW.bright(strong), reach: 9.0 }
        })
    }

    fn lamps(&self, apart: f32) -> impl Iterator<Item = Vec2> + '_ {
        self.lakes.iter().flat_map(move |lake| {
            let [first, last] = lake.shores();
            let count = ((last - first) / apart).ceil().max(1.0);
            let place = move |i: u32| first + (last - first) * (i as f32 + 0.5) / count;
            (0..count as u32).map(move |i| Vec2::new(place(i), lake.top + 0.25))
        })
    }

    /// How much higher it stands here than when it's calm.
    fn wave(&self, lake: &Lake, x: f32) -> f32 {
        let t = self.time;
        let calm = 0.045 * wander(x * 0.7 + t * 0.55, lake.seed)
            + 0.030 * wander(x * 1.9 - t * 0.9, lake.seed + 1);
        let waves = self.splashes.iter().filter(|splash| (splash.at.y - lake.top).abs() < 1.0);
        let waves = waves.map(|splash| {
            // Two crests that run apart, and a hole between them that closes.
            let far = (x - splash.at.x).abs();
            let left = 1.0 - splash.age / WAVES;
            let crest = (-((far - 0.35 - 5.5 * splash.age) / 0.45).powi(2)).exp();
            let hole = (-(far / 0.5).powi(2) - 6.0 * splash.age).exp();
            splash.strong * left * left * (crest - 0.8 * hole)
        });
        // Not at the shore, or it would lie on the rock there.
        let [first, last] = lake.shores();
        let free = ((x - first).min(last - x) / 0.6).clamp(0.0, 1.0);
        (calm + waves.sum::<f32>()) * free
    }

    pub fn paint(&self, painter: &mut Painter) {
        painter.neon();
        for lake in &self.lakes {
            self.paint_air(painter, lake);
            self.paint_body(painter, lake);
            self.paint_crust(painter, lake);
            self.paint_bubbles(painter, lake);
            self.paint_embers(painter, lake);
        }
    }

    /// Hot air over it, a little uneven, and always moving.
    fn paint_air(&self, painter: &mut Painter, lake: &Lake) {
        // It thins out towards the shores, so that it has no edge there.
        let [first, last] = lake.shores();
        let wide = 2.4f32.min((last - first) * 0.4);
        let thin = move |x: f32| {
            let share = ((x - first).min(last - x) / wide).clamp(0.0, 1.0);
            share * share * (3.0 - 2.0 * share)
        };
        let row = |(high, strong): (f32, f32)| {
            lake.columns.iter().step_by(2).chain(lake.columns.last()).map(move |column| {
                let uneven = 1.0 + 0.45 * wander(column.x * 0.55 + self.time * 0.4, lake.seed + 5);
                let at = Vec2::new(column.x, lake.top + high * uneven);
                (at, GLOW.light().bright(strong * uneven * thin(column.x)))
            })
        };
        for two in HEIGHTS.windows(2) {
            painter.band(row(two[0]).zip(row(two[1])).map(|(low, high)| [low, high]));
        }
    }

    fn paint_body(&self, painter: &mut Painter, lake: &Lake) {
        let row = |(deep, ink): (f32, Ink)| {
            lake.columns.iter().map(move |column| {
                let x = column.x;
                let top = lake.top + if deep < 0.3 { self.wave(lake, x) } else { 0.0 };
                // Brighter and darker places drift through it, slower further down.
                let slow = self.time * 0.35 / (1.0 + deep);
                let flow = wander(x * 0.55 + slow, lake.seed + 7 + (deep * 9.0) as u32)
                    + 0.6 * wander(x * 1.7 - slow * 1.6, lake.seed + 21);
                let ink = ink.bright(1.0 + 0.42 * flow * (deep * 4.0).min(1.0));
                (Vec2::new(x, (top - deep).max(column.y)), Ink(ink.0, ink.1, ink.2, 1.0))
            })
        };
        for two in DEPTHS.windows(2) {
            painter.band(row(two[0]).zip(row(two[1])).map(|(high, low)| [high, low]));
        }
        // Whatever is deeper than that is as dark as the last color.
        let (deepest, ink) = DEPTHS[DEPTHS.len() - 1];
        painter.band(row((deepest, ink)).zip(&lake.columns).map(|(high, low)| [high, (*low, ink)]));
    }

    /// Dark plates that float along, already cold on top.
    fn paint_crust(&self, painter: &mut Painter, lake: &Lake) {
        let [first, last] = lake.shores();
        let long = last - first;
        for i in 0..(long / 1.5) as u32 {
            let [a, b, c] = [0, 1, 2].map(|n| chance(lake.seed + 31 * i + n));
            let speed = 0.10 + 0.16 * b;
            let share = (a + self.time * speed / long).fract();
            let middle = first + long * share;
            // It comes up and melts again before it gets to a shore.
            let whole = (share.min(1.0 - share) * long / 1.2).min(1.0);
            let half = (0.22 + 0.42 * c) * whole;
            let points = (-3..=3).map(|n| {
                let off = n as f32 / 3.0;
                let x = middle + off * half;
                let y = lake.top + self.wave(lake, x) - 0.055 - 0.035 * b;
                let thick = 0.085 * (1.0 - off * off * 0.85) * whole;
                (Vec2::new(x, y), thick, Ink(0.20, 0.022, 0.006, 0.94))
            });
            painter.ribbon(&points.collect::<Vec<_>>(), false);
        }
    }

    /// They swell up, burst, and throw a few drops.
    fn paint_bubbles(&self, painter: &mut Painter, lake: &Lake) {
        let [first, last] = lake.shores();
        for i in 0..((last - first) / 2.0).ceil() as u32 {
            let seed = lake.seed + 400 + 17 * i;
            let turns = self.time / (1.7 + 2.2 * chance(seed)) + chance(seed + 1);
            // Another place and another size every time.
            let turn = seed + 7919 * (turns as u32 % 4096);
            let [a, b] = [2, 3].map(|n| chance(turn + n));
            let x = first + 0.5 + (last - first - 1.0).max(0.0) * a;
            let at = Vec2::new(x, lake.top + self.wave(lake, x));
            let size = 0.09 + 0.15 * b * b;
            let now = turns.fract();
            if now < 0.62 {
                let grown = size * (now / 0.62).sqrt();
                let middle = at + Vec2::Y * grown * 0.25;
                let [heart, rim] = [Ink(1.5, 0.40, 0.03, 1.0), Ink(3.0, 1.55, 0.28, 1.0)];
                painter.orb(middle, Vec2::new(grown, grown * 0.85), Vec2::X, heart, rim);
                continue;
            }
            let age = (now - 0.62) * 2.2;
            for n in 0..4 {
                let [side, up] = [4, 8].map(|k| chance(turn + k + n));
                let go = Vec2::new((side - 0.5) * 2.6, 2.2 + 2.6 * up);
                let place = at + go * age - Vec2::Y * 8.0 * age * age;
                if place.y > at.y {
                    painter.glow(place, 0.055 + 0.03 * side, BLAZE.light().bright(2.6));
                }
            }
        }
    }

    fn paint_embers(&self, painter: &mut Painter, lake: &Lake) {
        let [first, last] = lake.shores();
        for i in 0..((last - first) * 0.9) as u32 {
            let seed = lake.seed + 900 + 13 * i;
            let turns = self.time / (2.4 + 2.6 * chance(seed)) + chance(seed + 1);
            let turn = seed + 7919 * (turns as u32 % 4096);
            let [a, b] = [2, 3].map(|n| chance(turn + n));
            let up = turns.fract();
            let sway = 0.35 * wander(up * 3.0, turn) + 0.5 * (b - 0.5) * up;
            let x = first + (last - first) * a + sway;
            let at = Vec2::new(x, lake.top + (1.4 + 2.8 * b) * up);
            let strong = (up * 8.0).min(1.0) * (1.0 - up) * (1.0 - up);
            painter.glow(at, 0.045 + 0.035 * a, GLOW.mix(BLAZE, b).light().bright(2.4 * strong));
        }
    }
}

impl Lake {
    fn shores(&self) -> [f32; 2] {
        [self.columns[0].x, self.columns[self.columns.len() - 1].x]
    }
}

/// Where a pool can be seen: a rock in the middle of one makes two lakes.
fn lakes(pool: &Pool, walls: &Walls) -> Vec<Lake> {
    let top = pool.at.y + pool.size.y / 2.0;
    let [left, right] = [-0.5, 0.5].map(|side| pool.at.x + side * pool.size.x);
    let just_below = |x: f32| Vec2::new(x, top - 0.01);
    let is_open = |x: f32| walls.surface_around(just_below(x)).is_none();
    let column = |x: f32| {
        let deep = walls.distance(just_below(x), -Vec2::Y, pool.size.y);
        Vec2::new(x, top - 0.01 - deep - TUCKED)
    };
    // The exact place of a shore between an open place and a closed one.
    let shore = |mut open: f32, mut closed: f32| {
        for _ in 0..12 {
            let middle = (open + closed) / 2.0;
            if is_open(middle) { open = middle } else { closed = middle }
        }
        Vec2::new(open, top - TUCKED)
    };
    let count = ((right - left) / STEP).ceil().max(1.0) as u32;
    let place = |i: u32| left + (right - left) * i as f32 / count as f32;
    let mut all: Vec<Lake> = Vec::new();
    let mut now: Vec<Vec2> = Vec::new();
    let mut end = |columns: Vec<Vec2>| {
        if columns.len() > 3 {
            let seed = 1000 * (all.len() as u32 + 1) + (pool.at.x * 10.0) as i32 as u32 % 997;
            all.push(Lake { top, columns, seed });
        }
    };
    for i in 0..=count {
        let x = place(i);
        match (is_open(x), now.is_empty()) {
            (true, true) if i > 0 => now.extend([shore(x, place(i - 1)), column(x)]),
            (true, _) => now.push(column(x)),
            (false, false) => {
                now.push(shore(place(i - 1), x));
                end(std::mem::take(&mut now));
            }
            (false, true) => {}
        }
    }
    end(now);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::SolidView;

    /// A pool between two rocks, on a floor.
    fn lava() -> Lava {
        let rock = |x: f32, y: f32, w: f32, h: f32| SolidView {
            at: Vec2::new(x, y),
            half_size: Vec2::new(w, h) / 2.0,
            right: Vec2::X,
        };
        let solids =
            [rock(-6.0, 0.0, 6.0, 4.0), rock(6.0, 0.0, 6.0, 4.0), rock(0.0, -3.0, 20.0, 2.0)];
        let pool = Pool { at: Vec2::new(0.0, -0.5), size: Vec2::new(8.0, 3.0) };
        Lava::new(&[pool], &Walls::new(&solids, Vec2::new(30.0, 20.0)))
    }

    #[test]
    fn it_ends_where_the_rock_begins() {
        let lava = lava();
        assert_eq!(lava.lakes.len(), 1);
        let [first, last] = lava.lakes[0].shores();
        assert!((first + 3.0).abs() < 0.01 && (last - 3.0).abs() < 0.01, "{first} to {last}");
        let deepest = lava.lakes[0].columns.iter().map(|it| it.y).fold(f32::MAX, f32::min);
        assert!((deepest + 2.0).abs() < 0.1, "{deepest}");
        assert!(lava.still_lights().all(|light| light.at.x.abs() < 3.0 && light.at.y > 1.0));
    }

    #[test]
    fn a_blade_dips_in_only_where_there_is_lava() {
        let lava = lava();
        let dip = lava.dips(Vec2::new(0.0, 3.0), Vec2::new(0.0, -1.0));
        assert!(dip.unwrap().distance(Vec2::new(0.0, 1.0)) < 0.01);
        assert!(lava.dips(Vec2::new(5.0, 3.0), Vec2::new(5.0, -1.0)).is_none());
        assert!(lava.dips(Vec2::new(0.0, 3.0), Vec2::new(0.0, 1.5)).is_none());
    }

    /// Waves move the surface a little, but not so much that it lies about how high
    /// the lava is.
    #[test]
    fn waves_stay_small_and_calm_down() {
        let mut lava = lava();
        let highest = |lava: &Lava| {
            let xs = (-29..=29).map(|x| x as f32 / 10.0);
            xs.map(|x| lava.wave(&lava.lakes[0], x).abs()).fold(0.0, f32::max)
        };
        assert!(highest(&lava) < 0.08);
        lava.splash(Vec2::new(0.0, 1.0), 40.0);
        for _ in 0..60 {
            lava.update(1.0 / 60.0);
            assert!(highest(&lava) < 0.55, "{}", highest(&lava));
        }
        lava.update(0.5);
        assert!(lava.splashes.is_empty() && highest(&lava) < 0.08);
    }
}
