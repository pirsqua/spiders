//! Reads the `data` folder. What's in the files is checked by the sim.

use sim::GameData;
use std::path::Path;

/// The map that matches are played on when nobody asks for another one.
pub const MAP: &str = "bridge";

pub fn read(folder: &Path) -> Result<GameData, String> {
    let mut files = Vec::new();
    for inner in ["", "maps", "spiders", "weapons"] {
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
