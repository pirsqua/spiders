//! Bots try out the spear: how often somebody who starts with one beats each
//! sword, how its fights go, and what throwing it does.
//!
//! ```text
//! cargo run -p harness --release --example spear -- rounds=300
//! cargo run -p harness --release --example spear -- rounds=300 turn_speed=12 strength=360
//! ```
//!
//! Any other `name=value` tries another value for `[spear]` without changing the
//! feel file. `throws=1` has the spear's bot throw it at somebody 4 to 14 meters
//! away, and grab or call it back afterwards.

use harness::bots::Bot;
use sim::{Buttons, EventKind, FRAMES_PER_SECOND, GameData, MatchConfig, Mode, Phase, PlayerSetup};
use sim::{ItemKind, Sim};
use std::path::Path;

const MAP: &str = "bridge";

fn main() -> Result<(), String> {
    let mut rounds = 200;
    let mut throws = false;
    let mut changes: Vec<(String, String)> = Vec::new();
    for word in std::env::args().skip(1) {
        match word.split_once('=') {
            Some(("rounds", number)) => rounds = number.parse().map_err(|_| "rounds=NUMBER")?,
            Some(("throws", value)) => throws = value == "1",
            Some((name, value)) => changes.push((name.into(), value.into())),
            None => return Err("spear [rounds=200] [throws=1] [turn_speed=10] ...".into()),
        }
    }
    let data = data(&changes)?;
    println!("Starting with a spear against a sword, {rounds} rounds each, on {MAP}:");
    println!(
        "{:10}{:>7}{:>8}{:>8}{:>8}{:>9}{:>8}",
        "against", "wins%", "cuts", "cut_by", "clashes", "thrown", "by_throw"
    );
    for sword in ["basic", "short", "long"] {
        let sums = duels(&data, sword, rounds, throws);
        println!(
            "{:10}{:>7.0}{:>8}{:>8}{:>8}{:>9}{:>8}",
            sword,
            100.0 * sums.wins as f32 / sums.rounds.max(1) as f32,
            sums.cuts,
            sums.cut_by,
            sums.clashes,
            sums.thrown,
            sums.by_throw,
        );
    }
    Ok(())
}

/// The real files, nothing appearing during a round, a spider that starts with a
/// spear, and the changes asked for.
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
    let lancer = "name = \"Lancer\"\ngood_at = \"reach\"\nweapon = \"spear\"\n\
                  body_color = \"#2b2d42\"\neye_color = \"#f7f7ff\"\n";
    files.push(("spiders/lancer.toml".into(), lancer.into()));
    let feel = &mut files.iter_mut().find(|(name, _)| name == "feel.toml").unwrap().1;
    let mut text = String::new();
    let mut section = String::new();
    for line in feel.lines() {
        if line.starts_with('[') {
            section = line.to_string();
        }
        let key = line.split('=').next().unwrap_or("").trim();
        let changed = changes.iter().find(|(name, _)| section == "[spear]" && name == key);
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
    /// Knockouts by the spear, and of the one with the spear.
    cuts: u32,
    cut_by: u32,
    clashes: u32,
    thrown: u32,
    by_throw: u32,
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

/// Player 0 starts with the spear, player 1 with the sword.
fn duels(data: &GameData, sword: &str, rounds: u32, throws: bool) -> Sums {
    let mut sums = Sums::default();
    let mut seed = 1;
    while sums.rounds < rounds {
        let mut sim = Sim::new(&config(&["lancer", sword], seed), data).unwrap();
        let solids = sim.solids();
        let mut bots = [Bot::new(seed * 7 + 1), Bot::new(seed * 7 + 2)];
        let mut thrown_at = None;
        while !matches!(sim.view().phase, Phase::MatchOver { .. }) && sums.rounds < rounds {
            if sim.frame() > 20 * 60 * FRAMES_PER_SECOND {
                break;
            }
            let view = sim.view();
            let mut inputs: Vec<_> =
                (0..2).map(|player| bots[player].next(&view, &solids, player)).collect();
            let lancer = view.players[0].spider;
            let other = view.players[1].spider;
            if let (true, Some(me), Some(other)) = (throws, lancer, other) {
                let (me, other) = (&view.spiders[me], &view.spiders[other]);
                let far = me.at.distance(other.at);
                let pointing = (me.blade.tip - me.blade.handle).normalize_or_zero();
                let way = (other.at - me.at).normalize_or_zero();
                let holds_spear = me.blade.armed && me.blade.kind == ItemKind::Spear;
                if holds_spear
                    && view.phase == Phase::Fight
                    && (4.0..14.0).contains(&far)
                    && pointing.dot(way) > 0.97
                    && view.frame.is_multiple_of(30)
                {
                    inputs[0].buttons |= Buttons::THROW;
                }
            }
            sim.step(&inputs);
            let view = sim.view();
            let lancer = view.players[0].spider;
            for event in sim.events() {
                match event.kind {
                    EventKind::Clash { spiders, .. }
                        if lancer.is_some_and(|it| spiders.contains(&it)) =>
                    {
                        sums.clashes += 1;
                    }
                    EventKind::Thrown { spider, item, .. } if Some(spider) == lancer => {
                        sums.thrown += 1;
                        thrown_at = Some(item);
                    }
                    EventKind::KnockedOut { spider, by, .. } => {
                        if Some(spider) == lancer && by.is_some() {
                            sums.cut_by += 1;
                        } else if by.is_some() && by == lancer {
                            sums.cuts += 1;
                            let flying =
                                thrown_at.is_some_and(|item| view.items[item].thrown_by == lancer);
                            sums.by_throw += u32::from(flying);
                        }
                    }
                    EventKind::RoundOver { winner } => {
                        sums.rounds += 1;
                        sums.wins += u32::from(winner.is_some() && winner == lancer);
                        thrown_at = None;
                    }
                    _ => {}
                }
            }
        }
        seed += 1;
    }
    sums
}
