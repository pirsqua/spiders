//! How long a frame takes, and the worst thing that online play asks for: going back and
//! playing 8 frames again, with a copy and a hash of each. Once with swords only, and once
//! with every weapon and every modifier on strong. Last comes what the computer's own bots
//! think for, in a fight of one person and three of the hardest. Nothing else should be running.
//!
//! ```text
//! cargo run -p harness --release --example speed
//! cargo run -p harness --release --example speed -- minutes=30
//! ```
//!
//! With `minutes` somebody practices alone for that long with many weapons, in one single
//! round. That shows whether a round gets slower the longer it takes.

use harness::bots::Bot;
use harness::data;
use harness::rivals::{Rival, Skills};
use sim::{Buttons, FRAMES_PER_SECOND, GameData, Input, Level, MatchConfig, ModifierPick, Often};
use sim::{PlayerSetup, Sim, WeaponPicks};
use std::path::Path;
use std::time::Instant;

/// As many as net/src/settings.rs lets the others be behind.
const AGAIN: u32 = 8;

fn main() -> Result<(), String> {
    let data = data::read(Path::new("data"))?;
    let minutes = std::env::args().nth(1).and_then(|it| it.strip_prefix("minutes=")?.parse().ok());
    println!("milliseconds: middle, 99 of 100, worst");
    match minutes {
        Some(minutes) => alone(&data, minutes),
        None => {
            for players in [2, 4, 8] {
                fight(&data, players, false);
                fight(&data, players, true);
            }
            against_bots(&data)?;
        }
    }
    Ok(())
}

fn config(data: &GameData, players: usize, seed: u64, everything: bool) -> MatchConfig {
    let pick =
        |modifier: &String| ModifierPick { modifier: modifier.clone(), level: Level::Strong };
    let mut config = MatchConfig {
        maps: data.maps.keys().cloned().collect(),
        wins_needed: Some(10),
        weapons: WeaponPicks { often: Often::Never, off: Vec::new() },
        ..MatchConfig::new("", vec![PlayerSetup::new("basic"); players], seed)
    };
    if everything {
        config.weapons.often = Often::Many;
        config.modifiers = data.modifiers.keys().map(pick).collect();
    }
    config
}

fn fight(data: &GameData, players: usize, everything: bool) {
    let (mut step, mut save, mut hash, mut again) =
        (Times::new(), Times::new(), Times::new(), Times::new());
    for seed in 1..=3 {
        let mut sim = Sim::new(&config(data, players, seed, everything), data).expect("a setup");
        let mut bots: Vec<Bot> = (0..players as u64).map(|i| Bot::new(seed * 100 + i)).collect();
        for _ in 0..4000 {
            let (view, solids) = (sim.view(), sim.solids());
            let inputs: Vec<Input> =
                bots.iter_mut().enumerate().map(|(i, bot)| bot.next(&view, &solids, i)).collect();
            let copy = save.time(|| sim.save());
            hash.time(|| sim.hash());
            if sim.frame().is_multiple_of(5) {
                again.time(|| {
                    sim.load(&copy);
                    for _ in 0..AGAIN {
                        sim.step(&inputs);
                        std::hint::black_box((sim.save(), sim.hash()));
                    }
                });
                sim.load(&copy);
            }
            step.time(|| sim.step(&inputs));
        }
    }
    let what = if everything { "everything" } else { "swords only" };
    println!(
        "{players} spiders, {what}: frame {step}, copy {save}, hash {hash}, 8 frames again {again}"
    );
}

fn against_bots(data: &GameData) -> Result<(), String> {
    let skills = std::fs::read_to_string("data/bots.toml").map_err(|error| error.to_string())?;
    let skills = Skills::read(&skills)?;
    let hard = skills.called("Hard").ok_or("no Hard in bots.toml")?;
    let (mut think, mut step) = (Times::new(), Times::new());
    for seed in 1..=3 {
        let mut sim = Sim::new(&config(data, 4, seed, true), data).expect("a setup");
        let mut somebody = Bot::new(seed);
        let mut bots: Vec<Rival> = (1..4).map(|i| Rival::new(hard, &sim, seed * 100 + i)).collect();
        for _ in 0..8000 {
            let view = sim.view();
            let mut inputs = vec![somebody.next(&view, &sim.solids(), 0)];
            think.time(|| {
                let next = |(i, bot): (usize, &mut Rival)| bot.next(&sim, &view, i + 1);
                inputs.extend(bots.iter_mut().enumerate().map(next));
            });
            step.time(|| sim.step(&inputs));
        }
    }
    println!("somebody and 3 hard bots, everything: frame {step}, all bots think {think}");
    Ok(())
}

fn alone(data: &GameData, minutes: u32) {
    let mut sim = Sim::new(&config(data, 1, 1, true), data).expect("a setup");
    let mut bot = Bot::new(5);
    let mut again = Times::new();
    for frame in 1..=minutes * 60 * FRAMES_PER_SECOND {
        let mut input = bot.next(&sim.view(), &sim.solids(), 0);
        // It wastes everything it gets.
        match frame % 20 {
            0 => input.buttons |= Buttons::GRAB,
            4 | 8 | 12 => input.buttons |= Buttons::USE,
            16 => input.buttons |= Buttons::THROW,
            _ => {}
        }
        let copy = sim.save();
        if frame % 7 == 0 {
            again.time(|| {
                sim.load(&copy);
                (0..AGAIN).for_each(|_| {
                    sim.step(&[input]);
                    std::hint::black_box((sim.save(), sim.hash()));
                });
            });
            sim.load(&copy);
        }
        sim.step(&[input]);
        if frame % (minutes * 60 * FRAMES_PER_SECOND / 5).max(1) == 0 {
            let (things, bytes) = (sim.view().items.len(), sim.save().to_bytes().len());
            println!(
                "after {} minutes: round {}, {things} weapons, {bytes} bytes, 8 frames again {again}",
                frame / 60 / FRAMES_PER_SECOND,
                sim.view().round
            );
            again = Times::new();
        }
    }
}

struct Times(Vec<f64>);

impl Times {
    fn new() -> Self {
        Times(Vec::new())
    }

    fn time<T>(&mut self, work: impl FnOnce() -> T) -> T {
        let began = Instant::now();
        let result = work();
        self.0.push(began.elapsed().as_secs_f64() * 1000.0);
        result
    }
}

impl std::fmt::Display for Times {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut times = self.0.clone();
        times.sort_by(f64::total_cmp);
        let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
        write!(f, "{:.3} {:.3} {:.3}", at(0.5), at(0.99), at(1.0))
    }
}
