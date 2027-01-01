//! Half a second ahead: what would come of each thing that a bot could do now. It flies
//! every one of them through in its head, with its own sword and everybody else's turning
//! towards whoever comes, and sees who would hit whom first. That's what people call
//! experience, and a bot only uses it as often as its `care` says.

use super::ground::Ground;
use super::sword::reach;
use super::{Dice, direction};
use sim::{AIM_STEPS, SpiderView, Vec2};

/// Steps of a thirtieth of a second.
const STEP: f32 = 1.0 / 30.0;
const STEPS: u32 = 16;

// About how a spider moves. It only has to be good enough for half a second. The real
// numbers are in `data/feel.toml`, and changing those a bit makes bots a bit clumsier.
const GRAVITY: f32 = 24.0;
const PULL: f32 = 30.0;
const WHIP: f32 = 4.0;
const WHIP_TIME: f32 = 0.4;
const PULL_SPEED: f32 = 42.0;
const JUMP: f32 = 10.0;
const WALK: f32 = 6.9;
/// How fast a sword comes around, in radians a second: its own, and what it expects of
/// others.
const MY_TURN: f32 = 9.0;
const THEIR_TURN: f32 = 5.0;
/// Slower than this, a blade only pushes.
const HURTS: f32 = 5.0;

/// Something that it can do now.
#[derive(Clone, Copy, PartialEq)]
pub enum Move {
    /// Goes on as it is.
    Keep,
    /// Lets go of its web.
    LetGo,
    /// A web in this direction, in steps of the aim.
    Web(u16),
    Walk(Vec2),
    Jump(Vec2),
}

/// Somebody in this half second.
#[derive(Clone, Copy)]
struct Body {
    at: Vec2,
    velocity: Vec2,
    /// Length 1, where its weapon points.
    points: Vec2,
    /// From where to where that cuts, from the middle of the body.
    cuts: (f32, f32),
    falls: bool,
}

impl Body {
    fn new(of: &SpiderView) -> Self {
        let blade = of.blade.tip - of.blade.handle;
        let hold = if of.blade.armed { (of.blade.handle - of.at).length() } else { 0.0 };
        Body {
            at: of.at,
            velocity: of.velocity,
            points: blade.normalize_or(Vec2::Y),
            cuts: (hold, reach(of)),
            falls: of.grip.is_none() && of.web.is_none(),
        }
    }

    /// Turns its weapon towards `to`. Returns how fast that was, in radians a second.
    fn turn(&mut self, to: Vec2, most: f32) -> f32 {
        let to = to.normalize_or(self.points);
        let off = self.points.perp_dot(to);
        // Good enough for small angles, and for big ones it turns as fast as it can.
        let angle = if self.points.dot(to) < 0.0 { off.signum() } else { off };
        let by = angle.clamp(-most * STEP, most * STEP);
        self.points = (self.points + Vec2::new(-self.points.y, self.points.x) * by).normalize();
        by.abs() / STEP
    }

    /// Whether its weapon knocks this one out now, when it turns that fast.
    fn hits(&self, other: &Body, turns: f32, radius: f32) -> bool {
        if self.cuts.1 <= 0.0 {
            return false;
        }
        let to = other.at - self.at;
        let along = to.dot(self.points).clamp(self.cuts.0, self.cuts.1);
        let gap = (to - self.points * along).length();
        let closer = (self.velocity - other.velocity).dot(to.normalize_or_zero());
        gap < radius && (closer > HURTS || turns * along > HURTS * 1.5)
    }
}

/// How good it is to do this: 1 is a hit right now, and -1 is to be hit.
fn outcome(me: &SpiderView, others: &[&SpiderView], ground: &Ground, what: Move) -> f32 {
    let mut body = Body::new(me);
    let mut foes: Vec<Body> = others.iter().map(|other| Body::new(other)).collect();
    let mut web = me.web.filter(|_| what == Move::Keep);
    let mut age = WHIP_TIME / 2.0;
    let mut holds_on = me.grip.is_some();
    match what {
        Move::Keep | Move::LetGo => {}
        Move::Web(steps) => {
            let way = direction(steps);
            let Some(far) = ground.ray(me.at, way, me.web_range - 0.5) else { return -2.0 };
            (web, age, holds_on) = (Some(me.at + way * far), 0.0, false);
        }
        Move::Walk(way) => body.velocity = way * WALK,
        Move::Jump(way) => (body.velocity, holds_on) = (body.velocity + way * JUMP, false),
    }
    for step in 1..=STEPS {
        let late = step as f32 / STEPS as f32;
        if let Some(anchor) = web {
            let way = (anchor - body.at).normalize_or_zero();
            let along = body.velocity.dot(way);
            let pull = PULL * (1.0 + WHIP * (age / WHIP_TIME).min(1.0));
            body.velocity += way * (pull * STEP).min((PULL_SPEED - along).max(0.0));
            // A rope lets nobody fly away from its end.
            body.velocity -= way * along.min(0.0);
            age += STEP;
            if anchor.distance(body.at) < 1.2 {
                (web, body.velocity, holds_on) = (None, Vec2::ZERO, true);
            }
        }
        if !holds_on {
            body.velocity.y -= GRAVITY * STEP;
        }
        let next = body.at + body.velocity * STEP;
        if ground.clear(body.at, next) {
            body.at = next;
        } else {
            (body.velocity, holds_on) = (Vec2::ZERO, true);
        }
        if ground.above_lava(body.at) < 0.4 {
            return -0.9 + 0.5 * late;
        }
        let (mut wins, mut loses) = (false, false);
        let nearest = foes
            .iter()
            .map(|foe| foe.at)
            .min_by(|a, b| a.distance_squared(body.at).total_cmp(&b.distance_squared(body.at)));
        let mine = nearest.map_or(0.0, |at| body.turn(at - body.at, MY_TURN));
        for foe in &mut foes {
            if foe.falls {
                foe.velocity.y -= GRAVITY * STEP;
            }
            foe.at += foe.velocity * STEP;
            let theirs = foe.turn(body.at - foe.at, THEIR_TURN);
            wins |= body.hits(foe, mine, me.radius + 0.1);
            // A bit of room, because nobody reckons that exactly.
            loses |= foe.hits(&body, theirs, me.radius + 0.35);
        }
        match (wins, loses) {
            (true, false) => return 1.0 - 0.5 * late,
            (true, true) => return -0.3,
            (false, true) => return -1.0 + 0.5 * late,
            _ => {}
        }
    }
    0.0
}

/// The best of what it can do now, and how much better that is than to go on.
pub fn best(
    me: &SpiderView,
    others: &[&SpiderView],
    ground: &Ground,
    dice: &mut Dice,
) -> Option<Move> {
    let keep = outcome(me, others, ground, Move::Keep);
    let mut moves = Vec::new();
    if me.web.is_some() {
        moves.push(Move::LetGo);
    }
    if let Some((_, normal)) = me.grip {
        let along = Vec2::new(-normal.y, normal.x);
        moves.extend([along, -along].map(Move::Walk));
        moves.extend([normal, normal + along * 0.9, normal - along * 0.9].map(Move::Jump));
    }
    const LOOKS: u16 = 12;
    let first = dice.below(AIM_STEPS / LOOKS);
    moves.extend((0..LOOKS).map(|i| Move::Web(first + i * (AIM_STEPS / LOOKS))));
    let all = moves.into_iter().map(|it| (it, outcome(me, others, ground, it)));
    let (best, good) = all.max_by(|a, b| a.1.total_cmp(&b.1))?;
    // It changes its plans to get away, or for a hit that it's sure of.
    let gets_away = keep < -0.2 && good > keep + 0.15;
    let strikes = good > 0.5 && good > keep + 0.15;
    (gets_away || strikes).then_some(best)
}
