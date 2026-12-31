//! GGRS's test for games, with every weapon appearing often: guns, spears,
//! grenades and swords are grabbed, thrown, fired, stuck and blown up while every
//! frame is played again and compared.

mod common;

use common::sim_tests;
use ggrs::SessionBuilder;
use net::{Timeline, Types};
use sim::{Buttons, GameData};

/// The frozen data, with every kind of weapon appearing every second.
fn every_weapon() -> GameData {
    let mut files =
        sim_tests::files("name = \"Empty\"\nroom = [20.0, 20.0]\nspawns = [[0.0, 0.0]]", "");
    let feel = &mut files.iter_mut().find(|(name, _)| *name == "feel.toml").unwrap().1;
    let mut text = String::new();
    let mut section = "";
    for line in feel.lines() {
        if line.starts_with('[') {
            section = if line == "[spawns]" { "spawns" } else { "" };
        }
        let key = line.split('=').next().unwrap_or("").trim();
        let changed = match (section, key) {
            ("spawns", "first") => Some("first = 1.0"),
            ("spawns", "every") => Some("every = 1.0"),
            ("spawns", "most") => Some("most = 6"),
            ("spawns", "pistols" | "shotguns" | "grenades" | "spears" | "swords") => None,
            _ => Some(line),
        };
        match (changed, section, key) {
            (Some(line), _, _) => text.push_str(line),
            (None, _, key) => text.push_str(&format!("{key} = 1")),
        }
        text.push('\n');
    }
    *feel = text;
    GameData::from_files(&files).unwrap()
}

#[test]
fn every_weapon_stays_the_same_when_frames_are_played_again() {
    let data = every_weapon();
    let players = 4;
    let config = sim_tests::config("first", players, 11);
    let mut timeline = Timeline::new(&config, &data, 10, None).unwrap();
    let mut session = SessionBuilder::<Types>::new()
        .with_num_players(players)
        .unwrap()
        .with_max_prediction_window(8)
        .with_input_delay(2)
        .with_check_distance(7)
        .start_synctest_session()
        .unwrap();
    let mut bots = sim_tests::bots(players, 7);
    let mut seen = std::collections::BTreeSet::new();
    for frame in 0..3600u32 {
        let inputs = sim_tests::next_inputs(&mut bots);
        for (player, mut input) in inputs.into_iter().enumerate() {
            // Now and then a grab, a throw or a shot, each as a fresh press.
            input.buttons |= match (frame + player as u32 * 17) % 31 {
                0 => Buttons::GRAB,
                8 => Buttons::THROW,
                16 => Buttons::USE,
                _ => 0,
            };
            session.add_local_input(player, input).unwrap();
        }
        timeline.carry_out(session.advance_frame().unwrap());
        for event in timeline.sim().events() {
            seen.insert(format!("{:?}", event.kind).split([' ', '{']).next().unwrap().to_string());
        }
    }
    assert_eq!(timeline.sim().frame(), 3600);
    // The weapons did what they do, so this tested them.
    for kind in ["Spawned", "Grabbed", "Thrown", "Shot", "Armed", "Blast"] {
        assert!(seen.contains(kind), "no {kind} in {seen:?}");
    }
}
