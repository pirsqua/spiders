//! Bots for people to fight against. They press the same buttons as a person, see the
//! others a moment late and don't aim perfectly. How much of that is in
//! `data/bots.toml`. The bots in `bots.rs` are for tests, and for the fight behind the
//! menu.

mod skill;

use crate::bots::Bot;
use sim::{AIM_STEPS, FRAMES_PER_SECOND, Input, Sim, SolidView, SpiderView, View};
pub use skill::{FILE, Skill, Skills};
use std::collections::VecDeque;

/// Somebody to fight against, for one seat and one match.
pub struct Rival {
    skill: Skill,
    bot: Bot,
    dice: Dice,
    solids: Vec<SolidView>,
    /// What it saw last, the oldest first. It acts on that one.
    seen: VecDeque<View>,
    /// How far off its thumb is right now, in steps of the aim.
    shake: f32,
}

/// Random numbers that only depend on the seed.
struct Dice(u64);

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
}

impl Rival {
    /// `seed` should be another one for every bot in a match.
    pub fn new(skill: &Skill, sim: &Sim, seed: u64) -> Self {
        Rival {
            skill: skill.clone(),
            bot: Bot::new(seed),
            dice: Dice::new(seed),
            solids: sim.solids(),
            seen: VecDeque::new(),
            shake: 0.0,
        }
    }

    /// From now on it's that good. The file has changed.
    pub fn learn(&mut self, skill: &Skill) {
        self.skill = skill.clone();
    }

    pub fn skill(&self) -> &str {
        &self.skill.name
    }

    /// What it presses in the next frame. `now` is the match as it is, and has to come
    /// for every frame.
    pub fn next(&mut self, now: &View, player: usize) -> Input {
        let late = (self.skill.reaction * FRAMES_PER_SECOND as f32) as usize;
        if self.seen.back().is_some_and(|last| last.round != now.round) {
            self.seen.clear();
        }
        self.seen.push_back(now.clone());
        while self.seen.len() > late + 1 {
            self.seen.pop_front();
        }
        let view = self.as_it_seems(now, player);
        let mut input = self.bot.next(&view, &self.solids, player);
        input.aim = self.shaken(input.aim);
        input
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
    use sim::{EventKind, MatchConfig, Mode, PlayerSetup};
    use std::path::Path;

    fn skills() -> Skills {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/bots.toml");
        Skills::read(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// A match between these, in seat order. Returns who won each round.
    fn fight(names: &[&str], seed: u64, seconds: u32) -> (Vec<Option<usize>>, u64) {
        let data = crate::data::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../data")));
        let config = MatchConfig {
            seed,
            mode: Mode::Versus,
            map: crate::data::MAP.into(),
            players: names.iter().map(|_| PlayerSetup::new("basic")).collect(),
            modifiers: Vec::new(),
            wins_needed: Some(10),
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
                .map(|(player, rival)| rival.next(&view, player))
                .collect();
            sim.step(&inputs);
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
            let (rounds, hash) = fight(names, 3, 90);
            assert!(!rounds.is_empty(), "{names:?}");
            assert_eq!(fight(names, 3, 90), (rounds, hash));
        }
    }
}
