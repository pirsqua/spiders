//! A snapshot written to bytes and read back has to carry on exactly like the
//! match it came from. Coming back into an online match will need that.

mod common;

use common::{bots, config, next_inputs};
use sim::{Buttons, GameData, Input, Sim, Snapshot};
use std::path::Path;

/// The real files, as the game reads them.
fn real_data() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let mut files = Vec::new();
    for folder in ["", "maps/", "modifiers/", "spiders/", "weapons/"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let name = path.file_name().unwrap().to_str().unwrap().to_string();
                files.push((format!("{folder}{name}"), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    GameData::from_files(&files).unwrap()
}

/// Throws and grabs now and then, so that weapons fly, lie around and come back.
fn with_hands(mut inputs: Vec<Input>, frame: u32) -> Vec<Input> {
    for (i, input) in inputs.iter_mut().enumerate() {
        let beat = (frame + 37 * i as u32) % 97;
        if beat < 3 {
            input.buttons |= Buttons::THROW;
        } else if (40..43).contains(&beat) || (70..72).contains(&beat) {
            input.buttons |= Buttons::GRAB;
        }
    }
    inputs
}

/// Plays one match twice side by side. The second copy goes through bytes on
/// every frame. Returns the first frame where they differ.
fn first_difference(map: &str, players: usize, seed: u64, frames: u32) -> Option<u32> {
    let data = real_data();
    let mut real = Sim::new(&config(map, players, seed), &data).unwrap();
    let mut copy = Sim::new(&config(map, players, seed), &data).unwrap();
    let mut bots = bots(players, seed);
    for frame in 0..frames {
        let bytes = copy.save().to_bytes();
        copy.load(&Snapshot::from_bytes(&bytes).unwrap());
        let inputs = with_hands(next_inputs(&mut bots), frame);
        real.step(&inputs);
        copy.step(&inputs);
        if real.hash() != copy.hash() {
            return Some(frame);
        }
    }
    None
}

#[test]
fn bytes_on_every_frame_change_nothing() {
    for map in ["bridge", "switchback"] {
        for (players, seed) in [(2, 1), (4, 2), (3, 3)] {
            let frames = 60 * 40;
            let found = first_difference(map, players, seed, frames);
            assert_eq!(found, None, "{map} with {players} players, seed {seed}");
        }
    }
}

/// The same bots really throw, grab and call back, or the test above proves little.
#[test]
fn the_bots_above_throw_and_grab() {
    let data = real_data();
    let mut sim = Sim::new(&config("bridge", 4, 2), &data).unwrap();
    let mut bots = bots(4, 2);
    let mut seen = [0; 3];
    for frame in 0..60 * 40 {
        sim.step(&with_hands(next_inputs(&mut bots), frame));
        for event in sim.events() {
            match event.kind {
                sim::EventKind::Thrown { .. } => seen[0] += 1,
                sim::EventKind::Grabbed { .. } => seen[1] += 1,
                sim::EventKind::Recalled { .. } => seen[2] += 1,
                _ => {}
            }
        }
    }
    assert!(seen.iter().all(|&count| count > 3), "thrown, grabbed, called back: {seen:?}");
}
