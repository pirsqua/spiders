//! A snapshot written to bytes and read back has to carry on exactly like the
//! match it came from. Coming back into an online match will need that.

mod common;

use common::{bots, config, next_inputs};
use sim::{GameData, Sim, Snapshot};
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
        let inputs = next_inputs(&mut bots);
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
