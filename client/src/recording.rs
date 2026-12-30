//! Writes every match into a file while it's played, in the folder `replays`
//! next to `data`. What's in such a file is decided in the `sim` crate.
//!
//! A disk can take its time, so a thread does the writing. After a crash, all
//! but the last few seconds are in the file.

use sim::{About, Event, EventKind, GameData, Input, MatchConfig, Origin, Recorder, SetupError};
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::SystemTime;

/// The folder for replays, next to `data`.
pub const FOLDER: &str = "replays";

/// Three seconds. A match that's over before that leaves no file.
const FRAMES_PER_WRITE: u32 = 3 * sim::FRAMES_PER_SECOND;

/// How many replays stay. Older ones get deleted, unless someone has renamed
/// them.
pub const KEPT: usize = 30;

pub struct Recording {
    recorder: Recorder,
    /// How many frames were recorded when bytes went to the writer.
    sent: u32,
    jobs: Option<Sender<Job>>,
    /// Ends when there are no more jobs, or with a sentence about what's wrong.
    writer: Option<JoinHandle<Result<(), String>>>,
}

enum Job {
    Write(Vec<u8>),
    /// Puts a copy of the file somewhere else.
    CopyTo(PathBuf),
}

impl Recording {
    /// For a match that's about to play its first frame. `names` has one entry
    /// per player, empty for people who only have a color.
    pub fn start(
        folder: &Path,
        names: Vec<String>,
        config: &MatchConfig,
        data: &GameData,
    ) -> Result<Self, SetupError> {
        let began = now();
        let recorder = Recorder::new(About { origin: Origin::here(), began, names }, config, data)?;
        let (jobs, list) = channel();
        let folder = folder.to_path_buf();
        let writer = std::thread::spawn(move || write_down(&folder, &file_name(began), &list));
        Ok(Recording { recorder, sent: 0, jobs: Some(jobs), writer: Some(writer) })
    }

    /// One more frame of a match on this computer.
    pub fn add(&mut self, inputs: &[Input], hash: u64, events: &[Event]) {
        self.notice_winner(events);
        self.recorder.add(inputs, hash);
        self.write_if_due();
    }

    /// Whatever is new and certain in an online match. `events` are the ones from
    /// its last update.
    pub fn follow(&mut self, session: &net::Session, events: &[Event]) {
        self.notice_winner(events);
        session.record(&mut self.recorder);
        self.write_if_due();
    }

    fn notice_winner(&mut self, events: &[Event]) {
        for event in events {
            if let EventKind::MatchOver { winner } = event.kind {
                self.recorder.decided(winner, event.frame);
            }
        }
    }

    /// The data files changed in the middle of the match.
    pub fn reload(&mut self, data: &GameData) {
        self.recorder.reload(data);
    }

    fn write_if_due(&mut self) {
        let is_due = self.recorder.frame() >= self.sent + FRAMES_PER_WRITE;
        if is_due || self.recorder.is_finished() {
            self.write();
        }
    }

    fn write(&mut self) {
        let bytes = self.recorder.take();
        if !bytes.is_empty() {
            self.sent = self.recorder.frame();
            self.give(Job::Write(bytes));
        }
    }

    fn give(&mut self, job: Job) {
        if let Some(jobs) = &self.jobs {
            // If the writer has given up, nobody listens. `problem` says why.
            let _ = jobs.send(job);
        }
    }

    /// Nothing more comes. The rest gets written.
    pub fn finish(&mut self) {
        self.recorder.finish();
        if self.recorder.frame() >= FRAMES_PER_WRITE {
            self.write();
        }
    }

    /// Ends the recording and also puts it somewhere else, however short it is.
    pub fn finish_with_copy(&mut self, path: PathBuf) {
        self.recorder.finish();
        self.write();
        self.give(Job::CopyTo(path));
    }

    /// What went wrong with the file. The answer comes only once.
    pub fn problem(&mut self) -> Option<String> {
        let writer = self.writer.take_if(|writer| writer.is_finished())?;
        match writer.join() {
            Ok(result) => result.err(),
            Err(_) => Some("Writing the replay failed.".into()),
        }
    }

    /// Finishes, and waits until everything is on the disk. Only for the moment
    /// when the program ends, because it can take a while.
    pub fn finish_and_wait(&mut self) {
        self.finish();
        self.jobs = None;
        if let Some(Ok(Err(problem))) = self.writer.take().map(JoinHandle::join) {
            eprintln!("{problem}");
        }
    }
}

impl Drop for Recording {
    /// Leaving a match in the middle ends its recording as well.
    fn drop(&mut self) {
        if std::thread::panicking() {
            // The game is crashing, and the last seconds matter the most.
            self.finish_and_wait();
        } else {
            self.finish();
        }
    }
}

/// Runs on its own thread, until nobody can send a job anymore.
fn write_down(folder: &Path, name: &str, jobs: &Receiver<Job>) -> Result<(), String> {
    let mut open: Option<(PathBuf, File)> = None;
    for job in jobs {
        match (job, &mut open) {
            (Job::Write(bytes), Some((path, file))) => {
                file.write_all(&bytes).map_err(|error| problem(path, &error))?;
            }
            (Job::Write(bytes), None) => {
                let (path, mut file) =
                    create(folder, name).map_err(|error| problem(folder, &error))?;
                if let Err(error) = file.write_all(&bytes) {
                    // Without its beginning, nobody can use it.
                    let _ = std::fs::remove_file(&path);
                    return Err(problem(&path, &error));
                }
                open = Some((path, file));
                delete_old_ones(folder);
            }
            (Job::CopyTo(to), Some((path, _))) => {
                std::fs::copy(path, &to).map_err(|error| problem(&to, &error))?;
            }
            (Job::CopyTo(_), None) => {}
        }
    }
    Ok(())
}

fn problem(path: &Path, error: &std::io::Error) -> String {
    format!("This match isn't recorded: {}: {error}", path.display())
}

/// Two copies of the game can start a match in the same second. The second one
/// gets a number behind the name.
fn create(folder: &Path, name: &str) -> std::io::Result<(PathBuf, File)> {
    std::fs::create_dir_all(folder)?;
    let mut number = 1;
    loop {
        let path = match number {
            1 => folder.join(format!("{name}.replay")),
            _ => folder.join(format!("{name}-{number}.replay")),
        };
        match File::create_new(&path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists && number < 100 => number += 1,
            result => return result.map(|file| (path, file)),
        }
    }
}

/// Only files that still have the name they got here. It doesn't matter if one
/// can't be deleted.
fn delete_old_ones(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    files.retain(|path| path.file_name().and_then(|it| it.to_str()).is_some_and(is_our_name));
    // The oldest ones come first.
    files.sort();
    for path in files.iter().take(files.len().saturating_sub(KEPT)) {
        let _ = std::fs::remove_file(path);
    }
}

/// Like `2026-12-28_04-15-09.replay`, maybe with a number behind the time.
fn is_our_name(name: &str) -> bool {
    let Some(name) = name.strip_suffix(".replay") else { return false };
    let Some((time, number)) = name.split_at_checked(19) else { return false };
    let fits = |(c, pattern): (char, char)| match pattern {
        '0' => c.is_ascii_digit(),
        _ => c == pattern,
    };
    let number = number.strip_prefix('-').unwrap_or(number);
    time.chars().zip("0000-00-00_00-00-00".chars()).all(fits)
        && number.chars().all(|c| c.is_ascii_digit())
}

/// Seconds since the beginning of 1970.
pub fn now() -> u64 {
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    time.map_or(0, |time| time.as_secs())
}

/// Date and time, so that the names sort by age. It's the time in UTC, because
/// Rust can't tell in which time zone this computer is.
fn file_name(seconds: u64) -> String {
    let (hour, minute, second) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let (year, month, day) = date(seconds / (24 * 3600));
    format!("{year:04}-{month:02}-{day:02}_{hour:02}-{minute:02}-{second:02}")
}

/// Year, month and day, counted from 1 January 1970.
fn date(mut days: u64) -> (u64, usize, u64) {
    let is_leap =
        |year: u64| year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let mut year = 1970;
    while days >= 365 + u64::from(is_leap(year)) {
        days -= 365 + u64::from(is_leap(year));
        year += 1;
    }
    let february = 28 + u64::from(is_leap(year));
    let months = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 0;
    while days >= months[month] {
        days -= months[month];
        month += 1;
    }
    (year, month + 1, days + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DataFolder;
    use crate::picks::Picks;
    use sim::{Playback, Replay, Sim};

    fn folder(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!("spiders-{}-replays-{test}", std::process::id()))
    }

    /// Plays without anybody at the controls and records it.
    fn play(folder: &Path, frames: u32) -> Recording {
        let data = DataFolder::find().unwrap().read().unwrap();
        let mut sim = Sim::new(&Picks::default().config(2, 1), &data).unwrap();
        let names = vec![String::new(); 2];
        let mut recording = Recording::start(folder, names, sim.config(), &data).unwrap();
        for _ in 0..frames {
            sim.step(&[]);
            recording.add(&[], sim.hash(), sim.events());
        }
        recording
    }

    fn files(folder: &Path) -> Vec<PathBuf> {
        let mut files: Vec<_> =
            std::fs::read_dir(folder).unwrap().flatten().map(|it| it.path()).collect();
        files.sort();
        files
    }

    fn read(path: &Path) -> Replay {
        Replay::from_bytes(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn a_match_is_in_the_file_while_it_runs_and_complete_afterwards() {
        let folder = folder("running");
        let mut recording = play(&folder, 500);
        // The way it looks after a crash: everything that was sent so far.
        for _ in 0..500 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            if folder.is_dir() && files(&folder).first().is_some_and(|it| read(it).frames() == 360)
            {
                break;
            }
        }
        let files = files(&folder);
        assert_eq!((files.len(), read(&files[0]).frames()), (1, 360));
        assert!(!read(&files[0]).is_finished());

        recording.finish_and_wait();
        let replay = read(&files[0]);
        assert_eq!((replay.frames(), replay.is_finished()), (500, true));
        assert_eq!(Playback::new(replay).unwrap().verify(), Ok(()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_very_short_match_leaves_no_file_unless_someone_wants_it() {
        let folder = folder("short");
        play(&folder, 100).finish_and_wait();
        assert!(!folder.exists());
        let mut recording = play(&folder, 100);
        let copy = folder.join("copy");
        recording.finish_with_copy(copy.clone());
        recording.finish_and_wait();
        assert_eq!(read(&copy).frames(), 100);
        assert_eq!(files(&folder).len(), 2);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_the_last_ones_stay() {
        let folder = folder("many");
        std::fs::create_dir_all(&folder).unwrap();
        for day in 1..=31 {
            std::fs::write(folder.join(format!("2026-01-{day:02}_10-00-00.replay")), "").unwrap();
        }
        // Old as well, but somebody wants to keep these.
        for name in ["2025-01-01_10-00-00 best.replay", "Sam.replay", "notes.txt"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        play(&folder, 200).finish_and_wait();
        let files = files(&folder);
        assert_eq!(files.len(), KEPT + 3);
        assert!(files[0].ends_with("2025-01-01_10-00-00 best.replay"), "{files:?}");
        assert!(files[1].ends_with("2026-01-03_10-00-00.replay"), "{files:?}");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn two_matches_in_the_same_second_get_their_own_files() {
        let folder = folder("same");
        let first = create(&folder, "2026-01-01_10-00-00").unwrap().0;
        let second = create(&folder, "2026-01-01_10-00-00").unwrap().0;
        assert!(second.ends_with("2026-01-01_10-00-00-2.replay"));
        for path in [first, second] {
            assert!(is_our_name(path.file_name().unwrap().to_str().unwrap()));
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A file where the folder should be is as bad as a disk that can't be
    /// written.
    #[test]
    fn a_disk_that_cannot_be_written_gives_a_message() {
        let folder = folder("disk");
        std::fs::write(&folder, "").unwrap();
        let mut recording = play(&folder, 1000);
        let mut problem = None;
        for _ in 0..500 {
            problem = problem.or_else(|| recording.problem());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(problem.unwrap().starts_with("This match isn't recorded"));
        recording.finish_and_wait();
        std::fs::remove_file(folder).unwrap();
    }

    #[test]
    fn names_are_dates() {
        assert_eq!(file_name(0), "1970-01-01_00-00-00");
        assert_eq!(file_name(951_782_399), "2000-02-28_23-59-59");
        assert_eq!(file_name(951_782_400), "2000-02-29_00-00-00");
        assert_eq!(file_name(1_798_761_599), "2026-12-31_23-59-59");
        assert_eq!(file_name(1_798_761_600), "2027-01-01_00-00-00");
    }
}
