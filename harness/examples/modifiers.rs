//! Lets bots try the match modifiers, to see what each one does to a fight and
//! whether anything breaks. Good to run after writing a new one:
//!
//! ```text
//! cargo run -p harness --release --example modifiers
//! cargo run -p harness --release --example modifiers -- matches=12 only=dust,overgrown pairs
//! ```
//!
//! One line for each modifier on each level, one for the normal game, and one for all
//! of them at once. With `pairs`, also one for every two of them. The bots
//! change their swords from match to match, and play with 2, 3 and 4 on every map.

use harness::bots::Bot;
use harness::data::{self, spider_with};
use sim::{
    EventKind, FRAMES_PER_SECOND, GameData, Level, MatchConfig, Mode, ModifierPick, Phase,
    PlayerSetup, Sim, SpiderView, Vec2,
};
use std::path::Path;

/// A match that takes longer than this counts as one that never ends.
const LONGEST: u32 = 20 * 60 * FRAMES_PER_SECOND;

const SWORDS: [&str; 3] = ["regular", "short", "long"];

fn main() -> Result<(), String> {
    let (mut matches, mut only, mut pairs) = (4usize, String::new(), false);
    for word in std::env::args().skip(1) {
        match word.split_once('=') {
            Some(("matches", number)) => matches = number.parse().map_err(|_| "matches=NUMBER")?,
            Some(("only", names)) => only = names.into(),
            None if word == "pairs" => pairs = true,
            _ => return Err("modifiers [matches=4] [only=NAME,NAME] [pairs]".into()),
        }
    }
    let data = data::read(Path::new("data"))?;
    let is_wanted = |id: &str| only.is_empty() || only.split(',').any(|it| it == id);
    let ids: Vec<&String> = data.modifiers.keys().filter(|id| is_wanted(id)).collect();
    let pick = |id: &&String, level| ModifierPick { modifier: id.to_string(), level };

    let mut mixes = vec![("nothing".to_string(), Vec::new())];
    for id in &ids {
        mixes.push((id.to_string(), vec![pick(id, Level::Normal)]));
        mixes.push((format!("{id}, strong"), vec![pick(id, Level::Strong)]));
    }
    if pairs {
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                let both = [a, b].map(|id| pick(id, Level::Strong)).to_vec();
                mixes.push((format!("{a} + {b}"), both));
            }
        }
    }
    if ids.len() > 1 {
        let all = ids.iter().map(|id| pick(id, Level::Strong)).collect();
        mixes.push(("all, strong".into(), all));
    }

    println!(
        "{:26}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}",
        "",
        "rounds",
        "middle",
        "longst",
        "early%",
        "lava%",
        "clash",
        "hits",
        "speed",
        "missed",
        "apart",
        "stuck"
    );
    // One thread for each mix, but only as many at a time as the computer can take.
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    for some in mixes.chunks(threads) {
        let results: Vec<Result<Sums, String>> = std::thread::scope(|scope| {
            let run = |(_, picks): &(String, Vec<ModifierPick>)| {
                let (picks, data) = (picks.clone(), &data);
                scope.spawn(move || play_all(matches, &picks, data))
            };
            let threads: Vec<_> = some.iter().map(run).collect();
            threads.into_iter().map(|it| it.join().expect("a match crashed")).collect()
        });
        for ((name, _), sums) in some.iter().zip(results) {
            sums?.print(name);
        }
    }
    println!(
        "\n\
         middle, longst   seconds that a round takes\n\
         early%           knockouts in the first second of a fight\n\
         clash, hits      clashes and knockouts by a blade, a minute\n\
         speed            of a spider in m/s, in the middle of all moments\n\
         missed           a fast blade went through a spider that stayed, for 1000 hits\n\
         apart            the most that a blade was away from its spider's hand, in cm\n\
         stuck            spiders that hung in one place for 10 seconds, for 100 rounds"
    );
    Ok(())
}

fn play_all(matches: usize, picks: &[ModifierPick], data: &GameData) -> Result<Sums, String> {
    let mut sums = Sums::default();
    for number in 0..matches {
        for players in 2..=4 {
            for map in data.maps.keys() {
                let sword = |seat| SWORDS[(seat + number) % SWORDS.len()];
                let player = |seat| PlayerSetup::new(spider_with(sword(seat)));
                let config = MatchConfig {
                    seed: number as u64 + 1,
                    mode: Mode::Versus,
                    map: map.clone(),
                    players: (0..players).map(player).collect(),
                    modifiers: picks.to_vec(),
                    wins_needed: None,
                };
                play(&config, data, &mut sums)?;
            }
        }
    }
    Ok(sums)
}

#[derive(Default)]
struct Sums {
    rounds: Vec<f32>,
    /// Seconds of fighting.
    time: f32,
    knockouts: usize,
    early: usize,
    lava: usize,
    clashes: usize,
    hits: usize,
    missed: usize,
    speeds: Vec<f32>,
    apart: f32,
    stuck: usize,
}

impl Sums {
    fn print(mut self, name: &str) {
        self.rounds.sort_by(f32::total_cmp);
        self.speeds.sort_by(f32::total_cmp);
        let middle = |all: &[f32]| all.get(all.len() / 2).copied().unwrap_or(0.0);
        let share = |part: usize, whole: usize| part as f32 / whole.max(1) as f32;
        let a_minute = |count: usize| count as f32 / self.time * 60.0;
        println!(
            "{name:26}{:7}{:7.1}{:7.1}{:7.1}{:7.1}{:7.1}{:7.1}{:7.1}{:7.1}{:7.1}{:7.1}",
            self.rounds.len(),
            middle(&self.rounds),
            self.rounds.last().copied().unwrap_or(0.0),
            100.0 * share(self.early, self.knockouts),
            100.0 * share(self.lava, self.knockouts),
            a_minute(self.clashes),
            a_minute(self.hits),
            middle(&self.speeds),
            1000.0 * share(self.missed, self.hits),
            100.0 * self.apart,
            100.0 * share(self.stuck, self.rounds.len()),
        );
    }
}

/// How far a point is from the line between the ends of a blade, and how far along
/// that line it's closest.
fn from_blade(at: Vec2, [handle, tip]: [Vec2; 2]) -> (f32, f32) {
    let along = tip - handle;
    let share = ((at - handle).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    (at.distance(handle + along * share), share)
}

fn ends(spider: &SpiderView) -> [Vec2; 2] {
    [spider.blade.handle, spider.blade.tip]
}

fn play(config: &MatchConfig, data: &GameData, sums: &mut Sums) -> Result<(), String> {
    let mut sim = Sim::new(config, data).map_err(|error| error.to_string())?;
    let solids = sim.solids();
    let players = config.players.len();
    let mut bots: Vec<Bot> =
        (1..=players as u64).map(|i| Bot::new(config.seed * 1000 + i)).collect();
    // No modifier changes how far the hand is out, or this would have to know.
    let hold = data.spiders[&config.players[0].spider].feel.blade.hold;
    let mut fought = 0;
    let mut before = sim.view();
    // Where everybody hangs, and for how long.
    let mut hangs = vec![(Vec2::ZERO, 0u32); players];
    // Who was gone through by a fast blade, and how many frames ago.
    let mut doubts: Vec<(usize, u32)> = Vec::new();
    loop {
        let view = sim.view();
        let inputs: Vec<_> = (bots.iter_mut().enumerate())
            .map(|(player, bot)| bot.next(&view, &solids, player))
            .collect();
        sim.step(&inputs);
        let view = sim.view();
        if sim.frame() > LONGEST {
            println!("NO END: {config:?}");
            return Ok(());
        }
        for spider in &view.spiders {
            if !(spider.at.is_finite() && spider.blade.tip.is_finite()) {
                return Err(format!("Not a number in frame {}: {config:?}", sim.frame()));
            }
            if !spider.limp {
                sums.apart = sums.apart.max((spider.at.distance(spider.blade.handle) - hold).abs());
            }
        }
        for event in sim.events() {
            match event.kind {
                EventKind::RoundStarted { .. } => (fought, doubts) = (0, Vec::new()),
                EventKind::KnockedOut { spider, by, burnt } => {
                    sums.knockouts += 1;
                    sums.early += usize::from(fought < FRAMES_PER_SECOND);
                    sums.lava += usize::from(burnt);
                    sums.hits += usize::from(by.is_some());
                    doubts.retain(|(other, _)| *other != spider);
                }
                EventKind::Clash { .. } => sums.clashes += 1,
                EventKind::RoundOver { .. } => {
                    sums.rounds.push(fought as f32 / FRAMES_PER_SECOND as f32);
                }
                _ => {}
            }
        }
        if let Phase::MatchOver { .. } = view.phase {
            return Ok(());
        }
        if view.phase == Phase::Fight {
            fought += 1;
            sums.time += 1.0 / FRAMES_PER_SECOND as f32;
            for (i, spider) in view.spiders.iter().enumerate().filter(|(_, it)| !it.limp) {
                if fought % 10 == 0 {
                    sums.speeds.push(spider.velocity.length());
                }
                let hang = &mut hangs[i];
                *hang = if spider.at.distance(hang.0) < 1.0 {
                    (hang.0, hang.1 + 1)
                } else {
                    (spider.at, 0)
                };
                sums.stuck += usize::from(hang.1 == 10 * FRAMES_PER_SECOND);
                if before.round != view.round {
                    continue;
                }
                for (j, other) in
                    view.spiders.iter().enumerate().filter(|(j, it)| *j != i && !it.limp)
                {
                    // Which side of the blade the spider is on, before and now.
                    let old = &before.spiders[j];
                    let (gap, share) = from_blade(spider.at, ends(other));
                    let (gap_before, _) = from_blade(before.spiders[i].at, ends(old));
                    let side =
                        |at: Vec2, [handle, tip]: [Vec2; 2]| (tip - handle).perp_dot(at - handle);
                    let went_through =
                        side(spider.at, ends(other)) * side(before.spiders[i].at, ends(old)) < 0.0;
                    let now = other.blade.handle.lerp(other.blade.tip, share);
                    let then = old.blade.handle.lerp(old.blade.tip, share);
                    let speed = (now - then).length() * FRAMES_PER_SECOND as f32;
                    let is_close = gap.max(gap_before) < 1.0 && share > 0.02 && share < 0.98;
                    if went_through && is_close && speed > 10.0 {
                        doubts.push((i, 0));
                    }
                }
            }
            // Whoever still stands a moment later wasn't hit.
            doubts.iter_mut().for_each(|(_, age)| *age += 1);
            sums.missed += doubts.iter().filter(|(_, age)| *age == 4).count();
            doubts.retain(|(_, age)| *age < 4);
        }
        before = view;
    }
}
