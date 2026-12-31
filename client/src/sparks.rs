//! Sparks: little bits of glowing metal. They fly off, slow down in the air,
//! fall, bounce off whatever they hit, and go out. Like all effects they're only
//! there to look at.

use crate::haze::Haze;
use crate::paint::{Ink, Painter, chance, towards};
use crate::walls::Walls;
use sim::Vec2;
use std::f32::consts::{PI, TAU};

/// More than this at once is only noise, and costs time on a small computer. The
/// oldest ones go first, and those are the dimmest anyway.
const MOST: usize = 480;
/// How brightly each of them shines on what it flies past, and how far, in meters.
const SHINES: f32 = 1.6;
const REACH: f32 = 1.8;
/// Hot steel. All sparks from blades have this one color, whoever they belong
/// to: it's neither anybody's body nor a wall, and one color stays readable
/// where a mix of four would be confetti.
pub const STEEL: Ink = Ink::hex(0xffdc46);

#[derive(Clone)]
struct Spark {
    at: Vec2,
    velocity: Vec2,
    width: f32,
    /// The color of the metal itself, and of the light around it.
    ink: Ink,
    glow: Ink,
    weight: Weight,
    /// Seconds left, and how many it started with.
    left: f32,
    life: f32,
}

/// How something moves through the air: the share of its speed that it loses
/// each second, and how hard it falls.
#[derive(Copy, Clone)]
pub struct Weight {
    drag: f32,
    gravity: f32,
}
pub const METAL: Weight = Weight { drag: 2.4, gravity: 17.0 };
/// Light enough for the wind to carry.
pub const EMBER: Weight = Weight { drag: 3.0, gravity: 0.6 };
/// It stops in the air and then sinks, so that many of them make a ball.
pub const FIREWORK: Weight = Weight { drag: 3.4, gravity: 5.0 };

/// A group of sparks that fly off together.
pub struct Burst {
    pub at: Vec2,
    /// The color you see. The first moment is white-hot, whatever it is.
    pub ink: Ink,
    pub count: u32,
    /// Speed of the fastest ones.
    pub speed: f32,
    /// Which way most of them go. Zero means every way.
    pub towards: Vec2,
    pub width: f32,
    pub life: f32,
}

#[derive(Clone, Default)]
pub struct Sparks {
    all: Vec<Spark>,
    /// Goes up all the time, so that no two bursts look the same.
    turn: f32,
    count: u32,
}

impl Sparks {
    /// The oldest ones make room for new ones.
    fn add(&mut self, spark: Spark) {
        if self.all.len() >= MOST {
            self.all.remove(0);
        }
        self.all.push(spark);
    }

    fn next(&mut self) -> f32 {
        self.count = self.count.wrapping_add(1);
        chance(self.count)
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.all.len()
    }

    /// An even spray in all directions, or more to one side.
    pub fn burst(&mut self, burst: Burst, weight: Weight) {
        for _ in 0..burst.count {
            // Steps of the golden angle spread out evenly without being regular.
            self.turn += 2.399_963;
            let (a, b, c) = (self.next(), self.next(), self.next());
            let around = towards(self.turn);
            let velocity =
                (around + burst.towards).clamp_length_max(1.6) * burst.speed * (0.15 + 0.85 * a);
            let width = burst.width * (0.75 + 0.5 * b);
            let life = burst.life * (0.4 + 0.6 * c);
            let at = burst.at + around * width;
            self.add(Spark::new(at, velocity, width, burst.ink, weight, life));
        }
    }

    /// Steel hits something at `at`. The sparks fly around whoever stands close
    /// by, at one of the places in `clear`, because that's where you look.
    pub fn strike(&mut self, at: Vec2, count: u32, speed: f32, way: Vec2, clear: &[Vec2]) {
        // Most of them leave in three jets. Spread out evenly, they would grow
        // into a ring.
        let jets: [f32; 3] = std::array::from_fn(|_| self.next() * TAU);
        for i in 0..count as usize {
            let (a, b, c) = (self.next(), self.next(), self.next());
            let free = (self.next() - 0.5) * TAU;
            let angle = match jets.get(i % 5) {
                Some(jet) => jet + free.powi(3) * 0.06,
                None => free,
            };
            let mut go = (towards(angle) * if way == Vec2::ZERO { 1.0 } else { 0.8 } + way)
                .normalize_or(Vec2::Y);
            for spot in clear {
                let to = (*spot - at).normalize_or_zero();
                let apart = to.perp_dot(go).atan2(go.dot(to));
                // Too close to that direction: fold it over to the side.
                if apart.abs() < TAU / 6.0 {
                    go = towards((TAU / 3.0 - apart.abs()).copysign(apart)).rotate(to);
                }
            }
            let velocity = go * speed * (0.08 + 1.35 * a * a) + Vec2::Y * 2.5;
            // Nearly all of one size, and a few that last longer than the others.
            let width = 0.038 + 0.028 * b * b;
            let life = 0.40 + 0.65 * c + if b > 0.86 { 0.55 } else { 0.0 };
            let at = at + go * 0.5 * b;
            // Some are heavier than others, so they don't stay side by side.
            let weight = Weight { drag: METAL.drag * (0.55 + 0.95 * free.abs() / PI), ..METAL };
            self.add(Spark::new(at, velocity, width, STEEL, weight, life));
        }
    }

    pub fn update(&mut self, walls: &Walls, haze: &Haze, seconds: f32) {
        self.turn += seconds * 6.0;
        for spark in &mut self.all {
            spark.left -= seconds;
            let Weight { drag, gravity } = spark.weight;
            spark.velocity *= (-drag * seconds).exp();
            if gravity < 2.0 {
                spark.velocity += haze.wind(spark.at) * 4.0 * seconds;
            }
            spark.velocity.y -= gravity * seconds;
            fly(&mut spark.at, &mut spark.velocity, walls, seconds);
        }
        self.all.retain(|spark| spark.left > 0.0);
    }

    /// Each one lights up what it flies past, so the edge of a platform twinkles
    /// where they land. They're far too small for shadows, and that saves time.
    pub fn shine(&self, painter: &mut Painter) {
        let rays: [Vec2; 6] = std::array::from_fn(|i| towards(i as f32 / 6.0 * TAU) * REACH);
        for spark in &self.all {
            let (power, _) = spark.look();
            painter.lamp(spark.at, REACH, spark.glow.bright(SHINES * power), &rays);
        }
    }

    pub fn paint(&self, painter: &mut Painter) {
        for spark in &self.all {
            let (power, size) = spark.look();
            let speed = spark.velocity.length();
            let along = spark.velocity / speed.max(0.01);
            // Short dashes along their way. Slow ones are nearly dots.
            let long = (0.06 + speed * 0.021).min(0.50) * size;
            let wide = spark.width * (0.55 + 0.45 * size);
            let middle = spark.at - along * long / 2.0;
            let half = Vec2::new(long, wide) / 2.0;
            let ink = Ink(0.0, 0.0, 0.0, power.min(1.0)).plus(spark.ink.bright(power));
            painter.dash(middle, along, half, ink, spark.glow.bright(power));
        }
    }
}

impl Spark {
    fn new(at: Vec2, velocity: Vec2, width: f32, ink: Ink, weight: Weight, life: f32) -> Self {
        let (ink, glow) = (ink.pure(), ink.deep());
        Spark { at, velocity, width, ink, glow, weight, left: life, life }
    }

    /// How bright it is, and its size as a share of the full one. It starts white-hot,
    /// and goes out by getting shorter and dimmer.
    fn look(&self) -> (f32, f32) {
        let left = (self.left / self.life).clamp(0.0, 1.0);
        let fresh = (-(self.life - self.left) * 12.0).exp();
        let power = (left * 1.8).min(1.0) * (1.0 + 2.2 * fresh);
        (power, (left * 2.4).min(1.0))
    }
}

/// Moves something small and fast, and bounces it off walls. It looks along the
/// whole way, because at this speed it would jump right through a platform.
fn fly(at: &mut Vec2, velocity: &mut Vec2, walls: &Walls, seconds: f32) {
    let step = *velocity * seconds;
    let far = step.length();
    let way = step / far.max(1.0e-6);
    let free = walls.distance(*at, way, far);
    if free >= far {
        *at += step;
        return;
    }
    let Some((point, out)) = walls.side_at(*at + way * free) else { return };
    *at = point + out * 0.02;
    let into = velocity.dot(out).min(0.0);
    // It loses some speed along the wall, and more of it into the wall.
    *velocity = (*velocity - out * into) * 0.78 - out * into * 0.50;
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::SolidView;

    const ROOM: Vec2 = Vec2::new(20.0, 10.0);

    /// A thin platform in the middle, and a floor below it.
    fn walls() -> Walls {
        let solid = |y: f32, half_size: Vec2| SolidView {
            at: Vec2::new(0.0, y),
            half_size,
            right: Vec2::X,
        };
        Walls::new(&[solid(0.0, Vec2::new(8.0, 0.2)), solid(-6.0, Vec2::new(40.0, 1.0))], ROOM)
    }

    fn one(at: Vec2, velocity: Vec2) -> Sparks {
        let spark = Spark::new(at, velocity, 0.05, STEEL, METAL, 9.0);
        Sparks { all: vec![spark], ..Sparks::default() }
    }

    #[test]
    fn a_fast_spark_bounces_off_a_platform_and_loses_speed() {
        // Fast enough to be on the other side after one picture, even a slow one.
        for seconds in [1.0 / 60.0, 0.1] {
            let (walls, haze) = (walls(), Haze::default());
            let mut sparks = one(Vec2::new(0.0, 1.0), Vec2::new(5.0, -70.0));
            let mut bounced = false;
            for _ in 0..30 {
                sparks.update(&walls, &haze, seconds);
                let spark = &sparks.all[0];
                assert!(spark.at.x.abs() > 8.0 || spark.at.y >= 0.2, "{} went through", spark.at);
                if !bounced && spark.velocity.y > 0.0 {
                    bounced = true;
                    assert!(spark.velocity.y < 45.0, "{}", spark.velocity);
                }
            }
            assert!(bounced);
        }
    }

    #[test]
    fn sparks_that_start_inside_a_wall_come_out() {
        let (walls, haze) = (walls(), Haze::default());
        let mut sparks = Sparks::default();
        sparks.strike(Vec2::ZERO, 60, 30.0, Vec2::ZERO, &[]);
        for _ in 0..3 {
            sparks.update(&walls, &haze, 1.0 / 60.0);
        }
        assert!(sparks.all.iter().all(|spark| walls.surface_around(spark.at).is_none()));
    }

    #[test]
    fn they_die_and_there_are_never_too_many() {
        let (walls, haze) = (walls(), Haze::default());
        let mut sparks = Sparks::default();
        for _ in 0..60 {
            sparks.strike(Vec2::Y * 2.0, 60, 30.0, Vec2::ZERO, &[]);
            sparks.update(&walls, &haze, 1.0 / 60.0);
            assert!(sparks.count() <= MOST);
        }
        assert!(sparks.count() > 200);
        for _ in 0..60 * 2 {
            sparks.update(&walls, &haze, 1.0 / 60.0);
        }
        assert_eq!(sparks.count(), 0);
    }

    #[test]
    fn they_fly_around_the_fighters() {
        let mut sparks = Sparks::default();
        let fighters = [Vec2::new(-3.0, -1.0), Vec2::new(3.0, -1.0)];
        sparks.strike(Vec2::ZERO, 200, 30.0, Vec2::ZERO, &fighters);
        // Slow ones fall down long before they get there.
        let at_one = |spark: &&Spark| {
            let near = |to: &Vec2| spark.velocity.normalize().dot(to.normalize()) > 0.85;
            spark.velocity.length() > 8.0 && fighters.iter().any(near)
        };
        let hits = sparks.all.iter().filter(at_one).count();
        assert!(hits < 10, "{hits} of 200 fly at a fighter");
    }
}
