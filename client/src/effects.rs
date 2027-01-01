//! Paint, explosions, flashes and fireworks. They start when something happens in
//! the match, live for a moment, and never flow back into the sim.

use crate::glow::Skin;
use crate::haze::Haze;
use crate::lens::Lens;
use crate::light::Light;
use crate::paint::{Ink, Painter, chance, side, towards, wander};
use crate::sparks::{Burst, EMBER, FIREWORK, METAL, STEEL, Sparks};
use crate::spider::{Colors, paint_limb};
use crate::walls::Walls;
use sim::Vec2;
use std::f32::consts::{PI, TAU};

const MOST_SPLATS: usize = 70;
const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

/// A thin circle, for small things like a web that sticks.
#[derive(Clone)]
struct Ring {
    at: Vec2,
    ink: Ink,
    size: f32,
    age: f32,
    life: f32,
}

/// Fireworks that go off a little later.
#[derive(Clone)]
struct Rocket {
    /// Where on the screen: 0 is the middle, and 0.5 the edge.
    share: Vec2,
    colors: Colors,
    wait: f32,
}

#[derive(Clone)]
struct Flash {
    at: Vec2,
    ink: Ink,
    reach: f32,
    /// The color that it fills the air around it with. Black is none.
    fills: Ink,
    age: f32,
    life: f32,
}

impl Flash {
    /// At its brightest right away, and gone fast.
    fn light(&self) -> Light {
        let left = 1.0 - self.age / self.life;
        Light { at: self.at, ink: self.ink.faded(left * left), reach: self.reach }
    }
}

/// The round ball of light at a gun's muzzle, for a few pictures after a shot.
#[derive(Clone)]
struct Muzzle {
    at: Vec2,
    ink: Ink,
    size: f32,
    age: f32,
    life: f32,
}

/// Points of light where two things hit each other.
#[derive(Clone)]
struct Star {
    at: Vec2,
    ink: Ink,
    size: f32,
    turn: f32,
    age: f32,
}
const STAR_LIFE: f32 = 0.13;
/// How much of its arms stays when somebody has switched off the flashes.
const LEFT: f32 = 0.3;

/// The heart of an explosion: thin rays of light that shoot out and fade.
#[derive(Clone)]
struct Blast {
    at: Vec2,
    colors: Colors,
    size: f32,
    seed: u32,
    age: f32,
}
const BLAST_LIFE: f32 = 0.24;
/// How much an explosion fills the air with the color of whoever blew up, and how far,
/// as a share of the reach of its light.
const BLAST_FILLS: f32 = 0.9;
const FLOODS: f32 = 0.7;

/// Wet paint on its way to a wall.
#[derive(Clone)]
struct Drop {
    at: Vec2,
    velocity: Vec2,
    size: f32,
    ink: Ink,
    age: f32,
}

/// Paint on a wall. For each place along it: how deep the paint sits, and how
/// much further it runs down in the end.
#[derive(Clone)]
struct Splat {
    rows: Vec<(Vec2, f32, f32)>,
    specks: Vec<(Vec2, f32)>,
    into: Vec2,
    ink: Ink,
    age: f32,
}
const SPLAT_LIFE: f32 = 26.0;

/// A leg that lost its spider.
#[derive(Clone)]
struct Leg {
    at: Vec2,
    velocity: Vec2,
    /// Which way it's turned, and how fast it turns.
    angle: f32,
    spin: f32,
    /// Hip, ankle and foot, seen from the knee, before it started to turn.
    ends: [Vec2; 3],
    colors: Colors,
    left: f32,
}
const LEG_LIFE: f32 = 1.5;

/// What's left of a web after letting go.
#[derive(Clone)]
struct LooseWeb {
    from: Vec2,
    to: Vec2,
    ink: Ink,
    age: f32,
}
const LOOSE_WEB_LIFE: f32 = 0.45;

/// Dust in the air. It shows where light is, and which way the air goes.
#[derive(Clone)]
struct Mote {
    at: Vec2,
    size: f32,
    seed: u32,
}

#[derive(Clone, Default)]
pub struct Effects {
    pub sparks: Sparks,
    rings: Vec<Ring>,
    flashes: Vec<Flash>,
    rockets: Vec<Rocket>,
    /// Where on the screen some went off since the last picture, for the sound:
    /// -1 is the left edge.
    pops: Vec<f32>,
    stars: Vec<Star>,
    muzzles: Vec<Muzzle>,
    blasts: Vec<Blast>,
    drops: Vec<Drop>,
    splats: Vec<Splat>,
    legs: Vec<Leg>,
    loose_webs: Vec<LooseWeb>,
    motes: Vec<Mote>,
    /// Goes up all the time, to make everything a little irregular.
    count: u32,
    time: f32,
    /// How much of every flash is taken away, from 0 to 1. Whoever is at the screen
    /// decides (`comfort.rs`).
    pub dimmed: f32,
}

impl Effects {
    /// A clean room for the next round. Only the dust stays.
    pub fn clear(&mut self) {
        let motes = std::mem::take(&mut self.motes);
        let Effects { count, time, dimmed, .. } = *self;
        *self = Effects { motes, count, time, dimmed, ..Effects::default() };
    }

    fn next(&mut self) -> f32 {
        self.count = self.count.wrapping_add(1);
        chance(self.count)
    }

    /// Glowing specks that hang in the air for a while.
    pub fn embers(&mut self, at: Vec2, ink: Ink, count: u32) {
        let (speed, towards) = (8.0, Vec2::ZERO);
        let burst = Burst { at, ink, count, speed, towards, width: 0.05, life: 2.4 };
        self.sparks.burst(burst, EMBER);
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
            self.pops.push(share.x * 2.0);
            let (one, other) = if self.next() > 0.5 {
                (colors.body, colors.blade)
            } else {
                (colors.blade, colors.body)
            };
            self.flash(at, one.bright(5.0), 13.0, 0.7);
            self.star(at, WHITE.bright(4.0), 3.0);
            for (ink, count, speed) in [(one, 64, 30.0), (other, 30, 14.0)] {
                let towards = Vec2::ZERO;
                let burst = Burst { at, ink, count, speed, towards, width: 0.09, life: 1.9 };
                self.sparks.burst(burst, FIREWORK);
            }
        }
    }

    pub fn take_pops(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.pops)
    }

    pub fn ring(&mut self, at: Vec2, ink: Ink, size: f32, life: f32) {
        self.rings.push(Ring { at, ink, size, age: 0.0, life });
    }

    #[cfg(test)]
    pub fn rings(&self) -> usize {
        self.rings.len()
    }

    pub fn flash(&mut self, at: Vec2, ink: Ink, reach: f32, life: f32) {
        self.flashes.push(Flash { at, ink, reach, fills: Ink::default(), age: 0.0, life });
    }

    /// One that also fills the air with its color.
    pub fn flood(&mut self, at: Vec2, ink: Ink, reach: f32, life: f32, fills: Ink) {
        self.flashes.push(Flash { at, ink, reach, fills, age: 0.0, life });
    }

    /// The air that the brightest moments fill with their color. It's behind everything
    /// else, and gone in a split second.
    pub fn paint_floods(&self, painter: &mut Painter, walls: &Walls) {
        self.floods().for_each(|flood| flood.fill(painter, walls, 0.35));
    }

    pub fn floods(&self) -> impl Iterator<Item = Light> + '_ {
        let floods = self.flashes.iter().filter(|flash| flash.fills != Ink::default());
        floods.map(|flash| {
            let left = 1.0 - flash.age / flash.life;
            let ink = flash.fills.bright(left * left * (1.0 - self.dimmed));
            Light { at: flash.at, ink, reach: flash.reach * FLOODS }
        })
    }

    /// A ball of light at a gun's muzzle, `size` across.
    pub fn muzzle(&mut self, at: Vec2, ink: Ink, size: f32, life: f32) {
        self.muzzles.push(Muzzle { at, ink, size, age: 0.0, life });
    }

    pub fn star(&mut self, at: Vec2, ink: Ink, size: f32) {
        let turn = self.next() * PI;
        self.stars.push(Star { at, ink, size, turn, age: 0.0 });
    }

    pub fn loose_web(&mut self, from: Vec2, to: Vec2, ink: Ink) {
        self.loose_webs.push(LooseWeb { from, to, ink, age: 0.0 });
    }

    /// The big one, for a spider that goes down. `towards` is where the blade
    /// was going, and `legs` are the hips, knees, ankles and feet it had.
    pub fn explosion(
        &mut self,
        at: Vec2,
        colors: Colors,
        way: Vec2,
        legs: &[[Vec2; 4]],
        haze: &mut Haze,
        lens: &mut Lens,
    ) {
        self.count = self.count.wrapping_add(5);
        self.blasts.push(Blast { at, colors, size: 5.0, seed: self.count, age: 0.0 });
        // For a moment it's the brightest lamp in the room, and everything that
        // stands near it throws a shadow.
        let fills = colors.body.deep().bright(BLAST_FILLS);
        self.flood(at, colors.body.mix(WHITE, 0.15).bright(5.0), 18.0, 0.40, fills);
        lens.hit(0.75);
        haze.blast(at, 4.2, 26.0, colors.body.bright(0.05));

        let push = way * 0.45;
        self.sparks.strike(at, 26, 40.0, push, &[]);
        for (ink, count, speed, life) in
            [(colors.body, 24, 34.0, 0.85), (colors.blade, 8, 28.0, 0.75)]
        {
            let burst = Burst { at, ink, count, speed, towards: push, width: 0.062, life };
            self.sparks.burst(burst, METAL);
        }

        for i in 0..14 {
            let (a, b) = (self.next(), self.next());
            let velocity = (towards(i as f32 * 2.399_963) + push * 1.3) * (6.0 + 19.0 * a);
            let size = 0.06 + 0.13 * b * b;
            let ink = if i % 5 == 4 { colors.blade } else { colors.body };
            self.drops.push(Drop { at, velocity, size, ink: ink.bright(0.34), age: 0.0 });
        }
        for [hip, knee, ankle, foot] in legs {
            let out = (*knee - at).normalize_or(Vec2::Y);
            let (a, b) = (self.next(), self.next());
            self.legs.push(Leg {
                at: *knee,
                velocity: (out + push) * (9.0 + 11.0 * a) + Vec2::Y * 3.0,
                angle: 0.0,
                spin: (b - 0.5) * 34.0,
                ends: [hip, ankle, foot].map(|end| *end - *knee),
                colors,
                left: LEG_LIFE * (0.7 + 0.3 * a),
            });
        }
    }

    /// A grenade going off: a knockout's blast as big as the reach it knocks out
    /// in, with its light, smoke and shake, and debris flung out further. The flash
    /// and shake settings turn it down like a knockout's.
    pub fn grenade_blast(
        &mut self,
        at: Vec2,
        colors: Colors,
        reach: f32,
        haze: &mut Haze,
        lens: &mut Lens,
    ) {
        self.count = self.count.wrapping_add(5);
        self.blasts.push(Blast { at, colors, size: reach, seed: self.count, age: 0.0 });
        // A ball of fire and a ring that runs out to where it knocks out, so that
        // everybody sees how far it reached, also with the flashes off.
        self.muzzle(at, colors.body.mix(WHITE, 0.35), reach * 0.6, 0.2);
        self.ring(at, colors.body.mix(WHITE, 0.5).bright(2.0), reach, 0.35);
        let fills = colors.body.deep().bright(BLAST_FILLS);
        self.flood(at, colors.body.mix(WHITE, 0.2).bright(5.5), reach * 4.5, 0.40, fills);
        lens.hit(0.9);
        haze.blast(at, reach, 34.0, colors.body.bright(0.05));
        self.sparks.strike(at, 34, 46.0, Vec2::ZERO, &[]);
        for (ink, count, speed, life) in
            [(colors.body, 30, 40.0, 0.9), (WHITE.mix(colors.body, 0.3), 14, 30.0, 1.1)]
        {
            let burst = Burst { at, ink, count, speed, towards: Vec2::ZERO, width: 0.07, life };
            self.sparks.burst(burst, METAL);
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
        self.move_motes(walls, haze, room, seconds);
        self.sparks.update(walls, haze, seconds);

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
        self.muzzles.iter_mut().for_each(|muzzle| muzzle.age += seconds);
        self.muzzles.retain(|muzzle| muzzle.age < muzzle.life);
        self.stars.iter_mut().for_each(|star| star.age += seconds);
        self.stars.retain(|star| star.age < STAR_LIFE);
        self.blasts.iter_mut().for_each(|blast| blast.age += seconds);
        self.blasts.retain(|blast| blast.age < BLAST_LIFE);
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
        let shown = if self.dimmed < 1.0 { &self.flashes[..] } else { &[] };
        shown.iter().map(|flash| self.light_of(flash))
    }

    fn light_of(&self, flash: &Flash) -> Light {
        let light = flash.light();
        Light { ink: light.ink.faded(1.0 - self.dimmed), ..light }
    }

    /// How much of that falls on a place, from 0 to 1. A spider that sees a
    /// flash lights up with it. Only quick ones count: the long glow of a winner
    /// would turn them pale.
    pub fn falls_on(&self, at: Vec2, walls: &Walls) -> f32 {
        let of = |light: Light| {
            let far = light.at.distance(at);
            let way = (at - light.at) / far.max(1.0e-3);
            if far >= light.reach || walls.distance(light.at, way, far) < far - 0.05 {
                return 0.0;
            }
            let Ink(red, green, blue, _) = light.ink;
            light.strength_at(far) * red.max(green).max(blue) * 0.22
        };
        self.flashes
            .iter()
            .filter(|flash| flash.life < 0.5)
            .map(|flash| self.light_of(flash))
            .map(of)
            .sum::<f32>()
            .min(1.0)
    }

    /// What's behind the spiders: dust and paint on the walls.
    pub fn paint_behind(&self, painter: &mut Painter) {
        painter.needs_light(None);
        for mote in &self.motes {
            let twinkle = 0.55 + 0.45 * (self.time * 1.7 + mote.seed as f32 * 2.1).sin();
            if mote.size > 0.1 {
                let ink = WHITE.faded(0.05 * twinkle);
                painter.orb(mote.at, Vec2::splat(mote.size), Vec2::X, ink.light(), Ink::default());
            } else {
                let ink = WHITE.bright(0.55 * twinkle).light();
                painter.block(mote.at, Vec2::splat(mote.size), towards(mote.seed as f32), ink);
            }
        }
        painter.neon();
        for splat in &self.splats {
            // It lands bright and wet, and dries.
            let wet = (-splat.age * 1.6).exp();
            let left = ((SPLAT_LIFE - splat.age) / 6.0).min(1.0);
            let ink = splat.ink.bright(0.85 + 0.8 * wet).faded(left);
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
            let shine = WHITE.faded(0.20 * left).light();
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
        }
        for blast in &self.blasts {
            paint_blast(painter, blast, self.dimmed);
        }
        for ring in &self.rings {
            let age = ring.age / ring.life;
            let radius = ring.size * (1.0 - (1.0 - age).powi(3));
            painter.ring(ring.at, radius, 0.30 * (1.0 - age), ring.ink.faded((1.0 - age).powi(2)));
        }
        self.sparks.paint(painter);
        for muzzle in &self.muzzles {
            // Half of it stays without flashes: it shows where the shot came from.
            let left = 1.0 - muzzle.age / muzzle.life;
            let power = left * left * (0.5 + 0.5 * (1.0 - self.dimmed));
            // A solid ball that shrinks a little, in a wide glow.
            painter.glow(muzzle.at, muzzle.size * 1.6, muzzle.ink.bright(2.0 * power));
            let ball = muzzle.size * 0.5 * (0.6 + 0.4 * left);
            painter.circle(muzzle.at, ball, muzzle.ink.bright(3.0).faded(power.sqrt()));
            painter.circle(
                muzzle.at,
                ball * 0.5,
                muzzle.ink.mix(STEEL, 0.5).bright(4.0).faded(power.sqrt()),
            );
        }
        for star in &self.stars {
            let left = 1.0 - star.age / STAR_LIFE;
            // The glow goes, and a small dim star still shows where it was.
            let glow = 1.0 - self.dimmed;
            for i in 0..4 {
                let along = towards(star.turn + i as f32 * PI / 4.0);
                let long = star.size * (if i % 2 == 0 { 0.5 } else { 0.24 }) * (0.45 + 0.55 * left);
                let wide = Vec2::new(-along.y, along.x) * star.size * 0.035 * left;
                let ink = star.ink.light().faded(left * (LEFT + (1.0 - LEFT) * glow));
                let (tip, middle) = (along * long, star.at);
                painter.shape(&[middle - tip, middle - wide, middle + tip, middle + wide], ink);
            }
            painter.glow(star.at, star.size * 0.75, STEEL.bright(1.6 * left * left * glow));
            painter.glow(star.at, star.size * 0.22, star.ink.faded(0.7 * left * glow));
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

/// A small white heart, and rays of all lengths that shoot out of it. They get
/// thinner until nothing is left, so it's gone fast and never turns into a ring.
/// The rays also stay without any flashes, only dimmer, because they say who went down.
fn paint_blast(painter: &mut Painter, blast: &Blast, dimmed: f32) {
    let age = blast.age / BLAST_LIFE;
    let left = (1.0 - age).max(0.0);
    let grown = 1.0 - (1.0 - (blast.age / 0.09).min(1.0)).powi(3);
    let (body, hot) = (blast.colors.body.pure(), blast.colors.body.mix(WHITE, 0.6));
    let glow = 1.0 - dimmed;
    painter.glow(blast.at, blast.size * 0.75, blast.colors.body.bright(1.5 * left * left * glow));
    const RAYS: u32 = 19;
    let turn = chance(blast.seed) * TAU;
    for i in 0..RAYS {
        let (a, b) = (chance(blast.seed + i * 7), chance(blast.seed + 500 + i * 7));
        let along = towards(turn + (i as f32 + 0.8 * (a - 0.5)) / RAYS as f32 * TAU);
        let far = blast.size * (0.28 + 0.72 * b * b) * (0.35 + 0.65 * grown);
        let wide = Vec2::new(-along.y, along.x) * (0.05 + 0.13 * a) * left.powf(1.4);
        let belly = blast.at + along * far * 0.30;
        for (size, ink) in [(1.0, body.bright(1.2)), (0.5, hot.bright(3.0 - 2.0 * dimmed))] {
            let ink = ink.light().faded(0.25 + 0.75 * left);
            let (wide, tip) = (wide * size, blast.at + along * far * (0.55 + 0.45 * size));
            painter.shape(&[blast.at, belly + wide, tip, belly - wide], ink);
        }
    }
    painter.glow(blast.at, 1.5 * left, hot.bright(3.0 * left * glow));
}

fn paint_leg(painter: &mut Painter, leg: &Leg) {
    // The light in it goes out, with a flicker, and at the end it shrinks away.
    let left = (leg.left / LEG_LIFE).clamp(0.0, 1.0);
    let flicker = if chance((leg.left * 22.0) as u32) > left * 2.0 { 0.35 } else { 1.0 };
    let gone = (left * 6.0).min(1.0);
    let [hip, ankle, foot] = leg.ends.map(|end| leg.at + towards(leg.angle).rotate(end) * gone);
    let power = 0.42 * (0.25 + 0.75 * left) * flicker;
    let skin = Skin::new(leg.colors, power);
    paint_limb(painter, [hip, leg.at, ankle, foot], [1.0; 2], &skin);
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
    // Dim, because it doesn't matter any more.
    let ink = web.ink.faded(0.38 * left);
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
        let colors = Colors { body: ink, blade: ink };
        effects.explosion(Vec2::new(0.0, -4.0), colors, Vec2::X, &[], &mut haze, &mut lens);
        assert!(lens.trouble() > 0.5);
        // Without flashes there's less light, and the same rays in the same places.
        let mut painted = |dimmed: f32| {
            let mut painter = Painter::default();
            effects.dimmed = dimmed;
            effects.paint(&mut painter);
            let light = |ink: &[f32; 4]| ink[0] + ink[1] + ink[2];
            let light: f32 = painter.colors.iter().map(light).sum();
            (light, painter.corners.len())
        };
        let [full, less, off] = [0.0, 0.6, 1.0].map(&mut painted);
        assert!(full.0 > less.0 && less.0 > off.0 && off.0 > 0.1 * full.0, "{full:?} {off:?}");
        assert_eq!(full.1, off.1);
        effects.dimmed = 0.0;
        for _ in 0..90 {
            effects.update(&walls, &haze, room, 1.0 / 60.0);
        }
        assert!(effects.splats.len() > 5);
        assert!(effects.blasts.is_empty());
        for _ in 0..60 * 30 {
            effects.update(&walls, &haze, room, 1.0 / 60.0);
        }
        assert!(
            effects.sparks.count() == 0 && effects.splats.is_empty() && effects.drops.is_empty()
        );
    }

    #[test]
    fn fireworks_go_off_one_after_another_and_end() {
        let room = Vec2::new(20.0, 10.0);
        let (walls, mut haze) = (Walls::new(&[], room), Haze::default());
        haze.update(0.1);
        let mut effects = Effects::default();
        let ink = Ink(1.0, 0.2, 0.0, 1.0);
        effects.fireworks(Colors { body: ink, blade: ink });
        assert!(effects.flashes.is_empty());
        let mut lens = Lens::default();
        lens.update(&[], true, room, 1.6, 0.1, &sim::CameraFeel::default());
        for _ in 0..50 {
            effects.set_off(&lens, 1.0 / 60.0);
            effects.update(&walls, &haze, room, 1.0 / 60.0);
        }
        assert!(!effects.flashes.is_empty() && !effects.rockets.is_empty());
        for _ in 0..60 * 9 {
            effects.set_off(&lens, 1.0 / 60.0);
            effects.update(&walls, &haze, room, 1.0 / 60.0);
        }
        assert!(effects.rockets.is_empty() && effects.sparks.count() == 0);
    }
}
