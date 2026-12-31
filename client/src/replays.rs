//! The replays in the folder: reading them, and what the list says about each.

use crate::looks::Looks;
use crate::remembered::clean_name;
use sim::{FRAMES_PER_SECOND, MOST_REPLAY_BYTES, Replay};
use std::io::Read;
use std::path::{Path, PathBuf};

/// A folder can have more, but nobody scrolls that far.
const MOST_SHOWN: usize = 100;

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// Or why it can't be played.
    pub about: Result<Summary, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// Seconds since the beginning of 1970.
    pub began: u64,
    pub names: Vec<String>,
    pub looks: Looks,
    pub frames: u32,
    pub winner: Option<usize>,
}

/// All replays in the folder, the newest first.
pub fn find(folder: &Path) -> Vec<Entry> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.retain(|path| path.extension().is_some_and(|it| it == "replay"));
    // The names are dates, unless someone has changed them.
    paths.sort();
    let entry = |path: PathBuf| Entry { about: read(&path).map(|it| summary(&it)), path };
    let mut entries: Vec<Entry> = paths.into_iter().rev().take(MOST_SHOWN).map(entry).collect();
    entries.sort_by_key(|entry| {
        let began = entry.about.as_ref().map_or(0, |about| about.began);
        std::cmp::Reverse(began)
    });
    entries
}

/// Doesn't read more than a replay can have, because any file could be meant.
pub fn read(path: &Path) -> Result<Replay, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MOST_REPLAY_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("I can't read the replay: {error}"))?;
    Replay::from_bytes(&bytes).map_err(|error| error.to_string())
}

fn summary(replay: &Replay) -> Summary {
    let about = replay.about();
    let (frames, winner) = (replay.frames(), replay.winner());
    let looks = Looks::of(&replay.config().players);
    Summary { began: about.began, names: names(replay), looks, frames, winner }
}

/// Everyone's name. On one computer that's the color. The file can come from
/// anywhere, so only what fits on the screen gets through.
pub fn names(replay: &Replay) -> Vec<String> {
    let looks = Looks::of(&replay.config().players);
    let name = |(player, name): (usize, &String)| {
        let name = Some(clean_name(name)).filter(|name| !name.is_empty());
        name.unwrap_or_else(|| looks.name(player).into())
    };
    replay.about().names.iter().enumerate().map(name).collect()
}

/// How long ago something was, roughly.
pub fn how_long_ago(then: u64, now: u64) -> String {
    let some = |count: u64, what: &str| match count {
        1 => format!("1 {what} ago"),
        _ => format!("{count} {what}s ago"),
    };
    match now.saturating_sub(then) / 60 {
        0 => "just now".into(),
        minutes @ 1..60 => some(minutes, "minute"),
        minutes @ 60..1440 => some(minutes / 60, "hour"),
        minutes => some(minutes / 1440, "day"),
    }
}

/// Minutes and seconds.
pub fn time(frames: u32) -> String {
    let seconds = frames / FRAMES_PER_SECOND;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_is_told_the_way_people_do() {
        let ago = |seconds: u64| how_long_ago(1_000_000, 1_000_000 + seconds);
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(59 * 60), "59 minutes ago");
        assert_eq!(ago(5 * 3600 + 7), "5 hours ago");
        assert_eq!(ago(49 * 3600), "2 days ago");
        // A clock that was changed in between.
        assert_eq!(how_long_ago(100, 50), "just now");
        assert_eq!(
            (time(0), time(3660), time(36000)),
            ("0:00".into(), "1:01".into(), "10:00".into())
        );
    }

    #[test]
    fn broken_files_are_in_the_list_with_a_reason() {
        let folder = std::env::temp_dir().join(format!("spiders-{}-list", std::process::id()));
        assert_eq!(find(&folder), []);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.replay"), "nothing").unwrap();
        std::fs::write(folder.join("b.txt"), "nothing").unwrap();
        let entries = find(&folder);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].about, Err("This isn't a replay.".into()));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
