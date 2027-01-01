//! How a bot gets around the map: it looks for something to web to that helps, holds on
//! while it helps, and lets go with speed. Between two webs it runs or flies on for a
//! moment, like people do in the clips of SpiderHeck (`spiders/notes/feel` in the
//! project files: webs held for about half a second, and a second or so between two).

use super::ahead::{self, Move};
use super::ground::Ground;
use super::{Dice, Skill, direction, toward};
use sim::{AIM_STEPS, Buttons, FRAMES_PER_SECOND, Input, SpiderView, Vec2};

/// Why it goes somewhere.
#[derive(Clone, Copy, PartialEq)]
pub enum Goal {
    /// Straight at this one, sword ahead.
    Strike(Vec2),
    /// Around somebody whose sword points that way, at least so many meters away.
    Guard { other: Vec2, points: Vec2, near: f32 },
    /// To shoot at this one: not closer than the first distance, and not further away
    /// than the second one.
    Shoot(Vec2, f32, f32),
    /// To get a weapon.
    Fetch(Vec2),
    /// Away from this place.
    Flee(Vec2),
}

#[derive(Clone, Copy, PartialEq)]
enum Mood {
    /// Goes around the other one, to where their sword isn't.
    Circle,
    /// Gets above the other one, to come down on them.
    Above,
    /// Goes somewhere else for a moment.
    Roam(Vec2),
    /// Waits for a chance, at some distance.
    Wait,
}

pub struct Legs {
    mood: Mood,
    mood_until: u32,
    /// Direction and first frame of the web that it holds.
    web: Option<(u16, u32)>,
    next_web: u32,
    walk: Vec2,
    jump_until: u32,
    think: u32,
    still_at: Vec2,
    still_since: u32,
    /// Legs on a surface since then, and how long they stay there.
    landed: Option<u32>,
    rest: u32,
    /// On which side it passes the other one.
    side: f32,
    /// The way leads into a tunnel.
    tight: bool,
    /// It has seen lava coming for this many frames, and it takes this many to react.
    hot: u32,
    reacts: u32,
    /// Whether it thinks ahead right now, and until when.
    foresight: (bool, u32),
    /// What it does because of that, and until when.
    reflex: Option<(Move, u32)>,
}

impl Legs {
    pub fn new(now: u32) -> Self {
        Legs {
            mood: Mood::Wait,
            mood_until: now + 30,
            web: None,
            next_web: now + 10,
            walk: Vec2::ZERO,
            jump_until: 0,
            think: 0,
            still_at: Vec2::ZERO,
            still_since: now,
            landed: None,
            rest: 0,
            side: 1.0,
            tight: false,
            hot: 0,
            reacts: 0,
            foresight: (false, 0),
            reflex: None,
        }
    }

    /// `hands` is what its weapon wants in this frame: where to aim, and the buttons for it.
    #[expect(clippy::too_many_arguments, reason = "all of it is what one look at the match gives")]
    pub fn next(
        &mut self,
        me: &SpiderView,
        goal: Goal,
        hands: Input,
        others: &[&SpiderView],
        bold: f32,
        now: u32,
        ground: &mut Ground,
        skill: &Skill,
        dice: &mut Dice,
    ) -> Input {
        let act = hands.buttons & (Buttons::USE | Buttons::THROW | Buttons::GRAB);
        let target = match goal {
            Goal::Strike(at) | Goal::Shoot(at, ..) | Goal::Fetch(at) | Goal::Flee(at) => at,
            Goal::Guard { other, .. } => other,
        };
        if let Some(way) = self.escapes_lava(me, target, now, ground, skill, dice) {
            let jumps = if me.grip.is_some() { Buttons::JUMP } else { 0 };
            self.tight = false;
            let base = Input::new(Vec2::new(way.x.signum(), 0.2), hands.aim, 0, act | jumps);
            return self.fly(me, ground, now, way, 1.0, base, dice);
        }

        // Who only ever gets out of the way never gets anybody who waits for that.
        let care = skill.care * (1.0 - 0.7 * skill.impatience(bold));
        if let Some(input) = self.thinks_ahead(me, others, hands, care, now, ground, dice) {
            return Input { buttons: input.buttons | act, ..input };
        }

        let spot = self.spot(me, goal, bold, now, ground, dice);
        let there = ground.way(me.at, spot);
        let way = (there - me.at).normalize_or_zero();
        let ahead = (there - me.at).length();
        if now >= self.think {
            self.think = now + 8 + (dice.roll() * 20.0) as u32;
            self.walk = if dice.chance(0.1) { -way } else { way };
            if me.grip.is_some() && dice.chance(0.3) {
                self.jump_until = now + 12;
            }
        }
        // People run for a moment after they land, and wait for a good web.
        match (me.grip, self.landed) {
            (Some(_), None) => {
                self.landed = Some(now);
                self.rest = 15 + (dice.roll() * 90.0 * (1.3 - bold)) as u32;
            }
            (None, _) => self.landed = None,
            _ => {}
        }
        let rests = self.landed.is_some_and(|since| now < since + self.rest);
        let goes_in = matches!(goal, Goal::Strike(_) | Goal::Flee(_));
        let rests = rests && !goes_in;
        let waits = self.mood == Mood::Wait && ahead < 5.0 && !goes_in;
        if waits && me.grip.is_some() {
            // Back and forth, so that it's no easy target.
            let side = if (now / 40).is_multiple_of(2) { 1.0 } else { -1.0 };
            self.walk = Vec2::new(-way.y, way.x) * side;
        }
        let on_foot = self.web.is_none() && me.grip.is_some() && (ahead < 5.0 || rests || waits);
        let jumps = if now < self.jump_until { Buttons::JUMP } else { 0 };
        let base = Input::new(self.walk, hands.aim, 0, act | jumps);
        // Into a tunnel, people aim right at its mouth, and brake first if they're about
        // to fly past.
        self.tight = ahead < 16.0 && ground.gap(there) < 1.9;
        let past = me.velocity.length() > 12.0 && me.velocity.normalize_or_zero().dot(way) < 0.75;
        if self.tight && past && self.web.is_some_and(|(_, since)| now > since + 15) {
            self.web = None;
            self.next_web = now;
        }
        let wants = if !on_foot || (self.tight && ahead > 2.5) { skill.webs } else { 0.0 };
        self.fly(me, ground, now, way, wants, base, dice)
    }

    /// Close to others, a good player sees what comes next. Says what to press for that,
    /// if it's something else than what it was up to.
    #[expect(clippy::too_many_arguments, reason = "all of it is what one look at the match gives")]
    fn thinks_ahead(
        &mut self,
        me: &SpiderView,
        others: &[&SpiderView],
        hands: Input,
        care: f32,
        now: u32,
        ground: &Ground,
        dice: &mut Dice,
    ) -> Option<Input> {
        /// Nearer than this, in meters.
        const NEAR: f32 = 20.0;
        /// Frames from one thought to the next.
        const PACE: u32 = 4;
        if now >= self.foresight.1 {
            self.foresight = (dice.chance(care), now + 24);
        }
        let near: Vec<&SpiderView> =
            others.iter().copied().filter(|other| other.at.distance(me.at) < NEAR).collect();
        if near.is_empty() || !self.foresight.0 {
            self.reflex = None;
        } else if now.is_multiple_of(PACE) {
            match ahead::best(me, &near, ground, dice) {
                Some(Move::Web(_)) if self.web.is_some_and(|(_, since)| now < since + 9) => {}
                Some(what) => {
                    self.reflex = Some((what, now + PACE));
                    self.web = None;
                    if let Move::Web(steps) = what {
                        // Up for one frame, because a new web needs a new press.
                        self.web = Some((steps, now + 1));
                        self.reflex = None;
                        self.next_web = now + 2;
                        return Some(Input { web: steps, aim: hands.aim, ..Input::default() });
                    }
                    self.next_web = now + 8;
                }
                None => {}
            }
        }
        let (what, _) = self.reflex.filter(|(_, until)| now < *until)?;
        let (walk, buttons) = match what {
            Move::Walk(way) => (way, 0),
            Move::Jump(way) => (way, Buttons::JUMP),
            Move::Keep | Move::LetGo | Move::Web(_) => (Vec2::ZERO, 0),
        };
        Some(Input::new(walk, hands.aim, 0, buttons))
    }

    /// The way out of lava that it's in or will be in a moment, once it has noticed.
    fn escapes_lava(
        &mut self,
        me: &SpiderView,
        target: Vec2,
        now: u32,
        ground: &Ground,
        skill: &Skill,
        dice: &mut Dice,
    ) -> Option<Vec2> {
        let is_low = |seconds: f32| {
            let hangs = me.grip.is_some() || me.web.is_some();
            let falls = if hangs { 0.0 } else { 13.0 * seconds * seconds };
            ground.above_lava(me.at + me.velocity * seconds - Vec2::Y * falls) < 0.8
        };
        let danger = [0.0, 0.15, 0.3, 0.45].into_iter().any(is_low);
        if danger && self.hot == 0 {
            // A person sees it coming, but not always in time.
            let slow = skill.reaction * (0.6 + 1.2 * dice.roll());
            self.reacts = (slow * FRAMES_PER_SECOND as f32) as u32;
        }
        self.hot = if danger { self.hot + 1 } else { 0 };
        if self.hot <= self.reacts {
            return None;
        }
        let helps = me.web.is_some_and(|anchor| anchor.y > me.at.y + 1.5);
        if self.hot == self.reacts + 1 && !helps {
            self.web = None;
            self.next_web = now + 1;
        }
        let flies = me.velocity.x.abs() > 1.0;
        let side = if flies { me.velocity.x } else { target.x - me.at.x }.signum();
        Some(Vec2::new(side * 0.5, 0.86))
    }

    /// The place it wants to be at.
    fn spot(
        &mut self,
        me: &SpiderView,
        goal: Goal,
        bold: f32,
        now: u32,
        ground: &Ground,
        dice: &mut Dice,
    ) -> Vec2 {
        if (me.at - self.still_at).length() > 2.0 {
            (self.still_at, self.still_since) = (me.at, now);
        }
        let is_stuck = now > self.still_since + 100;
        if now >= self.mood_until || is_stuck {
            self.still_since = now;
            let circles = 0.35 + 0.35 * bold;
            let above = circles + 0.2;
            let waits = above + (1.0 - above) * 0.55;
            self.mood = match if is_stuck { 1.0 } else { dice.roll() } {
                roll if roll < circles => Mood::Circle,
                roll if roll < above => Mood::Above,
                roll if roll < waits => Mood::Wait,
                _ => Mood::Roam(somewhere(me.at, ground, dice)),
            };
            self.side = if dice.chance(0.5) { -1.0 } else { 1.0 };
            self.mood_until = now + 50 + (dice.roll() * 130.0) as u32;
        }
        if let Mood::Roam(spot) = self.mood {
            if (spot - me.at).length() < 3.0 {
                self.mood_until = now;
            }
            if matches!(goal, Goal::Guard { .. } | Goal::Shoot(..)) || is_stuck {
                return spot;
            }
        }
        match goal {
            Goal::Fetch(at) => at,
            Goal::Flee(from) => {
                let away = (me.at - from).normalize_or(Vec2::Y);
                let inside = ground.room / 2.0 - 2.0;
                (me.at + away * 10.0 + Vec2::Y * 2.0).clamp(-inside, inside)
            }
            Goal::Shoot(other, near, distant) => {
                let away = me.at - other;
                let sees = ground.clear(me.at, other);
                match away.length() {
                    far if far < near => {
                        let inside = ground.room / 2.0 - 2.0;
                        let back = other + away.normalize_or(Vec2::Y) * (near + distant) / 2.0;
                        (back + Vec2::Y * 2.0).clamp(-inside, inside)
                    }
                    far if far > distant || !sees => other,
                    _ => me.at + Vec2::new(-away.y, away.x).normalize_or_zero() * self.side * 4.0,
                }
            }
            Goal::Strike(at) => at,
            Goal::Guard { other, points, near } => {
                let away = (me.at - other).normalize_or(Vec2::Y);
                // To the side that their sword has further to go to.
                let side = if away.perp_dot(points) > 0.0 { -1.0 } else { 1.0 };
                let around = Vec2::new(-away.y, away.x) * side;
                let (way, room) = match self.mood {
                    _ if (me.at - other).length() < near => (away + around * 0.7, 2.0),
                    Mood::Circle | Mood::Roam(_) => (away * 0.5 + around, 1.0),
                    Mood::Above => (away * 0.3 + Vec2::Y, 1.5),
                    Mood::Wait => (away, 5.0),
                };
                let inside = ground.room / 2.0 - 1.5;
                let spot = other + way.normalize_or(away) * (near + room);
                spot.clamp(-inside, inside)
            }
        }
    }

    /// Holds on to its web while it helps, or looks for the next one. `wants` is how much
    /// it would like one, from 0 to 1.
    #[expect(clippy::too_many_arguments, reason = "all of it is what one look at the match gives")]
    fn fly(
        &mut self,
        me: &SpiderView,
        ground: &Ground,
        now: u32,
        way: Vec2,
        wants: f32,
        base: Input,
        dice: &mut Dice,
    ) -> Input {
        let mut input = Input { buttons: base.buttons & !Buttons::WEB, ..base };
        if let Some((steps, since)) = self.web {
            let age = now.saturating_sub(since);
            let missed = age > 6 && me.web.is_none();
            let done = me.web.is_some_and(|anchor| {
                let left = anchor - me.at;
                let far = left.length();
                let bends = left.dot(way) < 0.35 * far;
                age > 15
                    && (far < 1.3
                        || (me.velocity.dot(way) > 9.0 && bends)
                        || left.dot(way) < -0.2 * far
                        || age > 75)
            });
            if missed || done {
                self.web = None;
                // Often it flies on for a moment and looks where it lands.
                let coasts = if dice.chance(0.5) { 70.0 } else { 30.0 };
                self.next_web = now + 6 + (dice.roll() * coasts * (2.0 - wants)) as u32;
            } else {
                input.web = steps;
                input.buttons |= Buttons::WEB;
                return input;
            }
        }
        if wants > 0.0 && now >= self.next_web {
            match self.anchor(me, ground, way, dice).filter(|_| dice.chance(wants)) {
                Some(steps) => {
                    self.web = Some((steps, now));
                    input.web = steps;
                    input.buttons |= Buttons::WEB;
                }
                None => self.next_web = now + 10,
            }
        }
        input
    }

    /// The best thing to web to, out of 28 directions around it.
    fn anchor(&self, me: &SpiderView, ground: &Ground, way: Vec2, dice: &mut Dice) -> Option<u16> {
        const LOOKS: u16 = 28;
        let first = dice.below(AIM_STEPS);
        let mut best: Option<(f32, u16)> = None;
        for i in 0..LOOKS {
            let steps = (first + i * AIM_STEPS / LOOKS) % AIM_STEPS;
            let look = direction(steps);
            let Some(far) = ground.ray(me.at, look, me.web_range - 0.5) else { continue };
            // Webs go through lava, and one that does pulls it right in.
            if far < 2.5 || ground.above_lava(me.at + look * (far - 0.6)) < 1.2 {
                continue;
            }
            let score = look.dot(way) * (0.5 + 0.5 * (far / 9.0).min(1.0))
                + 0.4 * look.y
                + 0.35 * (far / 14.0).min(1.0)
                + 0.4 * dice.roll();
            if best.is_none_or(|(most, _)| score > most) {
                best = Some((score, steps));
            }
        }
        let straight = || ground.ray(me.at, way, me.web_range - 0.5).is_some_and(|far| far > 2.0);
        if self.tight && straight() {
            best = Some((0.0, toward(way)));
        }
        // Its thumb is a bit off here, too.
        let off = ((dice.roll() + dice.roll() - 1.0) * 20.0) as i32;
        best.map(|(_, steps)| (i32::from(steps) + off).rem_euclid(i32::from(AIM_STEPS)) as u16)
    }
}

/// A place 12 to 30 meters from here where a spider fits.
fn somewhere(at: Vec2, ground: &Ground, dice: &mut Dice) -> Vec2 {
    let inside = ground.room / 2.0 - 2.0;
    let place =
        |dice: &mut Dice| at + direction(dice.below(AIM_STEPS)) * (12.0 + 18.0 * dice.roll());
    let fits = |place: &Vec2| place.abs().cmplt(inside).all() && ground.gap(*place) > 0.8;
    (0..12).map(|_| place(dice)).find(fits).unwrap_or(Vec2::ZERO)
}
