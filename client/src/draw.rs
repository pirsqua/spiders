//! Paints the match: neon on black. Everything that moves is a light, and the
//! map shows up in the color of whatever is near it.

use crate::effects::{Burst, Effects};
use crate::legs::Legs;
use crate::light::{self, Light};
use crate::paint::{Ink, Painter};
use crate::walls::Walls;
use sim::{Event, EventKind, SolidView, SpiderView, Vec2, View};
use std::collections::VecDeque;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
/// The inside of a wall, and the little light that its edge always has.
const WALL: Ink = Ink::hex(0x07080f);
const WALL_EDGE: Ink = Ink::hex(0x4650b4).bright(1.4);
const DUST: Ink = Ink::hex(0x20264a);

/// Name and color of each player's spider, in player order.
pub const PLAYERS: [(&str, Ink); 8] = [
    ("Orange", Ink::hex(0xff8a14)),
    ("Cyan", Ink::hex(0x14e0ff)),
    ("Pink", Ink::hex(0xff2e93)),
    ("Lime", Ink::hex(0x9dff2e)),
    ("Blue", Ink::hex(0x3d6bff)),
    ("Red", Ink::hex(0xff3030)),
    ("Violet", Ink::hex(0xb04dff)),
    ("Gold", Ink::hex(0xffd84d)),
];

/// How long a blade and a fast body leave a trail, in seconds.
const BLADE_TRAIL: f32 = 0.13;
const BODY_TRAIL: f32 = 0.22;
/// How long a fresh web trembles, in seconds.
const TREMBLE: f32 = 0.4;

/// Where a spider was a moment ago.
struct Past {
    age: f32,
    at: Vec2,
    handle: Vec2,
    tip: Vec2,
}

/// What the drawing remembers about one spider.
#[derive(Default)]
struct Memory {
    legs: Legs,
    past: VecDeque<Past>,
    web: Option<Vec2>,
    /// Seconds since the web stuck.
    web_age: f32,
}

/// Everything that's only there to look at. It never flows back into the sim.
#[derive(Default)]
pub struct Stage {
    pub painter: Painter,
    walls: Walls,
    memories: Vec<Memory>,
    effects: Effects,
}

impl Stage {
    /// Where the camera should be moved to, for the shaking.
    pub fn shaken(&self) -> Vec2 {
        self.effects.shaken()
    }

    pub fn react(&mut self, events: &[Event], view: &View) {
        for event in events {
            self.react_to(event.kind, view);
        }
    }

    fn react_to(&mut self, event: EventKind, view: &View) {
        let effects = &mut self.effects;
        let ink_of = |spider: usize| PLAYERS[owner(view, spider) % PLAYERS.len()].1;
        // A little dust from where the feet push off.
        let dust = |spider: &SpiderView, ink: Ink, count: u32, speed: f32| {
            let (at, out) = spider.grip.unwrap_or((spider.at, Vec2::Y));
            let ink = ink.mix(WHITE, 0.3).bright(1.2);
            Burst { at, ink, count, speed, towards: out * 0.4, width: 0.07, life: 0.3 }
        };
        match event {
            EventKind::RoundStarted { .. } => {
                self.memories.clear();
                *effects = Effects::default();
                for (i, spider) in view.spiders.iter().enumerate() {
                    effects.ring(spider.at, ink_of(i).bright(2.0), 2.6, 0.5, 0.8);
                    effects.flash(spider.at, ink_of(i).bright(2.0), 7.0, 0.8);
                }
            }
            EventKind::Jumped { spider: i } => {
                if let Some(spider) = view.spiders.get(i) {
                    effects.burst(dust(spider, ink_of(i), 9, 5.0));
                }
            }
            EventKind::Landed { spider: i, speed } if speed > 9.0 => {
                if let Some(spider) = view.spiders.get(i) {
                    effects.burst(dust(spider, ink_of(i), 12, speed * 0.45));
                }
            }
            EventKind::WebStuck { spider, at } => {
                let ink = ink_of(spider).mix(WHITE, 0.4);
                let (towards, width, life) = (Vec2::ZERO, 0.07, 0.35);
                let ink = ink.bright(3.0);
                effects.burst(Burst { at, ink, count: 12, speed: 8.0, towards, width, life });
                effects.flash(at, ink_of(spider).bright(1.6), 5.0, 0.3);
                effects.ring(at, ink_of(spider).bright(2.0), 0.9, 0.3, 0.25);
            }
            EventKind::Clash { at, speed, spiders: [a, b] } => {
                let hot = Ink::hex(0xfff0c0);
                let speed = 12.0 + speed * 0.5;
                for (ink, count) in [(hot, 26), (ink_of(a), 10), (ink_of(b), 10)] {
                    let (towards, width, life) = (Vec2::ZERO, 0.09, 0.45);
                    let ink = ink.bright(5.0);
                    effects.burst(Burst { at, ink, count, speed, towards, width, life });
                }
                effects.flash(at, hot.bright(3.0), 8.0, 0.22);
                effects.ring(at, hot.bright(3.0), 2.2, 0.4, 0.22);
                effects.shake(0.16);
            }
            EventKind::Hit { at, by, target, .. } => {
                // Sparks fly on in the direction of the blade.
                let handle = view.spiders.get(by).map_or(at, |spider| spider.at);
                let towards = (at - handle).normalize_or_zero();
                let ink = ink_of(target).mix(WHITE, 0.5).bright(5.0);
                let (width, life) = (0.11, 0.6);
                effects.burst(Burst { at, ink, count: 40, speed: 22.0, towards, width, life });
            }
            EventKind::KnockedOut { spider: i, .. } => {
                if let Some(spider) = view.spiders.get(i) {
                    effects.explosion(spider.at, ink_of(i));
                }
            }
            EventKind::RoundOver { winner: Some(player) } => {
                let spider = view.players.get(player).and_then(|player| player.spider);
                if let Some(spider) = spider.and_then(|i| view.spiders.get(i)) {
                    let ink = PLAYERS[player % PLAYERS.len()].1;
                    effects.ring(spider.at, ink.bright(2.0), 4.0, 0.6, 0.9);
                    effects.embers(spider.at, ink.bright(3.0), 50);
                }
            }
            _ => {}
        }
    }

    /// Paints one picture. `next_webs` is where the players on this screen would
    /// shoot a web right now. `seconds` is how much time passed since the last
    /// picture, 0 while the game is paused.
    pub fn paint(
        &mut self,
        view: &View,
        solids: &[SolidView],
        room: Vec2,
        next_webs: &[Vec2],
        seconds: f32,
    ) {
        if self.walls.solids != solids {
            self.walls = Walls::new(solids, room);
        }
        self.effects.update(&self.walls, seconds);
        self.memories.resize_with(view.spiders.len(), Memory::default);
        for (i, spider) in view.spiders.iter().enumerate() {
            let ink = PLAYERS[owner(view, i) % PLAYERS.len()].1;
            let memory = &mut self.memories[i];
            if let (Some(anchor), None) = (memory.web, spider.web) {
                self.effects.loose_web(spider.at, anchor, ink.bright(1.2));
            }
            memory.update(spider, &self.walls, seconds);
        }

        let mut painter = std::mem::take(&mut self.painter);
        painter.clear();
        let lights = self.lights(view);
        self.paint_air(&mut painter, &lights);
        self.paint_walls(&mut painter, &lights);
        for (i, spider) in view.spiders.iter().enumerate() {
            let ink = PLAYERS[owner(view, i) % PLAYERS.len()].1;
            self.memories[i].paint_web(&mut painter, spider, ink);
            self.memories[i].paint_trails(&mut painter, spider, ink);
        }
        for (i, spider) in view.spiders.iter().enumerate() {
            let player = owner(view, i);
            let ink = PLAYERS[player % PLAYERS.len()].1;
            paint_spider(&mut painter, spider, &self.memories[i].legs, ink);
            if let Some(direction) = next_webs.get(player).filter(|_| !spider.limp) {
                for step in 0..4 {
                    let dot = spider.at + spider.aim * (3.2 + 0.7 * step as f32);
                    painter.glow(dot, 0.16, ink.bright(1.6 - 0.35 * step as f32));
                }
                if spider.web.is_none() {
                    self.paint_next_web(&mut painter, spider, *direction, ink);
                }
            }
        }
        self.effects.paint(&mut painter);
        self.painter = painter;
    }

    /// A small target where the next web would stick, if it's close enough.
    fn paint_next_web(&self, painter: &mut Painter, spider: &SpiderView, to: Vec2, ink: Ink) {
        let distance = self.walls.distance(spider.at, to, spider.web_range);
        let end = spider.at + to * distance;
        if distance < spider.web_range {
            painter.ring(end, 0.3, 0.14, ink.mix(WHITE, 0.4).bright(1.4));
            painter.circle(end, 0.05, ink.mix(WHITE, 0.6).bright(1.6));
        }
        let start = spider.at + to * (spider.radius * 1.8).min(distance);
        painter.beam(start, end, 0.05, ink.bright(0.5), ink.bright(0.12));
    }

    /// Everything that shines right now.
    fn lights(&self, view: &View) -> Vec<Light> {
        let mut lights: Vec<Light> = self.effects.lights().collect();
        for (i, spider) in view.spiders.iter().enumerate() {
            let ink = PLAYERS[owner(view, i) % PLAYERS.len()].1;
            if spider.limp {
                lights.push(Light { at: spider.at, ink: ink.bright(0.15), reach: 3.0 });
                continue;
            }
            lights.push(Light { at: spider.at, ink: ink.bright(0.7), reach: 5.5 });
            let blade = &spider.blade;
            let middle = blade.handle.lerp(blade.tip, 0.6);
            lights.push(Light { at: middle, ink: ink.bright(0.55), reach: 4.5 });
        }
        lights
    }

    /// The light in the air, and the specks that show it.
    fn paint_air(&self, painter: &mut Painter, lights: &[Light]) {
        for light in lights {
            light.paint(painter, &self.walls, 0.13);
        }
        for speck in &self.walls.dust {
            let lit = light::falling_on(lights, &self.walls, *speck, None);
            let at = *speck + self.effects.push(*speck);
            let ink = DUST.plus(lit.faded(0.9)).light();
            painter.block(at, Vec2::splat(0.028), Vec2::X, ink);
        }
    }

    fn paint_walls(&self, painter: &mut Painter, lights: &[Light]) {
        for solid in &self.walls.solids {
            painter.block(solid.at, solid.half_size, solid.right, WALL);
        }
        for edge in &self.walls.edges {
            let [from, to] = edge.ends;
            let lit = |at| light::falling_on(lights, &self.walls, at, Some(edge.out));
            let (start, end) = (lit(from), lit(to));
            // The light sinks a little way into the wall.
            let depth = edge.depth.min(0.8);
            let dark = Ink::default();
            painter.band([
                [(from, start.light().faded(0.3)), (from - edge.out * depth, dark)],
                [(to, end.light().faded(0.3)), (to - edge.out * depth, dark)],
            ]);
            let line = |at: Vec2, lit: Ink| {
                let ink = WALL_EDGE.plus(lit.faded(2.2));
                [(at, ink), (at - edge.out * 0.07, ink)]
            };
            painter.band([line(from, start), line(to, end)]);
        }
    }
}

/// Which player a spider belongs to.
fn owner(view: &View, spider: usize) -> usize {
    view.players.iter().position(|player| player.spider == Some(spider)).unwrap_or(spider)
}

impl Memory {
    fn update(&mut self, spider: &SpiderView, walls: &Walls, seconds: f32) {
        self.legs.update(spider, walls, seconds);
        self.web_age = if self.web == spider.web { self.web_age + seconds } else { 0.0 };
        self.web = spider.web;
        if seconds > 0.0 {
            self.past.iter_mut().for_each(|past| past.age += seconds);
            self.past.retain(|past| past.age < BODY_TRAIL);
            let (handle, tip) = (spider.blade.handle, spider.blade.tip);
            self.past.push_front(Past { age: 0.0, at: spider.at, handle, tip });
        }
    }

    fn paint_web(&self, painter: &mut Painter, spider: &SpiderView, ink: Ink) {
        let Some(anchor) = spider.web else { return };
        let along = anchor - spider.at;
        let side = Vec2::new(-along.y, along.x).normalize_or_zero();
        // It trembles after it sticks, and a bright spot runs along it.
        let calm = (1.0 - self.web_age / TREMBLE).max(0.0).powi(2);
        let wave = self.web_age * 70.0;
        const PIECES: u32 = 24;
        let point = |i: u32| {
            let share = i as f32 / PIECES as f32;
            let swing = (share * 3.0 * std::f32::consts::PI).sin() * wave.cos() * 0.3 * calm;
            spider.at + along * share + side * swing
        };
        let light = |i: u32| {
            let spot = 1.0 - (i as f32 / PIECES as f32 - self.web_age / 0.18).abs() * 5.0;
            ink.mix(WHITE, 0.35).bright(1.3 + 3.0 * spot.max(0.0))
        };
        for i in 0..PIECES {
            let (from, to) = (point(i), point(i + 1));
            painter.beam(from, to, 0.5, light(i).faded(0.16), light(i + 1).faded(0.16));
            painter.beam(from, to, 0.11, light(i), light(i + 1));
        }
        painter.glow(anchor, 0.45, ink.bright(1.6));
        painter.circle(anchor, 0.09, WHITE.bright(2.0));
    }

    fn paint_trails(&self, painter: &mut Painter, spider: &SpiderView, ink: Ink) {
        if spider.limp {
            return;
        }
        let pairs = self.past.iter().zip(self.past.iter().skip(1));
        for (now, before) in pairs {
            let passed = (before.age - now.age).max(1.0e-3);
            // Only fast things leave a trail.
            let body = ((now.at.distance(before.at) / passed - 11.0) / 18.0).clamp(0.0, 1.0);
            let share = |past: &Past, life: f32| (1.0 - past.age / life).max(0.0);
            let size = spider.radius * 1.7;
            let glow = |past| ink.faded(0.55 * body * share(past, BODY_TRAIL).powi(2));
            painter.beam(now.at, before.at, size, glow(now), glow(before));

            let fast = ((now.tip.distance(before.tip) / passed - 7.0) / 22.0).clamp(0.0, 1.0);
            if fast == 0.0 || now.age > BLADE_TRAIL {
                continue;
            }
            // Between two pictures the blade can turn a lot, so follow the curve.
            let (from, to) = (now.tip - now.handle, before.tip - before.handle);
            let turn = from.perp_dot(to).atan2(from.dot(to));
            let steps = (turn.abs() / 0.12).ceil().max(1.0);
            painter.band((0..=steps as u32).map(|i| {
                let part = i as f32 / steps;
                let age = now.age + (before.age - now.age) * part;
                let left = (1.0 - age / BLADE_TRAIL).max(0.0);
                let handle = now.handle.lerp(before.handle, part);
                let (sin, cos) = (turn * part).sin_cos();
                let along = Vec2::new(from.x * cos - from.y * sin, from.x * sin + from.y * cos);
                let ink = ink.light().bright(1.5 * fast * left * left);
                [(handle + along * 0.15, ink.faded(0.05)), (handle + along, ink)]
            }));
        }
    }
}

fn paint_spider(painter: &mut Painter, spider: &SpiderView, legs: &Legs, ink: Ink) {
    let size = spider.radius;
    // A spider that's down has lost its glow.
    let power = if spider.limp { 0.12 } else { 1.0 };
    let glow = ink.bright(power);

    let blade = &spider.blade;
    let along = (blade.tip - blade.handle).normalize_or_zero();
    if !spider.limp {
        painter.taper(spider.at, blade.handle + along * 0.12, 0.1, 0.14, glow.bright(0.8));
        painter.tube(
            blade.handle,
            blade.tip,
            blade.width * 8.0,
            glow.bright(0.35),
            glow.bright(0.5),
        );
        painter.tube(
            blade.handle,
            blade.tip,
            blade.width * 3.5,
            glow.bright(1.3),
            glow.bright(1.6),
        );
    }
    let core = ink.mix(WHITE, 0.55).bright(3.2 * power);
    painter.line(blade.handle, blade.tip, blade.width * 0.55, core);

    legs.paint(painter, spider, glow);
    // A dark body with a bright outline.
    painter.glow(spider.at, size * 2.6, glow.bright(0.5));
    painter.circle(spider.at, size + 0.03, glow.bright(2.2));
    painter.circle(spider.at, size - 0.05, ink.bright(0.09 * power));

    // Two eyes that look where the player aims.
    let side = Vec2::new(-spider.aim.y, spider.aim.x);
    for eye in [-1.0, 1.0] {
        let at = spider.at + spider.aim * size * 0.36 + side * (eye * size * 0.4);
        if spider.limp {
            painter.line(at - spider.aim * 0.07, at + spider.aim * 0.07, 0.05, ink.bright(0.4));
        } else {
            painter.circle(at, size * 0.24, ink.mix(WHITE, 0.8).bright(2.6));
        }
    }
}
