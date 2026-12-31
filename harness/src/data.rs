//! Reads the `data` folder. What's in the files is checked by the sim.

use sim::GameData;
use std::path::Path;

/// The map that matches are played on when nobody asks for another one.
pub const MAP: &str = "bridge";

/// The sword that each seat gets when nobody chooses, from the first player on,
/// and again from the start for more players. With two, it's the pair that bots
/// found about fair: the regular one against the long one.
pub const SEAT_SWORDS: [&str; 4] = ["regular", "long", "short", "long"];

/// The spider file that holds a sword: "regular" is in `basic.toml`, the others
/// are in files of their own name.
pub fn spider_with(sword: &str) -> String {
    if sword == sim::REGULAR_SWORD { "basic".into() } else { sword.into() }
}

pub fn read(folder: &Path) -> Result<GameData, String> {
    let mut files = Vec::new();
    for inner in ["", "maps", "modifiers", "spiders", "weapons"] {
        let Ok(entries) = std::fs::read_dir(folder.join(inner)) else { continue };
        for path in entries.flatten().map(|entry| entry.path()) {
            let name = path.file_name().and_then(|name| name.to_str());
            let Some(name) = name.filter(|name| name.ends_with(".toml")) else { continue };
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let name = if inner.is_empty() { name.into() } else { format!("{inner}/{name}") };
            files.push((name, text));
        }
    }
    // The same order on every computer.
    files.sort();
    GameData::from_files(&files).map_err(|error| format!("{}: {error}", folder.display()))
}
