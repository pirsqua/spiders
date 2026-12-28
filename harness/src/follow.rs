//! Follows the commands of a script, without a screen. What the commands do is
//! in `control`, and the game uses the same code.

use crate::HELP;
use harness::control::{Control, Lines, Next, Table};
use harness::headless::Headless;
use std::io::Write;
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / sim::FRAMES_PER_SECOND as u64);

pub fn run(words: &[String]) -> Result<(), String> {
    let folder = match words {
        [] => "data",
        [word] => word.strip_prefix("data=").ok_or(HELP)?,
        _ => return Err(HELP.into()),
    };
    let lines = Lines::read(std::io::stdin());
    let (mut control, mut table) = (Control::default(), Headless::new(folder));
    // When the next frame is due, for as long as time runs.
    let mut due = Instant::now();
    while !table.has_quit {
        let wait = due.saturating_duration_since(Instant::now());
        match lines.wait((!table.is_paused()).then_some(wait)) {
            Next::Line(line) => {
                let answer = control.answer(&line, &mut table);
                if writeln!(std::io::stdout(), "{answer}").is_err() {
                    // Nobody reads the answers anymore.
                    break;
                }
            }
            Next::NotYet => {
                control.play_frame(&mut table);
                // After a pause it goes on from now and doesn't catch up.
                due = (due + FRAME).max(Instant::now());
            }
            Next::End => break,
        }
    }
    Ok(())
}
