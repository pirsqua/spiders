//! Finds and reads the `data` folder, and notices when a file in it changes.

use harness::rivals::{FILE, Skills};
use sim::GameData;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const FOLDERS: [&str; 5] = ["", "maps", "modifiers", "spiders", "weapons"];

pub struct DataFolder {
    path: PathBuf,
    /// When the newest file was saved, and how many there were.
    seen: (Option<SystemTime>, usize),
}

/// The game's own files and a small map: one closed room, 36 meters wide.
#[cfg(test)]
pub fn data_with_small_map() -> GameData {
    let mut files = DataFolder::find().unwrap().read().unwrap().files;
    let map = include_str!("../../sim/tests/fixtures/map.toml");
    files.push(("maps/first.toml".into(), map.into()));
    GameData::from_files(&files).unwrap()
}

impl DataFolder {
    /// Looks where the game was started, next to the program, and in the repo.
    pub fn find() -> Result<Self, String> {
        let program = std::env::current_exe().ok();
        let places = [
            Some(PathBuf::from("data")),
            program.and_then(|path| Some(path.parent()?.join("data"))),
            Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")),
        ];
        let path = places.into_iter().flatten().find(|path| path.join("feel.toml").is_file());
        let path = path.ok_or("I can't find the data folder with feel.toml in it")?;
        Ok(DataFolder { path, seen: (None, 0) })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Where a file goes that belongs next to the data folder.
    pub fn beside(&self, name: &str) -> PathBuf {
        self.path.with_file_name(name)
    }

    /// The folder that the data folder is in.
    pub fn home(&self) -> PathBuf {
        self.path.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    /// Reads every data file. The sim checks what's in them.
    pub fn read(&mut self) -> Result<GameData, String> {
        self.seen = self.look();
        let mut files = Vec::new();
        for (name, path) in self.files() {
            let text =
                std::fs::read_to_string(&path).map_err(|error| format!("{name}: {error}"))?;
            files.push((name, text));
        }
        GameData::from_files(&files).map_err(|error| error.to_string())
    }

    /// How good the bots are that people can fight against.
    pub fn read_skills(&self) -> Result<Skills, String> {
        let text = std::fs::read_to_string(self.path.join(FILE));
        Skills::read(&text.map_err(|error| format!("{FILE}: {error}"))?)
    }

    /// Whether anything was saved since the last read.
    pub fn changed(&self) -> bool {
        self.look() != self.seen
    }

    /// The next look finds something new, whatever is on the disk.
    pub fn forget(&mut self) {
        self.seen = (None, 0);
    }

    fn look(&self) -> (Option<SystemTime>, usize) {
        let files = self.files();
        let saved = |(_, path): &(String, PathBuf)| path.metadata().ok()?.modified().ok();
        (files.iter().filter_map(saved).max(), files.len())
    }

    /// All data files, with their names as the sim wants them.
    fn files(&self) -> Vec<(String, PathBuf)> {
        let mut files = Vec::new();
        for folder in FOLDERS {
            let Ok(entries) = std::fs::read_dir(self.path.join(folder)) else { continue };
            for path in entries.flatten().map(|entry| entry.path()) {
                let name = path.file_name().and_then(|name| name.to_str());
                if let Some(name) = name.filter(|name| name.ends_with(".toml")) {
                    let slash = if folder.is_empty() { "" } else { "/" };
                    files.push((format!("{folder}{slash}{name}"), path.clone()));
                }
            }
        }
        // The same order on every computer.
        files.sort();
        files
    }
}

#[cfg(test)]
impl DataFolder {
    /// A copy that a test can change.
    pub fn at(path: PathBuf) -> Self {
        DataFolder { path, seen: (None, 0) }
    }
}
