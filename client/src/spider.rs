//! How a spider looks: Shrike. A sharp mask with two angry slits.
//! All of it is flat light in one color, on legs like needles that are far too
//! long for it, and the ends of the legs have the color of the blade. It's only
//! for show: the sim knows a circle and a blade, and nothing else.

use crate::blade::{Blade, paint_grip};
use crate::paint::{Ink, Painter};
use crate::walls::Walls;
use sim::{SpiderView, Vec2};
use std::f32::consts::PI;

/// The eyes are holes in the light.
const HOLE: Ink = Ink(0.004, 0.003, 0.010, 1.0);

// ---- What makes this one different from the others ----

/// The body, as shapes without dents. x goes the way it looks and y goes to its
/// back, and 1 is the radius of the part that can be hit.
const SHELL: &[&[Vec2]] = &[&[
    Vec2::new(0.04, 1.20),
    Vec2::new(1.26, 0.58),
    Vec2::new(0.80, -0.52),
    Vec2::new(0.20, -1.42),
    Vec2::new(-0.62, -0.46),
    Vec2::new(-1.18, 0.58),
]];
/// Two slits that slant down to the middle.
const EYES: &[&[Vec2]] = &[
    &[Vec2::new(0.30, -0.30), Vec2::new(0.36, 0.04), Vec2::new(1.04, 0.56), Vec2::new(0.86, -0.02)],
    &[
        Vec2::new(0.08, -0.30),
        Vec2::new(0.02, 0.04),
        Vec2::new(-0.70, 0.56),
        Vec2::new(-0.50, -0.02),
    ],
];
/// Where the legs and the arm start.
const HIPS: Vec2 = Vec2::new(0.06, 0.0);
const SHOULDER: Vec2 = Vec2::new(0.30, 0.45);
/// How much it turns its nose into its flight. A mask only leans.
const NOSE_FIRST: f32 = 0.30;

// ---- What they have in common ----

/// From the outside in. The last one only exists on the side away from the
/// weapon, because in front the arm takes its place: eight legs in all.
const LEGS: [Pair; 4] = [
    Pair { ahead: 1.92, behind: 1.84, upper: 1.12, lower: 1.62, trail: [0.80, -0.46] },
    Pair { ahead: 1.30, behind: 1.12, upper: 0.98, lower: 1.30, trail: [0.52, -0.20] },
    Pair { ahead: 0.76, behind: 0.88, upper: 0.70, lower: 1.04, trail: [0.26, 0.06] },
    Pair { ahead: 0.50, behind: 0.50, upper: 0.64, lower: 0.92, trail: [0.30, 0.30] },
];
const FEET: usize = 7;
/// The three straight pieces of a leg, thick where they start and thin where
/// they end, in meters. The last one is a needle.
const THIGH: [f32; 2] = [0.120, 0.074];
const SHIN: [f32; 2] = [0.080, 0.052];
const NEEDLE: f32 = 0.088;
/// The knobs at the knee and above the needle.
const KNOBS: [f32; 2] = [0.066, 0.052];
/// The arm: its two long pieces, in meters.
const ARM: [f32; 2] = [0.86, 0.74];

/// The colors of one player: the body, and the blade with the ends of the legs.
/// The two are far apart, so that color says who it is even from afar.
#[derive(Copy, Clone)]
pub struct Colors {
    pub body: Ink,
    pub blade: Ink,
}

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

/// What the drawing remembers about one spider.
pub struct Body {
    /// Legs to walk on. The arm needs no memory but the side of its elbow.
    feet: Vec<Foot>,
    elbow: f32,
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
    blade: Blade,
}

impl Body {
    pub fn new(spider: &SpiderView, seed: u32) -> Self {
        let foot = Foot { at: spider.at, from: spider.at, to: spider.at, step: 1.0, knee: 1.0 };
        let facing = if spider.aim.x < 0.0 { -1.0 } else { 1.0 };
        Body {
            feet: vec![foot; FEET],
            elbow: facing,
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
            blade: Blade::new(seed),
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

        self.blade.update(&spider.blade, seconds);
        // The elbow stays above the blade, and where it is when both sides are
        // about as high.
        let along = (spider.blade.tip - spider.blade.handle).normalize_or_zero();
        let above = Vec2::new(-along.y, along.x).dot(self.up);
        let side = if above.abs() > 0.3 { above.signum() } else { self.elbow.signum() };
        self.elbow += (side - self.elbow) * ease(22.0);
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
            let flight = (spider.velocity / 7.0).clamp_length_max(1.0);
            flight * NOSE_FIRST + right * self.facing * 0.45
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
            let (pair, way) = (&LEGS[i / 2], self.way(i));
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
            let (high, wide) = (self.up, right * self.way(i) * 0.35);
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

    /// Every second leg is on the left side of the spider. The last one is always
    /// on the side away from the weapon.
    fn way(&self, i: usize) -> f32 {
        match i {
            _ if i == FEET - 1 => -self.facing,
            _ if i.is_multiple_of(2) => -1.0,
            _ => 1.0,
        }
    }

    /// The angle between a leg and the way back along the flight. Positive is
    /// on the side of the belly.
    fn trail_angle(&self, i: usize) -> f32 {
        LEGS[i / 2].trail[if self.way(i) == self.facing { 0 } else { 1 }]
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
        let (pair, way) = (&LEGS[i / 2], self.way(i));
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
        let ahead = self.way(i) * self.facing;
        self.place(spider, HIPS.x + (0.34 - 0.10 * (i / 2) as f32) * ahead, HIPS.y)
    }

    /// The body: flat shapes in one color, with the eyes cut out.
    fn paint_shell(&self, painter: &mut Painter, spider: &SpiderView, ink: Ink) {
        let pieces = SHELL.iter().map(|piece| (piece, ink));
        for (piece, ink) in pieces.chain(EYES.iter().map(|eye| (eye, HOLE))) {
            painter.blend(piece.iter().map(|spot| (self.place(spider, spot.x, spot.y), ink)));
        }
    }

    /// Hip, knee and foot of a leg.
    fn leg(&self, spider: &SpiderView, i: usize) -> [Vec2; 3] {
        let size = spider.radius / NORMAL;
        let pair = &LEGS[i / 2];
        let hip = self.hip(spider, i);
        let (upper, lower) = (pair.upper * size, pair.lower * size);
        let (knee, foot) = bend(hip, self.feet[i].at, upper, lower, self.feet[i].knee);
        [hip, knee, foot]
    }

    /// Shoulder, elbow, wrist and hand of the arm that holds the blade.
    fn arm(&self, spider: &SpiderView) -> [Vec2; 4] {
        let size = spider.radius / NORMAL;
        let blade = &spider.blade;
        let along = (blade.tip - blade.handle).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let shoulder = self.place(spider, SHOULDER.x, SHOULDER.y);
        let hand = blade.handle - along * 0.20 * size;
        // The wrist comes down on the grip from the side of the elbow.
        let wrist = hand + (across * 0.25 * self.elbow + along * 0.06) * size;
        let [upper, lower] = ARM.map(|long| long * size);
        let out = across * self.elbow.signum() - along * 0.3;
        let side = (wrist - shoulder).perp_dot(out).signum() * self.elbow.abs();
        let (elbow, wrist) = bend(shoulder, wrist, upper, lower, side);
        [shoulder, elbow, wrist, hand]
    }

    /// The light around it. All of this lies below every spider.
    pub fn paint_glow(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        let Colors { body, blade } = colors;
        self.blade.paint_glow(painter, &spider.blade, blade);
        painter.glow(spider.at, spider.radius * 4.2, body.bright(0.09));
        for i in 0..FEET {
            let [_, _, ankle, foot] = joints(self.leg(spider, i), 1.0);
            let ink = blade.bright(0.26);
            painter.ribbon(&[(ankle, 0.34, ink), (foot, 0.30, ink)], true);
        }
    }

    pub fn paint(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        for i in (0..FEET).rev() {
            paint_limb(painter, self.leg(spider, i), 1.0, colors, 1.0);
        }
        self.blade.paint(painter, &spider.blade, colors.blade);
        let [shoulder, elbow, wrist, hand] = self.arm(spider);
        paint_pieces(painter, [shoulder, elbow, wrist, hand], colors, 1.0);
        self.paint_shell(painter, spider, colors.body.pure());
    }

    /// What's left when it's down: a dead shell without its legs and its light.
    pub fn paint_down(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        paint_grip(painter, &spider.blade, colors.blade, 0.25);
        self.paint_shell(painter, spider, colors.body.bright(0.10));
    }

    /// How fast the end of the blade moves.
    pub fn tip_speed(&self) -> Vec2 {
        self.blade.tip_speed()
    }

    /// Where the legs and the arm are, for when they fly off.
    pub fn legs(&self, spider: &SpiderView) -> Vec<[Vec2; 3]> {
        let [shoulder, elbow, _, hand] = self.arm(spider);
        let legs = (0..FEET).map(|i| self.leg(spider, i));
        legs.chain([[shoulder, elbow, hand]]).collect()
    }
}

/// The middle joint and the end of a limb with two straight pieces that reaches
/// for `goal`. `side` says to which side it bends. While that changes, it looks
/// shorter for a moment.
fn bend(from: Vec2, goal: Vec2, upper: f32, lower: f32, side: f32) -> (Vec2, Vec2) {
    let reach = goal - from;
    let far = reach.length().clamp((lower - upper).abs() + 0.05, (upper + lower) * 0.99);
    let along = reach.normalize_or(-Vec2::Y);
    // Where two circles meet: the joint can only be in two places.
    let middle = (upper * upper - lower * lower + far * far) / (2.0 * far);
    let out = (upper * upper - middle * middle).max(0.0).sqrt() * side;
    let across = Vec2::new(-along.y, along.x);
    (from + along * middle + across * out, from + along * far)
}

/// Which of the two groups a leg steps with.
fn group_of(i: usize) -> usize {
    (i / 2 + i) % 2
}

/// All joints of a leg: hip, knee, ankle and foot. The ankle sticks out by
/// `bow`, so that the needle comes down steeply.
fn joints([hip, knee, foot]: [Vec2; 3], bow: f32) -> [Vec2; 4] {
    let shin = foot - knee;
    let mut across = Vec2::new(-shin.y, shin.x);
    if across.dot(knee - hip) < 0.0 {
        across = -across;
    }
    // A stretched leg has no room for a bend.
    let bent = 1.0 - (knee - hip).normalize_or_zero().dot(shin.normalize_or_zero());
    let ankle = knee.lerp(foot, 0.52) + across * 0.17 * bow * bent.clamp(0.0, 1.0);
    [hip, knee, ankle, foot]
}

/// A leg: hip, knee and foot. `bow` is how much its ankle is bent, from 0 to 1,
/// and `power` is how bright it is.
pub fn paint_limb(painter: &mut Painter, leg: [Vec2; 3], bow: f32, colors: Colors, power: f32) {
    paint_pieces(painter, joints(leg, bow), colors, power);
}

/// Three straight sticks with knobs between them, and the last one is a needle
/// in the color of the blade.
fn paint_pieces(painter: &mut Painter, joints: [Vec2; 4], colors: Colors, power: f32) {
    let [hip, knee, ankle, foot] = joints;
    let body = colors.body.pure().bright(power);
    let tip = colors.blade.pure().bright(power);
    painter.taper(hip, knee, THIGH[0], THIGH[1], body);
    painter.taper(knee, ankle, SHIN[0], SHIN[1], body);
    painter.circle(knee, KNOBS[0], body);
    painter.circle(ankle, KNOBS[1], tip);
    painter.taper(ankle, foot, NEEDLE, 0.0, tip);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::towards;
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
