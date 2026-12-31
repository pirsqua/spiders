//! Bots try out the pistol: how often somebody who starts with one beats a
//! sword, what happens to the shots, how far a shot throws the shooter, and
//! whether being close to where weapons appear decides rounds.
//!
//! ```text
//! cargo run -p harness --release --example pistol -- rounds=300
//! cargo run -p harness --release --example pistol -- rounds=300 speed=60 kick=8 wait=0.3
//! ```
//!
//! `speed=`, `kick=`, `wait=`, `shots=` and `bounces=` try other values for
//! `[pistol]` without changing the feel file.

use harness::bots::Bot;
use sim::{EventKind, FRAMES_PER_SECOND, GameData, MatchConfig, Mode, Phase, PlayerSetup, Sim};
use std::path::Path;

const MAP: &str = "bridge";

fn main() -> Result<(), String> {
    let mut rounds = 200;
    let mut changes: Vec<(String, String)> = Vec::new();
    for word in std::env::args().skip(1) {
        match word.split_once('=') {
            Some(("rounds", number)) => rounds = number.parse().map_err(|_| "rounds=NUMBER")?,
            Some((name, value)) => changes.push((name.into(), value.into())),
            None => return Err("pistol [rounds=200] [speed=42] [kick=12] ...".into()),
        }
    }
    let duel = data(&changes, false)?;
    println!("Starting with a pistol against a sword, {rounds} rounds each, on {MAP}:");
    println!(
        "{:10}{:>7}{:>7}{:>7}{:>7}{:>9}{:>8}{:>7}{:>7}{:>6}",
        "against", "wins%", "shots", "hit%", "back%", "missed%", "own_out", "burnt", "cut", "kick"
    );
    for sword in ["basic", "short", "long"] {
        let sums = duels(&duel, sword, rounds);
        let shots = sums.shots.max(1) as f32;
        println!(
            "{:10}{:>7.0}{:>7}{:>7.0}{:>7.0}{:>9.0}{:>8}{:>7}{:>7}{:>6.1}",
            sword,
            100.0 * sums.gun_wins as f32 / sums.rounds.max(1) as f32,
            sums.shots,
            100.0 * sums.shot_hits as f32 / shots,
            100.0 * sums.sent_back as f32 / shots,
            100.0 * (sums.shots - sums.shot_hits.min(sums.shots)) as f32 / shots,
            sums.own_shot,
            sums.burnt,
            sums.cut,
            sums.kick / sums.kicks.max(1) as f32,
        );
    }
    let normal = data(&changes, true)?;
    let (near, rounds_seen, with_gun) = spawns(&normal, rounds);
    println!(
        "\nFour regular swords, weapons appearing: of {rounds_seen} rounds, the one nearest the first \
         weapon won {:.0}% (fair is 25%), whoever shot first won {:.0}%.",
        100.0 * near as f32 / rounds_seen.max(1) as f32,
        100.0 * with_gun as f32 / rounds_seen.max(1) as f32,
    );
    Ok(())
}

/// The real files, a spider that starts with a pistol, and the changes asked for.
/// Without `spawns`, nothing appears during a round.
fn data(changes: &[(String, String)], spawns: bool) -> Result<GameData, String> {
    let mut files = Vec::new();
    for inner in ["", "maps", "modifiers", "spiders", "weapons"] {
        let Ok(entries) = std::fs::read_dir(Path::new("data").join(inner)) else { continue };
        for path in entries.flatten().map(|entry| entry.path()) {
            let Some(name) = path.file_name().and_then(|it| it.to_str()) else { continue };
            if !name.ends_with(".toml") {
                continue;
            }
            let text = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
            let name = if inner.is_empty() { name.into() } else { format!("{inner}/{name}") };
            files.push((name, text));
        }
    }
    let gunner = "name = \"Gunner\"\ngood_at = \"guns\"\nweapon = \"pistol\"\n\
                  body_color = \"#2b2d42\"\neye_color = \"#f7f7ff\"\n";
    files.push(("spiders/gunner.toml".into(), gunner.into()));
    let feel = &mut files.iter_mut().find(|(name, _)| name == "feel.toml").unwrap().1;
    let mut text = String::new();
    let mut section = String::new();
    for line in feel.lines() {
        if line.starts_with('[') {
            section = line.to_string();
        }
        let key = line.split('=').next().unwrap_or("").trim();
        let changed = changes.iter().find(|(name, _)| section == "[pistol]" && name == key);
        if let Some((name, value)) = changed {
            text.push_str(&format!("{name} = {value}\n"));
        } else if !spawns && section == "[spawns]" && key == "most" {
            text.push_str("most = 0\n");
        } else {
            text.push_str(line);
            text.push('\n');
        }
    }
    *feel = text;
    files.sort();
    GameData::from_files(&files).map_err(|error| error.to_string())
}

#[derive(Default)]
struct Sums {
    rounds: u32,
    gun_wins: u32,
    shots: u32,
    shot_hits: u32,
    sent_back: u32,
    own_shot: u32,
    kick: f32,
    kicks: u32,
    /// How the one with the gun went out: burnt, by a sword or a shot, by nothing.
    burnt: u32,
    cut: u32,
}

fn config(players: &[&str], seed: u64) -> MatchConfig {
    MatchConfig {
        seed,
        mode: Mode::Versus,
        map: MAP.into(),
        players: players.iter().map(|it| PlayerSetup::new(*it)).collect(),
        modifiers: Vec::new(),
        wins_needed: Some(10),
    }
}

/// Player 0 starts with the pistol, player 1 with the sword.
fn duels(data: &GameData, sword: &str, rounds: u32) -> Sums {
    let mut sums = Sums::default();
    let mut seed = 1;
    while sums.rounds < rounds {
        let mut sim = Sim::new(&config(&["gunner", sword], seed), data).unwrap();
        let solids = sim.solids();
        let mut bots = [Bot::new(seed * 7 + 1), Bot::new(seed * 7 + 2)];
        let mut last_bounce = 0;
        while !matches!(sim.view().phase, Phase::MatchOver { .. }) && sums.rounds < rounds {
            if sim.frame() > 20 * 60 * FRAMES_PER_SECOND {
                break;
            }
            let view = sim.view();
            let before: Vec<sim::Vec2> = view.spiders.iter().map(|it| it.velocity).collect();
            let inputs: Vec<_> =
                (0..2).map(|player| bots[player].next(&view, &solids, player)).collect();
            sim.step(&inputs);
            let view = sim.view();
            let gunner = view.players[0].spider;
            for event in sim.events() {
                match event.kind {
                    EventKind::Shot { spider, towards, .. } => {
                        sums.shots += 1;
                        let change = view.spiders[spider].velocity - before[spider];
                        sums.kick += change.dot(-towards);
                        sums.kicks += 1;
                    }
                    EventKind::ShotBounced { off_sword: true, .. } => {
                        sums.sent_back += 1;
                        last_bounce = event.frame;
                    }
                    EventKind::KnockedOut { spider, burnt, by } if Some(spider) == gunner => {
                        sums.burnt += u32::from(burnt);
                        sums.cut += u32::from(by.is_some());
                        if event.frame < last_bounce + 40 {
                            sums.own_shot += 1;
                        }
                    }
                    EventKind::KnockedOut { by: Some(by), .. } => {
                        let was_shot = view.spiders[by].blade.kind == sim::ItemKind::Pistol
                            || Some(by) == gunner && !view.spiders[by].blade.armed;
                        if Some(by) == gunner && was_shot {
                            sums.shot_hits += 1;
                        }
                    }
                    EventKind::RoundOver { winner } => {
                        sums.rounds += 1;
                        sums.gun_wins += u32::from(winner.is_some() && winner == gunner);
                    }
                    _ => {}
                }
            }
        }
        seed += 1;
    }
    sums
}

/// Four regular swords, with weapons appearing. Who wins a round: the one nearest
/// the first weapon, and whoever shot first.
fn spawns(data: &GameData, rounds: u32) -> (u32, u32, u32) {
    let (mut near, mut seen, mut first_shooter_won) = (0, 0, 0);
    let mut seed = 100;
    while seen < rounds {
        let mut sim = Sim::new(&config(&["basic"; 4], seed), data).unwrap();
        let solids = sim.solids();
        let mut bots: Vec<Bot> = (0..4).map(|i| Bot::new(seed * 11 + i)).collect();
        let (mut nearest, mut shooter) = (None, None);
        while !matches!(sim.view().phase, Phase::MatchOver { .. }) && seen < rounds {
            if sim.frame() > 20 * 60 * FRAMES_PER_SECOND {
                break;
            }
            let view = sim.view();
            let inputs: Vec<_> =
                (0..4).map(|player| bots[player].next(&view, &solids, player)).collect();
            sim.step(&inputs);
            let view = sim.view();
            for event in sim.events() {
                match event.kind {
                    EventKind::Spawned { at, .. } if nearest.is_none() => {
                        let far = |i: usize| view.spiders[i].at.distance(at);
                        let alive = (0..view.spiders.len()).filter(|&i| !view.spiders[i].limp);
                        nearest = alive.min_by(|&a, &b| far(a).total_cmp(&far(b)));
                    }
                    EventKind::Shot { spider, .. } if shooter.is_none() => shooter = Some(spider),
                    EventKind::RoundOver { winner } => {
                        if nearest.is_some() {
                            seen += 1;
                            near += u32::from(winner.is_some() && winner == nearest);
                            first_shooter_won += u32::from(shooter.is_some() && winner == shooter);
                        }
                        (nearest, shooter) = (None, None);
                    }
                    _ => {}
                }
            }
        }
        seed += 1;
    }
    (near, seen, first_shooter_won)
}
