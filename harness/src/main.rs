//! Plays the game without a screen, for tests, CI and finding bugs.
//!
//! Every command is a file of its own and gets the words that come after its
//! name.

mod follow;
mod record;
mod verify;

use std::process::ExitCode;

const HELP: &str = "\
harness verify FILE...
    Plays replays again and compares the hashes. A folder means all replays in
    it. Fails if one of them goes differently or can't be read.

harness record FILE [players=4] [seconds=60] [seed=1] [data=data]
    Lets bots play by the files in the data folder, and writes a replay. It
    ends early if somebody wins the match.

harness control [data=data]
    Takes commands in JSON, one per line, and answers each with one line. A
    script can play a match with it and look at every frame. DESIGN.md has the
    commands in section 9.";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let result = match words.split_first() {
        Some((command, rest)) if command == "verify" => verify::run(rest),
        Some((command, rest)) if command == "record" => record::run(rest),
        Some((command, rest)) if command == "control" => follow::run(rest),
        _ => Err(HELP.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

/// Minutes and seconds.
fn time(frames: u32) -> String {
    let seconds = frames / sim::FRAMES_PER_SECOND;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
