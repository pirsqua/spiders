//! Players that press buttons on their own. They only see what a person sees,
//! and the sim can't tell them from one. They also play the fight behind the
//! menu, so they shouldn't look too stupid.

use sim::{AIM_STEPS, Buttons, Input, Phase, SpiderView, Vec2, View};

/// How far away somebody is who's worth a leap, in meters.
const LEAP_FROM: f32 = 2.5;
const LEAP_TO: f32 = 9.0;

/// Goes for the nearest other spider, with some randomness. The same seed and
/// the same match always give the same inputs.
#[derive(Clone)]
pub struct Bot {
    random: u64,
    /// What it does until it thinks again, in this frame.
    plan: Input,
    until: u32,
    attack: Attack,
}

/// A leap takes three steps. All numbers are frames of the match.
#[derive(Clone, Copy)]
enum Attack {
    /// The next one isn't due before that.
    Later { from: u32 },
    /// Holds the button. It lets go once the blade is charged that far and
    /// points at the other one, or when it takes too long.
    Charging { wanted: f32, give_up: u32 },
    /// In the air, with the blade ahead.
    Leaping { until: u32 },
}

impl Bot {
    pub fn new(seed: u64) -> Self {
        let random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        Bot { random, plan: Input::default(), until: 0, attack: Attack::Later { from: 0 } }
    }

    /// A random number below `end`.
    fn below(&mut self, end: u32) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 32) as u32 % end
    }

    pub fn next(&mut self, view: &View, player: usize) -> Input {
        let me = view.players[player].spider.map(|spider| &view.spiders[spider]);
        let other = nearest(view, player);
        let way = me.zip(other).map_or(Vec2::X, |(me, other)| other.at - me.at);
        if view.frame >= self.until {
            self.think(way, view.frame);
        }
        let mut input = self.plan;
        input.aim = match (me, other) {
            (Some(me), Some(other)) => {
                let fights = view.phase == Phase::Fight;
                let holds = fights && self.charges(me, way, view.frame);
                input.buttons |= if holds { Buttons::USE } else { 0 };
                self.aim(me, other, view.frame)
            }
            _ => self.plan.aim,
        };
        input
    }

    fn think(&mut self, way: Vec2, now: u32) {
        self.until = now + 8 + self.below(40);
        let mut buttons = if self.below(3) == 0 { Buttons::JUMP } else { 0 };
        // Far away, a web is the fastest way. But it lets go now and then, or it
        // could hang on one behind a wall for the rest of the match.
        let is_far = way.length() > 5.0;
        if (is_far && self.below(5) > 0) || self.below(4) == 0 {
            buttons |= Buttons::WEB;
        }
        // Mostly up, and a bit towards the other one.
        let web = Vec2::new(way.x.signum() * self.below(10) as f32 / 10.0, 0.8);
        let walk = Vec2::new(way.x.signum(), way.y.signum() * 0.5);
        let walk = if self.below(6) == 0 { -walk } else { walk };
        self.plan = Input::new(walk, Input::steps(way, 0), Input::steps(web, 0), buttons);
    }

    /// Whether it holds the attack button in this frame.
    fn charges(&mut self, me: &SpiderView, way: Vec2, now: u32) -> bool {
        let far = way.length();
        match self.attack {
            Attack::Later { from } if now >= from && far < LEAP_TO + 3.0 => {
                let wanted = 0.4 + self.below(60) as f32 / 100.0;
                self.attack = Attack::Charging { wanted, give_up: now + 80 };
                true
            }
            Attack::Charging { wanted, give_up } => {
                let blade = me.blade.tip - me.blade.handle;
                // Within about 20 degrees.
                let is_on_target = blade.dot(way) > 0.94 * blade.length() * far;
                let is_near = far < LEAP_FROM && me.blade.charge > 0.25;
                let is_ready = is_near || me.blade.charge >= wanted && far < LEAP_TO;
                if is_ready && is_on_target || now >= give_up {
                    self.attack = Attack::Leaping { until: now + 18 };
                    return false;
                }
                true
            }
            Attack::Leaping { until } if now >= until => {
                self.attack = Attack::Later { from: now + 30 + self.below(120) };
                false
            }
            _ => false,
        }
    }

    fn aim(&self, me: &SpiderView, other: &SpiderView, now: u32) -> u16 {
        let way = other.at - me.at;
        let far = way.length();
        if !matches!(self.attack, Attack::Later { .. }) {
            // Where the other one will be when the blade gets there, and a bit
            // higher, because a leap falls like everything else.
            let seconds = far / 20.0;
            let there = way + (other.velocity - me.velocity * 0.5) * seconds;
            let there = there + Vec2::Y * far * far * 0.02;
            return Input::steps(there, self.plan.aim);
        }
        // The weapon waves past the other spider, to hit it with some speed. From
        // far away it only shows where it wants to go.
        let (turn, reach) = if far < 6.0 { (28, 512) } else { (6, 128) };
        let wave = (now * turn) % reach;
        let wave = wave.min(reach - wave) as u16;
        let straight = Input::steps(way, self.plan.aim) + AIM_STEPS;
        (straight - reach as u16 / 4 + wave) % AIM_STEPS
    }
}

/// The nearest spider that's still standing, besides this player's own.
fn nearest(view: &View, player: usize) -> Option<&SpiderView> {
    let me = view.players[player].spider?;
    let at = view.spiders[me].at;
    let others = view.spiders.iter().enumerate().filter(|(i, spider)| *i != me && !spider.limp);
    others
        .map(|(_, spider)| spider)
        .min_by(|a, b| (a.at - at).length().total_cmp(&(b.at - at).length()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{EventKind, MatchConfig, Mode, PlayerSetup, Sim};

    /// Whoever hangs around forever isn't much of an opponent.
    #[test]
    fn bots_leap_and_finish_their_matches() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../data");
        let data = crate::data::read(data.as_ref()).unwrap();
        for (players, seed) in [(2, 1), (2, 6), (3, 7), (4, 5)] {
            let setup = vec![PlayerSetup { spider: "basic".into() }; players];
            let config =
                MatchConfig { seed, mode: Mode::Versus, map: "first".into(), players: setup };
            let mut sim = Sim::new(&config, &data).unwrap();
            let mut bots: Vec<_> = (1..=players as u64).map(Bot::new).collect();
            let mut leaps = 0;
            while !matches!(sim.view().phase, Phase::MatchOver { .. }) {
                assert!(sim.frame() < 5 * 60 * 60, "{players} players, seed {seed}: no end");
                let view = sim.view();
                let bots = bots.iter_mut().enumerate();
                let inputs: Vec<_> = bots.map(|(player, bot)| bot.next(&view, player)).collect();
                sim.step(&inputs);
                // A tap also counts as a leap, but it's a very short one.
                let far = |kind| matches!(kind, EventKind::Leapt { power, .. } if power > 0.4);
                leaps += sim.events().iter().filter(|event| far(event.kind)).count();
            }
            assert!(leaps >= 5, "{players} players, seed {seed}: only {leaps} leaps");
        }
    }
}
