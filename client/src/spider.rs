//! How a spider looks: a small round skull with two dark eyes, on thin legs
//! that are all a little different. It's lit from inside, in one color, and the
//! ends of the legs burn in the color of the blade (`glow.rs`). It's only for
//! show: the sim knows a circle and a blade, and nothing else.

use crate::blade::{Blade, paint_grip};
use crate::glow::{KNEE_AT, Run, Skin};
use crate::heads::{HEADS, from_light, rounded};
use crate::paint::{Ink, Painter, chance, side, towards};
use crate::walls::Walls;
use sim::{SpiderView, Vec2};
use std::f32::consts::PI;

/// The eyes are holes in the light.
const HOLE: Ink = Ink(0.004, 0.003, 0.010, 1.0);

/// Where each pair of legs starts, and the arm. x goes ahead for the legs in
/// front and back for the ones behind. 1 is the radius of the body.
const HIPS: [Vec2; 4] =
    [Vec2::new(0.52, 0.14), Vec2::new(0.46, 0.26), Vec2::new(0.32, -0.20), Vec2::new(0.24, -0.04)];
const SHOULDER: Vec2 = Vec2::new(0.16, 0.44);
/// How big the head is drawn: just as big as the part that can be hit, and the
/// legs only look long next to a small one.
const SMALL: f32 = 0.78;
/// How much it turns its nose into its flight. A face only leans.
const NOSE_FIRST: f32 = 0.30;

/// Where the feet of each pair stand, in front of the body and behind it, in
/// meters for a spider of normal size. The third one in front is folded under
/// the body. There's no fourth one in front, because the arm takes its place:
/// eight legs in all.
const STAND: [[f32; 2]; 4] = [[1.20, 1.26], [0.76, 0.96], [-0.06, 0.62], [0.36, 0.36]];
const FOLDED: usize = 2;
/// The three straight pieces of each leg, in meters: thigh, shin and needle. No
/// two are the same.
const LEGS: [[f32; 3]; 7] = [
    [0.60, 0.68, 0.62],
    [0.68, 0.60, 0.58],
    [0.50, 0.50, 0.58],
    [0.58, 0.48, 0.50],
    [0.46, 0.40, 0.46],
    [0.42, 0.46, 0.46],
    [0.34, 0.32, 0.32],
];
/// How far each one hangs down in the air, as a share of its length.
const HANG: [f32; 7] = [0.70, 0.64, 0.62, 0.74, 0.92, 0.80, 0.66];
/// Where the feet are in fast flight: the angle away from the way back, for the
/// leg in front and the one behind.
const TRAIL: [[f32; 2]; 4] = [[0.95, -0.62], [0.56, -0.28], [0.26, 0.02], [0.36, 0.36]];
/// The arm: longer than the legs, so that its elbow stands high up.
const ARM: [f32; 3] = [0.86, 0.74, 0.46];
/// How much the spiders differ from each other, as a share.
const OWN: f32 = 0.16;

/// How wide a thigh and a shin are, in meters: where they start, at their thinnest
/// place, and where they end. A thigh flows out of the body, and both swell at the knee.
const THIGH: [f32; 3] = [0.220, 0.052, 0.098];
const SHIN: [f32; 3] = [0.098, 0.042, 0.066];
/// Where they're thinnest, as a share of their length.
const THINNEST_AT: f32 = 0.5;
/// How long the bend of a knee is, in meters. Its outer side stays a sharp corner, but
/// sticks out no further than this many times its width.
const ROUND: f32 = 0.045;
const KNEE: f32 = 1.5;
/// A needle is a bit wider than the shin and ends in a point: how wide it is, in meters,
/// at which share of its length.
const NEEDLE: [(f32, f32); 7] = [
    (-0.06, 0.040),
    (0.0, 0.080),
    (0.08, 0.086),
    (0.25, 0.070),
    (0.50, 0.048),
    (0.78, 0.022),
    (1.0, 0.0),
];
/// How far the light around a needle reaches, in meters, and how strong it is.
const HALO: f32 = 0.42;
const SHINE: f32 = 0.55;
/// How far the light of a spider reaches along the ground and into it, in meters.
const POOL: Vec2 = Vec2::new(1.15, 0.50);
/// The arm is a bit stronger than the legs, above all where it starts.
const STRONG: f32 = 1.18;
const SHOULDERS: f32 = 1.5;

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

#[derive(Copy, Clone)]
struct Foot {
    at: Vec2,
    /// Where it's stepping from and to, and how far along it is from 0 to 1.
    from: Vec2,
    to: Vec2,
    step: f32,
    /// Away from the surface that it stands on. In a corner that's not the one below
    /// the body.
    out: Vec2,
    /// From 0 to 1: how little room there is between the body and a wall on its side.
    cramped: f32,
    /// From -1 to 1: which side of the leg the knee is on.
    knee: f32,
}

/// What the drawing remembers about one spider.
#[derive(Clone)]
pub struct Body {
    /// Its place in `HEADS`.
    pub head: usize,
    /// Makes this one's legs a little different from everyone else's.
    seed: u32,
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
    /// Light that runs out of the head, up from the feet, and into the web.
    leapt: Run,
    landed: Run,
    webbed: Run,
}

impl Body {
    pub fn new(spider: &SpiderView, seed: u32) -> Self {
        let at = spider.at;
        let foot = Foot { at, from: at, to: at, step: 1.0, out: Vec2::Y, cramped: 0.0, knee: 1.0 };
        let facing = if spider.aim.x < 0.0 { -1.0 } else { 1.0 };
        Body {
            head: 0,
            seed,
            feet: vec![foot; LEGS.len()],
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
            leapt: Run::default(),
            landed: Run::default(),
            webbed: Run::default(),
        }
    }

    fn right(&self) -> Vec2 {
        Vec2::new(self.up.y, -self.up.x)
    }

    pub fn landed(&mut self, speed: f32) {
        self.crouch_speed += speed * 1.5;
        self.landed = Run::back((speed / 26.0).clamp(0.35, 1.0), 0.20);
    }

    pub fn leapt(&mut self, power: f32) {
        self.leapt = Run::out(0.5 + 0.5 * power, 0.16);
    }

    pub fn webbed(&mut self) {
        self.webbed = Run::out(0.9, 0.14);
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

        for run in [&mut self.leapt, &mut self.landed, &mut self.webbed] {
            run.update(seconds);
        }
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
        // Easing never gets from one side to exactly the other, like from the air
        // to the ceiling. So it starts with a small push to the side.
        let push = if self.up.dot(up) < -0.95 { self.right() * 0.3 } else { Vec2::ZERO };
        self.up = (self.up + push + (up - self.up) * share).normalize_or(up);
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
            let (way, apart) = (self.way(i), self.apart(i));
            let wanted = spider.grip.and_then(|(at, out)| {
                // Reach ahead of where the body is going.
                let lead = (spider.velocity * 0.055).clamp_length_max(0.42 * size);
                let far = way * apart * size + lead.dot(right);
                let most = self.pieces(i).iter().sum::<f32>() * 0.95 * size;
                // What it can't reach there, it finds closer by.
                [1.0, 0.8, 0.6, 0.4].into_iter().find_map(|share| {
                    let foothold = walls.foothold(at, out, far * share)?;
                    Some(foothold).filter(|(at, _)| at.distance(spider.at) < most)
                })
            });
            let up = wanted.map_or(self.up, |(_, out)| out);
            let room = walls.distance(spider.at, right * way, 1.3 * size) / size;
            let cramped = ((1.3 - room) / 0.5).clamp(0.0, 1.0) * (1.0 - self.loose());
            let foot = &mut self.feet[i];
            foot.cramped += (cramped - foot.cramped) * (1.0 - (-20.0 * seconds).exp());
            // Easing never gets from one side to exactly the other.
            let near = if foot.out.dot(up) < -0.5 { up } else { foot.out };
            foot.out = (near + (up - near) * (1.0 - (-26.0 * seconds).exp())).normalize_or(up);
            let Some((wanted, _)) = wanted else {
                let goal = self.foot_in_the_air(spider, walls, landing, i);
                let foot = &mut self.feet[i];
                foot.at += spider.velocity * seconds;
                foot.at += (goal - foot.at) * (1.0 - (-24.0 * seconds).exp());
                (foot.to, foot.step) = (foot.at, 1.0);
                continue;
            };
            // Some legs step while the others stand, unless one is left far
            // behind. Once it stands still, every foot finds its own place.
            let stride = 0.10 + 0.26 * (spider.velocity.length() / 3.0).min(1.0);
            let late = self.feet[i].to.distance(wanted) / (stride * size);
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
            let foot = &self.feet[i];
            // Around a corner it matters more where the ankle is.
            let along = Vec2::new(foot.out.y, -foot.out.x);
            let turned = along.dot(self.up).abs() * (1.0 - self.loose());
            let line = foot.at + self.steep(i) * self.seen(spider, i)[2] * turned - hip;
            // A folded leg goes out to the side, and the others go up.
            let wide = right * self.way(i);
            let standing = if self.is_folded(i) { wide } else { self.up + foot.out + wide * 0.35 }
                .lerp(self.up + foot.out, foot.cramped);
            // In the air the knees point out and forward.
            let above = if self.trail_angle(i) < 0.0 { 1.0 } else { -1.0 };
            let flying =
                (self.up + wide * 0.35).lerp(self.front * 0.4 + self.back * above, self.rush);
            let outward = standing.lerp(flying, self.loose());
            let side = Vec2::new(-line.y, line.x).dot(outward);
            let foot = &mut self.feet[i];
            foot.knee += (side.signum() - foot.knee) * (1.0 - (-26.0 * seconds).exp());
        }
    }

    /// Every second leg is on the left side of the spider. The last one is always
    /// on the side away from the weapon.
    fn way(&self, i: usize) -> f32 {
        match i {
            _ if i == LEGS.len() - 1 => -self.facing,
            _ if i.is_multiple_of(2) => -1.0,
            _ => 1.0,
        }
    }

    /// 0 for a leg on the side of the weapon, 1 for one on the other side.
    fn behind(&self, i: usize) -> usize {
        usize::from(self.way(i) != self.facing)
    }

    fn is_folded(&self, i: usize) -> bool {
        i / 2 == FOLDED && self.behind(i) == 0
    }

    /// From -1 to 1, always the same for the same leg of the same spider.
    fn own(&self, i: usize) -> f32 {
        chance(self.seed * 97 + i as u32 * 13 + 5) * 2.0 - 1.0
    }

    /// How far from the middle of the body its foot stands.
    fn apart(&self, i: usize) -> f32 {
        let pair = match i / 2 {
            // Behind some spiders the two in the middle cross.
            pair @ (1 | 2) if self.behind(i) == 1 && self.own(0) > 0.0 => 3 - pair,
            pair => pair,
        };
        STAND[pair][self.behind(i)] * (1.0 + 0.5 * OWN * self.own(i + 7))
    }

    /// Thigh, shin and needle of a leg.
    fn pieces(&self, i: usize) -> [f32; 3] {
        let own = 0.5 * OWN * self.own(i);
        let [thigh, shin, needle] = LEGS[i];
        [thigh * (1.0 + own), shin * (1.0 - own), needle * (1.0 + own)]
    }

    /// From 0 on the ground to 1 in the air, with nothing to land on.
    fn loose(&self) -> f32 {
        self.aloft * (1.0 - self.brace)
    }

    /// The angle between a leg and the way back along the flight. Positive is
    /// on the side of the belly.
    fn trail_angle(&self, i: usize) -> f32 {
        TRAIL[i / 2][self.behind(i)]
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
        let in_front = self.behind(i) == 0;
        let along = spider.web.map(|anchor| (anchor - spider.at).normalize_or(Vec2::Y));
        if let (Some(along), None, 1) = (along, landing, i / 2) {
            // These two hold the web.
            return spider.at + along * (if in_front { 1.30 } else { 0.78 }) * size;
        }
        let speed = spider.velocity.length();
        let fast = ((speed - 4.0) / 10.0).clamp(0.0, 1.0);
        let flight = spider.velocity / speed.max(1.0e-3);
        let tail = (-flight * fast - self.up * (1.0 - fast)).normalize_or(-self.up);
        let mut belly = Vec2::new(-tail.y, tail.x);
        if belly.dot(self.front * 0.5 - self.back) < 0.0 {
            belly = -belly;
        }
        let tucked = if in_front { 1.25 } else { -1.25 } * (1.0 - 0.30 * (i / 2) as f32);
        let angle = tucked + (self.trail_angle(i) - tucked) * fast;
        let whole = self.pieces(i).iter().sum::<f32>();
        let long = whole * (HANG[i] + ((if in_front { 0.74 } else { 0.86 }) - HANG[i]) * fast);
        let goal = spider.at + (tail * angle.cos() + belly * angle.sin()) * long * size;
        let Some((at, out, brace)) = landing else { return goal };
        let spread = at + Vec2::new(out.y, -out.x) * self.way(i) * self.apart(i) * size;
        let spread = walls.nearest(spread).unwrap_or(spread);
        // Not further than it can reach.
        let spread = spider.at + (spread - spider.at).clamp_length_max(whole * 0.94 * size);
        goal.lerp(spread, brace)
    }

    fn hip(&self, spider: &SpiderView, i: usize) -> Vec2 {
        let ahead = self.way(i) * self.facing;
        self.place(spider, HIPS[i / 2].x * ahead, HIPS[i / 2].y)
    }

    /// The head, with the eyes cut out. The ink depends on how far a place is from the
    /// light in it: 0 is right there and 1 is the rim.
    fn paint_head(&self, painter: &mut Painter, spider: &SpiderView, ink: impl Fn(f32) -> Ink) {
        let head = &HEADS[self.head];
        let place = |at: Vec2| self.place(spider, at.x * SMALL, at.y * SMALL);
        for piece in head.shell {
            let rim = rounded(piece);
            let middle = rim.iter().sum::<Vec2>() / rim.len() as f32;
            // Several rings, because colors blend in a straight line from one to the next.
            const RINGS: [f32; 4] = [0.0, 0.42, 0.74, 1.0];
            painter.weave(rim.iter().chain(rim.first()).map(|corner| {
                RINGS.map(|share| {
                    let at = middle.lerp(*corner, share);
                    (place(at), ink(from_light(at)))
                })
            }));
        }
        for eye in head.eyes {
            painter.blend(rounded(eye).iter().map(|corner| (place(*corner), HOLE)));
        }
    }

    /// How much light runs through a leg, or through the arm, at a place from 0 at its
    /// start to 1 at the point of its needle.
    fn runs(&self, leg: Option<usize>, share: f32) -> f32 {
        // The web only gets it from the two that hold it.
        let web = if leg.is_some_and(|i| i / 2 == 1) { self.webbed.at(share) } else { 0.0 };
        self.leapt.at(share).max(self.landed.at(share)).max(web)
    }

    /// How long its pieces look, in meters. In a tight corner a leg doesn't fold up
    /// like a ruler: it turns away in depth, so it looks shorter.
    fn seen(&self, spider: &SpiderView, i: usize) -> [f32; 3] {
        let (size, foot) = (spider.radius / NORMAL, &self.feet[i]);
        let pieces = self.pieces(i).map(|long| long * size);
        let far = foot.at.distance(self.hip(spider, i)) + 0.25 * size;
        let fits = (1.15 * far / pieces.iter().sum::<f32>()).clamp(0.45, 1.0);
        pieces.map(|long| long * (1.0 + (fits - 1.0) * foot.cramped))
    }

    /// The way up along the needle of a leg that stands. It comes down steeply, and the
    /// folded one lies almost flat. On a wall in front of the spider the needle comes
    /// from above, because the body is below.
    fn steep(&self, i: usize) -> Vec2 {
        let out = self.feet[i].out;
        let wide = Vec2::new(out.y, -out.x) * self.way(i);
        let climbs = wide.dot(self.up).max(0.0);
        let folded = if self.is_folded(i) { 1.0 - self.feet[i].cramped } else { 0.0 };
        let steep = out * 0.90 + wide * (1.10 * climbs - 0.42);
        steep.lerp(wide * 0.95 + out * 0.22, folded)
    }

    /// Hip, knee, ankle and foot of a leg.
    fn leg(&self, spider: &SpiderView, i: usize) -> [Vec2; 4] {
        let [thigh, shin, needle] = self.seen(spider, i);
        let (hip, foot) = (self.hip(spider, i), self.feet[i].at);
        // In the air it goes on where the leg goes, a bit bent.
        let back = (hip - foot).normalize_or(self.up);
        let flying = back + Vec2::new(back.y, -back.x) * 0.55 * self.feet[i].knee;
        let steep = self.steep(i).lerp(flying, self.loose()).normalize_or(back);
        let (knee, ankle) = bend(hip, foot + steep * needle, thigh, shin, self.feet[i].knee);
        // Where there's little room it ends at the surface and not behind it.
        let end = (foot - ankle).clamp_length_max(needle);
        [hip, knee, ankle, ankle + if end.length() > needle * 0.5 { end } else { -steep * needle }]
    }

    /// Shoulder, elbow, wrist and hand of the arm that holds the blade.
    fn arm(&self, spider: &SpiderView) -> [Vec2; 4] {
        let size = spider.radius / NORMAL;
        let blade = &spider.blade;
        let along = (blade.tip - blade.handle).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let shoulder = self.place(spider, SHOULDER.x, SHOULDER.y);
        let [upper, fore, needle] = ARM.map(|long| long * size);
        // The needle comes down on the grip from the side of the elbow.
        let hand = blade.handle - along * 0.22 * size;
        let down = (across * self.elbow - along * 0.50).normalize_or(-along);
        let out = across * self.elbow.signum() - along * 0.3;
        let wrist = hand + down * needle;
        let side = (wrist - shoulder).perp_dot(out).signum() * self.elbow.abs();
        let (elbow, wrist) = bend(shoulder, wrist, upper, fore, side);
        [shoulder, elbow, wrist, hand]
    }

    /// The light around it. All of this lies below every spider.
    /// `power` is how fast the blade swings, from 0 to 1.
    pub fn paint_glow(
        &self,
        painter: &mut Painter,
        spider: &SpiderView,
        colors: Colors,
        power: f32,
    ) {
        let Colors { body, blade } = colors;
        self.blade.paint_glow(painter, &spider.blade, blade, power);
        painter.glow(spider.at, spider.radius * 3.6, body.deep().bright(0.16));
        self.paint_pool(painter, spider, body);
        let ink = blade.deep().even().bright(SHINE);
        for i in 0..LEGS.len() {
            let [_, _, ankle, foot] = self.leg(spider, i);
            let ink = ink.bright(1.0 + 1.5 * self.runs(Some(i), 0.9));
            painter.flame((ankle, HALO, ink), (foot, HALO * 0.7, ink.bright(0.7)));
        }
    }

    /// Its light on the ground right below it, which is black otherwise.
    fn paint_pool(&self, painter: &mut Painter, spider: &SpiderView, body: Ink) {
        let Some((at, out)) = spider.grip else { return };
        let along = Vec2::new(out.y, -out.x);
        let ink = body.deep().bright(0.34).light();
        let size = POOL * spider.radius / NORMAL;
        const SIDES: u32 = 14;
        const RINGS: [(f32, f32); 4] = [(0.0, 1.0), (0.3, 0.52), (0.62, 0.16), (1.0, 0.0)];
        painter.weave((0..=SIDES).map(|i| {
            let way = towards(PI * i as f32 / SIDES as f32) * size;
            RINGS.map(|(far, left)| (at + (along * way.x - out * way.y) * far, ink.faded(left)))
        }));
    }

    /// `fine` is how much of the glass of its legs you can see from here, from 0 to 1.
    pub fn paint(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors, fine: f32) {
        let skin = Skin::new(colors, 1.0, spider.blade.charge, fine);
        for i in (0..LEGS.len()).rev() {
            // Thinner towards the middle, so that they don't grow together.
            let thick = 1.0 - 0.07 * (i / 2) as f32;
            let runs = |share: f32| self.runs(Some(i), share);
            paint_limb(painter, self.leg(spider, i), [thick, 1.0], &skin, runs);
        }
        self.blade.paint(painter, &spider.blade, colors.blade);
        let runs = |share: f32| self.runs(None, share);
        paint_limb(painter, self.arm(spider), [STRONG, SHOULDERS], &skin, runs);
        let run = 0.8 * self.runs(None, -0.15);
        self.paint_head(painter, spider, |out| skin.head(out, run));
    }

    /// What's left when it's down: a dead shell without its legs and its light.
    pub fn paint_down(&self, painter: &mut Painter, spider: &SpiderView, colors: Colors) {
        paint_grip(painter, &spider.blade, colors.blade, 0.25);
        self.paint_head(painter, spider, |_| colors.body.bright(0.10));
    }

    /// How fast the end of the blade moves.
    pub fn tip_speed(&self) -> Vec2 {
        self.blade.tip_speed()
    }

    /// Where the legs and the arm are, for when they fly off.
    pub fn legs(&self, spider: &SpiderView) -> Vec<[Vec2; 4]> {
        let legs = (0..LEGS.len()).map(|i| self.leg(spider, i));
        legs.chain([self.arm(spider)]).collect()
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

/// A leg: hip, knee, ankle and foot. The two numbers are how wide it is compared with
/// an ordinary one, and the same once more for where it starts. `runs` says how much
/// light runs through it, from 0 at the hip to 1 at the point of the needle.
pub fn paint_limb(
    painter: &mut Painter,
    joints: [Vec2; 4],
    [thick, start]: [f32; 2],
    skin: &Skin,
    runs: impl Fn(f32) -> f32,
) {
    /// How far along the whole leg the ankle is, needle included.
    const ANKLE_AT: f32 = 0.70;
    let [hip, knee, ankle, foot] = joints;
    let [before, after] = [(hip, knee), (knee, ankle)].map(|(a, b)| (b - a).normalize_or_zero());
    let bend = ROUND.min(0.4 * hip.distance(knee)).min(0.4 * knee.distance(ankle));
    let [from, to] = [knee - before * bend, knee + after * bend];
    // Left edge, middle and right edge. `share` goes from 0 at the hip to 1 at the ankle.
    let row = |at: Vec2, along: Vec2, wide: [f32; 2], share: f32| {
        let across = along.perp() * thick / 2.0;
        let [edge, middle] = skin.leg(share, runs(share * ANKLE_AT));
        [(at + across * wide[0], edge), (at, middle), (at - across * wide[1], edge)]
    };
    let thigh = (0..=6).map(|i| {
        let share = i as f32 / 6.0;
        let wide = swell(share, [THIGH[0] * start, THIGH[1], THIGH[2]]);
        row(hip.lerp(from, share), before, [wide; 2], KNEE_AT * share)
    });
    let outer = (before - after).dot(before.perp() + after.perp()) > 0.0;
    let bent = (1..4).map(|i| {
        let share = i as f32 / 4.0;
        let at = from.lerp(knee, share).lerp(knee.lerp(to, share), share);
        let along = before.lerp(after, share).normalize_or(after);
        // The outer edge goes straight on up to the corner.
        let straight = if share < 0.5 { before } else { after };
        let corner = THIGH[2] * (1.0 / along.dot(straight).max(0.1)).min(KNEE);
        let inner = THIGH[2] * 0.9;
        row(at, along, if outer { [corner, inner] } else { [inner, corner] }, KNEE_AT)
    });
    let shin = (0..=6).map(|i| {
        let share = i as f32 / 6.0;
        row(
            to.lerp(ankle, share),
            after,
            [swell(share, SHIN); 2],
            KNEE_AT + (1.0 - KNEE_AT) * share,
        )
    });
    painter.weave(thigh.chain(bent).chain(shin));
    let across = side(ankle, foot) * thick / 2.0;
    painter.band(NEEDLE.map(|(share, wide)| {
        let at = ankle.lerp(foot, share);
        let ink = skin.needle(share, runs(ANKLE_AT + (1.0 - ANKLE_AT) * share.max(0.0)));
        [(at + across * wide, ink), (at - across * wide, ink)]
    }));
}

/// How wide a piece of a leg is, from 0 at its start to 1 at its end: thin somewhere in
/// between, with soft curves to both ends.
fn swell(share: f32, [start, thin, end]: [f32; 3]) -> f32 {
    if share < THINNEST_AT {
        thin + (start - thin) * (1.0 - share / THINNEST_AT).powi(2)
    } else {
        thin + (end - thin) * ((share - THINNEST_AT) / (1.0 - THINNEST_AT)).powf(1.6)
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
            heat: 0.0,
            burns: false,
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
            for (i, leg) in legs.into_iter().take(LEGS.len()).enumerate() {
                // Shorter only while a knee changes sides, and never longer.
                let long = [0, 1, 2].map(|piece: usize| leg[piece].distance(leg[piece + 1]));
                for (long, most) in long.into_iter().zip(body.pieces(i)) {
                    assert!(long < most + 0.01, "{frame}");
                }
                let whole = body.pieces(i).iter().sum::<f32>();
                assert!(long.iter().sum::<f32>() > 0.35 * whole, "{frame}");
                assert!(leg.iter().all(|joint| joint.is_finite()));
            }
            let feet_on_the_floor = body.feet.iter().filter(|foot| foot.at.y < 0.01).count();
            // At a run, three legs always stand.
            assert!(!(30..120).contains(&frame) || feet_on_the_floor >= 3, "{frame}");
        }
    }

    #[test]
    fn in_a_corner_the_feet_go_up_the_wall_and_never_into_it() {
        let aim = Vec2::new(1.0, 0.6).normalize();
        let place = |at: Vec2| {
            let blade =
                BladeView { handle: at + aim * 1.3, tip: at + aim * 5.2, width: 0.13, charge: 0.0 };
            SpiderView {
                at,
                velocity: Vec2::ZERO,
                radius: NORMAL,
                aim,
                grip: Some((Vec2::new(at.x, 0.0), Vec2::Y)),
                reach: 0.85,
                web: None,
                web_range: 20.0,
                web_wait: 0.0,
                blade,
                hits_left: 1,
                limp: false,
                heat: 0.0,
                burns: false,
            }
        };
        let solid = |at: Vec2, half_size: Vec2| SolidView { at, half_size, right: Vec2::X };
        // A floor that ends on the right at 6, and a wall on the left at 0.
        let floor = solid(Vec2::new(-7.0, -1.0), Vec2::new(13.0, 1.0));
        let wall = solid(Vec2::new(-1.0, 5.0), Vec2::new(1.0, 10.0));
        let solids = [floor, wall];
        let walls = Walls::new(&solids, Vec2::new(60.0, 40.0));
        for (x, sides) in [(0.30, Vec2::X), (0.80, Vec2::X), (5.98, Vec2::X)] {
            for seed in 0..6 {
                let spider = place(Vec2::new(x, 0.47));
                let mut body = Body::new(&spider, seed);
                for _ in 0..60 {
                    body.update(&spider, &walls, 1.0 / 60.0);
                }
                // Three legs or so have to go around the corner.
                let around = body.feet.iter().filter(|foot| foot.out.dot(sides) > 0.9).count();
                assert!((2..=4).contains(&around), "{x} {seed}: {around}");
                for (i, leg) in body.legs(&spider).into_iter().take(LEGS.len()).enumerate() {
                    for joint in leg {
                        let deep = |solid: &SolidView| {
                            (solid.half_size - (joint - solid.at).abs()).min_element()
                        };
                        let most = solids.iter().map(deep).fold(f32::MIN, f32::max);
                        assert!(most < 0.09, "{x} {seed}: leg {i} is {most} in the wall");
                    }
                }
            }
        }
    }

    #[test]
    fn a_leg_is_thin_in_between_and_its_knee_is_a_corner() {
        let joints = [Vec2::ZERO, Vec2::new(0.4, 0.5), Vec2::new(0.9, 0.1), Vec2::new(1.0, -0.5)];
        let colors = crate::draw::colors(0);
        let skin = Skin::new(colors, 1.0, 0.0, 1.0);
        let mut painter = Painter::default();
        paint_limb(&mut painter, joints, [1.0; 2], &skin, |_| 0.0);
        let corners: Vec<Vec2> = painter.corners.iter().map(|at| Vec2::new(at[0], at[1])).collect();
        // Three corners a row, up to the needle.
        let rows = &corners.as_chunks::<3>().0[..17];
        let wide: Vec<f32> = rows.iter().map(|[left, _, right]| left.distance(*right)).collect();
        let (thigh, shin) = (&wide[..7], &wide[10..]);
        for (piece, [start, thin, end]) in [(thigh, THIGH), (shin, SHIN)] {
            let least = piece.iter().copied().fold(f32::MAX, f32::min);
            assert!((least - thin).abs() < 0.004, "{piece:?}");
            assert!((piece[0] - start).abs() < 1.0e-4 && (piece[6] - end).abs() < 1.0e-4);
        }
        // The outer corner sticks out of the knee, but not like a thorn.
        let far = corners.iter().map(|at| (*at - joints[1]).dot(Vec2::new(0.0, 1.0)));
        let far = far.fold(0.0, f32::max);
        assert!((0.04..0.10).contains(&far), "{far}");
    }

    #[test]
    fn light_runs_when_it_leaps_and_calms_down_again() {
        let blade = BladeView { handle: Vec2::X, tip: Vec2::X * 2.0, width: 0.16, charge: 0.0 };
        let spider = SpiderView {
            at: Vec2::ZERO,
            velocity: Vec2::new(12.0, 3.0),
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
            heat: 0.0,
            burns: false,
        };
        let walls = Walls::new(&[], Vec2::new(60.0, 20.0));
        let mut body = Body::new(&spider, 1);
        let brightest = |body: &Body, leg: Option<usize>| {
            (0..=20).map(|i| body.runs(leg, i as f32 / 20.0)).fold(0.0, f32::max)
        };
        assert_eq!(brightest(&body, Some(0)), 0.0);
        body.leapt(1.0);
        (0..4).for_each(|_| body.update(&spider, &walls, 1.0 / 60.0));
        assert!((0..LEGS.len()).all(|i| brightest(&body, Some(i)) > 0.5));
        (0..30).for_each(|_| body.update(&spider, &walls, 1.0 / 60.0));
        assert_eq!(brightest(&body, Some(0)), 0.0);
        // Only two legs hold a web.
        body.webbed();
        (0..4).for_each(|_| body.update(&spider, &walls, 1.0 / 60.0));
        let lit = (0..LEGS.len()).filter(|i| brightest(&body, Some(*i)) > 0.0).count();
        assert_eq!((lit, brightest(&body, None)), (2, 0.0));
    }

    #[test]
    fn it_turns_over_when_it_starts_at_the_ceiling() {
        let blade = BladeView { handle: Vec2::X, tip: Vec2::X * 2.0, width: 0.16, charge: 0.0 };
        let spider = SpiderView {
            at: Vec2::ZERO,
            velocity: Vec2::ZERO,
            radius: NORMAL,
            aim: Vec2::X,
            grip: Some((Vec2::Y * 0.47, -Vec2::Y)),
            reach: 0.85,
            web: None,
            web_range: 20.0,
            web_wait: 0.0,
            blade,
            hits_left: 1,
            limp: false,
            heat: 0.0,
            burns: false,
        };
        let ceiling =
            SolidView { at: Vec2::Y * 1.47, half_size: Vec2::new(20.0, 1.0), right: Vec2::X };
        let walls = Walls::new(&[ceiling], Vec2::new(60.0, 20.0));
        let mut body = Body::new(&spider, 1);
        for _ in 0..40 {
            body.update(&spider, &walls, 1.0 / 60.0);
        }
        assert!(body.up.dot(-Vec2::Y) > 0.99, "{}", body.up);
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
            heat: 0.0,
            burns: false,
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
