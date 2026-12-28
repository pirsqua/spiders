//! How a spider looks: Widow. A sleek pointed drop in one solid color, with a
//! big sharp mark that glows, a small low head with a slanted eye, and legs like
//! needles. All of it is only for show. The sim knows a circle and a blade, and
//! nothing else.

use crate::paint::{Ink, Painter, chance, towards};
use crate::walls::Walls;
use sim::{SpiderView, Vec2};
use std::collections::VecDeque;
use std::f32::consts::PI;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
const BLACK: Ink = Ink(0.0, 0.0, 0.0, 1.0);

/// From the outside in.
const LEGS: [Pair; 3] = [
    Pair { ahead: 1.36, behind: 1.32, upper: 0.94, lower: 1.26, trail: [0.80, -0.42] },
    Pair { ahead: 1.00, behind: 0.88, upper: 0.82, lower: 1.12, trail: [0.55, -0.14] },
    Pair { ahead: 0.66, behind: 0.50, upper: 0.70, lower: 0.98, trail: [0.36, 0.14] },
];
/// Where the legs and arms start, as shares of the radius.
const HIPS: Vec2 = Vec2::new(0.42, -0.30);
const ARMS: Vec2 = Vec2::new(0.80, -0.25);
/// The outline of the abdomen: from the front over the back to the point at
/// the end, and along the belly to the front again.
const DROP: [Vec2; 14] = [
    Vec2::new(0.98, 0.04),
    Vec2::new(0.86, 0.46),
    Vec2::new(0.50, 0.80),
    Vec2::new(0.0, 0.96),
    Vec2::new(-0.54, 0.88),
    Vec2::new(-1.08, 0.62),
    Vec2::new(-1.68, 0.32),
    Vec2::new(-2.45, 0.16),
    Vec2::new(-1.62, -0.08),
    Vec2::new(-1.02, -0.36),
    Vec2::new(-0.46, -0.62),
    Vec2::new(0.06, -0.70),
    Vec2::new(0.54, -0.58),
    Vec2::new(0.88, -0.30),
];
/// How far the elbows stick out, in meters.
const ELBOW: f32 = 0.20;

/// The colors of one player: the body, and the hot ends of the legs.
#[derive(Copy, Clone)]
pub struct Colors {
    pub body: Ink,
    pub tips: Ink,
    /// Which marks it has on its back, so that color isn't the only sign.
    pub marks: u32,
}

/// How long a blade and a fast body leave a trail, in seconds.
const BLADE_TRAIL: f32 = 0.10;
const BODY_TRAIL: f32 = 0.20;
/// The radius that all numbers here are made for, in meters.
const NORMAL: f32 = 0.30;
const STEP_SECONDS: f32 = 0.065;
/// This long before it hits a wall it turns its feet towards it, in seconds.
const BRACE: f32 = 0.13;
/// How long or high it still looks in the middle of a turn, as a share. Less
/// than this, and nobody can tell what it is.
const THINNEST: f32 = 0.70;

/// A pair of legs, in meters for a spider of normal size.
struct Pair {
    /// Where the feet stand, before and behind the body.
    ahead: f32,
    behind: f32,
    /// The two halves of the leg.
    upper: f32,
    lower: f32,
    /// Where the feet are in the air: the angle away from the flight, for the
    /// leg in front and the one in the back.
    trail: [f32; 2],
}

#[derive(Copy, Clone)]
struct Foot {
    at: Vec2,
    /// Where it's stepping from and to, and how far along it is from 0 to 1.
    from: Vec2,
    to: Vec2,
    step: f32,
    /// From -1 to 1: which side of the leg the knee is on.
    knee: f32,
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
    /// Six legs to walk on. The two arms on the blade need no memory.
    feet: Vec<Foot>,
    /// Away from the surface, smoothly.
    up: Vec2,
    /// 1 or -1: whether it looks to the right or to the left along the surface.
    facing: f32,
    /// To its nose and to its back, always at a right angle.
    front: Vec2,
    back: Vec2,
    /// How long and how high it looks while it turns around in depth. 1 is
    /// normal.
    turned: Vec2,
    /// 0 is its normal height, and 1 is pressed flat against the ground.
    crouch: f32,
    crouch_speed: f32,
    /// From 0 to 1: how fast it is, whether it flies, and how close the wall is.
    rush: f32,
    aloft: f32,
    brace: f32,
    past: VecDeque<Past>,
    time: f32,
}

impl Body {
    pub fn new(spider: &SpiderView, seed: u32) -> Self {
        let foot = Foot { at: spider.at, from: spider.at, to: spider.at, step: 1.0, knee: 1.0 };
        let facing = if spider.aim.x < 0.0 { -1.0 } else { 1.0 };
        Body {
            feet: vec![foot; LEGS.len() * 2],
            up: Vec2::Y,
            facing,
            front: Vec2::X * facing,
            back: Vec2::Y,
            turned: Vec2::ONE,
            crouch: 0.0,
            crouch_speed: 0.0,
            rush: 0.0,
            aloft: 0.0,
            brace: 0.0,
            past: VecDeque::new(),
            time: chance(seed) * 10.0,
        }
    }

    fn right(&self) -> Vec2 {
        Vec2::new(self.up.y, -self.up.x)
    }

    pub fn landed(&mut self, speed: f32) {
        self.crouch_speed += speed * 1.5;
    }

    pub fn update(&mut self, spider: &SpiderView, walls: &Walls, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        self.time += seconds;
        let ease = |rate: f32| 1.0 - (-rate * seconds).exp();
        let speed = spider.velocity.length();
        let flight = spider.velocity / speed.max(1.0e-3);

        // Is there a wall right ahead?
        let far = (speed * BRACE).max(1.0e-3);
        let gap = walls.distance(spider.at, flight, far);
        let landing = spider.grip.is_none() && gap < far && speed > 2.0;
        let ground = if landing { walls.side_at(spider.at + flight * gap) } else { None };
        let brace = if ground.is_some() { 1.0 - 0.6 * gap / far } else { 0.0 };
        self.brace += (brace - self.brace) * ease(30.0);
        let aloft = if spider.grip.is_some() { 0.0 } else { 1.0 };
        self.aloft += (aloft - self.aloft) * ease(22.0);
        self.rush += ((speed / 26.0).min(1.0) - self.rush) * ease(16.0);

        // A broken one stops turning.
        if !spider.limp {
            self.turn(spider, ground.map(|(_, out)| out), ease(20.0));
        }

        // Pressed down by a landing, and up again without bobbing.
        let rest = 0.55 * self.brace;
        let push = (rest - self.crouch) * 330.0 * seconds;
        // Dividing, instead of taking away, stays calm on a slow computer too.
        self.crouch_speed = (self.crouch_speed + push) / (1.0 + 36.0 * seconds);
        self.crouch = (self.crouch + self.crouch_speed * seconds).clamp(-0.1, 1.0);

        let ground = ground.map(|(at, out)| (at, out, brace));
        self.move_feet(spider, walls, ground, seconds);

        self.past.iter_mut().for_each(|past| past.age += seconds);
        self.past.retain(|past| past.age < BODY_TRAIL);
        let (handle, tip) = (spider.blade.handle, spider.blade.tip);
        self.past.push_front(Past { age: 0.0, at: spider.at, handle, tip });
    }

    /// Which way it points. On a surface it looks where the weapon goes, and in
    /// the air it flies nose first.
    fn turn(&mut self, spider: &SpiderView, landing: Option<Vec2>, share: f32) {
        let up = match (spider.grip, landing, spider.web) {
            (Some((_, out)), ..) | (None, Some(out), _) => out,
            (None, None, Some(anchor)) => (anchor - spider.at).normalize_or(Vec2::Y),
            _ => Vec2::Y,
        };
        self.up = (self.up + (up - self.up) * share).normalize_or(up);
        let right = self.right();
        let standing = spider.grip.is_some() || landing.is_some();
        let before = self.facing;
        // The nose dips, and more so when it runs.
        let front = if standing {
            let look = spider.aim.dot(right);
            if look.abs() > 0.25 {
                self.facing = look.signum();
            }
            let front = right * self.facing;
            let run = (spider.velocity.dot(front) / 7.0).clamp(-1.0, 1.0);
            front - self.up * (0.10 + 0.10 * run)
        } else {
            let sideways = spider.velocity.dot(right);
            if sideways.abs() > 1.5 {
                self.facing = sideways.signum();
            }
            (spider.velocity / 7.0).clamp_length_max(1.0) + right * self.facing * 0.45
        };
        if spider.grip.is_none() && self.facing != before {
            // The legs turn with it in the same snap, as if seen in a mirror.
            for foot in &mut self.feet {
                foot.at -= right * 2.0 * (foot.at - spider.at).dot(right);
                foot.knee = -foot.knee;
            }
            self.feet
                .as_chunks_mut()
                .0
                .iter_mut()
                .for_each(|[one, other]| std::mem::swap(one, other));
        }
        let front = front.normalize_or(right * self.facing);
        // Its back stays on the upper side. Straight up and straight down, it
        // stays where it is.
        let mut back = Vec2::new(-front.y, front.x);
        let above = back.dot(self.up);
        let wrong = if above.abs() > 0.2 { above < 0.0 } else { back.dot(self.back) < 0.0 };
        if wrong {
            back = -back;
        }
        let side = front.perp_dot(back);
        self.turned += (Vec2::ONE - self.turned) * share;
        let ahead = self.front.dot(front);
        if ahead < -0.2 || self.front.perp_dot(self.back) * side < 0.0 {
            // It turns around in a snap: at once the other way, and then it
            // grows back to its full size, as if it turned in depth. Turning
            // there little by little would squash it into a line.
            let thin = if ahead < 0.0 { &mut self.turned.x } else { &mut self.turned.y };
            *thin = THINNEST;
            self.front = front;
        }
        self.front = (self.front + (front - self.front) * share).normalize_or(front);
        self.back = Vec2::new(-self.front.y, self.front.x) * side;
    }

    /// Where a point of the body is: x goes to the nose and y to the back, and 1
    /// is the radius of the body.
    fn place(&self, spider: &SpiderView, x: f32, y: f32) -> Vec2 {
        // Fast ones get long and thin, and squeezed ones low and wide.
        let long = (1.0 + 0.20 * self.rush + 0.10 * self.crouch) * self.turned.x;
        let high = (1.0 - 0.12 * self.rush - 0.24 * self.crouch) * self.turned.y;
        let middle = spider.at - self.up * 0.30 * self.crouch * spider.radius;
        let along = self.front * long.max(THINNEST) * x;
        middle + (along + self.back * high.max(THINNEST) * y) * spider.radius
    }

    fn move_feet(
        &mut self,
        spider: &SpiderView,
        walls: &Walls,
        landing: Option<(Vec2, Vec2, f32)>,
        seconds: f32,
    ) {
        let size = spider.radius / NORMAL;
        let right = self.right();
        let stepping = |feet: &[Foot], group: usize| {
            feet.iter().enumerate().any(|(i, foot)| foot.step < 1.0 && group_of(i) == group)
        };
        for i in 0..self.feet.len() {
            let (pair, way) = (&LEGS[i / 2], way(i));
            let in_front = way == self.facing;
            let apart = if in_front { pair.ahead } else { pair.behind };
            let wanted = spider.grip.and_then(|(_, out)| {
                // Reach ahead of where the body is going.
                let lead = (spider.velocity * 0.055).clamp_length_max(0.42 * size);
                let below = spider.at + (right * way * apart - out * 0.47) * size + lead;
                let most = (pair.upper + pair.lower) * 0.98 * size;
                let at = walls.nearest(below)?;
                // Past the end of a platform, the feet line up along its edge
                // instead of all standing on the same corner.
                let past = at.distance(below) > 0.3 * size;
                let inward = right * way * -0.17 * (i / 2) as f32 * size;
                let at = if past { walls.nearest(at + inward)? } else { at };
                Some(at).filter(|at| at.distance(spider.at) < most)
            });
            let Some(wanted) = wanted else {
                let goal = self.foot_in_the_air(spider, walls, landing, i);
                let foot = &mut self.feet[i];
                foot.at += spider.velocity * seconds;
                foot.at += (goal - foot.at) * (1.0 - (-24.0 * seconds).exp());
                (foot.to, foot.step) = (foot.at, 1.0);
                continue;
            };
            // Three legs step while the other three stand, unless one is left
            // far behind.
            let late = self.feet[i].to.distance(wanted) / (0.40 * size);
            let free = !stepping(&self.feet, 1 - group_of(i));
            let foot = &mut self.feet[i];
            if foot.step >= 1.0 && (late > 1.0 && free || late > 2.0) {
                (foot.from, foot.to, foot.step) = (foot.at, wanted, 0.0);
            }
            if foot.step < 1.0 {
                foot.step = (foot.step + seconds / STEP_SECONDS).min(1.0);
                // Up at once, and then it stabs down.
                let lift = (foot.step.sqrt() * PI).sin() * 0.26 * size;
                foot.at = foot.from.lerp(foot.to, foot.step) + self.up * lift;
            }
        }
        for i in 0..self.feet.len() {
            let hip = self.hip(spider, i);
            let line = self.feet[i].at - hip;
            let (high, wide) = (self.up, right * way(i) * 0.35);
            // In the air the knees point out and forward.
            let above = if self.trail_angle(i) < 0.0 { 1.0 } else { -1.0 };
            let flying = self.front * 0.4 + self.back * above;
            let share = self.aloft * (1.0 - self.brace);
            let outward = (high + wide).lerp(flying, share);
            let side = Vec2::new(-line.y, line.x).dot(outward);
            let foot = &mut self.feet[i];
            foot.knee += (side.signum() - foot.knee) * (1.0 - (-26.0 * seconds).exp());
        }
    }

    /// How much the legs are bent like hooks. In a fast flight they're straight.
    fn bow(&self) -> f32 {
        1.0 - 0.7 * self.aloft * (1.0 - self.brace) * (self.rush * 2.0).min(1.0)
    }

    /// The angle between a leg and the way back along the flight. Positive is
    /// on the side of the belly.
    fn trail_angle(&self, i: usize) -> f32 {
        LEGS[i / 2].trail[if way(i) == self.facing { 0 } else { 1 }]
    }

    /// Where a foot goes while there's nothing to stand on: pulled in when it's
    /// slow, swept back when it's fast, and spread out right before it lands.
    fn foot_in_the_air(
        &self,
        spider: &SpiderView,
        walls: &Walls,
        landing: Option<(Vec2, Vec2, f32)>,
        i: usize,
    ) -> Vec2 {
        let size = spider.radius / NORMAL;
        let (pair, way) = (&LEGS[i / 2], way(i));
        let in_front = way == self.facing;
        let along = spider.web.map(|anchor| (anchor - spider.at).normalize_or(Vec2::Y));
        if let (Some(along), None, 1) = (along, landing, i / 2) {
            // These two hold the web.
            return spider.at + along * (if in_front { 1.40 } else { 0.80 }) * size;
        }
        let speed = spider.velocity.length();
        let fast = ((speed - 4.0) / 10.0).clamp(0.0, 1.0);
        let flight = spider.velocity / speed.max(1.0e-3);
        let tail = (-flight * fast - self.up * (1.0 - fast)).normalize_or(-self.up);
        let mut belly = Vec2::new(-tail.y, tail.x);
        if belly.dot(self.front * 0.5 - self.back) < 0.0 {
            belly = -belly;
        }
        let tucked = if in_front { 0.95 } else { -0.95 } * (1.0 - 0.32 * (i / 2) as f32);
        let angle = tucked + (self.trail_angle(i) - tucked) * fast;
        let whole = pair.upper + pair.lower;
        let long = whole * (0.46 + (if in_front { 0.30 } else { 0.42 }) * fast);
        let goal = spider.at + (tail * angle.cos() + belly * angle.sin()) * long * size;
        let Some((at, out, brace)) = landing else { return goal };
        let apart = if in_front { pair.ahead } else { pair.behind };
        let spread = at + Vec2::new(out.y, -out.x) * way * apart * size;
        let spread = walls.nearest(spread).unwrap_or(spread);
        // Not further than it can reach.
        let spread = spider.at + (spread - spider.at).clamp_length_max(whole * 0.94 * size);
        goal.lerp(spread, brace)
    }

    fn hip(&self, spider: &SpiderView, i: usize) -> Vec2 {
        let ahead = way(i) * self.facing;
        self.place(spider, HIPS.x + (0.34 - 0.10 * (i / 2) as f32) * ahead, HIPS.y)
    }

    /// Hip, knee and foot of a leg.
    fn leg(&self, spider: &SpiderView, i: usize) -> [Vec2; 3] {
        let size = spider.radius / NORMAL;
        let pair = &LEGS[i / 2];
        let hip = self.hip(spider, i);
        let (upper, lower) = (pair.upper * size, pair.lower * size);
        let reach = self.feet[i].at - hip;
        let least = (lower - upper).abs() + 0.05 * size;
        let far = reach.length().clamp(least, (upper + lower) * 0.99);
        let along = reach.normalize_or(-self.up);
        // Where two circles meet: the knee can only be in two places. While it
        // changes sides, the leg looks shorter for a moment.
        let middle = (upper * upper - lower * lower + far * far) / (2.0 * far);
        let bend = (upper * upper - middle * middle).max(0.0).sqrt() * self.feet[i].knee;
        let across = Vec2::new(-along.y, along.x);
        [hip, hip + along * middle + across * bend, hip + along * far]
    }

    /// Shoulder, elbow and hand of the two arms that hold the blade.
    fn arms(&self, spider: &SpiderView) -> [[Vec2; 3]; 2] {
        let size = spider.radius / NORMAL;
        let blade = &spider.blade;
        let along = (blade.tip - blade.handle).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        // The elbows point up and down, whichever way the blade goes.
        let high = if across.dot(self.back) < 0.0 { -1.0 } else { 1.0 };
        [(1.0, -0.06), (-1.0, -0.24)].map(|(side, on_hilt)| {
            let shoulder = self.place(spider, ARMS.x, ARMS.y + 0.22 * side);
            let hand = blade.handle + along * on_hilt * size;
            let elbow = shoulder.lerp(hand, 0.42) + across * high * side * ELBOW * size;
            [shoulder, elbow, hand]
        })
    }

    /// Where it was a moment ago, compared to now.
    fn ago(&self, seconds: f32) -> Vec2 {
        let Some(now) = self.past.front() else { return Vec2::ZERO };
        let mut newer = now;
        for past in &self.past {
            if past.age >= seconds {
                let share = (seconds - newer.age) / (past.age - newer.age).max(1.0e-4);
                return newer.at.lerp(past.at, share.clamp(0.0, 1.0)) - now.at;
            }
            newer = past;
        }
        newer.at - now.at
    }

    /// What a fast blade leaves behind: a thin crescent with a sharp outer edge.
    fn paint_swing(&self, painter: &mut Painter, colors: Colors) {
        let body = rich(colors.body);
        let shown = self.past.iter().take_while(|past| past.age <= BLADE_TRAIL).count();
        // How fast the tip was between each picture and the one before it.
        let speeds: Vec<f32> = (0..=shown)
            .filter_map(|i| Some((self.past.get(i)?, self.past.get(i + 1)?)))
            .map(|(now, before)| now.tip.distance(before.tip) / (before.age - now.age).max(1.0e-3))
            .collect();
        // The mean of both sides, so that the light doesn't change in steps.
        let speed = |i: usize| {
            let after = speeds.get(i).or(speeds.last()).copied().unwrap_or(0.0);
            (after + i.checked_sub(1).and_then(|i| speeds.get(i)).copied().unwrap_or(after)) / 2.0
        };
        let (mut light, mut edge) = (Vec::new(), Vec::new());
        for (i, (now, before)) in
            self.past.iter().zip(self.past.iter().skip(1)).take(shown).enumerate()
        {
            // Between two pictures the blade can turn a lot, so follow the curve.
            let (from, to) = (now.tip - now.handle, before.tip - before.handle);
            let turn = from.perp_dot(to).atan2(from.dot(to));
            let steps = (turn.abs() / 0.12).ceil().max(1.0);
            for step in 0..=steps as u32 {
                let part = step as f32 / steps;
                let age = now.age + (before.age - now.age) * part;
                let left = (1.0 - age / BLADE_TRAIL).max(0.0);
                let fast = speed(i) + (speed(i + 1) - speed(i)) * part;
                let fast = ((fast - 12.0) / 26.0).clamp(0.0, 1.0);
                let handle = now.handle.lerp(before.handle, part);
                let along = towards(turn * part).rotate(from);
                // It gets thinner with age, until only the tip is left.
                let (near, thin) = (1.0 - 0.46 * left, 1.0 - 0.025 * left);
                let ink = body.light().bright(0.9 * fast * left);
                let outer = ink.mix(WHITE.light().bright(fast), 0.3 * left);
                light.push([(handle + along * near, ink.faded(0.05)), (handle + along, outer)]);
                let ink = body.mix(WHITE, 0.55).light().bright(2.4 * fast * left);
                edge.push([(handle + along * thin, ink), (handle + along, ink)]);
            }
        }
        painter.band(light);
        painter.band(edge);
    }

    /// The light around it, and what it leaves behind when it's fast. All of this
    /// lies below every spider.
    pub fn paint_glow(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        let body = rich(colors.body);
        // One thread of light along the flight, from the point of its tail.
        let fast = ((spider.velocity.length() - 9.0) / 14.0).clamp(0.0, 1.0);
        let start = self.place(spider, -1.9, 0.5);
        let points: Vec<_> = (0..=8)
            .map(|i| {
                let left = 1.0 - i as f32 / 8.0;
                let at = start + self.ago(BODY_TRAIL * 0.9 * (1.0 - left));
                (at, 0.09 * left, body.light().bright(1.2 * fast * left * left))
            })
            .collect();
        painter.ribbon(&points, false);
        self.paint_swing(painter, colors);
        let blade = &spider.blade;
        let (soft, strong) = (body.bright(0.10), body.bright(0.16));
        painter.tube(blade.handle, blade.tip, blade.width * 6.0, soft, strong);
        painter.glow(spider.at, spider.radius * 3.0, body.bright(0.26));
    }

    /// A needle of light, white-hot in the middle.
    fn paint_blade(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        let blade = &spider.blade;
        let size = spider.radius / NORMAL;
        let along = (blade.tip - blade.handle).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let long = blade.handle.distance(blade.tip);
        let spot = |x: f32, y: f32| blade.handle + along * x + across * y * blade.width;
        let body = rich(colors.body);
        painter.tube(
            spot(0.1, 0.0),
            spot(long - 0.2, 0.0),
            blade.width * 2.6,
            body.bright(0.55),
            body.bright(0.75),
        );
        // Widest right above the hand, and then one long point.
        let needle = |wide: f32, end: f32| {
            [
                spot(0.0, -0.5 * wide),
                spot(0.0, 0.5 * wide),
                spot(0.30, wide),
                spot(long * 0.72, 0.80 * wide),
                spot(end, 0.0),
                spot(long * 0.72, -0.80 * wide),
                spot(0.30, -wide),
            ]
        };
        painter.shape(&needle(0.44, long), body.bright(2.6));
        painter.shape(&needle(0.24, long - 0.14), body.mix(WHITE, 0.90).bright(5.0));
        let dark = Ink(0.012, 0.010, 0.022, 1.0);
        painter.taper(spot(-0.36 * size, 0.0), spot(0.0, 0.0), 0.03 * size, 0.07 * size, dark);
        // Two thin thorns as a guard.
        for side in [-1.0, 1.0f32] {
            let thorn = [spot(0.02, 0.0), spot(0.20, 1.25 * side), spot(-0.06, 0.45 * side)];
            painter.shape(&thorn, body.bright(2.2));
        }
    }

    pub fn paint(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        // The legs on the far side are darker and behind everything.
        for (i, power) in [(2, 0.14), (3, 0.14), (4, 0.36), (5, 0.36), (0, 1.0), (1, 1.0)] {
            paint_limb(painter, self.leg(spider, i), self.bow(), colors, power);
        }
        self.paint_blade(painter, spider, colors);
        for (arm, power) in self.arms(spider).into_iter().zip([1.0, 0.6]) {
            paint_arm(painter, arm, colors, power);
        }
        self.paint_shell(painter, spider, colors, 1.0);
    }

    /// The outline of the abdomen, as steps around it: a drop that ends in a
    /// point. `grow` is 1 for its full size.
    fn drop(&self, spider: &SpiderView, grow: f32) -> [Vec2; 14] {
        const MIDDLE: Vec2 = Vec2::new(-0.3, 0.1);
        DROP.map(|spot| self.on_back(spider, MIDDLE + (spot - MIDDLE) * grow))
    }

    /// Where a point of the abdomen is. It hangs high at the back.
    fn on_back(&self, spider: &SpiderView, spot: Vec2) -> Vec2 {
        let spot = towards(-0.24).rotate(spot) * 1.08;
        self.place(spider, spot.x - 0.46, spot.y + 0.16)
    }

    fn paint_shell(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors, power: f32) {
        let at = |x: f32, y: f32| self.place(spider, x, y);
        let (body, tips) = (rich(colors.body), rich(colors.tips));
        let ink = |times: f32| {
            Ink(body.0 * times * power, body.1 * times * power, body.2 * times * power, 1.0)
        };
        // The abdomen: solid color, lighter on the back, with one dark facet
        // along the belly.
        painter.shape(&self.drop(spider, 1.15), BLACK.faded(0.85));
        let shell = self.drop(spider, 1.0);
        painter.blend(
            shell.iter().enumerate().map(|(i, at)| (*at, ink(if i < 6 { 2.2 } else { 1.7 }))),
        );
        let belly = [self.on_back(spider, Vec2::new(-0.10, -0.34))];
        let belly: Vec<Vec2> =
            belly.into_iter().chain(shell[7..].iter().copied()).chain([shell[0]]).collect();
        painter.shape(&belly, ink(0.48));
        self.paint_mark(painter, spider, colors, power);
        // The head is low and sharp. It lies on top, so that its dark outline
        // keeps it apart from the abdomen.
        const HEAD: [(f32, f32); 7] = [
            (1.96, -0.66),
            (1.44, 0.02),
            (0.96, 0.24),
            (0.46, 0.08),
            (0.46, -0.44),
            (0.90, -0.64),
            (1.36, -0.72),
        ];
        let head =
            |grow: f32| HEAD.map(|(x, y)| at(1.05 + (x - 1.05) * grow, -0.22 + (y + 0.22) * grow));
        painter.shape(&head(1.28), BLACK.faded(0.9));
        painter.shape(&head(1.0), ink(2.2));
        // One long slanted eye. A row of small ones turns to dust from afar.
        let (from, to) = (at(1.80, -0.58), at(1.02, -0.04));
        painter.taper(from, to, 0.10 * spider.radius, 0.50 * spider.radius, BLACK);
        let light = tips.mix(WHITE, 0.35).bright(5.0 * power);
        painter.taper(from, to, 0.02 * spider.radius, 0.25 * spider.radius, light);
    }

    /// The sharp sign on its back, a different one for each player. Its edge is
    /// black, because a light on a solid color is hard to see.
    fn paint_mark(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors, power: f32) {
        // It goes out while no web is ready, so everybody can see who has to wait.
        let lit = if spider.web_wait > 0.0 { 0.06 } else { 1.0 };
        let light = rich(colors.tips).mix(WHITE, 0.45).bright(5.0 * power * lit);
        // Each part goes from its wide end to its point.
        let parts: &[[(f32, f32); 2]] = match colors.marks % 4 {
            // A long slit, like the eye of a cat.
            0 => &[[(-0.20, 0.14), (0.72, 0.14)], [(-0.20, 0.14), (-1.40, 0.18)]],
            // A star with four points.
            1 => &[
                [(-0.22, 0.14), (0.60, 0.14)],
                [(-0.22, 0.14), (-1.20, 0.18)],
                [(-0.22, 0.14), (-0.22, 0.86)],
                [(-0.22, 0.14), (-0.22, -0.56)],
            ],
            // A bolt of lightning.
            2 => &[[(-0.06, 0.40), (0.70, -0.26)], [(-0.34, -0.10), (-1.24, 0.46)]],
            // Two arrowheads, one behind the other.
            _ => &[
                [(0.56, 0.12), (-0.04, 0.74)],
                [(0.56, 0.12), (-0.04, -0.46)],
                [(-0.26, 0.14), (-0.86, 0.66)],
                [(-0.26, 0.14), (-0.86, -0.28)],
            ],
        };
        let place = |(x, y): (f32, f32)| self.on_back(spider, Vec2::new(x, y));
        for (grow, ink) in [(1.0, BLACK), (0.0, light)] {
            for [from, to] in parts {
                let (from, to) = (place(*from), place(*to));
                let more = (to - from).normalize_or_zero() * 0.18 * grow * spider.radius;
                let [start, end] = [0.36 + 0.36 * grow, 0.24 * grow].map(|w| w * spider.radius);
                painter.taper(from - more * 0.5, to + more, start, end, ink);
            }
        }
    }

    /// What's left when it's down: a dead shell without its legs and its light.
    pub fn paint_down(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        let blade = &spider.blade;
        let along = (blade.tip - blade.handle).normalize_or_zero();
        painter.taper(
            blade.handle - along * 0.36,
            blade.handle,
            0.03,
            0.07,
            Ink(0.05, 0.05, 0.08, 1.0),
        );
        self.paint_shell(painter, spider, colors, 0.07);
    }

    /// How fast the end of the blade moves.
    pub fn tip_speed(&self) -> Vec2 {
        match (self.past.front(), self.past.get(1)) {
            (Some(now), Some(before)) if before.age > 1.0e-3 => (now.tip - before.tip) / before.age,
            _ => Vec2::ZERO,
        }
    }

    /// Where the legs and arms are, for when they fly off.
    pub fn legs(&self, spider: &SpiderView) -> Vec<[Vec2; 3]> {
        (0..self.feet.len()).map(|i| self.leg(spider, i)).chain(self.arms(spider)).collect()
    }
}

/// Every second leg is on the left side of the spider.
fn way(i: usize) -> f32 {
    if i.is_multiple_of(2) { -1.0 } else { 1.0 }
}

/// Which of the two groups of three a leg steps with.
fn group_of(i: usize) -> usize {
    (i / 2 + i) % 2
}

/// The same color, but deeper. Bright colors turn pale on the screen, and this
/// makes up for it.
fn rich(ink: Ink) -> Ink {
    let most = ink.0.max(ink.1).max(ink.2).max(1.0e-4);
    let deep = |part: f32| most * (part / most).powf(1.3);
    Ink(deep(ink.0), deep(ink.1), deep(ink.2), ink.3)
}

/// Points along a leg, from the hip to the tip: the place, and the share of the
/// way. The lower half bows out by `bow`, as a share of its length.
fn curve([hip, knee, foot]: [Vec2; 3], bow: f32) -> [(Vec2, f32); 9] {
    let along = foot - knee;
    let mut across = Vec2::new(-along.y, along.x);
    if across.dot(knee - hip) < 0.0 {
        across = -across;
    }
    std::array::from_fn(|i| {
        let share = i as f32 / 8.0;
        let down = ((i as f32 - 2.0) / 6.0).max(0.0);
        let at = if i < 2 {
            hip.lerp(knee, i as f32 / 2.0)
        } else {
            knee.lerp(foot, down) + across * bow * 4.0 * down * (1.0 - down)
        };
        (at, share)
    })
}

/// A leg like a needle: hip, knee and foot. `bow` is how much it's bent, from 0
/// to 1, and `power` is how bright it is.
pub fn paint_limb(painter: &mut Painter, leg: [Vec2; 3], bow: f32, colors: Colors, power: f32) {
    const WIDTHS: [f32; 9] = [0.120, 0.112, 0.092, 0.090, 0.078, 0.062, 0.044, 0.024, 0.0];
    let (body, tips) = (rich(colors.body), rich(colors.tips));
    let points = curve(leg, 0.05 * bow);
    let row = |grow: f32, ink: &dyn Fn(f32) -> Ink| {
        let row = points.iter().zip(WIDTHS);
        row.map(|((at, share), wide)| (*at, wide + grow, ink(*share))).collect::<Vec<_>>()
    };
    painter.ribbon(&row(0.05, &|_| BLACK.faded(0.8)), false);
    let light = |share: f32| {
        let hot = ((share - 0.55) / 0.35).clamp(0.0, 1.0);
        body.bright(1.5 + 4.2 * share.min(0.3)).mix(tips.bright(4.0), hot).bright(power)
    };
    painter.ribbon(&row(0.0, &light), false);
}

fn paint_arm(painter: &mut Painter, arm: [Vec2; 3], colors: Colors, power: f32) {
    let [shoulder, elbow, hand] = arm;
    let body = rich(colors.body);
    let row = |sizes: [f32; 3], inks: [Ink; 3]| {
        [(shoulder, sizes[0], inks[0]), (elbow, sizes[1], inks[1]), (hand, sizes[2], inks[2])]
    };
    painter.ribbon(&row([0.12, 0.10, 0.08], [BLACK.faded(0.8); 3]), false);
    let inks =
        [body.bright(1.6 * power), body.bright(2.4 * power), colors.tips.bright(3.2 * power)];
    painter.ribbon(&row([0.070, 0.055, 0.030], inks), false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{BladeView, SolidView};

    #[test]
    fn legs_stay_whole_whatever_the_feet_do() {
        let blade = BladeView { handle: Vec2::X, tip: Vec2::X * 2.0, width: 0.16, charge: 0.0 };
        let mut spider = SpiderView {
            at: Vec2::new(0.0, 0.47),
            velocity: Vec2::new(6.9, 0.0),
            radius: NORMAL,
            aim: Vec2::X,
            grip: Some((Vec2::ZERO, Vec2::Y)),
            reach: 0.85,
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
            let legs = body.legs(&spider);
            assert_eq!(legs.len(), 8);
            for (i, [hip, knee, foot]) in legs.into_iter().take(6).enumerate() {
                // Shorter only while a knee changes sides, and never longer.
                let pair = &LEGS[i / 2];
                assert!(hip.distance(knee) < pair.upper + 0.01, "{frame}");
                assert!(knee.distance(foot) < pair.lower + 0.01, "{frame}");
                assert!(hip.distance(knee) + knee.distance(foot) > 0.4, "{frame}");
                assert!(hip.is_finite() && foot.is_finite());
            }
            let feet_on_the_floor = body.feet.iter().filter(|foot| foot.at.y < 0.01).count();
            // At a run, three legs always stand.
            assert!(!(30..120).contains(&frame) || feet_on_the_floor >= 3, "{frame}");
        }
    }

    #[test]
    fn a_body_never_gets_thin_while_it_turns() {
        let blade = BladeView { handle: Vec2::X, tip: Vec2::X * 2.0, width: 0.16, charge: 0.0 };
        let mut spider = SpiderView {
            at: Vec2::ZERO,
            velocity: Vec2::ZERO,
            radius: NORMAL,
            aim: Vec2::X,
            grip: None,
            reach: 0.85,
            web: None,
            web_range: 20.0,
            web_wait: 0.0,
            blade,
            hits_left: 1,
            limp: false,
        };
        let walls = Walls::new(&[], Vec2::new(60.0, 20.0));
        let mut body = Body::new(&spider, 1);
        for frame in 0..600 {
            // It flies in tight loops, back and forth, and now and then it
            // stands and looks the other way.
            let time = frame as f32 / 60.0;
            spider.velocity = towards(time * 9.0 + (time * 5.0).sin() * 3.0) * 12.0;
            spider.aim = towards(time * 4.0);
            spider.grip = (frame / 40 % 3 == 0).then_some((Vec2::ZERO, Vec2::Y));
            body.update(&spider, &walls, 1.0 / 60.0);
            let spot = |x: f32, y: f32| body.place(&spider, x, y) / spider.radius;
            let (long, high) = (spot(1.0, 0.0) - spot(0.0, 0.0), spot(0.0, 1.0) - spot(0.0, 0.0));
            assert!(long.length() > 0.69 && high.length() > 0.69, "{frame}");
            // Leaning over makes it thin as well.
            assert!(long.dot(high).abs() < 0.01, "{frame}");
        }
    }
}
