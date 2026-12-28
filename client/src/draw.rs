//! Paints the match: neon in a dark attic. Everything that moves is a light,
//! and the rest shows up in the color of whatever is near it.

use crate::attic::Attic;
use crate::effects::{Burst, Effects};
use crate::haze::Haze;
use crate::lantern::Lantern;
use crate::lens::Lens;
use crate::light::Light;
use crate::paint::{Ink, Painter, towards};
use crate::sign::{Score, Sign, paint_score};
use crate::spider::{Body, Colors};
use crate::walls::Walls;
use sim::{Event, EventKind, SolidView, SpiderView, Vec2, View};

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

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

/// The hot ends of their legs: a neighbor of their own color, so that you still
/// recognize them at once.
const TIPS: [Ink; 8] = [
    Ink::hex(0xffe640),
    Ink::hex(0x8a6bff),
    Ink::hex(0xb95cff),
    Ink::hex(0x2effb4),
    Ink::hex(0x40d0ff),
    Ink::hex(0xff9a3d),
    Ink::hex(0xff6ad5),
    Ink::hex(0xfff6c0),
];

pub fn colors(player: usize) -> Colors {
    let i = player % PLAYERS.len();
    Colors { body: PLAYERS[i].1, tips: TIPS[i], marks: i as u32 }
}

/// How long a fresh web trembles, in seconds.
const TREMBLE: f32 = 0.45;

/// What the drawing remembers about one spider.
struct Memory {
    body: Body,
    web: Option<Vec2>,
    /// Seconds since the web stuck.
    web_age: f32,
    /// It went down for good, and its legs are gone.
    broken: bool,
}

/// What one picture is made of, besides the match itself.
pub struct Scene<'a> {
    pub view: &'a View,
    pub solids: &'a [SolidView],
    pub room: Vec2,
    /// Where the players on this screen would shoot a web right now.
    pub next_webs: &'a [Vec2],
    /// Big words on the screen, and their color.
    pub words: (&'a str, Ink),
    /// Rounds that win the match.
    pub needed: u32,
    /// Width of the window divided by its height.
    pub aspect: f32,
    /// Time since the last picture, 0 while the game is paused.
    pub seconds: f32,
    /// The same, but it also goes on during a pause.
    pub real_seconds: f32,
}

/// Everything that's only there to look at. It never flows back into the sim.
#[derive(Default)]
pub struct Stage {
    /// The scene, painted again for every picture.
    pub painter: Painter,
    /// Light on its way to the light picture.
    pub lamps: Painter,
    /// The map, painted once.
    pub map: Painter,
    pub attic: Attic,
    /// Goes up when `map` and `attic` are new.
    pub map_version: u32,
    pub haze: Haze,
    pub lens: Lens,
    lantern: Lantern,
    walls: Walls,
    memories: Vec<Memory>,
    effects: Effects,
    sign: Sign,
}

impl Stage {
    pub fn react(&mut self, events: &[Event], view: &View) {
        for event in events {
            self.react_to(event.kind, view);
        }
    }

    /// The places where the picture bends, from new to old.
    pub fn shocks(&self) -> impl Iterator<Item = (Vec2, f32, f32)> + '_ {
        self.effects.shocks()
    }

    fn react_to(&mut self, event: EventKind, view: &View) {
        let effects = &mut self.effects;
        let colors_of = |spider: usize| colors(owner(view, spider));
        // A little dust from where the feet push off.
        let dust = |spider: &SpiderView, ink: Ink, count: u32, speed: f32| {
            let (at, out) = spider.grip.unwrap_or((spider.at, Vec2::Y));
            let ink = ink.mix(WHITE, 0.3).bright(1.6);
            Burst { at, ink, count, speed, towards: out * 0.5, width: 0.06, life: 0.4 }
        };
        match event {
            EventKind::RoundStarted { .. } => {
                self.memories.clear();
                effects.clear();
                for (i, spider) in view.spiders.iter().enumerate() {
                    let ink = colors_of(i).body;
                    effects.ring(spider.at, ink.bright(2.4), 2.6, 0.8);
                    effects.flash(spider.at, ink.bright(5.0), 9.0, 0.8);
                }
            }
            EventKind::Jumped { spider: i } => {
                if let Some(spider) = view.spiders.get(i) {
                    effects.burst(dust(spider, colors_of(i).body, 8, 6.0));
                    let down = spider.at - spider.velocity.normalize_or(Vec2::Y) * 0.7;
                    self.haze.drag(down, 1.8, -spider.velocity * 0.5, 0.8);
                }
            }
            EventKind::Landed { spider: i, speed } if speed > 7.0 => {
                if let Some(spider) = view.spiders.get(i) {
                    effects.burst(dust(
                        spider,
                        colors_of(i).body,
                        (speed * 0.8) as u32,
                        speed * 0.5,
                    ));
                    self.haze.blast(spider.at, 2.0, speed * 0.35, Ink(0.0, 0.0, 0.0, 0.25));
                    if let Some(memory) = self.memories.get_mut(i) {
                        memory.body.landed(speed);
                    }
                    self.lens.hit(((speed - 16.0) * 0.012).clamp(0.0, 0.25));
                }
            }
            EventKind::WebStuck { spider, at } => {
                let Colors { body, tips, .. } = colors_of(spider);
                let (towards, width, life) = (Vec2::ZERO, 0.055, 0.45);
                let ink = body.mix(WHITE, 0.4).bright(3.4);
                effects.burst(Burst { at, ink, count: 9, speed: 8.0, towards, width, life });
                effects.flash(at, body.bright(3.2), 6.0, 0.35);
                effects.ring(at, tips.bright(2.4), 0.9, 0.28);
                self.haze.blast(at, 1.3, 5.0, body.bright(0.05));
            }
            EventKind::Clash { at, speed, spiders: [a, b] } => {
                let hot = Ink::hex(0xfff0c0);
                let fast = 13.0 + speed * 0.6;
                for (ink, count) in [(hot, 26), (colors_of(a).body, 13), (colors_of(b).body, 13)] {
                    let (towards, width, life) = (Vec2::ZERO, 0.085, 0.75);
                    let ink = ink.bright(5.5);
                    effects.burst(Burst { at, ink, count, speed: fast, towards, width, life });
                }
                effects.star(at, hot.bright(5.0), 3.4);
                effects.flash(at, hot.bright(7.0), 11.0, 0.24);
                effects.shock(at, 4.0, 0.012);
                self.haze.blast(at, 2.2, 12.0, hot.bright(0.12));
                self.lens.hit(0.34);
            }
            EventKind::Hit { at, by, target, .. } => {
                // Sparks fly on in the direction of the blade.
                let handle = view.spiders.get(by).map_or(at, |spider| spider.at);
                let towards = (at - handle).normalize_or_zero();
                let ink = colors_of(target).body.mix(WHITE, 0.5).bright(5.0);
                let (width, life) = (0.10, 0.8);
                effects.burst(Burst { at, ink, count: 24, speed: 24.0, towards, width, life });
                effects.star(at, WHITE.bright(5.0), 3.0);
                self.lens.hit(0.25);
            }
            EventKind::KnockedOut { spider: i, by } => {
                if let (Some(spider), Some(memory)) =
                    (view.spiders.get(i), self.memories.get_mut(i))
                {
                    memory.broken = true;
                    let from = by.and_then(|by| view.spiders.get(by)).map(|by| by.at);
                    let way =
                        from.map_or(Vec2::ZERO, |from| (spider.at - from).normalize_or_zero());
                    let legs = memory.body.legs(spider);
                    let (haze, lens) = (&mut self.haze, &mut self.lens);
                    effects.explosion(spider.at, colors_of(i), way, &legs, haze, lens);
                }
            }
            EventKind::MatchOver { winner } => effects.fireworks(colors(winner)),
            EventKind::RoundOver { winner: Some(player) } => {
                let spider = view.players.get(player).and_then(|player| player.spider);
                if let Some(spider) = spider.and_then(|i| view.spiders.get(i)) {
                    let colors = colors(player);
                    effects.ring(spider.at, colors.tips.bright(2.6), 4.0, 0.9);
                    effects.embers(spider.at, colors.body.bright(4.0), 40);
                    effects.flash(spider.at, colors.body.bright(4.0), 12.0, 1.2);
                }
            }
            _ => {}
        }
    }

    pub fn paint(&mut self, scene: &Scene) {
        let Scene { view, room, seconds, .. } = *scene;
        if self.walls.solids != scene.solids {
            self.new_map(scene.solids, room);
        }
        self.remember(view, seconds);
        self.stir(view, seconds);
        self.haze.update(seconds);
        self.lantern.update(self.haze.wind(self.lantern.at()), seconds);
        self.effects.set_off(&self.lens, seconds);
        self.effects.update(&self.walls, &self.haze, room, seconds);
        let standing = view.spiders.iter().filter(|spider| !spider.limp);
        let spots: Vec<Vec2> = standing.map(|spider| spider.at).collect();
        self.lens.update(&spots, room, scene.aspect, seconds);
        self.sign.update(scene.words.0, scene.words.1, scene.real_seconds);

        let mut lamps = std::mem::take(&mut self.lamps);
        lamps.clear();
        self.shine(&mut lamps, view);
        self.lamps = lamps;

        let mut painter = std::mem::take(&mut self.painter);
        painter.clear();
        self.lantern.paint(&mut painter);
        self.effects.paint_behind(&mut painter);
        for (i, spider) in view.spiders.iter().enumerate() {
            let memory = &self.memories[i];
            let colors = colors(owner(view, i));
            if memory.broken {
                memory.body.paint_down(&mut painter, spider, colors);
                continue;
            }
            memory.body.paint_trail(&mut painter, spider, colors);
            self.paint_web(&mut painter, spider, memory, colors);
        }
        for (i, spider) in view.spiders.iter().enumerate() {
            // Until the knockout is final, a limp spider still looks whole.
            if self.memories[i].broken {
                continue;
            }
            let player = owner(view, i);
            let colors = colors(player);
            self.memories[i].body.paint(&mut painter, spider, colors);
            if let Some(direction) = scene.next_webs.get(player).filter(|_| !spider.limp) {
                for step in 0..4 {
                    let dot = spider.at + spider.aim * (3.2 + 0.7 * step as f32);
                    painter.glow(dot, 0.16, colors.body.bright(1.6 - 0.35 * step as f32));
                }
                if spider.web.is_none() {
                    self.paint_next_web(&mut painter, spider, *direction, colors.body);
                }
            }
        }
        self.effects.paint(&mut painter);
        self.paint_signs(&mut painter, scene);
        self.painter = painter;
    }

    fn new_map(&mut self, solids: &[SolidView], room: Vec2) {
        self.walls = Walls::new(solids, room);
        self.haze = Haze::new(room, &self.walls);
        self.attic = Attic::new(room);
        self.lantern = Lantern::new(room);
        self.map.clear();
        self.walls.paint(&mut self.map);
        self.map_version += 1;
    }

    fn remember(&mut self, view: &View, seconds: f32) {
        self.memories.truncate(view.spiders.len());
        for (i, spider) in view.spiders.iter().enumerate() {
            if self.memories.len() <= i {
                let body = Body::new(spider, i as u32);
                self.memories.push(Memory { body, web: None, web_age: 0.0, broken: false });
            }
            let memory = &mut self.memories[i];
            // Online, a knockout can turn out not to have happened.
            memory.broken &= spider.limp;
            if let (Some(anchor), None) = (memory.web, spider.web) {
                let ink = colors(owner(view, i)).body.mix(WHITE, 0.45).bright(1.8);
                self.effects.loose_web(spider.at, anchor, ink);
            }
            memory.web_age = if memory.web == spider.web { memory.web_age + seconds } else { 0.0 };
            memory.web = spider.web;
            memory.body.update(spider, &self.walls, seconds);
        }
    }

    /// Bodies and blades take the air along.
    fn stir(&mut self, view: &View, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        for (spider, memory) in view.spiders.iter().zip(&self.memories) {
            if spider.limp {
                continue;
            }
            self.haze.drag(spider.at, 1.1, spider.velocity, 0.35);
            let speed = memory.body.tip_speed().clamp_length_max(38.0);
            for (share, reach) in [(0.55, 0.8), (1.0, 1.0)] {
                let at = spider.blade.handle.lerp(spider.blade.tip, share);
                self.haze.drag(at, reach, speed * share * 0.7, 0.5);
            }
        }
    }

    /// Everything that shines right now.
    fn shine(&self, painter: &mut Painter, view: &View) {
        if let Some(moonbeam) = &self.attic.moonbeam {
            moonbeam.paint(painter, &self.walls, 24.0);
        }
        self.lantern.light().paint(painter, &self.walls, 0.25);
        for light in self.effects.lights() {
            light.paint(painter, &self.walls, 0.35);
        }
        for (i, spider) in view.spiders.iter().enumerate() {
            let Colors { body, tips, .. } = colors(owner(view, i));
            if spider.limp {
                Light { at: spider.at, ink: body.bright(0.10), reach: 2.5 }.paint(
                    painter,
                    &self.walls,
                    0.2,
                );
                continue;
            }
            Light { at: spider.at, ink: body.mix(tips, 0.25).bright(1.7), reach: 7.5 }.paint(
                painter,
                &self.walls,
                0.22,
            );
            // The blade shines along its whole length.
            let blade = &spider.blade;
            for share in [0.35, 0.95] {
                let wanted = blade.handle.lerp(blade.tip, share);
                let at = self.walls.until_wall(spider.at, wanted);
                let ink = body.mix(WHITE, 0.12).bright(1.5);
                Light { at, ink, reach: 6.5 }.paint(painter, &self.walls, 0.25);
            }
            if let (Some(anchor), Some(memory)) = (spider.web, self.memories.get(i)) {
                let fresh = 1.0 + 2.0 * (1.0 - memory.web_age / TREMBLE).max(0.0);
                let at = anchor + (spider.at - anchor).normalize_or_zero() * 0.2;
                Light { at, ink: body.bright(0.45 * fresh), reach: 3.2 }.paint(
                    painter,
                    &self.walls,
                    0.1,
                );
            }
        }
    }

    fn paint_web(
        &self,
        painter: &mut Painter,
        spider: &SpiderView,
        memory: &Memory,
        colors: Colors,
    ) {
        let Some(anchor) = spider.web else { return };
        let along = anchor - spider.at;
        let long = along.length();
        let across = Vec2::new(-along.y, along.x).normalize_or_zero();
        let age = memory.web_age;
        // It trembles after it sticks, and a bright spot runs along it.
        let calm = (1.0 - age / TREMBLE).max(0.0).powi(2);
        const PIECES: u32 = 28;
        let point = |i: u32, strand: f32| {
            let share = i as f32 / PIECES as f32;
            let loose = (share * std::f32::consts::PI).sin();
            let wave = (share * 11.0 - age * 60.0).sin() * 0.34 * calm * loose;
            // Two threads, twisted around each other.
            let twist =
                (share * long * 5.5 + strand * std::f32::consts::PI + age * 2.0).sin() * 0.026;
            spider.at + along * share + across * (wave + twist)
        };
        let ink = colors.body.mix(WHITE, 0.55);
        let light = |i: u32| {
            let share = i as f32 / PIECES as f32;
            let spot = 1.0 - (share - age / 0.16).abs() * 5.0;
            let glint = ((share * long * 1.3 - age * 9.0).sin() - 0.86).max(0.0) * 9.0;
            1.25 + 4.0 * spot.max(0.0) + glint
        };
        let glow = |i| (point(i, 0.0), 0.42, colors.body.bright(0.24 * light(i)));
        painter.ribbon(&(0..=PIECES).map(glow).collect::<Vec<_>>(), true);
        for strand in [0.0, 1.0f32] {
            // Thicker towards the wall.
            let thread = |i: u32| {
                let size = 0.022 + 0.024 * i as f32 / PIECES as f32;
                (point(i, strand), size, ink.bright(light(i)).light())
            };
            painter.ribbon(&(0..=PIECES).map(thread).collect::<Vec<_>>(), false);
        }
        // Where it sticks, it holds on with small threads of its own.
        let grown = (age / 0.07).min(1.0);
        let back = -along.normalize_or_zero();
        for (i, turn) in [-1.25, -0.8, -0.4, 0.4, 0.8, 1.25].into_iter().enumerate() {
            let way = towards(turn).rotate(back);
            let end = self.walls.nearest(anchor + way * (0.62 - 0.05 * i as f32) * grown);
            let end = end.unwrap_or(anchor);
            let start = anchor + back * 0.20;
            painter.taper(start, end, 0.035, 0.018, ink.bright(1.3).light());
        }
        painter.glow(anchor, 0.5, colors.body.bright(1.0));
        painter.circle(anchor + back * 0.04, 0.075, WHITE.bright(2.4));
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

    /// The score and the big words. They stay in place while the camera moves.
    fn paint_signs(&self, painter: &mut Painter, scene: &Scene) {
        let size = self.lens.size();
        let top = self.lens.center + Vec2::Y * size.y / 2.0;
        let scores: Vec<Score> = scene
            .view
            .players
            .iter()
            .enumerate()
            .map(|(i, player)| {
                let spider = player.spider.and_then(|i| scene.view.spiders.get(i));
                let standing = spider.is_some_and(|spider| !spider.limp);
                Score { ink: colors(i).body, wins: player.wins, standing }
            })
            .collect();
        let unit = size.y * 0.019;
        paint_score(painter, top - Vec2::Y * unit * 1.9, unit, &scores, scene.needed);
        self.sign.paint(painter, top - Vec2::Y * size.y * 0.20, size.y * 0.095);
    }
}

/// Which player a spider belongs to.
fn owner(view: &View, spider: usize) -> usize {
    view.players.iter().position(|player| player.spider == Some(spider)).unwrap_or(spider)
}
