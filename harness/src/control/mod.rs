//! Debug control: a script plays the game and looks at it. One command in JSON
//! per line goes in, and one line with the answer comes out.
//!
//! ```text
//! {"do":"start","players":4,"seed":7,"bots":[0,1,2,3]}
//! {"ok":true,"frame":0,"hash":"0f3c..."}
//! {"do":"step","until":"knocked_out","frames":3600}
//! {"ok":true,"frame":312,"hash":"9a01...","stepped":312,"event":{...}}
//! ```
//!
//! The harness answers without a screen, and so does the real game when it's
//! started with `--control`. All of the code here is shared. What's different
//! between the two is behind the trait [`Table`].
//!
//! **It only talks through standard input and output.** So the person who
//! starts the program is the one who gives the commands, and nobody else can.
//! Never add a socket or a file to get commands from. A test looks for that.
//!
//! - `lines.rs` reads the lines, and doesn't trust them.
//! - `command.rs` turns a line into a command, or says what's wrong with it.
//! - `feel.rs` changes values from the feel file for one match.
//! - `pad.rs` is a pretend gamepad, for everything around a match.
//! - `answers.rs` writes down what a script gets to see.

mod answers;
mod command;
mod feel;
mod lines;
mod pad;

pub use lines::{Line, Lines, Next};
pub use pad::{Pad, PadButton};

use crate::bots::Bot;
use crate::data::spider_with;
use answers::Log;
use command::{Command, Start, Until};
use serde_json::{Map, Value, json};
use sim::{About, Event, GameData, Input, Look, MatchConfig, Mode, Origin, PlayerSetup, Recorder};
use sim::{Sim, Snapshot, View};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// What kind of match there is right now. It decides what a script may do.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// None yet, or the menu is open.
    Nothing,
    /// A script began it and plays every seat, itself or with bots.
    Script,
    /// People play it, all on this computer.
    People,
    Replay,
    /// Others depend on it, so a script can look and nothing else.
    Online,
}

/// Where a match runs: in the harness without a screen, or in the real game.
/// `Control` asks what's allowed first, so nothing here has to check that.
pub trait Table {
    fn kind(&self) -> Kind;
    fn sim(&self) -> Option<&Sim>;
    /// The data files as they are on the disk right now.
    fn read_data(&mut self) -> Result<GameData, String>;
    /// Begins a match for a script. Time stands still at first.
    fn start(&mut self, config: &MatchConfig, data: GameData) -> Result<(), String>;
    /// Opens a replay at a frame. Time stands still at first.
    fn open_replay(&mut self, path: &Path, frame: u32) -> Result<(), String>;
    /// Plays one frame with the script's inputs. Without any, the match knows
    /// itself what gets pressed. The answer is nothing at the end of a replay.
    fn play_frame(&mut self, inputs: Option<&[Input]>) -> Option<Vec<Event>>;
    /// Goes back to a moment of the match that's running.
    fn load(&mut self, snapshot: &Snapshot);
    fn is_paused(&self) -> bool;
    fn set_paused(&mut self, paused: bool);
    /// Begins to save a picture.
    fn take_picture(&mut self, path: &Path) -> Result<(), String>;
    /// Whether that picture is on the disk by now, and nothing if not yet.
    fn picture(&mut self) -> Option<Result<(), String>>;
    /// Holds a pretend gamepad like this until the next time. Nothing pulls it
    /// out.
    fn hold_pad(&mut self, number: usize, pad: Option<Pad>) -> Result<(), String>;
    /// Ends the program, after the answer.
    fn quit(&mut self);
}

/// Carries out commands, one after the other.
#[derive(Default)]
pub struct Control {
    /// Who plays in the match that the script began, one per player.
    seats: Vec<Seat>,
    /// Writes that match down.
    recorder: Option<Recorder>,
    slots: BTreeMap<String, Slot>,
    log: Log,
    /// The command that isn't done yet.
    job: Option<Job>,
}

#[derive(Clone)]
enum Seat {
    /// The script holds this until it sends something else.
    Held(Input),
    Bot(Bot),
}

/// A moment to come back to. The bots go back as well, or it would become
/// another match.
struct Slot {
    config: MatchConfig,
    snapshot: Snapshot,
    seats: Vec<Seat>,
    recorder: Option<Recorder>,
}

enum Job {
    Step(Step),
    Picture,
}

struct Step {
    /// The match it began in.
    kind: Kind,
    left: u32,
    done: u32,
    until: Option<Until>,
}

/// The fields of an answer. Whoever gets an error gets a sentence.
type Answer = Result<Map<String, Value>, String>;

impl Control {
    /// Carries out one command to the end, however long it takes.
    pub fn answer(&mut self, line: &Line, table: &mut impl Table) -> String {
        let mut answer = self.begin(line, table);
        loop {
            match answer {
                Some(answer) => return answer,
                None => answer = self.go_on(table, Duration::MAX),
            }
        }
    }

    /// Begins with a command. Most are done at once, and then this is the
    /// answer. For the others, `go_on` has it later.
    pub fn begin(&mut self, line: &Line, table: &mut impl Table) -> Option<String> {
        let command = line.as_ref().map_err(String::clone).and_then(|line| command::read(line));
        let answer = command.and_then(|command| self.carry_out(command, table));
        if self.job.is_some() { None } else { Some(answers::line(answer)) }
    }

    /// Whether the last command isn't done yet. The next one has to wait.
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    /// Goes on with the last command for about this long. Returns the answer
    /// once it's done.
    pub fn go_on(&mut self, table: &mut impl Table, time: Duration) -> Option<String> {
        let answer = match self.job.take()? {
            Job::Step(step) => self.go_on_stepping(step, table, time)?,
            Job::Picture => match table.picture() {
                Some(result) => result.map(|()| answers::done(table)),
                None => {
                    self.job = Some(Job::Picture);
                    return None;
                }
            },
        };
        Some(answers::line(answer))
    }

    /// Plays one frame of whatever match there is, and returns what happened.
    /// It's nothing at the end of a replay.
    pub fn play_frame(&mut self, table: &mut impl Table) -> Option<Vec<Value>> {
        let inputs = match table.kind() {
            Kind::Script => Some(self.inputs(table.sim()?)),
            _ => None,
        };
        let events = table.play_frame(inputs.as_deref())?;
        let sim = table.sim()?;
        if let (Some(inputs), Some(recorder)) = (inputs, &mut self.recorder) {
            recorder.add(&inputs, sim.hash());
            if let Some((winner, frame)) = answers::match_winner(&events) {
                recorder.decided(winner, frame);
            }
        }
        Some(self.log.add(&events, &sim.view()))
    }

    /// Remembers what happened in frames that were played without a script.
    pub fn note(&mut self, events: &[Event], view: &View) {
        self.log.add(events, view);
    }

    fn inputs(&mut self, sim: &Sim) -> Vec<Input> {
        let (view, solids) = (sim.view(), sim.solids());
        let input = |(player, seat): (usize, &mut Seat)| match seat {
            Seat::Held(input) => *input,
            Seat::Bot(bot) => bot.next(&view, &solids, player),
        };
        self.seats.iter_mut().enumerate().map(input).collect()
    }

    /// Does what the command says. A command that takes longer becomes the job.
    fn carry_out(&mut self, command: Command, table: &mut impl Table) -> Answer {
        allow(&command, table.kind())?;
        match command {
            Command::Start(start) => self.start(&start, table)?,
            Command::Replay { path, frame } => {
                table.open_replay(&path, frame)?;
                *self = Control::default();
            }
            Command::Step { frames, until } => {
                table.set_paused(true);
                let step = Step { kind: table.kind(), left: frames, done: 0, until };
                self.job = Some(Job::Step(step));
            }
            Command::Pause => table.set_paused(true),
            Command::Resume => table.set_paused(false),
            Command::Input { player, input } => *self.seat(player)? = Seat::Held(input),
            Command::Bot { player } => {
                let seed = table.sim().map_or(0, |sim| sim.config().seed);
                *self.seat(player)? = Seat::Bot(bot(seed, player));
            }
            Command::State => return Ok(answers::state(table)),
            Command::Events => return Ok(self.log.take(answers::done(table))),
            Command::Screenshot { path } => {
                table.take_picture(&path)?;
                self.job = Some(Job::Picture);
            }
            Command::Save { slot } => self.save(slot, table)?,
            Command::Load { slot } => self.load(&slot, table)?,
            Command::SaveReplay { path } => self.save_replay(&path)?,
            Command::Pad { number, pad } => table.hold_pad(number, pad)?,
            Command::Quit => table.quit(),
        }
        Ok(answers::done(table))
    }

    fn start(&mut self, start: &Start, table: &mut impl Table) -> Result<(), String> {
        let sword = |seat: usize| start.swords.get(seat).map_or(sim::REGULAR_SWORD, String::as_str);
        let name = |names: &[String], seat: usize| names.get(seat).cloned().unwrap_or_default();
        let player = |seat| PlayerSetup {
            spider: spider_with(sword(seat)),
            look: Look { color: name(&start.colors, seat), head: name(&start.heads, seat) },
        };
        let players = (0..start.players).map(player).collect();
        let config = MatchConfig {
            seed: start.seed,
            mode: Mode::Versus,
            maps: start.maps.clone(),
            players,
            modifiers: start.modifiers.clone(),
            wins_needed: start.wins_needed,
            weapons: start.weapons.clone(),
        };
        let mut seats = vec![Seat::Held(command::still()); start.players];
        for number in &start.bots {
            let seat = seats.get_mut(*number).ok_or_else(|| no_player(*number))?;
            *seat = Seat::Bot(bot(start.seed, *number));
        }
        let data = feel::change(table.read_data()?, &start.feel)?;
        // This also finds every mistake in the setup before anything changes.
        let recorder = Recorder::new(about(start.players), &config, &data);
        let recorder = recorder.map_err(|error| error.to_string())?;
        table.start(&config, data)?;
        *self = Control { seats, recorder: Some(recorder), ..Control::default() };
        if let Some(sim) = table.sim() {
            self.log.add(sim.events(), &sim.view());
        }
        Ok(())
    }

    fn seat(&mut self, player: usize) -> Result<&mut Seat, String> {
        self.seats.get_mut(player).ok_or_else(|| no_player(player))
    }

    /// Plays frames until it's done or out of time. Nothing means that it has to
    /// go on later.
    fn go_on_stepping(
        &mut self,
        mut step: Step,
        table: &mut impl Table,
        time: Duration,
    ) -> Option<Answer> {
        let started = Instant::now();
        let mut found = None;
        let mut is_over = false;
        while step.left > 0 && found.is_none() && !is_over {
            // In the real game, somebody can press a key in the middle of it.
            if table.kind() != step.kind {
                return Some(Err("The match ended in the middle of this step.".into()));
            }
            if started.elapsed() >= time {
                self.job = Some(Job::Step(step));
                return None;
            }
            match self.play_frame(table) {
                Some(events) => {
                    (step.left, step.done) = (step.left - 1, step.done + 1);
                    let fits = |event: &Value| step.until.as_ref().is_some_and(|it| it.fits(event));
                    found = events.into_iter().find(fits);
                }
                None => is_over = true,
            }
        }
        let mut answer = answers::done(table);
        answer.insert("stepped".into(), json!(step.done));
        if step.until.is_some() {
            // Nothing if it didn't happen within that many frames.
            answer.insert("event".into(), found.unwrap_or_default());
        }
        if is_over {
            answer.insert("replay_is_over".into(), json!(true));
        }
        Some(Ok(answer))
    }

    fn save(&mut self, name: String, table: &impl Table) -> Result<(), String> {
        let sim = table.sim().ok_or(NO_MATCH)?;
        // Only the script's own match has these.
        let is_ours = table.kind() == Kind::Script;
        let slot = Slot {
            config: sim.config().clone(),
            snapshot: sim.save(),
            seats: self.seats.clone(),
            recorder: self.recorder.clone().filter(|_| is_ours),
        };
        self.slots.insert(name, slot);
        Ok(())
    }

    fn load(&mut self, name: &str, table: &mut impl Table) -> Result<(), String> {
        let slot =
            self.slots.get(name).ok_or_else(|| format!("Nothing is saved as \"{name}\"."))?;
        // A snapshot only makes sense in the match that it comes from.
        if table.sim().map(Sim::config) != Some(&slot.config) {
            return Err(format!("\"{name}\" was saved in another match."));
        }
        table.load(&slot.snapshot);
        self.seats.clone_from(&slot.seats);
        self.recorder.clone_from(&slot.recorder);
        self.log = Log::default();
        Ok(())
    }

    fn save_replay(&self, path: &Path) -> Result<(), String> {
        // The match may go on, so only a copy ends here.
        let mut recorder = self.recorder.clone().ok_or(NO_MATCH)?;
        recorder.finish();
        std::fs::write(path, recorder.take())
            .map_err(|error| format!("I can't write {}: {error}", path.display()))
    }
}

const NO_MATCH: &str = "There's no match yet. Begin one with start, or open a replay.";

/// Whether a command makes sense in this kind of match. **Online, everything is
/// refused that isn't on the list**, so a new command can't slip through.
fn allow(command: &Command, kind: Kind) -> Result<(), String> {
    let only_looks =
        matches!(command, Command::State | Command::Events | Command::Screenshot { .. });
    // Someone with a gamepad can press buttons anywhere, and most of all in a menu.
    let needs_no_match = matches!(
        command,
        Command::Start(_) | Command::Replay { .. } | Command::Pad { .. } | Command::Quit
    );
    let plays =
        matches!(command, Command::Input { .. } | Command::Bot { .. } | Command::SaveReplay { .. });
    let saves = matches!(command, Command::Save { .. } | Command::Load { .. });
    match kind {
        Kind::Online if !only_looks => {
            Err("This is an online match. A script can only look: state, events, screenshot."
                .into())
        }
        Kind::Nothing if !only_looks && !needs_no_match => Err(NO_MATCH.into()),
        Kind::People if plays => {
            Err("People play this match. A script only plays in one that it began with start."
                .into())
        }
        Kind::Replay if plays || saves => {
            Err("This is a replay. It plays by itself, and replay opens it at any frame.".into())
        }
        _ => Ok(()),
    }
}

fn no_player(number: usize) -> String {
    format!("There's no player {number} in this match. The first one is 0.")
}

/// The same bots as in `harness record`, so a match can be played either way.
fn bot(seed: u64, player: usize) -> Bot {
    Bot::new(seed.wrapping_mul(1000).wrapping_add(player as u64 + 1))
}

fn about(players: usize) -> About {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    About {
        origin: Origin::here(),
        began: now.map_or(0, |time| time.as_secs()),
        // Without names, everyone is called by their color.
        names: vec![String::new(); players],
    }
}
