//! Paints the match: the map, spiders, webs, blades and sparks.

use crate::legs::Legs;
use crate::paint::{Ink, Painter};
use sim::{Event, EventKind, SolidView, SpiderView, Vec2, View};

pub const BACKGROUND: Ink = Ink::hex(0x171926);
const WALL: Ink = Ink::hex(0x353a57);
const WALL_EDGE: Ink = Ink::hex(0x5a6190);
const WEB: Ink = Ink::hex(0xdfe6ff);
const WHITE: Ink = Ink::hex(0xffffff);

/// Name and color of each player's spider, in player order.
pub const PLAYERS: [(&str, Ink); 8] = [
    ("Orange", Ink::hex(0xff9f1c)),
    ("Teal", Ink::hex(0x2ec4b6)),
    ("Pink", Ink::hex(0xff5d8f)),
    ("Lime", Ink::hex(0xb8de4f)),
    ("Blue", Ink::hex(0x5aa9ff)),
    ("Red", Ink::hex(0xf25c54)),
    ("Violet", Ink::hex(0xb185f0)),
    ("Sand", Ink::hex(0xe5c890)),
];

struct Spark {
    at: Vec2,
    velocity: Vec2,
    size: f32,
    ink: Ink,
    /// Seconds left, and how many it started with.
    left: f32,
    life: f32,
}

/// Everything that's only there to look at. It never flows back into the sim.
#[derive(Default)]
pub struct Stage {
    pub painter: Painter,
    legs: Vec<Legs>,
    sparks: Vec<Spark>,
    /// How hard the picture shakes. It fades on its own.
    shake: f32,
    /// Counts up to give every spark another direction.
    turn: f32,
}

impl Stage {
    /// Where the camera should be moved to, for the shaking.
    pub fn shaken(&self) -> Vec2 {
        Vec2::new((self.turn * 7.1).sin(), (self.turn * 9.7).cos()) * self.shake
    }

    pub fn react(&mut self, events: &[Event], view: &View) {
        for event in events {
            match event.kind {
                EventKind::RoundStarted { .. } => {
                    self.legs.clear();
                    self.sparks.clear();
                }
                EventKind::Jumped { spider } => {
                    if let Some(spider) = view.spiders.get(spider) {
                        let feet = spider.at - Vec2::Y * spider.radius;
                        self.burst(feet, 6, 3.0, 0.07, WALL_EDGE, 0.25);
                    }
                }
                EventKind::Landed { spider, speed } if speed > 9.0 => {
                    if let Some(spider) = view.spiders.get(spider) {
                        let feet = spider.grip.map_or(spider.at, |(point, _)| point);
                        self.burst(feet, 8, speed * 0.3, 0.08, WALL_EDGE, 0.3);
                    }
                }
                EventKind::WebStuck { at, .. } => self.burst(at, 6, 3.5, 0.06, WEB, 0.25),
                EventKind::Clash { at, speed, .. } => {
                    self.burst(at, 14, 5.0 + speed * 0.25, 0.09, WHITE, 0.3);
                    self.shake = self.shake.max(0.12);
                }
                EventKind::Hit { at, speed, target, .. } => {
                    let ink = PLAYERS[owner(view, target) % PLAYERS.len()].1;
                    self.burst(at, 30, 6.0 + speed * 0.3, 0.16, ink, 0.6);
                    self.shake = self.shake.max(0.35);
                }
                _ => {}
            }
        }
    }

    fn burst(&mut self, at: Vec2, count: u32, speed: f32, size: f32, ink: Ink, life: f32) {
        for _ in 0..count {
            // Steps of the golden angle spread out evenly without being regular.
            self.turn += 2.399_963;
            let speed = speed * (0.4 + 0.6 * (self.turn * 5.3).sin().abs());
            let velocity = Vec2::new(self.turn.cos(), self.turn.sin()) * speed;
            self.sparks.push(Spark { at, velocity, size, ink, left: life, life });
        }
    }

    /// Paints one picture. `seconds` is how much time passed since the last
    /// one, 0 while the game is paused.
    pub fn paint(&mut self, view: &View, solids: &[SolidView], aims: &[bool], seconds: f32) {
        self.shake *= (-9.0 * seconds).exp();
        self.turn += seconds * 6.0;
        self.legs.resize(view.spiders.len(), Legs::default());

        let mut painter = std::mem::take(&mut self.painter);
        painter.clear();
        for solid in solids {
            painter.block(solid.at, solid.half_size, solid.right, WALL_EDGE);
        }
        for solid in solids {
            let inside = (solid.half_size - Vec2::splat(0.09)).max(Vec2::splat(0.01));
            painter.block(solid.at, inside, solid.right, WALL);
        }
        for spider in &view.spiders {
            if let Some(anchor) = spider.web {
                painter.line(spider.at, anchor, 0.07, WEB.see_through(0.85));
                painter.circle(anchor, 0.14, WEB);
            }
        }
        for (i, spider) in view.spiders.iter().enumerate() {
            let player = owner(view, i);
            let ink = PLAYERS[player % PLAYERS.len()].1;
            self.legs[i].update(spider, solids, seconds);
            paint_spider(&mut painter, spider, &self.legs[i], ink);
            if aims.get(player).copied().unwrap_or(false) && !spider.limp {
                for step in 0..4 {
                    let dot = spider.at + spider.aim * (3.2 + 0.7 * step as f32);
                    painter.circle(dot, 0.05, ink.see_through(0.55 - 0.12 * step as f32));
                }
            }
        }
        for spark in &mut self.sparks {
            spark.left -= seconds;
            spark.velocity.y -= 14.0 * seconds;
            spark.at += spark.velocity * seconds;
            let share = (spark.left / spark.life).max(0.0);
            painter.circle(spark.at, spark.size * share, spark.ink.see_through(share));
        }
        self.sparks.retain(|spark| spark.left > 0.0);
        self.painter = painter;
    }
}

/// Which player a spider belongs to.
fn owner(view: &View, spider: usize) -> usize {
    view.players.iter().position(|player| player.spider == Some(spider)).unwrap_or(spider)
}

fn paint_spider(painter: &mut Painter, spider: &SpiderView, legs: &Legs, ink: Ink) {
    let dark = Ink::hex(0x0f1018);
    let ink = if spider.limp { ink.mix(BACKGROUND, 0.6) } else { ink };
    let leg = ink.mix(dark, 0.35);
    let size = spider.radius;

    let blade = &spider.blade;
    let along = (blade.tip - blade.handle).normalize_or_zero();
    if !spider.limp {
        painter.taper(spider.at, blade.handle + along * 0.12, 0.16, 0.2, leg);
        painter.line(blade.handle, blade.tip, blade.width * 2.6, ink.see_through(0.18));
        painter.line(blade.handle, blade.tip, blade.width * 1.7, ink.see_through(0.35));
    }
    let core = if spider.limp { ink } else { WHITE };
    painter.line(blade.handle, blade.tip, blade.width * 0.8, core);

    legs.paint(painter, spider, leg);
    painter.circle(spider.at, size + 0.05, dark);
    painter.circle(spider.at, size, ink);

    // Two eyes that look where the player aims.
    let side = Vec2::new(-spider.aim.y, spider.aim.x);
    for eye in [-1.0, 1.0] {
        let at = spider.at + spider.aim * size * 0.38 + side * (eye * size * 0.42);
        if spider.limp {
            painter.line(at - spider.aim * 0.07, at + spider.aim * 0.07, 0.05, dark);
        } else {
            painter.circle(at, size * 0.3, WHITE);
            painter.circle(at + spider.aim * size * 0.11, size * 0.16, dark);
        }
    }
}
