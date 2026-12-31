//! Long matches for four bots with every weapon appearing, on every map. Checks
//! that a copy that goes through bytes stays in step, and that no round gets
//! stuck: how long rounds last, and the longest time nobody standing had anything
//! in hand to fight with.
//!
//! ```text
//! cargo run -p harness --release --example long_matches -- matches=6
//! cargo run -p harness --release --example long_matches -- matches=6 weapons=0
//! ```
//!
//! `weapons=0` lets nothing appear, to compare with swords alone.

use harness::bots::Bot;
use sim::{EventKind, FRAMES_PER_SECOND, GameData, MatchConfig, Mode, Phase, PlayerSetup};
use sim::{Sim, Snapshot};
use std::collections::BTreeMap;
use std::path::Path;

fn main() -> Result<(), String> {
    let mut matches = 4;
    let mut weapons = true;
    for word in std::env::args().skip(1) {
        match word.split_once('=') {
            Some(("matches", number)) => matches = number.parse().map_err(|_| "matches=NUMBER")?,
            Some(("weapons", value)) => weapons = value != "0",
            _ => return Err("long_matches [matches=4] [weapons=0]".into()),
        }
    }
    let data = data(weapons)?;
    let minutes = 10;
    println!("{matches} matches of up to {minutes} minutes on each map, four bots, every weapon:");
    for map in data.maps.keys() {
        let mut rounds = 0;
        let mut lengths = Vec::new();
        let mut longest_stuck = 0;
        let mut longest_empty = 0;
        let mut kinds: BTreeMap<String, u32> = BTreeMap::new();
        let mut unfinished = 0;
        for seed in 1..=matches {
            let config = MatchConfig {
                seed,
                mode: Mode::Versus,
                map: map.clone(),
                players: vec![PlayerSetup::new("basic"); 4],
                modifiers: Vec::new(),
                wins_needed: Some(7),
            };
            let mut sim = Sim::new(&config, &data).map_err(|error| format!("{error:?}"))?;
            let mut copy = Sim::new(&config, &data).map_err(|error| format!("{error:?}"))?;
            let solids = sim.solids();
            let mut bots: Vec<Bot> = (0..4).map(|i| Bot::new(seed * 13 + i)).collect();
            let (mut round_start, mut stuck_since) = (0, None);
            let mut empty_since = [None; 4];
            while !matches!(sim.view().phase, Phase::MatchOver { .. }) {
                if sim.frame() > minutes * 60 * FRAMES_PER_SECOND {
                    unfinished += 1;
                    break;
                }
                let view = sim.view();
                let inputs: Vec<_> =
                    (0..4).map(|player| bots[player].next(&view, &solids, player)).collect();
                if sim.frame().is_multiple_of(30) {
                    copy.load(&Snapshot::from_bytes(&sim.save().to_bytes()).unwrap());
                }
                sim.step(&inputs);
                copy.step(&inputs);
                if sim.hash() != copy.hash() {
                    return Err(format!(
                        "{map}, match {seed}: the copy left step at {}",
                        sim.frame()
                    ));
                }
                let view = sim.view();
                for event in sim.events() {
                    match event.kind {
                        EventKind::RoundStarted { .. } => round_start = event.frame,
                        EventKind::RoundOver { .. } => {
                            rounds += 1;
                            lengths.push(event.frame - round_start);
                        }
                        EventKind::Spawned { item, .. } => {
                            let kind = format!("{:?}", view.items[item].blade.kind);
                            *kinds.entry(kind).or_default() += 1;
                        }
                        _ => {}
                    }
                }
                // Nothing to fight with: nobody standing holds a weapon.
                let fighting = view.phase == Phase::Fight;
                let armed = view.spiders.iter().any(|it| !it.limp && it.blade.armed);
                for (i, spider) in view.spiders.iter().enumerate().take(4) {
                    if fighting && !spider.limp && !spider.blade.armed {
                        let since = *empty_since[i].get_or_insert(sim.frame());
                        longest_empty = longest_empty.max(sim.frame() - since);
                        if std::env::var("TELL").is_ok() && sim.frame() - since == 600 {
                            let own = &view.items[i];
                            eprintln!(
                                "{map} {seed} frame {}: spider {i} at {:?} empty for 10 s; its sword: holder {:?} gone {} at {:?} called {:?}; loose: {:?}",
                                sim.frame(),
                                spider.at,
                                own.holder,
                                own.gone,
                                own.blade.handle,
                                own.called_by,
                                view.items
                                    .iter()
                                    .filter(|it| it.holder.is_none() && !it.gone)
                                    .map(|it| (it.blade.kind, it.blade.handle))
                                    .collect::<Vec<_>>()
                            );
                        }
                    } else {
                        empty_since[i] = None;
                    }
                }
                if fighting && !armed {
                    let since = *stuck_since.get_or_insert(sim.frame());
                    longest_stuck = longest_stuck.max(sim.frame() - since);
                } else {
                    stuck_since = None;
                }
            }
        }
        let seconds = |frames: u32| frames as f32 / FRAMES_PER_SECOND as f32;
        lengths.sort();
        let at = |share: f32| lengths.get((lengths.len() as f32 * share) as usize).copied();
        let (half, most, longest) = (at(0.5), at(0.9), lengths.last().copied());
        let [half, most, longest] = [half, most, longest].map(|it| seconds(it.unwrap_or(0)));
        println!(
            "{map}: {rounds} rounds, half under {half:.0} s, 9 in 10 under {most:.0} s, \
             the longest {longest:.0} s, {unfinished} matches unfinished. \
             Nobody standing held anything for {:.1} s at most, one spider for {:.1} s. Appeared: {kinds:?}",
            seconds(longest_stuck),
            seconds(longest_empty),
        );
    }
    Ok(())
}

/// The real files. Without `weapons`, nothing appears during a round.
fn data(weapons: bool) -> Result<GameData, String> {
    let mut files = Vec::new();
    for inner in ["", "maps", "modifiers", "spiders", "weapons"] {
        let Ok(entries) = std::fs::read_dir(Path::new("data").join(inner)) else { continue };
        for path in entries.flatten().map(|entry| entry.path()) {
            let Some(name) = path.file_name().and_then(|it| it.to_str()) else { continue };
            if !name.ends_with(".toml") {
                continue;
            }
            let mut text = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
            if name == "feel.toml" && !weapons {
                text = text.replace("most       = 2", "most       = 0");
            }
            let name = if inner.is_empty() { name.into() } else { format!("{inner}/{name}") };
            files.push((name, text));
        }
    }
    files.sort();
    GameData::from_files(&files).map_err(|error| error.to_string())
}
