//! Reads commands, one per line, on a thread of its own. Reading waits until
//! there's something, and the game can't wait.

use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, sync_channel};
use std::time::Duration;

/// A command, or what's wrong with that line.
pub type Line = Result<String, String>;

/// No command comes close to this.
pub const MOST_BYTES: usize = 64 * 1024;

/// So many lines get read ahead. After that, whoever writes them has to wait.
const MOST_WAITING: usize = 100;

pub struct Lines(Receiver<Line>);

pub enum Next {
    Line(Line),
    NotYet,
    /// Nothing comes anymore.
    End,
}

impl Lines {
    pub fn read(source: impl Read + Send + 'static) -> Self {
        let (sender, lines) = sync_channel(MOST_WAITING);
        std::thread::spawn(move || {
            let mut source = BufReader::new(source);
            while let Some(line) = read_line(&mut source) {
                let is_empty = line.as_ref().is_ok_and(|line| line.trim().is_empty());
                if !is_empty && sender.send(line).is_err() {
                    break;
                }
            }
        });
        Lines(lines)
    }

    /// The next line if it's there already.
    pub fn next(&self) -> Next {
        match self.0.try_recv() {
            Ok(line) => Next::Line(line),
            Err(TryRecvError::Empty) => Next::NotYet,
            Err(TryRecvError::Disconnected) => Next::End,
        }
    }

    /// Waits for the next line, but not longer than this if there's a limit.
    pub fn wait(&self, limit: Option<Duration>) -> Next {
        match limit {
            None => self.0.recv().map_or(Next::End, Next::Line),
            Some(limit) => match self.0.recv_timeout(limit) {
                Ok(line) => Next::Line(line),
                Err(RecvTimeoutError::Timeout) => Next::NotYet,
                Err(RecvTimeoutError::Disconnected) => Next::End,
            },
        }
    }
}

/// Never holds more than one line of the allowed length in memory, whatever
/// comes in. Nothing means that this was the end.
fn read_line(source: &mut impl BufRead) -> Option<Line> {
    let mut bytes = Vec::new();
    let limit = MOST_BYTES as u64 + 1;
    if source.by_ref().take(limit).read_until(b'\n', &mut bytes).ok()? == 0 {
        return None;
    }
    if bytes.len() > MOST_BYTES && bytes.last() != Some(&b'\n') {
        source.skip_until(b'\n').ok()?;
        return Some(Err(format!("This line is longer than {MOST_BYTES} bytes.")));
    }
    Some(String::from_utf8(bytes).map_err(|_| "This line isn't text (UTF-8).".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: Vec<u8>) -> Vec<Line> {
        let lines = Lines::read(std::io::Cursor::new(source));
        let mut all = Vec::new();
        while let Next::Line(line) = lines.wait(None) {
            all.push(line);
        }
        assert!(matches!(lines.next(), Next::End));
        all
    }

    #[test]
    fn a_bad_line_does_not_harm_the_next_one() {
        let long = "x".repeat(MOST_BYTES * 3);
        let mut source = format!("one\r\n\n  \n{long}\ntwo\n").into_bytes();
        source.extend(b"\xff\xfe\nthree");
        let lines = read(source);
        assert_eq!(lines[0].as_deref().map(str::trim), Ok("one"));
        assert!(lines[1].as_ref().unwrap_err().contains("longer than 65536"));
        assert_eq!(lines[2].as_deref().map(str::trim), Ok("two"));
        assert!(lines[3].as_ref().unwrap_err().contains("UTF-8"));
        // The last line doesn't need an end.
        assert_eq!((lines[4].as_deref(), lines.len()), (Ok("three"), 5));
    }

    #[test]
    fn the_longest_line_still_works() {
        let longest = "x".repeat(MOST_BYTES);
        assert_eq!(
            read(format!("{longest}\ny").into_bytes()),
            [Ok(longest + "\n"), Ok("y".into())]
        );
        assert_eq!(read(Vec::new()), []);
    }
}
