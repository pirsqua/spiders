//! How a bot fights with a sword or a spear.
//!
//! Whoever flies into a blade is out, also when that blade stands still. So the fight is
//! about where the swords point. Somebody who points at you is **guarded**: a good bot
//! stays out of their reach, goes around to where their sword isn't, and bats it aside.
//! Once it points elsewhere there's an **opening**, and the bot goes straight in with its
//! own sword ahead. How well it tells the two apart is its `care`.

use super::{Dice, Skill, direction, toward, turn};
use sim::{AIM_STEPS, Buttons, FRAMES_PER_SECOND, Input, SpiderView, Vec2};

/// Leaps from further away than this hit nothing, in meters.
const LEAP_TO: f32 = 9.5;
/// Whoever comes this fast needs no leap on top. Charging makes the sword shorter, and
/// that's the last thing they need.
const FAST: f32 = 13.0;
/// A throw hits somebody between these distances.
const THROW: std::ops::Range<f32> = 6.0..14.0;
/// How fast a thrown sword flies and falls, for aiming it.
const THROW_SPEED: f32 = 32.0;
const THROW_FALL: f32 = 20.0;
/// An eighth of a circle, in steps of the aim.
const EIGHTH: f32 = AIM_STEPS as f32 / 8.0;

/// A leap takes three steps. All numbers are frames of the match.
#[derive(Clone, Copy)]
enum Attack {
    /// The next one isn't due before that.
    Later { from: u32 },
    /// Holds the button. It lets go once the blade is charged that far and points at the
    /// other one, or when it takes too long.
    Charging { wanted: f32, give_up: u32 },
    /// In the air, with the blade ahead.
    Leaping { until: u32 },
    /// Aims a throw.
    Throwing { give_up: u32 },
}

pub struct Sword {
    /// Whether it goes in, and until when it sticks to that.
    pub goes_in: bool,
    until: u32,
    attack: Attack,
    /// On which side its swing is, 1 or -1, and since which frame.
    side: f32,
    turned: u32,
    /// How far to each side it swings when it bats at another sword, in steps.
    wide: f32,
    /// How far out of reach it likes to stay, in meters.
    pub room: f32,
}

/// What it sees of the one it fights.
pub struct Fight<'a> {
    pub me: &'a SpiderView,
    pub other: &'a SpiderView,
    pub now: u32,
    /// Nothing stands between the two.
    pub is_clear: bool,
    /// How much it dares right now, from 0 to 1, and how much of its patience is gone.
    pub bold: f32,
    pub impatience: f32,
}

/// How far somebody's weapon reaches from their middle, as it is without a charge.
pub fn reach(of: &SpiderView) -> f32 {
    if !of.blade.armed {
        return 0.0;
    }
    let blade = (of.blade.tip - of.blade.handle).length() / (1.0 - 0.65 * of.blade.charge);
    (of.blade.handle - of.at).length() + blade
}

impl Sword {
    pub fn new(dice: &mut Dice, now: u32) -> Self {
        Sword {
            goes_in: false,
            until: 0,
            // Nobody storms off in the first moment.
            attack: Attack::Later { from: now + 30 + (dice.roll() * 60.0) as u32 },
            side: 1.0,
            turned: 0,
            wide: EIGHTH * (0.5 + 0.8 * dice.roll()),
            room: 0.8 + 2.0 * dice.roll(),
        }
    }

    pub fn next(&mut self, fight: &Fight, skill: &Skill, dice: &mut Dice) -> Input {
        if fight.now >= self.until {
            self.make_up_its_mind(fight, skill, dice);
        }
        let buttons = self.attack(fight, skill, dice);
        Input { aim: self.aim(fight, skill), buttons, ..Input::default() }
    }

    fn make_up_its_mind(&mut self, fight: &Fight, skill: &Skill, dice: &mut Dice) {
        let Fight { me, other, now, bold, impatience, .. } = *fight;
        let knows = dice.chance(skill.care);
        self.goes_in = if knows {
            // How far their sword points past it, and how far it will have come around
            // until it gets there.
            let theirs = other.blade.tip - other.blade.handle;
            let off = turn(f32::from(toward(theirs)), f32::from(toward(me.at - other.at))).abs();
            let is_open = off > EIGHTH * (1.6 - bold) || !other.blade.armed;
            let is_longer = reach(me) > reach(other) + 0.8;
            is_open || is_longer && dice.chance(0.5) || dice.chance(0.5 * impatience)
        } else {
            dice.chance(0.25 + 0.5 * bold)
        };
        let long = if self.goes_in { 25.0 } else { 15.0 };
        self.until = now + 6 + (dice.roll() * long) as u32;
    }

    /// The buttons for leaps and throws in this frame.
    fn attack(&mut self, fight: &Fight, skill: &Skill, dice: &mut Dice) -> u16 {
        let Fight { me, other, now, is_clear, .. } = *fight;
        let way = other.at - me.at;
        let far = way.length();
        let blade = me.blade.tip - me.blade.handle;
        let points =
            |at: Vec2, closely: f32| blade.dot(at) > closely * blade.length() * at.length();
        match self.attack {
            Attack::Later { from } if now >= from && is_clear => {
                let is_guarded = !self.goes_in && far > reach(other) + 0.5;
                if THROW.contains(&far) && is_guarded && dice.chance(skill.throws) {
                    self.attack = Attack::Throwing { give_up: now + 50 };
                } else if self.goes_in && far < LEAP_TO + 2.0 && closing(me, other) < FAST {
                    let wanted = 0.3 + 0.6 * dice.roll();
                    self.attack = Attack::Charging { wanted, give_up: now + 80 };
                    return Buttons::USE;
                } else if is_guarded {
                    // Not now. It thinks about it again in a moment.
                    self.attack = Attack::Later { from: now + 20 };
                }
                0
            }
            Attack::Charging { wanted, give_up } => {
                let is_near = far < reach(me) + 1.0 && me.blade.charge > 0.25;
                let is_ready = is_near || me.blade.charge >= wanted && far < LEAP_TO;
                // Within about 15 degrees.
                if is_ready && points(way, 0.966) || now >= give_up {
                    self.attack = Attack::Leaping { until: now + 18 };
                    return 0;
                }
                Buttons::USE
            }
            Attack::Leaping { until } if now >= until => {
                self.attack = Attack::Later { from: now + skill.rest_for(dice) };
                0
            }
            Attack::Throwing { give_up } => {
                let hits = THROW.contains(&far) && is_clear && points(throw_at(me, other), 0.985);
                if hits || now >= give_up {
                    self.attack = Attack::Later { from: now + skill.rest_for(dice) };
                }
                if hits { Buttons::THROW } else { 0 }
            }
            _ => 0,
        }
    }

    fn aim(&mut self, fight: &Fight, skill: &Skill) -> u16 {
        let Fight { me, other, now, .. } = *fight;
        let way = other.at - me.at;
        let far = way.length();
        let closer = closing(me, other);
        match self.attack {
            Attack::Throwing { .. } => return toward(throw_at(me, other)),
            // A leap falls like everything else, so it starts a bit higher.
            Attack::Charging { .. } if closer < FAST => {
                let seconds = far / 20.0;
                let there = way + other.velocity * seconds;
                return toward(there + Vec2::Y * far * far * 0.02);
            }
            _ => {}
        }
        // Straight at them, where they are once the blade is there. That's how to go in,
        // and also what stops somebody who comes.
        let seconds = ((far - reach(me)) / closer.max(1.0)).clamp(0.0, 0.12);
        let straight = way + (other.velocity - me.velocity) * seconds;
        let blades_meet = far < reach(me) + reach(other) - 0.5;
        let bats = !self.goes_in && blades_meet && closer < 8.0 && other.blade.armed;
        if !bats || skill.swing < 0.05 {
            return toward(straight);
        }
        // Out of their reach, but not out of their sword's: back and forth across it. No
        // thumb does that more than about seven times a second.
        let middle = other.blade.handle.lerp(other.blade.tip, 0.7) - me.at;
        let target = f32::from(toward(middle)) + self.side * self.wide;
        let blade = f32::from(toward(me.blade.tip - me.blade.handle));
        let least = (8.0 / skill.swing) as u32;
        let is_there = turn(target, blade).abs() < 33.0;
        if now >= self.turned + least && (is_there || now >= self.turned + least + 20) {
            self.side = -self.side;
            self.turned = now;
        }
        target.round().rem_euclid(f32::from(AIM_STEPS)) as u16 % AIM_STEPS
    }
}

/// How fast the two get closer, in meters a second.
fn closing(me: &SpiderView, other: &SpiderView) -> f32 {
    (me.velocity - other.velocity).dot((other.at - me.at).normalize_or_zero())
}

/// Where somebody's sword points, as far as it will have turned towards `me` in a moment.
pub fn guards(other: &SpiderView) -> Vec2 {
    direction(toward(other.blade.tip - other.blade.handle))
}

/// Which way a throw has to go to meet the other one.
fn throw_at(me: &SpiderView, other: &SpiderView) -> Vec2 {
    let way = other.at - me.at;
    let seconds = way.length() / THROW_SPEED;
    way + (other.velocity - me.velocity) * seconds + Vec2::Y * THROW_FALL * seconds * seconds / 2.0
}

const _: () = assert!(FRAMES_PER_SECOND == 60, "the numbers of frames here are for 60 a second");
