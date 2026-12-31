//! Bots try out the grenade: somebody who starts with one against a sword. How
//! often it wins, how its blasts end, and how often a grenade sticks to the sword.
//!
//! ```text
//! cargo run -p harness --release --example grenade -- rounds=300
//! cargo run -p harness --release --example grenade -- rounds=300 reach=3.5 fuse=2.5
//! ```
//!
//! Any `name=value` tries another value for `[grenade]` without changing the feel
//! file. A thrower has one grenade a round, and nothing after it.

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
            None => return Err("grenade [rounds=200] [reach=4.5] ...".into()),
        }
    }
    let data = data(&changes)?;
    println!("Starting with a grenade against a sword, {rounds} rounds each, on {MAP}:");
    println!(
        "{:10}{:>7}{:>8}{:>8}{:>9}{:>8}{:>8}{:>8}",
        "against", "wins%", "thrown", "blasts", "out_by_it", "own_out", "stuck", "cut_by"
    );
    for sword in ["basic", "short", "long"] {
        let sums = duels(&data, sword, rounds);
        println!(
            "{:10}{:>7.0}{:>8}{:>8}{:>9}{:>8}{:>8}{:>8}",
            sword,
            100.0 * sums.wins as f32 / sums.rounds.max(1) as f32,
            sums.thrown,
            sums.blasts,
            sums.out_by_it,
            sums.own_out,
            sums.stuck,
            sums.cut_by,
        );
    }
    Ok(())
}

/// The real files, nothing appearing during a round, a spider that starts with a
/// grenade, and the changes asked for.
fn data(changes: &[(String, String)]) -> Result<GameData, String> {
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
    let thrower = "name = \"Thrower\"\ngood_at = \"blasts\"\nweapon = \"grenade\"\n\
                  body_color = \"#2b2d42\"\neye_color = \"#f7f7ff\"\n";
    files.push(("spiders/thrower.toml".into(), thrower.into()));
    let feel = &mut files.iter_mut().find(|(name, _)| name == "feel.toml").unwrap().1;
    let mut text = String::new();
    let mut section = String::new();
    for line in feel.lines() {
        if line.starts_with('[') {
            section = line.to_string();
        }
        let key = line.split('=').next().unwrap_or("").trim();
        let changed = changes.iter().find(|(name, _)| section == "[grenade]" && name == key);
        if let Some((name, value)) = changed {
            text.push_str(&format!("{name} = {value}\n"));
        } else if section == "[spawns]" && key == "most" {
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
    wins: u32,
    thrown: u32,
    blasts: u32,
    /// The sword knocked out by the blast, and the thrower by its own.
    out_by_it: u32,
    own_out: u32,
    stuck: u32,
    cut_by: u32,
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

/// Player 0 starts with the grenade, player 1 with the sword.
fn duels(data: &GameData, sword: &str, rounds: u32) -> Sums {
    let mut sums = Sums::default();
    let mut seed = 1;
    while sums.rounds < rounds {
        let mut sim = Sim::new(&config(&["thrower", sword], seed), data).unwrap();
        let solids = sim.solids();
        let mut bots = [Bot::new(seed * 7 + 1), Bot::new(seed * 7 + 2)];
        let mut blasted = 0;
        while !matches!(sim.view().phase, Phase::MatchOver { .. }) && sums.rounds < rounds {
            if sim.frame() > 20 * 60 * FRAMES_PER_SECOND {
                break;
            }
            let view = sim.view();
            let inputs: Vec<_> =
                (0..2).map(|player| bots[player].next(&view, &solids, player)).collect();
            sim.step(&inputs);
            let view = sim.view();
            let thrower = view.players[0].spider;
            for event in sim.events() {
                match event.kind {
                    EventKind::Thrown { spider, .. } if Some(spider) == thrower => sums.thrown += 1,
                    EventKind::Stuck { .. } => sums.stuck += 1,
                    EventKind::Blast { .. } => {
                        sums.blasts += 1;
                        blasted = event.frame;
                    }
                    EventKind::KnockedOut { spider, .. } if event.frame == blasted => {
                        if Some(spider) == thrower {
                            sums.own_out += 1;
                        } else {
                            sums.out_by_it += 1;
                        }
                    }
                    EventKind::KnockedOut { spider, by: Some(_), .. }
                        if Some(spider) == thrower =>
                    {
                        sums.cut_by += 1;
                    }
                    EventKind::RoundOver { winner } => {
                        sums.rounds += 1;
                        sums.wins += u32::from(winner.is_some() && winner == thrower);
                    }
                    _ => {}
                }
            }
        }
        seed += 1;
    }
    sums
}
