//! Plays replays again and compares the hashes.

use crate::{HELP, time};
use sim::{MOST_REPLAY_BYTES, Playback, Replay};
use std::io::Read;
use std::path::{Path, PathBuf};

pub fn run(words: &[String]) -> Result<(), String> {
    if words.is_empty() {
        return Err(HELP.into());
    }
    let files = files(words)?;
    let mut wrong = 0;
    for file in &files {
        match verify(file) {
            Ok(result) => println!("OK     {}: {result}", file.display()),
            Err(problem) => {
                wrong += 1;
                println!("WRONG  {}: {problem}", file.display());
            }
        }
    }
    if wrong > 0 {
        return Err(format!("{wrong} of {} replays went wrong.", files.len()));
    }
    Ok(())
}

/// A folder stands for all the replays in it.
fn files(words: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for path in words.iter().map(PathBuf::from) {
        if !path.is_dir() {
            files.push(path);
            continue;
        }
        let entries = std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut inside: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        inside.retain(|path| path.extension().is_some_and(|it| it == "replay"));
        if inside.is_empty() {
            return Err(format!("There are no replays in {}.", path.display()));
        }
        inside.sort();
        files.extend(inside);
    }
    Ok(files)
}

fn verify(file: &Path) -> Result<String, String> {
    let bytes = read(file).map_err(|error| error.to_string())?;
    let replay = Replay::from_bytes(&bytes).map_err(|error| error.to_string())?;
    let frames = replay.frames();
    let (players, origin) = (replay.players(), replay.about().origin.clone());
    let end = if replay.is_finished() { "" } else { ", but the end of the file is missing" };
    let mut playback = Playback::new(replay).map_err(|error| error.to_string())?;
    let warning = playback.warning().map(|it| format!("\n       {it}")).unwrap_or_default();
    match playback.verify() {
        Ok(()) => Ok(format!(
            "the same in all {frames} frames ({}, players: {players}){end}. Made by {origin}.{warning}",
            time(frames)
        )),
        Err(difference) => Err(format!(
            "{difference}, that's after {}. Made by {origin}.{warning}",
            time(difference.same)
        )),
    }
}

/// Doesn't read more than a replay can have, because any file could be meant.
fn read(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(file)?.take(MOST_REPLAY_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}
