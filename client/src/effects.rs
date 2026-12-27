//! Sparks, flashes and shockwaves. They start when something happens in the
//! match, live for a moment, and never flow back into the sim.

use crate::light::Light;
use crate::paint::{Ink, Painter};
use crate::walls::Walls;
use sim::Vec2;

/// More than this at once is only noise, and costs time on a small computer.
const MOST_SPARKS: usize = 1400;

struct Spark {
    at: Vec2,
    velocity: Vec2,
    width: f32,
    ink: Ink,
    /// Share of its speed that it loses each second, and how hard it falls.
    drag: f32,
    gravity: f32,
    /// Seconds left, and how many it started with.
    left: f32,
    life: f32,
}

/// A group of sparks that fly off together.
pub struct Burst {
    pub at: Vec2,
    pub ink: Ink,
    pub count: u32,
    /// Speed of the fastest ones.
    pub speed: f32,
    /// Which way most of them go. Zero means every way.
    pub towards: Vec2,
    pub width: f32,
    pub life: f32,
}

struct Ring {
    at: Vec2,
    ink: Ink,
    size: f32,
    thickness: f32,
    age: f32,
    life: f32,
}

struct Flash {
    at: Vec2,
    ink: Ink,
    reach: f32,
    age: f32,
    life: f32,
}

/// What's left of a web after letting go.
struct LooseWeb {
    from: Vec2,
    to: Vec2,
    ink: Ink,
    age: f32,
}
const LOOSE_WEB_LIFE: f32 = 0.35;

#[derive(Default)]
pub struct Effects {
    sparks: Vec<Spark>,
    rings: Vec<Ring>,
    flashes: Vec<Flash>,
    loose_webs: Vec<LooseWeb>,
    /// How hard the picture shakes, in meters. It fades on its own.
    shake: f32,
    /// Goes up all the time, to make everything a little irregular.
    turn: f32,
}

impl Effects {
    pub fn burst(&mut self, burst: Burst) {
        for _ in 0..burst.count {
            // Steps of the golden angle spread out evenly without being regular.
            self.turn += 2.399_963;
            let spread = 0.25 + 0.75 * (self.turn * 5.3).sin().abs();
            let around = Vec2::new(self.turn.cos(), self.turn.sin());
            let velocity = (around + burst.towards).clamp_length_max(1.6) * burst.speed * spread;
            let life = burst.life * (0.5 + 0.5 * (self.turn * 3.1).cos().abs());
            self.sparks.push(Spark {
                at: burst.at,
                velocity,
                width: burst.width,
                ink: burst.ink,
                drag: 2.2,
                gravity: 16.0,
                left: life,
                life,
            });
        }
    }

    /// Glowing specks that hang in the air for a while.
    pub fn embers(&mut self, at: Vec2, ink: Ink, count: u32) {
        let before = self.sparks.len();
        let (speed, towards) = (7.0, Vec2::ZERO);
        self.burst(Burst { at, ink, count, speed, towards, width: 0.07, life: 1.6 });
        for spark in &mut self.sparks[before..] {
            (spark.drag, spark.gravity) = (3.5, 2.0);
        }
    }

    pub fn ring(&mut self, at: Vec2, ink: Ink, size: f32, thickness: f32, life: f32) {
        self.rings.push(Ring { at, ink, size, thickness, age: 0.0, life });
    }

    pub fn flash(&mut self, at: Vec2, ink: Ink, reach: f32, life: f32) {
        self.flashes.push(Flash { at, ink, reach, age: 0.0, life });
    }

    pub fn loose_web(&mut self, from: Vec2, to: Vec2, ink: Ink) {
        self.loose_webs.push(LooseWeb { from, to, ink, age: 0.0 });
    }

    pub fn shake(&mut self, strength: f32) {
        self.shake = self.shake.max(strength);
    }

    /// The big one, for a spider that goes down.
    pub fn explosion(&mut self, at: Vec2, ink: Ink) {
        let hot = ink.mix(Ink(1.0, 1.0, 1.0, 1.0), 0.6);
        self.flash(at, ink.mix(hot, 0.35).bright(4.5), 13.0, 0.5);
        self.ring(at, ink.bright(5.0), 9.0, 1.3, 0.5);
        self.ring(at, hot.bright(4.0), 5.0, 0.5, 0.35);
        let everywhere = Vec2::ZERO;
        for (ink, count, speed, width, life) in [
            (hot.bright(5.0), 60, 34.0, 0.10, 0.55),
            (ink.bright(4.0), 130, 24.0, 0.12, 0.95),
            (ink.bright(2.5), 60, 12.0, 0.16, 1.3),
        ] {
            self.burst(Burst { at, ink, count, speed, towards: everywhere, width, life });
        }
        self.embers(at, ink.bright(3.0), 70);
        self.shake(0.55);
    }

    /// Moves everything on by this many seconds.
    pub fn update(&mut self, walls: &Walls, seconds: f32) {
        self.shake *= (-8.0 * seconds).exp();
        self.turn += seconds * 6.0;
        let extra = self.sparks.len().saturating_sub(MOST_SPARKS);
        self.sparks.drain(..extra);
        for spark in &mut self.sparks {
            spark.left -= seconds;
            spark.velocity *= (-spark.drag * seconds).exp();
            spark.velocity.y -= spark.gravity * seconds;
            spark.at += spark.velocity * seconds;
            if let Some((point, out)) = walls.surface_around(spark.at) {
                // Bounce off, and lose some speed.
                spark.at = point + out * 0.01;
                let into = spark.velocity.dot(out).min(0.0);
                spark.velocity = (spark.velocity - out * into * 1.6) * 0.75;
            }
        }
        self.sparks.retain(|spark| spark.left > 0.0);
        self.rings.iter_mut().for_each(|ring| ring.age += seconds);
        self.rings.retain(|ring| ring.age < ring.life);
        self.flashes.iter_mut().for_each(|flash| flash.age += seconds);
        self.flashes.retain(|flash| flash.age < flash.life);
        self.loose_webs.iter_mut().for_each(|web| web.age += seconds);
        self.loose_webs.retain(|web| web.age < LOOSE_WEB_LIFE);
    }

    /// Where the camera should be moved to, for the shaking.
    pub fn shaken(&self) -> Vec2 {
        Vec2::new((self.turn * 7.1).sin(), (self.turn * 9.7).cos()) * self.shake
    }

    /// The flashes, as light that falls on the walls.
    pub fn lights(&self) -> impl Iterator<Item = Light> + '_ {
        self.flashes.iter().map(|flash| {
            let left = 1.0 - flash.age / flash.life;
            Light { at: flash.at, ink: flash.ink.faded(left * left), reach: flash.reach }
        })
    }

    /// How far a shockwave pushes a speck in the air aside.
    pub fn push(&self, at: Vec2) -> Vec2 {
        let push = |ring: &Ring| {
            let (radius, left) = ring.now();
            let apart = at - ring.at;
            let near = 1.0 - ((apart.length() - radius).abs() / 1.6).min(1.0);
            apart.normalize_or_zero() * near * left * ring.thickness * 0.9
        };
        self.rings.iter().map(push).sum()
    }

    pub fn paint(&self, painter: &mut Painter) {
        for web in &self.loose_webs {
            let left = (1.0 - web.age / LOOSE_WEB_LIFE).powi(2);
            // It snaps towards the wall and sags.
            let end = web.from.lerp(web.to, 1.0 - left);
            let point = |i: u32| {
                let share = i as f32 / 12.0;
                let sag = (share * std::f32::consts::PI).sin() * 3.0 * web.age;
                end.lerp(web.to, share) - Vec2::Y * sag
            };
            for i in 0..12 {
                let ink = web.ink.faded(left);
                painter.beam(point(i), point(i + 1), 0.16, ink, ink);
            }
        }
        for ring in &self.rings {
            let (radius, left) = ring.now();
            painter.ring(
                ring.at,
                radius,
                ring.thickness * (0.3 + 0.7 * left),
                ring.ink.faded(left),
            );
        }
        for spark in &self.sparks {
            let left = (spark.left / spark.life).max(0.0);
            // Fast ones become streaks.
            let tail = spark.at - (spark.velocity * 0.045).clamp_length(spark.width, 1.8);
            let ink = spark.ink.faded(left.sqrt());
            let width = spark.width * (0.4 + 0.6 * left);
            painter.beam(tail, spark.at, width * 2.2, Ink::default(), ink);
            painter.taper(tail, spark.at, 0.0, width * 0.7, ink.light());
            painter.circle(spark.at, width * 0.35, ink.light());
        }
    }
}

impl Ring {
    /// How big it is now, and how much of its strength is left.
    fn now(&self) -> (f32, f32) {
        let age = self.age / self.life;
        // Fast at first, then slower.
        (self.size * (1.0 - (1.0 - age).powi(3)), (1.0 - age).powi(2))
    }
}
