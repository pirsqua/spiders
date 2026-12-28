//! Sparks, paint, explosions and flashes. They start when something happens in
//! the match, live for a moment, and never flow back into the sim.

use crate::haze::Haze;
use crate::lens::Lens;
use crate::light::Light;
use crate::paint::{Ink, Painter, chance, side, towards, wander};
use crate::spider::Colors;
use crate::walls::Walls;
use sim::Vec2;
use std::f32::consts::{PI, TAU};

/// More than this at once is only noise, and costs time on a small computer.
const MOST_SPARKS: usize = 900;
const MOST_SPLATS: usize = 70;
const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

/// A glowing bit of metal: short, fat and hot.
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

/// A thin circle, for small things like a web that sticks.
struct Ring {
    at: Vec2,
    ink: Ink,
    size: f32,
    age: f32,
    life: f32,
}

/// Fireworks that go off a little later.
struct Rocket {
    /// Where on the screen: 0 is the middle, and 0.5 the edge.
    share: Vec2,
    colors: Colors,
    wait: f32,
}

struct Flash {
    at: Vec2,
    ink: Ink,
    reach: f32,
    age: f32,
    life: f32,
}

/// Points of light where two things hit each other.
struct Star {
    at: Vec2,
    ink: Ink,
    size: f32,
    turn: f32,
    age: f32,
}
const STAR_LIFE: f32 = 0.13;

/// The heart of an explosion: a disc of light that burns away from the inside.
struct Blast {
    at: Vec2,
    colors: Colors,
    size: f32,
    seed: u32,
    age: f32,
}
const BLAST_LIFE: f32 = 0.42;

/// Bends the picture like a lens, see `finish.wgsl`.
struct Shock {
    at: Vec2,
    size: f32,
    strength: f32,
    age: f32,
}
const SHOCK_LIFE: f32 = 0.5;

/// Wet paint on its way to a wall.
struct Drop {
    at: Vec2,
    velocity: Vec2,
    size: f32,
    ink: Ink,
    age: f32,
}

/// Paint on a wall. For each place along it: how deep the paint sits, and how
/// much further it runs down in the end.
struct Splat {
    rows: Vec<(Vec2, f32, f32)>,
    specks: Vec<(Vec2, f32)>,
    into: Vec2,
    ink: Ink,
    age: f32,
}
const SPLAT_LIFE: f32 = 26.0;

/// A leg that lost its spider.
struct Leg {
    at: Vec2,
    velocity: Vec2,
    angle: f32,
    spin: f32,
    size: f32,
    bend: f32,
    colors: Colors,
    left: f32,
}
const LEG_LIFE: f32 = 2.6;

/// What's left of a web after letting go.
struct LooseWeb {
    from: Vec2,
    to: Vec2,
    ink: Ink,
    age: f32,
}
const LOOSE_WEB_LIFE: f32 = 0.45;

/// Dust in the air. It shows where light is, and which way the air goes.
struct Mote {
    at: Vec2,
    size: f32,
    seed: u32,
}

#[derive(Default)]
pub struct Effects {
    sparks: Vec<Spark>,
    rings: Vec<Ring>,
    flashes: Vec<Flash>,
    rockets: Vec<Rocket>,
    stars: Vec<Star>,
    blasts: Vec<Blast>,
    shocks: Vec<Shock>,
    drops: Vec<Drop>,
    splats: Vec<Splat>,
    legs: Vec<Leg>,
    loose_webs: Vec<LooseWeb>,
    motes: Vec<Mote>,
    /// Goes up all the time, to make everything a little irregular.
    turn: f32,
    count: u32,
    time: f32,
}

impl Effects {
    /// A clean room for the next round. Only the dust stays.
    pub fn clear(&mut self) {
        let motes = std::mem::take(&mut self.motes);
        *self = Effects { motes, turn: self.turn, time: self.time, ..Effects::default() };
    }

    fn next(&mut self) -> f32 {
        self.count = self.count.wrapping_add(1);
        chance(self.count)
    }

    pub fn burst(&mut self, burst: Burst) {
        for _ in 0..burst.count {
            // Steps of the golden angle spread out evenly without being regular.
            self.turn += 2.399_963;
            let (a, b, c) = (self.next(), self.next(), self.next());
            let around = towards(self.turn);
            let velocity =
                (around + burst.towards).clamp_length_max(1.6) * burst.speed * (0.15 + 0.85 * a);
            // A few big ones among many small ones.
            let width = burst.width * (0.55 + 1.25 * b * b * b);
            let life = burst.life * (0.4 + 0.6 * c);
            let (drag, gravity) = (1.9, 20.0);
            let at = burst.at + around * width;
            let ink = burst.ink;
            self.sparks.push(Spark { at, velocity, width, ink, drag, gravity, left: life, life });
        }
    }

    /// Glowing specks that hang in the air for a while.
    pub fn embers(&mut self, at: Vec2, ink: Ink, count: u32) {
        let before = self.sparks.len();
        let (speed, towards) = (8.0, Vec2::ZERO);
        self.burst(Burst { at, ink, count, speed, towards, width: 0.05, life: 2.4 });
        for spark in &mut self.sparks[before..] {
            (spark.drag, spark.gravity) = (3.0, 0.6);
        }
    }

    /// Fireworks all over the screen, for whoever wins the match.
    pub fn fireworks(&mut self, colors: Colors) {
        for i in 0..14 {
            let share = Vec2::new(self.next() - 0.5, self.next() * 0.65 - 0.22) * 0.8;
            let wait = 0.35 + 0.33 * i as f32 + 0.25 * self.next();
            self.rockets.push(Rocket { share, colors, wait });
        }
    }

    /// Sets off the rockets whose time has come, where the camera looks.
    pub fn set_off(&mut self, lens: &Lens, seconds: f32) {
        self.rockets.iter_mut().for_each(|rocket| rocket.wait -= seconds);
        let (now, later) =
            std::mem::take(&mut self.rockets).into_iter().partition(|rocket| rocket.wait <= 0.0);
        self.rockets = later;
        let now: Vec<Rocket> = now;
        for Rocket { share, colors, .. } in now {
            let at = lens.center + lens.size() * share;
            let (one, other) = if self.next() > 0.5 {
                (colors.body, colors.tips)
            } else {
                (colors.tips, colors.body)
            };
            self.flash(at, one.bright(5.0), 13.0, 0.7);
            self.star(at, WHITE.bright(4.0), 3.0);
            let before = self.sparks.len();
            for (ink, count, speed) in [(one, 64, 30.0), (other, 30, 14.0)] {
                let (ink, towards) = (ink.bright(4.5), Vec2::ZERO);
                self.burst(Burst { at, ink, count, speed, towards, width: 0.09, life: 1.9 });
            }
            // They stop in the air as a ball and then sink.
            for spark in &mut self.sparks[before..] {
                (spark.drag, spark.gravity) = (3.4, 5.0);
            }
        }
    }

    pub fn ring(&mut self, at: Vec2, ink: Ink, size: f32, life: f32) {
        self.rings.push(Ring { at, ink, size, age: 0.0, life });
    }

    pub fn flash(&mut self, at: Vec2, ink: Ink, reach: f32, life: f32) {
        self.flashes.push(Flash { at, ink, reach, age: 0.0, life });
    }

    pub fn star(&mut self, at: Vec2, ink: Ink, size: f32) {
        let turn = self.next() * PI;
        self.stars.push(Star { at, ink, size, turn, age: 0.0 });
    }

    pub fn shock(&mut self, at: Vec2, size: f32, strength: f32) {
        self.shocks.push(Shock { at, size, strength, age: 0.0 });
    }

    pub fn loose_web(&mut self, from: Vec2, to: Vec2, ink: Ink) {
        self.loose_webs.push(LooseWeb { from, to, ink, age: 0.0 });
    }

    /// The big one, for a spider that goes down. `towards` is where the blade
    /// was going, and `legs` are the hips, knees and feet it had.
    pub fn explosion(
        &mut self,
        at: Vec2,
        colors: Colors,
        way: Vec2,
        legs: &[[Vec2; 3]],
        haze: &mut Haze,
        lens: &mut Lens,
    ) {
        let hot = colors.body.mix(WHITE, 0.6);
        self.count = self.count.wrapping_add(5);
        self.blasts.push(Blast { at, colors, size: 4.5, seed: self.count, age: 0.0 });
        self.flash(at, colors.body.mix(WHITE, 0.10).bright(13.0), 19.0, 0.55);
        self.flash(at, colors.body.bright(1.6), 9.0, 1.7);
        self.star(at, hot.bright(5.0), 6.5);
        self.shock(at, 11.0, 0.034);
        lens.hit(0.85);
        haze.blast(at, 4.2, 26.0, colors.body.bright(0.55));

        let push = way * 0.45;
        for (ink, count, speed, width, life) in [
            (hot.bright(6.0), 34, 36.0, 0.11, 0.7),
            (colors.body.bright(4.2), 72, 27.0, 0.14, 1.5),
            (colors.tips.bright(4.0), 40, 20.0, 0.12, 1.7),
        ] {
            self.burst(Burst { at, ink, count, speed, towards: push, width, life });
        }
        self.embers(at, colors.body.bright(4.0), 46);

        for i in 0..30 {
            let (a, b) = (self.next(), self.next());
            let velocity = (towards(i as f32 * 2.399_963) + push * 1.3) * (5.0 + 17.0 * a);
            let size = 0.09 + 0.26 * b * b;
            let ink = if i % 5 == 4 { colors.tips } else { colors.body };
            self.drops.push(Drop { at, velocity, size, ink: ink.bright(0.95), age: 0.0 });
        }
        for [hip, knee, foot] in legs {
            let out = (*knee - at).normalize_or(Vec2::Y);
            let (a, b) = (self.next(), self.next());
            let apart = *foot - *hip;
            self.legs.push(Leg {
                at: *knee,
                velocity: (out + push) * (9.0 + 11.0 * a) + Vec2::Y * 3.0,
                angle: apart.y.atan2(apart.x),
                spin: (b - 0.5) * 34.0,
                size: hip.distance(*knee) / 0.74,
                bend: if b > 0.5 { 1.0 } else { -1.0 },
                colors,
                left: LEG_LIFE * (0.7 + 0.3 * a),
            });
        }
    }

    fn splat(&mut self, at: Vec2, size: f32, ink: Ink, walls: &Walls) {
        let Some((point, out)) = walls.side_at(at) else { return };
        let along = Vec2::new(-out.y, out.x);
        let half = size * 2.6;
        let seed = (self.next() * 9999.0) as u32;
        // Where it runs down: a place, a width and a length for each.
        let runs: Vec<_> = (0..3 + (size * 9.0) as u32)
            .map(|_| {
                let place = (self.next() * 2.0 - 1.0) * 0.8;
                let long = self.next();
                (place * half, 0.05 + 0.05 * self.next(), size * (0.3 + 2.0 * long * long))
            })
            .collect();
        // Down the face of a floor, but not up from a ceiling.
        let down = (0.25 + 0.75 * out.y).clamp(0.12, 1.0);
        let count = (half * 2.0 / 0.028) as i32;
        let mut rows = Vec::new();
        for i in 0..=count {
            let x = (i as f32 / count as f32 * 2.0 - 1.0) * half;
            let place = point + along * x;
            // Not around corners, and not into the open.
            let open = walls.surface_around(place + out * 0.03).is_none();
            let backed = walls.surface_around(place - out * 0.04).is_some();
            if !open || !backed {
                // Keep the longer piece.
                if rows.len() as i32 > count / 2 {
                    break;
                }
                rows.clear();
                continue;
            }
            let full = (1.0 - (x / half).powi(2)).max(0.0).sqrt();
            let lumps = 0.5 + 0.5 * wander(x * 3.0 / size, seed);
            let run = runs.iter().map(|(middle, wide, long)| {
                let off = (x - middle).abs() / wide;
                // A round end, and wider where it starts.
                let round = (1.0 - off * off).max(0.0).sqrt() * long;
                round + 0.10 * size * (-off * off * 0.4).exp()
            });
            let run = run.fold(0.0, f32::max) * full.sqrt() * down;
            rows.push((place, size * full * (0.22 + 0.62 * lumps), run));
        }
        let specks = (0..3 + (size * 8.0) as u32)
            .filter_map(|_| {
                let x = (self.next() * 2.0 - 1.0) * half * 1.15;
                let deep = size * (0.7 + 1.5 * self.next());
                let at = point + along * x - out * deep;
                let small = 0.018 + 0.05 * self.next().powi(2);
                let inside = walls.surface_around(at + out * 2.0 * small).is_some()
                    && walls.surface_around(at - out * 2.0 * small).is_some();
                inside.then_some((at, small))
            })
            .collect();
        if self.splats.len() >= MOST_SPLATS {
            self.splats.remove(0);
        }
        self.splats.push(Splat { rows, specks, into: -out, ink, age: 0.0 });
    }

    /// Moves everything on by this many seconds.
    pub fn update(&mut self, walls: &Walls, haze: &Haze, room: Vec2, seconds: f32) {
        self.time += seconds;
        self.turn += seconds * 6.0;
        self.move_motes(walls, haze, room, seconds);
        let extra = self.sparks.len().saturating_sub(MOST_SPARKS);
        self.sparks.drain(..extra);
        for spark in &mut self.sparks {
            spark.left -= seconds;
            spark.velocity *= (-spark.drag * seconds).exp();
            if spark.gravity < 2.0 {
                // Light enough for the wind to carry.
                spark.velocity += haze.wind(spark.at) * 4.0 * seconds;
            }
            spark.velocity.y -= spark.gravity * seconds;
            bounce(&mut spark.at, &mut spark.velocity, walls, seconds, 0.45);
        }
        self.sparks.retain(|spark| spark.left > 0.0);

        let mut wet = Vec::new();
        for drop in &mut self.drops {
            drop.age += seconds;
            drop.velocity.y -= 26.0 * seconds;
            drop.at += drop.velocity * seconds;
            if walls.surface_around(drop.at).is_some() {
                wet.push((drop.at, drop.size, drop.ink));
                drop.age = f32::MAX;
            }
        }
        self.drops.retain(|drop| drop.age < 3.0);
        for (at, size, ink) in wet {
            self.splat(at, size * 1.25, ink, walls);
        }

        for leg in &mut self.legs {
            leg.left -= seconds;
            leg.velocity.y -= 24.0 * seconds;
            leg.velocity *= (-0.5 * seconds).exp();
            if bounce(&mut leg.at, &mut leg.velocity, walls, seconds, 0.40) {
                leg.spin *= 0.55;
            }
            leg.angle += leg.spin * seconds;
        }
        self.legs.retain(|leg| leg.left > 0.0);

        self.rings.iter_mut().for_each(|ring| ring.age += seconds);
        self.rings.retain(|ring| ring.age < ring.life);
        self.flashes.iter_mut().for_each(|flash| flash.age += seconds);
        self.flashes.retain(|flash| flash.age < flash.life);
        self.stars.iter_mut().for_each(|star| star.age += seconds);
        self.stars.retain(|star| star.age < STAR_LIFE);
        self.blasts.iter_mut().for_each(|blast| blast.age += seconds);
        self.blasts.retain(|blast| blast.age < BLAST_LIFE);
        self.shocks.iter_mut().for_each(|shock| shock.age += seconds);
        self.shocks.retain(|shock| shock.age < SHOCK_LIFE);
        self.splats.iter_mut().for_each(|splat| splat.age += seconds);
        self.splats.retain(|splat| splat.age < SPLAT_LIFE);
        self.loose_webs.iter_mut().for_each(|web| web.age += seconds);
        self.loose_webs.retain(|web| web.age < LOOSE_WEB_LIFE);
    }

    fn move_motes(&mut self, walls: &Walls, haze: &Haze, room: Vec2, seconds: f32) {
        // One for every few square meters.
        let wanted = (room.x * room.y / 3.6) as u32;
        while self.motes.len() < wanted as usize {
            let seed = self.motes.len() as u32 + 1;
            let at = Vec2::new(chance(seed) - 0.5, chance(seed + 5000) - 0.5) * room;
            // Most are tiny, and a few are close to the camera and blurred.
            let near = chance(seed + 900);
            let size = if near > 0.95 { 0.13 } else { 0.014 + 0.022 * near };
            self.motes.push(Mote { at, size, seed });
        }
        for mote in &mut self.motes {
            let phase = self.time * 0.35 + mote.seed as f32;
            let own = Vec2::new(phase.sin() * 0.22, (phase * 0.7).cos() * 0.16 - 0.05);
            mote.at += (own + haze.wind(mote.at) * 0.75) * seconds;
            // Whoever leaves the room comes back in on the other side.
            for i in 0..2 {
                let half = room[i] / 2.0;
                if mote.at[i].abs() > half {
                    mote.at[i] -= mote.at[i].signum() * room[i];
                }
            }
            if let Some((point, out)) = walls.surface_around(mote.at) {
                mote.at = point + out * 0.02;
            }
        }
    }

    /// Everything here that shines on its surroundings.
    pub fn lights(&self) -> impl Iterator<Item = Light> + '_ {
        self.flashes.iter().map(|flash| {
            let left = 1.0 - flash.age / flash.life;
            Light { at: flash.at, ink: flash.ink.faded(left * left), reach: flash.reach }
        })
    }

    /// Where the picture bends right now: place, radius and strength.
    pub fn shocks(&self) -> impl Iterator<Item = (Vec2, f32, f32)> + '_ {
        self.shocks.iter().rev().map(|shock| {
            let age = shock.age / SHOCK_LIFE;
            let grown = 1.0 - (1.0 - age).powi(3);
            (shock.at, shock.size * grown, shock.strength * (1.0 - age).powi(2))
        })
    }

    /// What's behind the spiders: dust and paint on the walls.
    pub fn paint_behind(&self, painter: &mut Painter) {
        painter.needs_light(None);
        for mote in &self.motes {
            let twinkle = 0.55 + 0.45 * (self.time * 1.7 + mote.seed as f32 * 2.1).sin();
            if mote.size > 0.1 {
                let ink = WHITE.faded(0.10 * twinkle);
                painter.orb(mote.at, Vec2::splat(mote.size), Vec2::X, ink.light(), Ink::default());
            } else {
                let ink = WHITE.bright(1.5 * twinkle).light();
                painter.block(mote.at, Vec2::splat(mote.size), towards(mote.seed as f32), ink);
            }
        }
        painter.neon();
        for splat in &self.splats {
            // It lands bright and wet, and dries.
            let wet = (-splat.age * 1.6).exp();
            let left = ((SPLAT_LIFE - splat.age) / 6.0).min(1.0);
            let ink = splat.ink.bright(0.60 + 1.5 * wet).faded(left);
            // It spreads at once, and then takes its time to run down.
            let spread = 1.0 - (-splat.age * 14.0).exp();
            let ran = 1.0 - (-splat.age * 1.1).exp();
            painter.band(splat.rows.iter().map(|(at, deep, run)| {
                let end = *at + splat.into * (deep * spread + run * (0.25 * spread + 0.75 * ran));
                [(*at - splat.into * 0.035, ink), (end, ink.bright(0.62))]
            }));
            for (at, size) in &splat.specks {
                painter.circle(*at, *size * spread, ink.bright(0.8));
            }
            painter.needs_light(Some(-splat.into));
            let shine = WHITE.faded(0.42 * left).light();
            let row = |(at, ..): &(Vec2, f32, f32)| (*at - splat.into * 0.01, 0.055, shine);
            painter.ribbon(&splat.rows.iter().map(row).collect::<Vec<_>>(), false);
            painter.neon();
        }
    }

    pub fn paint(&self, painter: &mut Painter) {
        for web in &self.loose_webs {
            paint_loose_web(painter, web);
        }
        for leg in &self.legs {
            paint_leg(painter, leg);
        }
        for drop in &self.drops {
            let speed = drop.velocity.length();
            let along = drop.velocity.normalize_or(Vec2::X);
            let long = drop.size * (1.0 + (speed * 0.055).min(1.6));
            let shape = Vec2::new(long, drop.size * 0.85);
            painter.orb(drop.at, shape, along, drop.ink.bright(1.25), drop.ink.bright(0.85));
            let shine = drop.at + Vec2::new(-0.2, 0.32) * drop.size;
            painter.circle(shine, drop.size * 0.18, WHITE.bright(1.2));
        }
        for blast in &self.blasts {
            paint_blast(painter, blast);
        }
        for ring in &self.rings {
            let age = ring.age / ring.life;
            let radius = ring.size * (1.0 - (1.0 - age).powi(3));
            painter.ring(ring.at, radius, 0.30 * (1.0 - age), ring.ink.faded((1.0 - age).powi(2)));
        }
        for spark in &self.sparks {
            let left = (spark.left / spark.life).max(0.0);
            // Fast ones become streaks, and slow ones are fat drops of light.
            let long = (spark.velocity * 0.026).clamp_length_max(1.1);
            let width = spark.width * (left * 2.2).min(1.0);
            let (tail, head) = (spark.at - long, spark.at);
            // They cool down from white to their own color.
            let ink = spark.ink.faded((left * 3.0).min(1.0));
            let hot = ink.mix(WHITE.bright(4.0), (left - 0.62).max(0.0));
            painter.beam(tail, head, width * 4.5, ink.faded(0.02), ink.faded(0.09));
            painter.limb(tail, head, [width * 0.35, width], [ink.light(), hot.light()]);
            painter.circle(head, width * 0.5, hot.light());
        }
        for star in &self.stars {
            let left = 1.0 - star.age / STAR_LIFE;
            for i in 0..4 {
                let along = towards(star.turn + i as f32 * PI / 4.0);
                let long = star.size * (if i % 2 == 0 { 0.5 } else { 0.24 }) * (0.45 + 0.55 * left);
                let wide = Vec2::new(-along.y, along.x) * star.size * 0.035 * left;
                let ink = star.ink.light().faded(left);
                let (tip, middle) = (along * long, star.at);
                painter.shape(&[middle - tip, middle - wide, middle + tip, middle + wide], ink);
            }
            painter.glow(star.at, star.size * 0.34, star.ink.faded(0.6 * left));
        }
    }
}

/// Moves something, and bounces it off walls. Returns whether it hit one.
fn bounce(at: &mut Vec2, velocity: &mut Vec2, walls: &Walls, seconds: f32, keep: f32) -> bool {
    *at += *velocity * seconds;
    let Some((point, out)) = walls.surface_around(*at) else { return false };
    *at = point + out * 0.02;
    let into = velocity.dot(out).min(0.0);
    *velocity = (*velocity - out * into) * 0.80 - out * into * keep;
    true
}

fn paint_blast(painter: &mut Painter, blast: &Blast) {
    let age = blast.age;
    let grown = 1.0 - (1.0 - (age / 0.26).min(1.0)).powi(3);
    let outer = blast.size * (0.30 + 0.70 * grown);
    // The hole starts a moment later and catches up.
    let eaten = ((age - 0.025) / 0.34).clamp(0.0, 1.0).powf(0.62);
    let left = (1.0 - age / BLAST_LIFE).max(0.0);
    let (body, hot) = (blast.colors.body, blast.colors.body.mix(WHITE, 0.32));
    let turn = chance(blast.seed) * TAU;
    // Round bubbles all along the edge of the hole.
    let bubble = |angle: f32| {
        let a = ((angle * 4.5 + turn).sin()).abs().sqrt();
        let b = ((angle * 2.0 - turn * 2.0).sin()).abs().sqrt();
        0.80 + 0.17 * a + 0.12 * b
    };
    // Soot in the middle makes the light around it look brighter.
    painter.orb(
        blast.at,
        Vec2::splat(outer * eaten),
        Vec2::X,
        Ink(0.0, 0.0, 0.0, 0.62 * left),
        Ink(0.0, 0.0, 0.0, 0.30 * left),
    );
    const SIDES: u32 = 96;
    painter.band((0..=SIDES).map(|i| {
        let angle = i as f32 / SIDES as f32 * TAU;
        let spoke = towards(angle);
        let far = outer * (1.0 + 0.018 * wander(angle.sin() * 2.0 + turn, 1));
        let near = (outer * eaten * bubble(angle)).min(far);
        let share = eaten * 0.8;
        [
            (blast.at + spoke * near, hot.mix(body, share).bright(2.3 * (0.4 + 0.6 * left))),
            (blast.at + spoke * far, body.bright(1.05 * (0.4 + 0.6 * left))),
        ]
    }));
    // Rays that shoot out ahead of it.
    let out = (1.0 - age / 0.30).max(0.0);
    for i in 0..18u32 {
        let (a, b) = (chance(blast.seed + i * 3), chance(blast.seed + i * 3 + 1));
        let spoke = towards(turn + (i as f32 + 0.7 * a) / 18.0 * TAU);
        let start = outer * (0.80 + 0.55 * grown * b);
        let long = blast.size * (0.25 + 0.95 * b) * out;
        let ink = if i % 3 == 0 { hot } else { body };
        let wide = 0.05 + 0.13 * a;
        let (from, to) = (blast.at + spoke * start, blast.at + spoke * (start + long));
        painter.limb(from, to, [wide * out, 0.0], [ink.bright(5.0).light(); 2]);
        painter.limb(
            from,
            from - spoke * wide * 1.5,
            [wide * out, 0.0],
            [ink.bright(5.0).light(); 2],
        );
    }
}

fn paint_leg(painter: &mut Painter, leg: &Leg) {
    // The light in it goes out, with a flicker.
    let left = (leg.left / LEG_LIFE).clamp(0.0, 1.0);
    let flicker = if chance((leg.left * 22.0) as u32) > left * 2.0 { 0.35 } else { 1.0 };
    let (body, tips) = (leg.colors.body, leg.colors.tips);
    let gone = (left * 6.0).min(1.0);
    let along = towards(leg.angle);
    let bent = towards(leg.angle + 1.15 * leg.bend);
    let hip = leg.at - along * 0.62 * leg.size;
    let foot = leg.at + bent * 0.84 * leg.size;
    let power = (0.25 + 0.75 * left) * flicker;
    let wide = |width: f32| width * leg.size * gone;
    painter.limb(
        hip,
        leg.at,
        [wide(0.10), wide(0.09)],
        [body.bright(0.8 * power), body.bright(power)],
    );
    painter.limb(
        leg.at,
        foot,
        [wide(0.09), wide(0.02)],
        [body.bright(power), tips.bright(3.4 * power)],
    );
    painter.circle(leg.at, wide(0.06), body.bright(1.2 * power));
    painter.beam(leg.at, foot, wide(0.4), tips.bright(0.1 * power), tips.bright(0.4 * power));
}

fn paint_loose_web(painter: &mut Painter, web: &LooseWeb) {
    let age = web.age / LOOSE_WEB_LIFE;
    let left = (1.0 - age).powi(2);
    // It snaps towards the wall like a rubber band, and curls up.
    let end = web.from.lerp(web.to, 1.0 - (1.0 - age).powi(3));
    let across = side(end, web.to);
    const PIECES: u32 = 22;
    let point = |i: u32| {
        let share = i as f32 / PIECES as f32;
        let loose = (share * PI).sin();
        let curl = (share * 15.0 + web.age * 36.0).sin() * 0.30 * age.sqrt() * (1.0 - share);
        end.lerp(web.to, share) - Vec2::Y * loose * 7.0 * web.age * web.age + across * curl
    };
    let ink = web.ink.faded(left);
    let row = |size: f32, ink: Ink| (0..=PIECES).map(|i| (point(i), size, ink)).collect::<Vec<_>>();
    painter.ribbon(&row(0.24, ink.faded(0.28)), true);
    painter.ribbon(&row(0.034, ink.light()), false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::SolidView;

    #[test]
    fn an_explosion_paints_the_walls_and_ends() {
        let floor =
            SolidView { at: Vec2::new(0.0, -6.0), half_size: Vec2::new(12.0, 1.0), right: Vec2::X };
        let room = Vec2::new(20.0, 10.0);
        let walls = Walls::new(&[floor], room);
        let mut haze = Haze::new(room, &walls);
        let (mut effects, mut lens) = (Effects::default(), Lens::default());
        let ink = Ink(1.0, 0.2, 0.0, 1.0);
        let colors = Colors { body: ink, tips: ink, marks: 0 };
        effects.explosion(Vec2::new(0.0, -4.0), colors, Vec2::X, &[], &mut haze, &mut lens);
        assert!(lens.trouble() > 0.5);
        for _ in 0..90 {
            effects.update(&walls, &haze, room, 1.0 / 60.0);
        }
        assert!(effects.splats.len() > 5);
        assert!(effects.blasts.is_empty());
        for _ in 0..60 * 30 {
            effects.update(&walls, &haze, room, 1.0 / 60.0);
        }
        assert!(effects.sparks.is_empty() && effects.splats.is_empty() && effects.drops.is_empty());
    }

    #[test]
    fn fireworks_go_off_one_after_another_and_end() {
        let room = Vec2::new(20.0, 10.0);
        let (walls, mut haze) = (Walls::new(&[], room), Haze::default());
        haze.update(0.1);
        let mut effects = Effects::default();
        let ink = Ink(1.0, 0.2, 0.0, 1.0);
        effects.fireworks(Colors { body: ink, tips: ink, marks: 0 });
        assert!(effects.flashes.is_empty());
        let mut lens = Lens::default();
        lens.update(&[], room, 1.6, 0.1);
        for _ in 0..50 {
            effects.set_off(&lens, 1.0 / 60.0);
            effects.update(&walls, &haze, room, 1.0 / 60.0);
        }
        assert!(!effects.flashes.is_empty() && !effects.rockets.is_empty());
        for _ in 0..60 * 9 {
            effects.set_off(&lens, 1.0 / 60.0);
            effects.update(&walls, &haze, room, 1.0 / 60.0);
        }
        assert!(effects.rockets.is_empty() && effects.sparks.is_empty());
    }
}
