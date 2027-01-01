//! Bots for people to fight against. They press the same buttons as a person, see the
//! others a moment late and don't aim perfectly. How good they are is in
//! `data/bots.toml`. The bots in `bots.rs` are for tests, and for the fight behind the
//! menu.
//!
//! `legs.rs` is how they get around, `sword.rs` how they fight, `ground.rs` what they
//! know about the map, and `skill.rs` reads the file. Here it all comes together, with
//! guns and grenades.

mod ahead;
mod ground;
mod legs;
mod skill;
mod sword;

use crate::bots::{best_distance, blast_near, lead, lob, wanted_item, would_hit};
use ground::Ground;
use legs::{Goal, Legs};
use sim::{AIM_STEPS, Buttons, FRAMES_PER_SECOND, Input, ItemKind, Phase, Sim};
use sim::{SpiderView, Vec2, View};
pub use skill::{FILE, Skill, Skills};
use std::collections::VecDeque;
use sword::{Fight, Sword, guards, reach};

/// From so many seconds over its patience on, a bot dares everything.
const ALL_IN: f32 = 20.0;

/// Somebody to fight against, for one seat and one match.
pub struct Rival {
    skill: Skill,
    dice: Dice,
    ground: Ground,
    legs: Legs,
    sword: Sword,
    /// What it saw last, the oldest first. It acts on that one.
    seen: VecDeque<View>,
    /// The first frame of the fight in this round.
    began: Option<u32>,
    /// How far off its thumb is right now, in steps of the aim.
    shake: f32,
    /// The weapon that lies around and that it noticed, and whether it wants it.
    eye: Option<(usize, bool)>,
    /// With empty hands, it calls its weapon back in this frame.
    calls: Option<u32>,
    /// It stands there and thinks from then on, until then.
    hesitates: (u32, u32),
    /// Where it aimed last.
    aim: u16,
}

/// Random numbers that only depend on the seed.
pub struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Dice((seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5851_f42d_4c95_7f2d) | 1)
    }

    /// From 0 to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Yes, this often: 0 is never and 1 is always.
    fn chance(&mut self, often: f32) -> bool {
        self.roll() < often
    }

    fn below(&mut self, end: u16) -> u16 {
        (self.roll() * f32::from(end)) as u16
    }
}

/// A direction in steps of the aim, whatever its length.
fn toward(way: Vec2) -> u16 {
    Input::steps(way.normalize_or_zero(), 0)
}

/// The other way around. It's the sim's own sine.
fn direction(steps: u16) -> Vec2 {
    Input { aim: steps, ..Input::default() }.aim_direction()
}

/// From one direction to another, the short way, in steps.
fn turn(from: f32, to: f32) -> f32 {
    let whole = f32::from(AIM_STEPS);
    (to - from + whole / 2.0).rem_euclid(whole) - whole / 2.0
}

impl Rival {
    /// `seed` should be another one for every bot in a match.
    pub fn new(skill: &Skill, sim: &Sim, seed: u64) -> Self {
        let mut dice = Dice::new(seed);
        Rival {
            skill: skill.clone(),
            ground: Ground::new(sim),
            legs: Legs::new(0),
            sword: Sword::new(&mut dice, 0),
            dice,
            seen: VecDeque::new(),
            began: None,
            shake: 0.0,
            eye: None,
            calls: None,
            hesitates: (0, 0),
            aim: AIM_STEPS / 4,
        }
    }

    /// From now on it's that good. The file has changed.
    pub fn learn(&mut self, skill: &Skill) {
        self.skill = skill.clone();
    }

    pub fn skill(&self) -> &str {
        &self.skill.name
    }

    /// What it presses in the next frame. `now` is what `sim` shows, and has to come for
    /// every frame.
    pub fn next(&mut self, sim: &Sim, now: &View, player: usize) -> Input {
        let late = (self.skill.reaction * FRAMES_PER_SECOND as f32) as usize;
        if self.seen.back().is_some_and(|last| last.round != now.round) {
            if !self.ground.is_of(sim) {
                self.ground = Ground::new(sim);
            }
            self.seen.clear();
            self.began = None;
            self.legs = Legs::new(now.frame);
            self.sword = Sword::new(&mut self.dice, now.frame);
            self.hesitates = (now.frame, now.frame);
        }
        if now.phase == Phase::Fight {
            self.began.get_or_insert(now.frame);
        }
        self.seen.push_back(now.clone());
        while self.seen.len() > late + 1 {
            self.seen.pop_front();
        }
        let view = self.as_it_seems(now, player);
        let input = match self.stands_there(now, player) {
            true => Input { aim: self.aim, ..Input::default() },
            false => self.decide(&view, player),
        };
        self.aim = input.aim;
        Input { aim: self.shaken(input.aim), ..input }
    }

    /// Every few seconds, when its legs are on something, it stops for a moment and its
    /// sword stays where it is. That's the best chance to get it.
    fn stands_there(&mut self, now: &View, player: usize) -> bool {
        const PER_SECOND: f32 = FRAMES_PER_SECOND as f32;
        let frame = now.frame;
        let (from, until) = self.hesitates;
        if frame < from || now.phase != Phase::Fight {
            return false;
        }
        if frame < until {
            return true;
        }
        if until > from {
            let next = frame + ((1.0 + 2.0 * self.dice.roll()) * PER_SECOND) as u32;
            self.hesitates = (next, next);
            return false;
        }
        let me = now.players[player].spider.map(|mine| &now.spiders[mine]);
        if me.is_some_and(|me| me.grip.is_some() && me.web.is_none() && me.blade.charge == 0.0) {
            let long = self.skill.hesitates * (0.5 + self.dice.roll());
            self.hesitates = (frame, frame + (long * PER_SECOND) as u32);
        }
        false
    }

    /// How much it dares. That grows when a round drags on, or two with guns would keep
    /// away from each other forever.
    fn bold(&self, now: u32) -> f32 {
        let Skill { bold, patience, .. } = self.skill;
        let fights = self.began.map_or(0, |began| now - began) as f32 / FRAMES_PER_SECOND as f32;
        let share = ((fights - patience) / ALL_IN).clamp(0.0, 1.0);
        bold + (1.0 - bold) * share
    }

    fn decide(&mut self, view: &View, player: usize) -> Input {
        let now = view.frame;
        let up = Input { aim: AIM_STEPS / 4, ..Input::default() };
        let mine = view.players[player].spider;
        let Some(me) = mine.map(|mine| &view.spiders[mine]).filter(|me| !me.limp) else {
            return up;
        };
        let others = view.spiders.iter().enumerate();
        let others = others.filter(|(i, spider)| Some(*i) != mine && !spider.limp);
        let far = |spider: &SpiderView| (spider.at - me.at).length();
        let other = others.map(|(_, spider)| spider).min_by(|a, b| far(a).total_cmp(&far(b)));
        if let Phase::GetReady { .. } = view.phase {
            return other.map_or(up, |other| Input { aim: toward(other.at - me.at), ..up });
        }
        let Some(other) = other.filter(|_| view.phase == Phase::Fight) else {
            // It has won. It holds its weapon up, hops a bit and keeps out of the lava.
            let (ground, dice, bold) = (&mut self.ground, &mut self.dice, self.skill.bold);
            let stays = Goal::Fetch(me.at);
            return self.legs.next(me, stays, up, &[], bold, now, ground, &self.skill, dice);
        };

        let bold = self.bold(now);
        let impatience = self.skill.impatience(bold);
        let is_clear = self.ground.clear(me.at, other.at);
        let fight = Fight { me, other, now, is_clear, bold, impatience };
        let (goal, mut hands) = match me.blade.kind {
            _ if !me.blade.armed => (Goal::Flee(other.at), self.empty_hands(me, other, now)),
            ItemKind::Sword | ItemKind::Spear => {
                self.calls = None;
                let hands = self.sword.next(&fight, &self.skill, &mut self.dice);
                let near = reach(other) + self.sword.room;
                let goal = match self.sword.goes_in {
                    true => Goal::Strike(other.at),
                    false => Goal::Guard { other: other.at, points: guards(other), near },
                };
                (goal, hands)
            }
            kind => {
                let (near, distant) = best_distance(kind).unwrap_or((6.0, 12.0));
                // Once it has lost its patience, it comes as close as with a sword.
                let closer = 1.0 - 0.7 * impatience;
                let goal = Goal::Shoot(other.at, near * closer, distant * closer);
                (goal, self.shoot(view, &fight))
            }
        };
        let goal = match self.wanted(view, me, far(other)) {
            _ if let Some(away) = blast_near(view, me) => Goal::Flee(me.at - away),
            Some(item) => {
                let at = view.items[item].blade.handle;
                if at.distance(me.at) < 1.5 && now.is_multiple_of(4) {
                    hands.buttons |= Buttons::GRAB;
                }
                Goal::Fetch(at)
            }
            None => goal,
        };
        let others = view.spiders.iter().enumerate();
        let others = others.filter(|(i, spider)| Some(*i) != mine && !spider.limp);
        let others: Vec<&SpiderView> = others.map(|(_, spider)| spider).collect();
        let (ground, dice) = (&mut self.ground, &mut self.dice);
        self.legs.next(me, goal, hands, &others, bold, now, ground, &self.skill, dice)
    }

    /// It calls its weapon back after a moment, and until then it keeps its arm up.
    fn empty_hands(&mut self, me: &SpiderView, other: &SpiderView, now: u32) -> Input {
        let wait = (self.skill.reaction + 0.15 + 0.4 * self.dice.roll()) * 60.0;
        let calls = *self.calls.get_or_insert(now + wait as u32);
        let mut hands = Input { aim: toward(other.at - me.at), ..Input::default() };
        if now >= calls {
            hands.buttons = Buttons::GRAB;
            self.calls = None;
        }
        hands
    }

    /// Something that lies around and that it goes for. It makes up its mind once for
    /// each of them.
    fn wanted(&mut self, view: &View, me: &SpiderView, fight: f32) -> Option<usize> {
        let item = wanted_item(view, me, fight)?;
        if self.eye.is_none_or(|(known, _)| known != item) {
            self.eye = Some((item, self.dice.chance(self.skill.guns)));
        }
        let wants = self.eye.is_some_and(|(_, wants)| wants) || !me.blade.armed;
        wants.then_some(item)
    }

    /// With a pistol, a shotgun or a grenade in its hand.
    fn shoot(&mut self, view: &View, fight: &Fight) -> Input {
        let Fight { me, other, now, .. } = *fight;
        if me.blade.kind == ItemKind::Grenade {
            let (way, is_clear) = lob(me, other, self.ground.solids());
            let blade = (me.blade.tip - me.blade.handle).normalize_or_zero();
            let is_aimed = blade.dot(way.normalize_or_zero()) > 0.985;
            let in_range = (4.0..13.0).contains(&(other.at - me.at).length());
            let runs_out = me.blade.fuse.is_some_and(|left| left < 1.2);
            let throws = runs_out || is_aimed && is_clear && in_range;
            let buttons = if throws { Buttons::THROW } else { 0 };
            return Input { aim: toward(way), buttons, ..Input::default() };
        }
        // A shot sets off a grenade at once. Who knows that shoots at one that lies next
        // to somebody, if it's far enough away itself.
        let bomb = view.items.iter().map(|item| (item.blade.handle + item.blade.tip) / 2.0);
        let bomb = bomb.zip(&view.items).find(|(at, item)| {
            let is_grenade = item.blade.kind == ItemKind::Grenade && !item.gone;
            let is_right = at.distance(other.at) < 3.5 && at.distance(me.at) > 6.5;
            is_grenade && is_right && self.ground.clear(me.blade.tip, *at)
        });
        let bomb = bomb.filter(|_| self.skill.guns >= 0.8).map(|(at, _)| SpiderView {
            at,
            velocity: Vec2::ZERO,
            ..other.clone()
        });
        let target = bomb.as_ref().unwrap_or(other);
        let way = lead(me, target);
        let fires = would_hit(me, target, way, self.ground.solids()) && now.is_multiple_of(2);
        let buttons = if fires { Buttons::USE } else { 0 };
        Input { aim: toward(way), buttons, ..Input::default() }
    }

    /// The match with everybody else where they were a moment ago. Itself it knows as it
    /// is now, and who's down is easy to see.
    fn as_it_seems(&self, now: &View, player: usize) -> View {
        let mut view = now.clone();
        let me = now.players[player].spider;
        let Some(old) = self.seen.front() else { return view };
        let seconds = (now.frame - old.frame) as f32 / FRAMES_PER_SECOND as f32;
        for (i, (spider, old)) in view.spiders.iter_mut().zip(&old.spiders).enumerate() {
            if Some(i) != me {
                let limp = spider.limp;
                // It goes on in the same direction, as well as one can guess.
                let way = old.velocity * seconds;
                *spider = SpiderView { at: old.at + way, limp, ..old.clone() };
                spider.blade.handle += way;
                spider.blade.tip += way;
            }
        }
        // The same for weapons. They keep their places in the list, and new ones come last.
        for (item, old) in view.items.iter_mut().zip(&old.items) {
            if item.holder == me || item.gone {
                continue;
            }
            if old.holder == item.holder {
                let way = old.velocity * seconds;
                item.blade = old.blade;
                item.blade.handle += way;
                item.blade.tip += way;
            }
        }
        view
    }

    /// The same aim with a thumb that's a bit off. The error wanders, with a new one
    /// about every 0.3 seconds.
    fn shaken(&mut self, aim: u16) -> u16 {
        const KEEPS: f32 = 0.945;
        /// The square root of 1 - KEEPS * KEEPS.
        const ADDS: f32 = 0.327;
        let steps = f32::from(AIM_STEPS);
        let usual = self.skill.aim_error / 360.0 * steps;
        let roll = (0..3).map(|_| self.dice.roll() * 2.0 - 1.0).sum::<f32>();
        self.shake = self.shake * KEEPS + roll * usual * ADDS;
        (f32::from(aim) + self.shake).round().rem_euclid(steps) as u16 % AIM_STEPS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{EventKind, MatchConfig, PlayerSetup};
    use std::path::Path;

    fn skills() -> Skills {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/bots.toml");
        Skills::read(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// A match between these, in seat order. Returns who won each round.
    fn fight(names: &[&str], maps: &[&str], seed: u64, seconds: u32) -> (Vec<Option<usize>>, u64) {
        let data = crate::data::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../data")));
        let config = MatchConfig {
            wins_needed: Some(10),
            maps: maps.iter().map(|map| map.to_string()).collect(),
            ..MatchConfig::new(
                crate::data::MAP,
                names.iter().map(|_| PlayerSetup::new("basic")).collect(),
                seed,
            )
        };
        let mut sim = Sim::new(&config, &data.unwrap()).unwrap();
        let skills = skills();
        let rival = |(seat, name): (usize, &&str)| {
            Rival::new(skills.called(name).unwrap(), &sim, seed * 10 + seat as u64)
        };
        let mut rivals: Vec<Rival> = names.iter().enumerate().map(rival).collect();
        let mut rounds = Vec::new();
        for _ in 0..seconds * FRAMES_PER_SECOND {
            let view = sim.view();
            let inputs: Vec<Input> = rivals
                .iter_mut()
                .enumerate()
                .map(|(player, rival)| rival.next(&sim, &view, player))
                .collect();
            sim.step(&inputs);
            if sim.view().round == view.round {
                assert!(rivals.iter().all(|rival| rival.ground.is_of(&sim)));
            }
            rounds.extend(sim.events().iter().filter_map(|event| match event.kind {
                EventKind::RoundOver { winner } => Some(winner),
                _ => None,
            }));
        }
        (rounds, sim.hash())
    }

    #[test]
    fn they_finish_rounds_and_the_same_seed_gives_the_same_match() {
        for names in [&["Easy", "Easy"][..], &["Hard", "Normal", "Easy", "Hard"]] {
            let (rounds, hash) = fight(names, &[crate::data::MAP], 3, 90);
            assert!(!rounds.is_empty(), "{names:?}");
            assert_eq!(fight(names, &[crate::data::MAP], 3, 90), (rounds, hash));
        }
    }

    #[test]
    fn they_find_their_way_when_the_map_changes() {
        let (rounds, _) = fight(&["Hard", "Hard", "Normal"], &["bridge", "switchback"], 5, 120);
        assert!(rounds.len() >= 4, "only {rounds:?}");
    }
}
