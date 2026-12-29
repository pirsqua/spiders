//! Paints the match: neon in a valley at dusk. Everything that moves is a light,
//! and the rest shows up in the color of whatever is near it.

use crate::clarity::Mark;
use crate::effects::{Burst, Effects};
use crate::haze::Haze;
use crate::heads::head_of;
use crate::lamps::Lamp;
use crate::lens::Lens;
use crate::light::Light;
use crate::paint::{Ink, Painter, towards};
use crate::ready::{Charge, paint_next_web};
use crate::sign::{Entrance, Score, Sign, paint_score};
use crate::spider::{Body, Colors};
use crate::valley::Valley;
use crate::walls::Walls;
use sim::{Event, EventKind, Phase, SolidView, SpiderView, Vec2, View};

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

/// The color of their blades and of the ends of their legs. It's far from the
/// color of the body, no two of the first four look alike, and none of those
/// four looks like somebody else's body.
const BLADES: [Ink; 8] = [
    Ink::hex(0x2f62ff),
    Ink::hex(0xffdf20),
    Ink::hex(0x12ffa0),
    Ink::hex(0xff2430),
    Ink::hex(0xffa31a),
    Ink::hex(0x7fe9ff),
    Ink::hex(0xc8ff30),
    Ink::hex(0xff40d0),
];

pub fn colors(player: usize) -> Colors {
    let i = player % PLAYERS.len();
    Colors { body: PLAYERS[i].1, blade: BLADES[i] }
}

/// How long a fresh web trembles, in seconds.
const TREMBLE: f32 = 0.45;

/// What the drawing remembers about one spider.
struct Memory {
    body: Body,
    web: Option<Vec2>,
    /// Seconds since the web stuck.
    web_age: f32,
    charge: Charge,
    /// It went down for good, and its legs are gone.
    broken: bool,
}

/// What one picture is made of, besides the match itself.
pub struct Scene<'a> {
    pub view: &'a View,
    pub solids: &'a [SolidView],
    pub room: Vec2,
    /// Where the players on this screen would shoot a web right now.
    pub next_webs: &'a [Option<Vec2>],
    /// The heads that players picked, as places in `HEADS`.
    pub heads: &'a [usize],
    /// Big words on the screen, and their color.
    pub words: (&'a str, Colors),
    /// Rounds that win the match.
    pub needed: u32,
    /// Width of the window divided by its height.
    pub aspect: f32,
    /// Time since the last picture, 0 while the game is paused.
    pub seconds: f32,
    /// The same, but it also goes on during a pause.
    pub real_seconds: f32,
    /// Leaves out the spiders, to measure how well they stand out.
    pub hide_fighters: bool,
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
    pub valley: Valley,
    /// Goes up when `map` and `valley` are new.
    pub map_version: u32,
    pub haze: Haze,
    pub lens: Lens,
    /// Under the platforms. They never move.
    lamps_on_map: Vec<Lamp>,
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

    /// After a jump in time: nothing that flew around or trembled a moment ago
    /// belongs here, and whoever is down is down already.
    pub fn settle(&mut self, view: &View, room: Vec2) {
        self.effects.clear();
        self.memories.clear();
        // Half a second of standing still, so that every leg finds its place.
        for _ in 0..30 {
            self.remember(view, &[], 1.0 / 60.0);
        }
        for (memory, spider) in self.memories.iter_mut().zip(&view.spiders) {
            memory.broken = spider.limp;
        }
        let standing = view.spiders.iter().filter(|spider| !spider.limp);
        let spots: Vec<Vec2> = standing.map(|spider| spider.at).collect();
        self.lens.update(&spots, room, self.lens.aspect, 2.0);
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
            let ink = ink.mix(WHITE, 0.2).bright(0.9);
            Burst { at, ink, count, speed, towards: out * 0.5, width: 0.035, life: 0.3 }
        };
        match event {
            EventKind::RoundStarted { .. } => {
                self.memories.clear();
                effects.clear();
                for (i, spider) in view.spiders.iter().enumerate() {
                    let ink = colors_of(i).body;
                    effects.ring(spider.at, ink.bright(2.4), 2.6, 0.8);
                    effects.flash(spider.at, ink.bright(2.0), 7.0, 0.8);
                }
            }
            EventKind::Jumped { spider: i } => {
                if let Some(spider) = view.spiders.get(i) {
                    effects.burst(dust(spider, colors_of(i).body, 5, 6.0));
                    let down = spider.at - spider.velocity.normalize_or(Vec2::Y) * 0.7;
                    self.haze.drag(down, 1.8, -spider.velocity * 0.5, 0.8);
                }
            }
            EventKind::Leapt { spider: i, power } => {
                // It pushes the air away behind it. In front of it nothing
                // happens, because that's where you look.
                if let Some(spider) = view.spiders.get(i) {
                    let Colors { body, blade } = colors_of(i);
                    let way = (spider.blade.tip - spider.blade.handle).normalize_or_zero();
                    let at = spider.at - way * 0.6;
                    let (ink, count) =
                        (body.mix(WHITE, 0.3).bright(2.6), (2.0 + 8.0 * power) as u32);
                    let (speed, width, life) = (10.0 + 16.0 * power, 0.04, 0.24);
                    effects.burst(Burst { at, ink, count, speed, towards: -way, width, life });
                    effects.ring(at, blade.bright(1.1), 0.5 + 0.7 * power, 0.20);
                    self.haze.drag(at, 2.0, -way * 20.0 * power, 0.9);
                }
            }
            EventKind::Landed { spider: i, speed } if speed > 7.0 => {
                if let Some(spider) = view.spiders.get(i) {
                    effects.burst(dust(
                        spider,
                        colors_of(i).body,
                        (speed * 0.35) as u32,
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
                let Colors { body, blade } = colors_of(spider);
                let (towards, width, life) = (Vec2::ZERO, 0.035, 0.25);
                let ink = body.mix(WHITE, 0.4).bright(2.2);
                effects.burst(Burst { at, ink, count: 5, speed: 8.0, towards, width, life });
                effects.flash(at, body.bright(0.8), 3.0, 0.15);
                effects.ring(at, blade.bright(1.4), 0.55, 0.2);
                self.haze.blast(at, 1.3, 5.0, body.bright(0.05));
            }
            EventKind::Clash { at, speed, spiders: [a, b] } => {
                // A sharp flash and a few thin sparks. The fighters stay in view.
                let hot = Ink::hex(0xfff0c0);
                let fast = 22.0 + speed * 0.6;
                for (ink, count) in [(hot, 5), (colors_of(a).blade, 4), (colors_of(b).blade, 4)] {
                    let (towards, width, life) = (Vec2::ZERO, 0.04, 0.24);
                    let ink = ink.bright(3.6);
                    effects.burst(Burst { at, ink, count, speed: fast, towards, width, life });
                }
                effects.star(at, hot.bright(4.0), 2.2);
                effects.flash(at, hot.bright(1.6), 6.0, 0.12);
                effects.shock(at, 3.0, 0.008);
                self.haze.blast(at, 2.2, 12.0, Ink::default());
                self.lens.hit(0.30);
            }
            EventKind::Hit { at, by, target, .. } => {
                // Sparks fly on in the direction of the blade.
                let handle = view.spiders.get(by).map_or(at, |spider| spider.at);
                let towards = (at - handle).normalize_or_zero();
                let ink = colors_of(target).body.mix(WHITE, 0.5).bright(5.0);
                let (width, life) = (0.045, 0.28);
                effects.burst(Burst { at, ink, count: 9, speed: 34.0, towards, width, life });
                effects.star(at, WHITE.bright(4.0), 2.4);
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
                    effects.ring(spider.at, colors.blade.bright(2.6), 4.0, 0.9);
                    effects.embers(spider.at, colors.body.bright(2.0), 24);
                    effects.flash(spider.at, colors.body.bright(1.6), 10.0, 1.2);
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
        self.remember(view, scene.heads, seconds);
        self.stir(view, seconds);
        self.haze.update(seconds);
        self.effects.set_off(&self.lens, seconds);
        self.effects.update(&self.walls, &self.haze, room, seconds);
        let standing = view.spiders.iter().filter(|spider| !spider.limp);
        let spots: Vec<Vec2> = standing.map(|spider| spider.at).collect();
        self.lens.update(&spots, room, scene.aspect, seconds);
        let over = matches!(view.phase, Phase::RoundOver { .. } | Phase::MatchOver { .. });
        let entrance = match over {
            // First you see who got hit, and then you read who won.
            true => Entrance { wait: 0.3, slams: true, down: 0.165 },
            // Below the crossbeam, where no blade reaches from any place to start.
            false => Entrance { wait: 0.0, slams: false, down: 0.61 },
        };
        self.sign.update(scene.words.0, scene.words.1, entrance, scene.real_seconds);

        let mut lamps = std::mem::take(&mut self.lamps);
        lamps.clear();
        self.shine(&mut lamps, view);
        self.lamps = lamps;

        let mut painter = std::mem::take(&mut self.painter);
        painter.clear();
        // From back to front. Nothing that's only for show may cover a spider
        // that's still fighting, so all of it comes first. That goes for the big
        // words as well: whoever just won stands in front of them.
        self.effects.paint_behind(&mut painter);
        for (i, spider) in view.spiders.iter().enumerate() {
            if self.memories[i].broken {
                self.memories[i].body.paint_down(&mut painter, spider, colors(owner(view, i)));
            }
        }
        self.effects.paint(&mut painter);
        let (top, size) = self.top();
        self.sign.paint(&mut painter, top, size);
        if !scene.hide_fighters {
            self.paint_fighters(&mut painter, scene);
        }
        self.paint_score(&mut painter, scene);
        self.painter = painter;
    }

    /// Where every spider that's still fighting is on the screen right now.
    pub fn marks(&self, view: &View, window: Vec2) -> Vec<Mark> {
        let (shaken, turned) = self.lens.shaken();
        let scale = window.x / self.lens.size().x;
        let place = |at: Vec2| {
            let seen = towards(-turned).rotate(at - self.lens.center - shaken);
            window / 2.0 + seen * Vec2::new(scale, -scale)
        };
        let fighting = view.spiders.iter().enumerate().filter(|(_, spider)| !spider.limp);
        fighting
            .map(|(i, spider)| Mark {
                player: owner(view, i),
                body: place(spider.at),
                radius: spider.radius * scale,
                blade: [spider.blade.handle, spider.blade.tip].map(place),
                width: spider.blade.width * scale,
            })
            .collect()
    }

    fn paint_fighters(&self, painter: &mut Painter, scene: &Scene) {
        let view = scene.view;
        // Until the knockout is final, a limp spider still looks whole.
        let fighters = || {
            let all = view.spiders.iter().zip(&self.memories).enumerate();
            all.filter(|(_, (_, memory))| !memory.broken)
                .map(|(i, (spider, memory))| (owner(view, i), spider, memory))
        };
        for (_, spider, _) in fighters() {
            paint_shade(painter, spider);
        }
        // Everything soft first, so that nobody's glow lies on somebody else.
        for (player, spider, memory) in fighters() {
            let colors = colors(player);
            memory.body.paint_glow(painter, spider, colors);
            self.paint_web(painter, spider, memory, colors);
            memory.charge.paint_arrows(painter, spider, colors.blade);
        }
        for (player, spider, memory) in fighters() {
            memory.body.paint(painter, spider, colors(player));
        }
        for (player, spider, _) in fighters().filter(|(_, spider, _)| !spider.limp) {
            let Some(direction) = scene.next_webs.get(player).copied().flatten() else { continue };
            let ink = colors(player).body;
            // While it charges, the arrowheads take the place of the dots.
            let dots = if spider.blade.charge > 0.0 { 0 } else { 4 };
            for step in 0..dots {
                let dot = spider.at + spider.aim * (3.2 + 0.7 * step as f32);
                painter.glow(dot, 0.16, ink.bright(1.6 - 0.35 * step as f32));
            }
            if spider.web.is_none() {
                let distance = self.walls.distance(spider.at, direction, spider.web_range);
                let end = spider.at + direction * distance;
                paint_next_web(painter, spider, end, distance < spider.web_range, ink);
            }
        }
    }

    fn new_map(&mut self, solids: &[SolidView], room: Vec2) {
        self.walls = Walls::new(solids, room);
        self.haze = Haze::new(room, &self.walls);
        self.valley = Valley::new(room);
        self.lamps_on_map = Lamp::under_platforms(&self.walls, room);
        self.map.clear();
        for lamp in &self.lamps_on_map {
            lamp.paint_cone(&mut self.map, &self.walls);
        }
        self.walls.paint(&mut self.map);
        self.map_version += 1;
    }

    fn remember(&mut self, view: &View, heads: &[usize], seconds: f32) {
        self.memories.truncate(view.spiders.len());
        for (i, spider) in view.spiders.iter().enumerate() {
            if self.memories.len() <= i {
                let body = Body::new(spider, i as u32);
                let charge = Charge::default();
                self.memories.push(Memory { body, web: None, web_age: 0.0, charge, broken: false });
            }
            let memory = &mut self.memories[i];
            memory.body.head = head_of(heads, owner(view, i));
            // Online, a knockout can turn out not to have happened.
            memory.broken &= spider.limp;
            if let (Some(anchor), None) = (memory.web, spider.web) {
                let ink = colors(owner(view, i)).body.mix(WHITE, 0.45).bright(1.8);
                self.effects.loose_web(spider.at, anchor, ink);
            }
            memory.web_age = if memory.web == spider.web { memory.web_age + seconds } else { 0.0 };
            memory.web = spider.web;
            memory.body.update(spider, &self.walls, seconds);
            memory.charge.update(spider, seconds);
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
        for lamp in &self.lamps_on_map {
            lamp.light().paint(painter, &self.walls, 0.25);
        }
        for light in self.effects.lights() {
            light.paint(painter, &self.walls, 0.35);
        }
        for (i, spider) in view.spiders.iter().enumerate() {
            let colors = colors(owner(view, i));
            let body = colors.body;
            if spider.limp {
                Light { at: spider.at, ink: body.bright(0.10), reach: 2.5 }.paint(
                    painter,
                    &self.walls,
                    0.2,
                );
                continue;
            }
            Light { at: spider.at, ink: body.bright(0.75), reach: 6.0 }.paint(
                painter,
                &self.walls,
                0.22,
            );
            // The blade shines along its whole length.
            let blade = &spider.blade;
            for share in [0.35, 0.95] {
                let wanted = blade.handle.lerp(blade.tip, share);
                let at = self.walls.until_wall(spider.at, wanted);
                let ink = colors.blade.mix(WHITE, 0.10).bright(0.8);
                Light { at, ink, reach: 5.5 }.paint(painter, &self.walls, 0.25);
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
            let wave = (share * 11.0 - age * 60.0).sin() * 0.20 * calm * loose;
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
        let glow = |i| (point(i, 0.0), 0.28, colors.body.bright(0.24 * light(i)));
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

    /// The middle of the upper edge of the screen, and how big the screen is, in
    /// meters. What's placed with this stays there while the camera moves.
    fn top(&self) -> (Vec2, Vec2) {
        let size = self.lens.size();
        (self.lens.center + Vec2::Y * size.y / 2.0, size)
    }

    fn paint_score(&self, painter: &mut Painter, scene: &Scene) {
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
        let (top, size) = self.top();
        paint_score(painter, top, size, &scores, scene.needed);
    }
}

/// Takes the light out of whatever is right behind a spider and its blade. In
/// the dark you don't notice it, and in front of an explosion it's what keeps
/// them easy to see.
fn paint_shade(painter: &mut Painter, spider: &SpiderView) {
    let dark = Ink(0.0, 0.0, 0.0, 0.72);
    painter.shade(spider.at, spider.radius * 2.7, dark);
    let (from, to) = (spider.blade.handle, spider.blade.tip);
    let wide = 0.95;
    painter.ribbon_shade(&[
        (from, wide * 0.7, dark),
        (from.lerp(to, 0.5), wide, dark),
        (to, wide * 0.8, dark),
    ]);
}

/// Which player a spider belongs to.
fn owner(view: &View, spider: usize) -> usize {
    view.players.iter().position(|player| player.spider == Some(spider)).unwrap_or(spider)
}
