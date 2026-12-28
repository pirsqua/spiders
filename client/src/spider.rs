//! How a spider looks: a round head with big eyes, a tail end that swings
//! along, eight legs that find their own footing, and the blade. All of it is
//! only for show. The sim knows a circle and a blade, and nothing else.

use crate::paint::{Ink, Painter, chance, side, towards};
use crate::walls::Walls;
use sim::{SpiderView, Vec2};
use std::collections::VecDeque;
use std::f32::consts::PI;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

/// The colors of one player: the body, and the hot ends of the legs.
#[derive(Copy, Clone)]
pub struct Colors {
    pub body: Ink,
    pub tips: Ink,
    /// Which marks it has on its back, so that color isn't the only sign.
    pub marks: u32,
}

/// How long a blade and a fast body leave a trail, in seconds.
const BLADE_TRAIL: f32 = 0.11;
const BODY_TRAIL: f32 = 0.20;

/// For each pair of legs from the outside in: how far they stand to the side,
/// in meters for a spider of normal size.
const SPREAD: [f32; 4] = [1.42, 1.12, 0.80, 0.46];
const UPPER: f32 = 0.74;
const LOWER: f32 = 0.98;
const STEP_SECONDS: f32 = 0.075;
/// The radius that the numbers here are made for.
const NORMAL: f32 = 0.45;

#[derive(Copy, Clone)]
struct Foot {
    at: Vec2,
    /// Where it's stepping from and to, and how far along it is from 0 to 1.
    from: Vec2,
    to: Vec2,
    step: f32,
}

/// Where a spider was a moment ago.
struct Past {
    age: f32,
    at: Vec2,
    handle: Vec2,
    tip: Vec2,
}

/// What the drawing remembers about one spider.
pub struct Body {
    feet: Vec<Foot>,
    /// Which way its back points, smoothly.
    up: Vec2,
    /// From -1 to 1: which side the head is on.
    face: f32,
    tail: Vec2,
    tail_speed: Vec2,
    /// 1 is its normal height. Landing hard squeezes it.
    height: f32,
    height_speed: f32,
    past: VecDeque<Past>,
    time: f32,
    seed: u32,
}

impl Body {
    pub fn new(spider: &SpiderView, seed: u32) -> Self {
        let foot = Foot { at: spider.at, from: spider.at, to: spider.at, step: 1.0 };
        Body {
            feet: vec![foot; SPREAD.len() * 2],
            up: Vec2::Y,
            face: if spider.aim.x < 0.0 { -1.0 } else { 1.0 },
            tail: spider.at,
            tail_speed: Vec2::ZERO,
            height: 1.0,
            height_speed: 0.0,
            past: VecDeque::new(),
            time: chance(seed) * 10.0,
            seed,
        }
    }

    fn right(&self) -> Vec2 {
        Vec2::new(self.up.y, -self.up.x)
    }

    pub fn landed(&mut self, speed: f32) {
        self.height_speed -= speed * 0.55;
    }

    pub fn update(&mut self, spider: &SpiderView, walls: &Walls, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        self.time += seconds;
        let ease = |rate: f32| 1.0 - (-rate * seconds).exp();
        let up = match (spider.grip, spider.web) {
            (Some((_, out)), _) => out,
            (None, Some(anchor)) => (anchor - spider.at).normalize_or(Vec2::Y),
            // In the air it leans into the flight.
            _ => Vec2::new(spider.velocity.x * 0.035, 1.0).normalize(),
        };
        self.up = (self.up + (up - self.up) * ease(15.0)).normalize_or(up);
        let look = spider.aim.dot(self.right());
        if look.abs() > 0.15 {
            self.face += (look.signum() - self.face) * ease(16.0);
        }

        let size = spider.radius / NORMAL;
        let rest = spider.at + (self.right() * self.face * -0.36 + self.up * 0.03) * size;
        self.tail_speed +=
            ((rest - self.tail) * 330.0 - (self.tail_speed - spider.velocity) * 21.0) * seconds;
        self.tail += self.tail_speed * seconds;
        self.tail = rest + (self.tail - rest).clamp_length_max(0.26 * size);

        self.height_speed += ((1.0 - self.height) * 420.0 - self.height_speed * 19.0) * seconds;
        self.height = (self.height + self.height_speed * seconds).clamp(0.62, 1.3);

        self.move_feet(spider, walls, size, seconds);

        self.past.iter_mut().for_each(|past| past.age += seconds);
        self.past.retain(|past| past.age < BODY_TRAIL);
        let (handle, tip) = (spider.blade.handle, spider.blade.tip);
        self.past.push_front(Past { age: 0.0, at: spider.at, handle, tip });
    }

    fn move_feet(&mut self, spider: &SpiderView, walls: &Walls, size: f32, seconds: f32) {
        let (up, right) = (self.up, self.right());
        for i in 0..self.feet.len() {
            let (rank, way) = (i / 2, if i % 2 == 0 { -1.0 } else { 1.0 });
            let sideways = right * way * SPREAD[rank] * size;
            let wanted = spider.grip.and_then(|(_, out)| {
                // Reach a little ahead of where the body is going.
                let ahead = (spider.velocity * 0.055).clamp_length_max(0.6 * size);
                let below = spider.at + sideways - out * 0.7 * size + ahead;
                walls.nearest(below).filter(|at| at.distance(spider.at) < 1.75 * size)
            });
            let foot = &mut self.feet[i];
            let Some(wanted) = wanted else {
                // Nothing to stand on. The front legs hold the web, and the rest
                // trails behind.
                let hold = spider.web.filter(|_| rank == 1);
                let goal = if let Some(anchor) = hold {
                    let along = (anchor - spider.at).normalize_or(Vec2::Y);
                    spider.at + along * (1.05 + 0.18 * way) * size
                } else {
                    let droop = up * (0.62 - 0.34 * rank as f32);
                    let wave = (self.time * 7.0 + i as f32 * 1.9).sin() * 0.07;
                    let trail = (spider.velocity * -0.035).clamp_length_max(0.85);
                    spider.at + sideways * 0.80 - droop * size + (trail + up * wave) * size
                };
                foot.at += spider.velocity * seconds;
                foot.at += (goal - foot.at) * (1.0 - (-17.0 * seconds).exp());
                (foot.to, foot.step) = (foot.at, 1.0);
                continue;
            };
            let late = foot.to.distance(wanted) > (0.38 + 0.05 * rank as f32) * size;
            if foot.step >= 1.0 && late {
                (foot.from, foot.to, foot.step) = (foot.at, wanted, 0.0);
            }
            if foot.step < 1.0 {
                foot.step = (foot.step + seconds / STEP_SECONDS).min(1.0);
                let lift = (foot.step * PI).sin() * 0.24 * size;
                foot.at = foot.from.lerp(foot.to, foot.step) + up * lift;
            }
        }
    }

    /// Hip, knee and foot of a leg.
    fn leg(&self, spider: &SpiderView, i: usize) -> [Vec2; 3] {
        let size = spider.radius / NORMAL;
        let (rank, way) = (i / 2, if i.is_multiple_of(2) { -1.0 } else { 1.0 });
        let start = self.right() * way * (0.30 - 0.05 * rank as f32) + self.up * -0.05;
        let hip = spider.at + start * size;
        let (upper, lower) = (UPPER * size, LOWER * size);
        let reach = self.feet[i].at - hip;
        let far = reach.length().clamp(0.3 * size, (upper + lower) * 0.985);
        let along = reach.normalize_or(-self.up);
        let foot = hip + along * far;
        // Where two circles meet: the knee can only be in two places, and this
        // takes the higher one.
        let middle = (upper * upper - lower * lower + far * far) / (2.0 * far);
        let bend = (upper * upper - middle * middle).max(0.0).sqrt();
        let mut out = Vec2::new(-along.y, along.x);
        if out.dot(self.up + self.right() * way * 0.35) < 0.0 {
            out = -out;
        }
        [hip, hip + along * middle + out * bend, foot]
    }

    pub fn paint_trail(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        for (now, before) in self.past.iter().zip(self.past.iter().skip(1)) {
            let passed = (before.age - now.age).max(1.0e-3);
            // Only fast things leave a trail.
            let fast = ((now.at.distance(before.at) / passed - 12.0) / 16.0).clamp(0.0, 1.0);
            let left = |past: &Past| (1.0 - past.age / BODY_TRAIL).max(0.0);
            let glow = |past| colors.body.faded(0.34 * fast * left(past).powi(2));
            let size = spider.radius * (0.6 + 1.3 * left(now));
            painter.beam(now.at, before.at, size, glow(now), glow(before));
            for line in [-0.62, 0.05, 0.70f32] {
                let apart = side(now.at, before.at) * spider.radius * line;
                let ink = |past| colors.tips.faded(1.1 * fast * left(past).powi(2)).light();
                let width = 0.035 * left(now);
                painter.limb(
                    now.at + apart,
                    before.at + apart,
                    [width, width * 0.8],
                    [ink(now), ink(before)],
                );
            }
        }
    }

    /// What a fast blade leaves behind: a fan of white-hot light with frayed
    /// edges.
    fn paint_swing(&self, painter: &mut Painter, colors: Colors) {
        const STRIPS: u32 = 12;
        let beat = (self.time * 30.0) as u32;
        for (now, before) in self.past.iter().zip(self.past.iter().skip(1)) {
            if now.age > BLADE_TRAIL {
                break;
            }
            let passed = (before.age - now.age).max(1.0e-3);
            let speed = now.tip.distance(before.tip) / passed;
            let fast = ((speed - 9.0) / 24.0).clamp(0.0, 1.0);
            if fast == 0.0 {
                continue;
            }
            // Between two pictures the blade can turn a lot, so follow the curve.
            let (from, to) = (now.tip - now.handle, before.tip - before.handle);
            let turn = from.perp_dot(to).atan2(from.dot(to));
            let steps = (turn.abs() / 0.14).ceil().max(1.0);
            for strip in 0..STRIPS {
                let (near, far) =
                    ((strip as f32) / STRIPS as f32, (strip + 1) as f32 / STRIPS as f32);
                // Each strip lasts a different time. That's what frays the end.
                let life = BLADE_TRAIL * (0.46 + 0.34 * far + 0.20 * chance(beat * 17 + strip));
                painter.band((0..=steps as u32).map(|i| {
                    let part = i as f32 / steps;
                    let age = now.age + (before.age - now.age) * part;
                    let left = (1.0 - age / life).max(0.0);
                    let handle = now.handle.lerp(before.handle, part);
                    let along = towards(turn * part).rotate(from);
                    let hot = colors.body.mix(WHITE, 0.62 * left.powi(4)).light();
                    let ink = hot.bright(2.3 * fast * left.powf(1.4));
                    [near, far]
                        .map(|out| (handle + along * out, ink.faded(0.12 + 0.88 * out * out)))
                }));
            }
        }
    }

    fn paint_blade(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        let blade = &spider.blade;
        let whole = blade.tip - blade.handle;
        let along = whole.normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let width = blade.width;
        let body = colors.body;

        self.paint_swing(painter, colors);
        painter.tube(blade.handle, blade.tip, width * 12.0, body.bright(0.34), body.bright(0.42));
        painter.tube(blade.handle, blade.tip, width * 4.2, body.bright(1.0), body.bright(1.3));

        // Raw energy: a white bar whose edges never stand still.
        const PIECES: u32 = 15;
        let beat = (self.time * 34.0) as u32;
        let edge = |i: u32, side: u32| {
            let share = i as f32 / PIECES as f32;
            let shape = (share * 9.0).min(1.0).min(((1.0 - share) * 7.0 + 0.25).min(1.0));
            let frayed = 0.40 + 0.34 * chance(beat * 101 + i * 2 + side + self.seed * 7);
            width * shape * frayed
        };
        for (grow, ink) in [(1.62, body.bright(2.2)), (1.0, body.mix(WHITE, 0.82).bright(5.5))] {
            painter.band((0..=PIECES).map(|i| {
                let at = blade.handle + whole * i as f32 / PIECES as f32;
                [(at + across * edge(i, 0) * grow, ink), (at - across * edge(i, 1) * grow, ink)]
            }));
        }

        // The hilt.
        let (start, end) = (blade.handle - along * 0.30, blade.handle + along * 0.10);
        painter.line(start, end, width * 1.02, Ink(0.02, 0.02, 0.035, 1.0));
        painter.needs_light(None);
        painter.taper(start, end, width * 0.5, width * 0.5, Ink(0.5, 0.5, 0.6, 0.0));
        painter.neon();
        for ring in [0.0, 0.5, 1.0f32] {
            let at = start.lerp(end, ring);
            let half = across * width * (0.55 + 0.28 * ring);
            painter.taper(at - half, at + half, 0.05, 0.05, body.bright(1.7));
        }
    }

    pub fn paint(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        let r = spider.radius;
        let size = r / NORMAL;
        let (up, right) = (self.up, self.right());
        let body = colors.body;
        let face = right * self.face;

        // The legs on the far side are darker and behind everything.
        for i in [2, 3, 6, 7] {
            self.paint_leg(painter, spider, colors, i, 0.42);
        }
        self.paint_blade(painter, spider, colors);
        painter.glow(spider.at, r * 3.4, body.bright(0.55));

        // The tail end, with marks that glow.
        let tail_way = (self.tail - spider.at).normalize_or(-face);
        let tail_size = Vec2::new(0.98, 0.84 * self.height) * r;
        let tail_at = self.tail + up * (self.height - 1.0) * r * 0.5;
        painter.orb(tail_at, tail_size * 1.16, tail_way, body.bright(1.6), body.bright(3.2));
        painter.orb(tail_at, tail_size, tail_way, body.bright(0.30), body.bright(0.09));
        self.paint_marks(painter, tail_at, tail_way, r, colors);

        for i in [0, 1, 4, 5] {
            self.paint_leg(painter, spider, colors, i, 1.0);
        }

        // The head.
        let head = spider.at + (face * 0.20 + up * (self.height - 1.0) * 0.4) * r;
        let head_size = Vec2::new(0.88, 0.84 * self.height) * r;
        // Two short arms on the hilt.
        let hilt = spider.blade.handle;
        let grip = (spider.blade.tip - hilt).normalize_or_zero();
        for (start, end) in [(0.42, -0.24), (-0.30, -0.06)] {
            let shoulder = head + (up * start + spider.aim * 0.45) * r;
            let hand = hilt + grip * end * size;
            let elbow = (shoulder + hand) / 2.0 + up * start.signum() * 0.16 * size;
            painter.limb(shoulder, elbow, [0.10 * size, 0.09 * size], [body.bright(1.5); 2]);
            let inks = [body.bright(1.6), colors.tips.bright(2.8)];
            painter.limb(elbow, hand, [0.09 * size, 0.07 * size], inks);
            painter.circle(elbow, 0.05 * size, body.bright(1.6));
            painter.circle(hand, 0.06 * size, colors.tips.bright(3.0));
        }
        painter.orb(head, head_size * 1.15, right, body.bright(2.0), body.bright(3.8));
        painter.orb(
            head + up * 0.03 * r,
            head_size * 0.96,
            right,
            body.bright(0.42),
            body.bright(0.14),
        );
        self.paint_eyes(painter, spider, head, r);
    }

    fn paint_leg(
        &self,
        painter: &mut Painter,
        spider: &SpiderView,
        colors: Colors,
        i: usize,
        power: f32,
    ) {
        let size = spider.radius / NORMAL;
        let [hip, knee, foot] = self.leg(spider, i);
        let (body, tips) = (colors.body.bright(power), colors.tips.bright(power));
        let wide = |width: f32| width * size;
        // Dark lines around the legs keep them apart from each other.
        let dark = Ink(0.0, 0.0, 0.0, 0.75);
        painter.limb(hip, knee, [wide(0.20), wide(0.16)], [dark; 2]);
        painter.limb(knee, foot, [wide(0.16), wide(0.07)], [dark; 2]);
        painter.beam(knee, foot, wide(0.42), tips.bright(0.10), tips.bright(0.42));
        painter.limb(hip, knee, [wide(0.13), wide(0.095)], [body.bright(1.1), body.bright(1.9)]);
        let middle = knee.lerp(foot, 0.42);
        let joint = colors.body.mix(colors.tips, 0.55).bright(2.4 * power);
        painter.limb(knee, middle, [wide(0.095), wide(0.075)], [body.bright(1.9), joint]);
        painter.limb(middle, foot, [wide(0.075), wide(0.022)], [joint, tips.bright(4.6)]);
        painter.circle(knee, wide(0.062), body.bright(2.2));
        painter.circle(foot, wide(0.034), tips.bright(4.6));
    }

    fn paint_marks(&self, painter: &mut Painter, at: Vec2, along: Vec2, r: f32, colors: Colors) {
        let ink = colors.tips.mix(WHITE, 0.35).bright(2.4);
        let across = Vec2::new(-along.y, along.x);
        let place = |x: f32, y: f32| at + (along * x + across * y) * r;
        match colors.marks % 4 {
            // Two arrows.
            0 => {
                for x in [-0.12, 0.28f32] {
                    for y in [-0.34, 0.34f32] {
                        painter.taper(place(x + 0.24, 0.0), place(x, y), 0.055, 0.03, ink);
                    }
                }
            }
            // Three dots.
            1 => {
                for (x, y, size) in [(0.36, 0.0, 0.13), (-0.02, 0.26, 0.10), (-0.02, -0.26, 0.10)] {
                    painter.circle(place(x, y), size * r * 1.3, ink);
                }
            }
            // An hourglass.
            2 => {
                let middle = place(0.16, 0.0);
                painter.shape(&[middle, place(0.52, 0.24), place(0.52, -0.24)], ink);
                painter.shape(&[middle, place(-0.20, 0.24), place(-0.20, -0.24)], ink);
            }
            // Stripes.
            _ => {
                for (x, y) in [(-0.10, 0.44), (0.18, 0.46), (0.46, 0.32)] {
                    painter.taper(place(x, -y), place(x, y), 0.05, 0.05, ink);
                }
            }
        }
    }

    fn paint_eyes(&self, painter: &mut Painter, spider: &SpiderView, head: Vec2, r: f32) {
        let (up, face) = (self.up, self.right() * self.face);
        // It blinks now and then, quickly.
        let beat = self.time * 0.42 + chance(self.seed + 9);
        let awake = if beat.fract() < 0.045 { 0.12 } else { 1.0 };
        let look = spider.aim;
        for side in [-1.0, 1.0f32] {
            // Both slide to the side it faces, and the front one looks bigger.
            let front = side * self.face;
            let (x, size) = (side * 0.315 + self.face * 0.155, 0.32 + 0.02 * front);
            let at = head + (self.right() * x + up * (0.11 - 0.03 * front) + look * 0.10) * r;
            let shape = Vec2::new(size, size * awake * 1.12) * r;
            let right = self.right();
            painter.orb(at, shape * 1.22, right, Ink(0.0, 0.0, 0.0, 0.9), Ink(0.0, 0.0, 0.0, 0.7));
            painter.orb(at, shape, right, WHITE.bright(2.4), WHITE.bright(1.9));
            if awake == 1.0 {
                let pupil = at + look * size * 0.40 * r;
                painter.circle(pupil, size * 0.50 * r, Ink(0.004, 0.004, 0.012, 1.0));
                painter.circle(
                    pupil + (up - face * 0.6) * size * 0.22 * r,
                    size * 0.15 * r,
                    WHITE.bright(2.0),
                );
            }
        }
        // Two small ones on top.
        for side in [-0.12, 0.12f32] {
            let x = side + self.face * 0.22;
            painter.circle(head + (self.right() * x + up * 0.52) * r, 0.06 * r, WHITE.bright(1.5));
        }
    }

    /// What's left when it's down: an empty shell without a light.
    pub fn paint_down(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        let r = spider.radius;
        let body = colors.body;
        let blade = &spider.blade;
        let along = (blade.tip - blade.handle).normalize_or_zero();
        let (start, end) = (blade.handle - along * 0.30, blade.handle + along * 0.12);
        painter.line(start, end, blade.width, Ink(0.03, 0.03, 0.045, 1.0));
        painter.needs_light(None);
        painter.line(start, end, blade.width * 0.8, Ink(0.30, 0.30, 0.36, 0.0));
        painter.neon();
        painter.circle(spider.at, r * 0.74, body.bright(0.16));
        painter.circle(spider.at, r * 0.62, Ink(0.004, 0.004, 0.008, 1.0));
        painter.needs_light(None);
        painter.circle(spider.at, r * 0.62, body.bright(0.10).light());
        painter.neon();
        for x in [-0.24, 0.24f32] {
            let at = spider.at + Vec2::new(x, 0.04) * r;
            for lean in [-1.0, 1.0f32] {
                let half = Vec2::new(0.13, 0.13 * lean) * r;
                painter.taper(at - half, at + half, 0.045, 0.045, body.bright(0.75));
            }
        }
    }

    /// How fast the end of the blade moves.
    pub fn tip_speed(&self) -> Vec2 {
        match (self.past.front(), self.past.get(1)) {
            (Some(now), Some(before)) if before.age > 1.0e-3 => (now.tip - before.tip) / before.age,
            _ => Vec2::ZERO,
        }
    }

    /// Where the legs are, for when they fly off.
    pub fn legs(&self, spider: &SpiderView) -> Vec<[Vec2; 3]> {
        (0..self.feet.len()).map(|i| self.leg(spider, i)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{BladeView, SolidView};

    #[test]
    fn legs_stay_whole_whatever_the_feet_do() {
        let blade = BladeView { handle: Vec2::X, tip: Vec2::X * 2.0, width: 0.16, charge: 0.0 };
        let mut spider = SpiderView {
            at: Vec2::new(0.0, 0.7),
            velocity: Vec2::new(9.0, 0.0),
            radius: NORMAL,
            aim: Vec2::X,
            grip: Some((Vec2::ZERO, Vec2::Y)),
            reach: 1.15,
            web: None,
            web_range: 20.0,
            web_wait: 0.0,
            blade,
            hits_left: 1,
            limp: false,
        };
        let half_size = Vec2::new(30.0, 1.0);
        let floor = SolidView { at: -Vec2::Y, half_size, right: Vec2::X };
        let walls = Walls::new(&[floor], Vec2::new(60.0, 20.0));
        let mut body = Body::new(&spider, 1);
        for frame in 0..240 {
            if frame == 120 {
                // It jumps.
                (spider.grip, spider.velocity) = (None, Vec2::new(5.0, 12.0));
            }
            spider.at += spider.velocity / 60.0;
            body.update(&spider, &walls, 1.0 / 60.0);
            for [hip, knee, foot] in body.legs(&spider) {
                assert!((hip.distance(knee) - UPPER).abs() < 0.03, "{frame}");
                assert!((knee.distance(foot) - LOWER).abs() < 0.03, "{frame}");
                assert!(hip.is_finite() && foot.is_finite());
            }
        }
    }
}
