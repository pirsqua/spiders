//! Bots try out the shotgun: how often somebody who starts with one beats each
//! sword, how often a blast hits, takes out two, or comes back off a sword, and
//! how hard it shoves the shooter.
//!
//! ```text
//! cargo run -p harness --release --example shotgun -- rounds=300
//! cargo run -p harness --release --example shotgun -- rounds=300 range=18 pellets=9
//! ```
//!
//! Any `name=value` tries another value for `[shotgun]` without changing the feel
//! file. `players=3` puts two swords against it, to see blasts that take out two.

use harness::bots::Bot;
use sim::{EventKind, FRAMES_PER_SECOND, GameData, MatchConfig, Mode, Phase, PlayerSetup, Sim};
use std::path::Path;

const MAP: &str = "bridge";

fn main() -> Result<(), String> {
    let mut rounds = 200;
    let mut players = 2;
    let mut changes: Vec<(String, String)> = Vec::new();
    for word in std::env::args().skip(1) {
        match word.split_once('=') {
            Some(("rounds", number)) => rounds = number.parse().map_err(|_| "rounds=NUMBER")?,
            Some(("players", number)) => players = number.parse().map_err(|_| "players=2 to 4")?,
            Some((name, value)) => changes.push((name.into(), value.into())),
            None => return Err("shotgun [rounds=200] [players=2] [range=14] ...".into()),
        }
    }
    let data = data(&changes)?;
    let others = players - 1;
    println!("Starting with a shotgun against {others} sword(s), {rounds} rounds each, on {MAP}:");
    println!(
        "{:10}{:>7}{:>8}{:>7}{:>8}{:>7}{:>8}{:>8}{:>6}",
        "against", "wins%", "blasts", "hit%", "two_out", "back%", "own_out", "cut_by", "kick"
    );
    for sword in ["basic", "short", "long"] {
        let sums = duels(&data, sword, players, rounds);
        let blasts = sums.blasts.max(1) as f32;
        println!(
            "{:10}{:>7.0}{:>8}{:>7.0}{:>8}{:>7.0}{:>8}{:>8}{:>6.1}",
            sword,
            100.0 * sums.wins as f32 / sums.rounds.max(1) as f32,
            sums.blasts,
            100.0 * sums.hitting as f32 / blasts,
            sums.two_out,
            100.0 * sums.sent_back as f32 / blasts,
            sums.own_shot,
            sums.cut_by,
            sums.kick / blasts,
        );
    }
    Ok(())
}

/// The real files, nothing appearing during a round, a spider that starts with a
/// shotgun, and the changes asked for.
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
    let shooter = "name = \"Shooter\"\ngood_at = \"blasts\"\nweapon = \"shotgun\"\n\
                  body_color = \"#2b2d42\"\neye_color = \"#f7f7ff\"\n";
    files.push(("spiders/shooter.toml".into(), shooter.into()));
    let feel = &mut files.iter_mut().find(|(name, _)| name == "feel.toml").unwrap().1;
    let mut text = String::new();
    let mut section = String::new();
    for line in feel.lines() {
        if line.starts_with('[') {
            section = line.to_string();
        }
        let key = line.split('=').next().unwrap_or("").trim();
        let changed = changes.iter().find(|(name, _)| section == "[shotgun]" && name == key);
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
    blasts: u32,
    /// Blasts that knocked somebody out, and ones that knocked out two or more.
    hitting: u32,
    two_out: u32,
    /// Blasts with a pellet sent back by a sword.
    sent_back: u32,
    /// The shooter knocked out by a pellet that came back, or by a sword.
    own_shot: u32,
    cut_by: u32,
    kick: f32,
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

/// Player 0 starts with the shotgun, the others with the sword.
fn duels(data: &GameData, sword: &str, players: usize, rounds: u32) -> Sums {
    let mut sums = Sums::default();
    let mut seed = 1;
    let mut names = vec![sword; players];
    names[0] = "shooter";
    while sums.rounds < rounds {
        let mut sim = Sim::new(&config(&names, seed), data).unwrap();
        let solids = sim.solids();
        let mut bots: Vec<Bot> = (0..players as u64).map(|i| Bot::new(seed * 7 + i)).collect();
        // The last blast: when, how many it took out, whether a pellet came back.
        let mut last: Option<(u32, u32)> = None;
        let mut bounce = 0;
        while !matches!(sim.view().phase, Phase::MatchOver { .. }) && sums.rounds < rounds {
            if sim.frame() > 20 * 60 * FRAMES_PER_SECOND {
                break;
            }
            let view = sim.view();
            let before: Vec<sim::Vec2> = view.spiders.iter().map(|it| it.velocity).collect();
            let inputs: Vec<_> =
                (0..players).map(|player| bots[player].next(&view, &solids, player)).collect();
            sim.step(&inputs);
            let view = sim.view();
            let shooter = view.players[0].spider;
            for event in sim.events() {
                match event.kind {
                    EventKind::Shot { spider, towards, .. } => {
                        sums.blasts += 1;
                        sums.kick += (view.spiders[spider].velocity - before[spider]).dot(-towards);
                        last = Some((event.frame, 0));
                    }
                    EventKind::ShotBounced { off_sword: true, .. } => {
                        if last.is_some_and(|(frame, _)| bounce < frame) {
                            sums.sent_back += 1;
                        }
                        bounce = event.frame;
                    }
                    EventKind::KnockedOut { spider, by, .. } if Some(spider) == shooter => {
                        let pellet = bounce > 0 && event.frame < bounce + 40;
                        sums.own_shot += u32::from(pellet);
                        sums.cut_by += u32::from(by.is_some() && !pellet);
                    }
                    EventKind::KnockedOut { by, .. } if by.is_some() && by == shooter => {
                        if let Some((frame, out)) = &mut last
                            && event.frame < *frame + 40
                        {
                            *out += 1;
                            sums.hitting += u32::from(*out == 1);
                            sums.two_out += u32::from(*out == 2);
                        }
                    }
                    EventKind::RoundOver { winner } => {
                        sums.rounds += 1;
                        sums.wins += u32::from(winner.is_some() && winner == shooter);
                        (last, bounce) = (None, 0);
                    }
                    _ => {}
                }
            }
        }
        seed += 1;
    }
    sums
}
