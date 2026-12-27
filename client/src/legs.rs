//! Eight legs that find their own footing. They're only for show: the sim
//! knows nothing about them.

use crate::paint::{Ink, Painter};
use crate::walls::Walls;
use sim::{SpiderView, Vec2};

/// Where the feet of one spider are.
#[derive(Clone, Default)]
pub struct Legs {
    feet: Vec<Foot>,
}

#[derive(Copy, Clone)]
struct Foot {
    at: Vec2,
    /// Where it's stepping from and to, and how far along it is from 0 to 1.
    from: Vec2,
    to: Vec2,
    step: f32,
}

/// How far each leg stands to the side, in meters.
const SPREAD: [f32; 8] = [-1.15, 1.15, -0.8, 0.8, -0.5, 0.5, -0.25, 0.25];
const STEP_SECONDS: f32 = 0.07;

impl Legs {
    pub fn update(&mut self, spider: &SpiderView, walls: &Walls, seconds: f32) {
        let up = spider.grip.map_or(Vec2::Y, |(_, normal)| normal);
        let side = Vec2::new(up.y, -up.x);
        let size = spider.radius / 0.45;
        if self.feet.len() != SPREAD.len() {
            let foot = Foot { at: spider.at, from: spider.at, to: spider.at, step: 1.0 };
            self.feet = vec![foot; SPREAD.len()];
        }
        for (i, foot) in self.feet.iter_mut().enumerate() {
            let spread = SPREAD[i] * size;
            let walking = spider.grip.is_some();
            // Reach a little ahead of where the body is going.
            let ahead = if walking { spider.velocity * 0.05 } else { spider.velocity * -0.02 };
            let below = spider.at + side * spread - up * 0.65 * size + ahead.clamp_length_max(0.6);
            let wanted = if walking { walls.nearest(below) } else { None };
            let Some(wanted) = wanted.filter(|at| at.distance(spider.at) < 1.9 * size) else {
                // Nothing to stand on: let the leg dangle.
                let tucked = spider.at + (below - spider.at) * 0.85;
                foot.at += (tucked - foot.at) * (1.0 - (-25.0 * seconds).exp());
                foot.to = foot.at;
                foot.step = 1.0;
                continue;
            };
            let late = foot.to.distance(wanted) > 0.45 * size;
            if foot.step >= 1.0 && late {
                foot.from = foot.at;
                foot.to = wanted;
                foot.step = 0.0;
            }
            if foot.step < 1.0 {
                foot.step = (foot.step + seconds / STEP_SECONDS).min(1.0);
                let lift = (foot.step * std::f32::consts::PI).sin() * 0.18 * size;
                foot.at = foot.from.lerp(foot.to, foot.step) + up * lift;
            }
        }
    }

    /// Neon tubes: a bright line in a soft glow, with light at the joints.
    pub fn paint(&self, painter: &mut Painter, spider: &SpiderView, ink: Ink) {
        let up = spider.grip.map_or(Vec2::Y, |(_, normal)| normal);
        let size = spider.radius / 0.45;
        for (i, foot) in self.feet.iter().enumerate() {
            let side = Vec2::new(up.y, -up.x) * SPREAD[i].signum();
            let hip = spider.at + side * spider.radius * 0.55;
            // The knee sits above the middle, further out for the longer legs.
            let bend = 0.5 + 0.3 * SPREAD[i].abs();
            let knee = (hip + foot.at) / 2.0 + (up * bend + side * 0.12) * size;
            let (hot, dim) = (ink.bright(1.7), ink.bright(0.9));
            for (from, to, start, end) in [(hip, knee, dim, hot), (knee, foot.at, hot, dim)] {
                painter.beam(from, to, 0.34 * size, start.faded(0.22), end.faded(0.22));
                painter.taper(from, to, 0.055 * size, 0.055 * size, start.mix(end, 0.5));
            }
            painter.circle(knee, 0.045 * size, hot);
        }
    }
}
