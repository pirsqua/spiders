//! Debug control in the real game: a script plays, looks and takes pictures
//! with the same commands as in the harness. The commands themselves are in
//! `harness/src/control`. Here is only what they do to the match on the screen.
//!
//! It's there only after `--control`, and it only talks through standard input
//! and output. So nobody can use it who couldn't start programs on this
//! computer anyway. Nothing in the menu, a file, a replay or the network may
//! ever create a [`Script`].
//!
//! A match that a script began belongs to the script: no key or gamepad plays
//! in it, and data files that change on the disk don't count. That's why it goes
//! exactly like the same one in the harness. Esc gets the game back.
//!
//! Everything around a match is different: there a script can plug in pretend
//! gamepads (`pretend.rs`), and what they do goes the way of real ones.

use crate::aim::Pointer;
use crate::controls::Seats;
use crate::draw::Scene;
use crate::game::{FRAME, Game};
use crate::menu::Screen;
use crate::pretend::{Driver, PretendPads};
use crate::screen::sign_colors;
use crate::watch::Watching;
use crate::{Clock, Session, banner, message};
use bevy::platform::cell::SyncCell;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use harness::control::{Control, Kind, Lines, Next, Pad, Table};
use sim::{Event, GameData, Input, MatchConfig, Sim, Snapshot, View};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a picture may take because of a script. A long step goes on in the
/// next one, so that the window never freezes.
const TIME_PER_PICTURE: Duration = Duration::from_millis(100);

/// Before this many pictures, some of the shaders may not be there yet, and the
/// screen is black.
const FIRST_PICTURES: u32 = 10;

/// A picture that isn't there after this long doesn't come anymore.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

pub struct Script {
    /// The cell is only there because Bevy wants to share everything.
    lines: SyncCell<Lines>,
    control: Control,
    picture: Picture,
    pads: PretendPads,
    /// The game has just heard of a change of a gamepad, and gets one picture to
    /// do something about it before the next command.
    waits: bool,
}

/// A picture on its way to the disk.
#[derive(Default)]
enum Picture {
    #[default]
    Nothing,
    Wanted(PathBuf),
    Coming {
        since: Instant,
        result: SaveResult,
    },
}

/// Nothing until the file is written.
pub type SaveResult = Arc<Mutex<Option<Result<(), String>>>>;

impl Script {
    pub fn new(source: impl Read + Send + 'static) -> Self {
        let lines = SyncCell::new(Lines::read(source));
        Script {
            lines,
            control: Control::default(),
            picture: Picture::default(),
            pads: PretendPads::default(),
            waits: false,
        }
    }

    /// Remembers what happened in frames that the script didn't play.
    pub fn note(&mut self, events: &[Event], view: &View) {
        self.control.note(events, view);
    }

    /// Carries out what's waiting, and returns the answers.
    fn work(&mut self, session: &mut Session, seats: &mut Seats, aspect: f32) -> Work {
        let started = Instant::now();
        let mut work = Work::default();
        while !work.quit && !self.pads.has_news() {
            let left = TIME_PER_PICTURE.saturating_sub(started.elapsed());
            let (picture, pads, quit) = (&mut self.picture, &mut self.pads, &mut work.quit);
            let mut table = OnScreen { session, seats, aspect, picture, pads, quit };
            let answer = if self.control.is_busy() {
                self.control.go_on(&mut table, left)
            } else if left.is_zero() {
                break;
            } else if let Next::Line(line) = self.lines.get().next() {
                self.control.begin(&line, &mut table)
            } else {
                break;
            };
            work.answers.extend(answer);
            if self.control.is_busy() && (left.is_zero() || self.is_waiting_for_picture()) {
                break;
            }
        }
        work
    }

    fn is_waiting_for_picture(&self) -> bool {
        !matches!(self.picture, Picture::Nothing)
    }

    /// Time runs in the script's match. Bots have to think again in every frame.
    fn let_time_pass(&mut self, session: &mut Session, seats: &mut Seats, seconds: f32) {
        for _ in 0..session.game.frames_due(seconds) {
            let (picture, pads, quit) = (&mut self.picture, &mut self.pads, &mut false);
            let mut table = OnScreen { session, seats, aspect: 1.0, picture, pads, quit };
            self.control.play_frame(&mut table);
        }
    }
}

/// What came out of the commands.
#[derive(Default)]
struct Work {
    answers: Vec<String>,
    quit: bool,
}

/// Does what the script says, before anything else gets played or drawn.
pub fn follow(
    mut session: ResMut<Session>,
    mut seats: ResMut<Seats>,
    clock: Res<Clock>,
    window: Single<&Window>,
    mut commands: Commands,
    mut driver: Driver,
    mut exit: MessageWriter<AppExit>,
) {
    // It gets the whole session, so it can't stay inside.
    let Some(mut script) = session.script.take() else { return };
    let aspect = window.width() / window.height().max(1.0);
    let work = if std::mem::take(&mut script.waits) {
        Work::default()
    } else {
        script.work(&mut session, &mut seats, aspect)
    };
    if session.online.is_some() {
        // The others play against people, not against a script.
        script.pads.pull_all_out();
    }
    script.waits = script.pads.has_news();
    script.pads.send(&mut driver);
    for answer in work.answers {
        // If nobody reads them, the game goes on all the same.
        let _ = writeln!(std::io::stdout(), "{answer}");
    }
    if work.quit {
        exit.write(AppExit::Success);
    }
    let is_ours = session.game.by_script && session.online.is_none();
    if is_ours && session.watching.is_none() && !script.control.is_busy() {
        script.let_time_pass(&mut session, &mut seats, clock.seconds);
    }
    if let Picture::Wanted(path) = &script.picture
        && clock.pictures > FIRST_PICTURES
    {
        // Where the camera looks goes next to it, so a script can find a place in
        // the picture: the middle and the size in meters.
        let lens = &session.stage.lens;
        let size = lens.size();
        let where_ = format!(
            "{{\"center\":[{},{}],\"size\":[{},{}],\"free\":{}}}\n",
            lens.center.x, lens.center.y, size.x, size.y, lens.free
        );
        let _ = std::fs::write(path.with_extension("lens.json"), where_);
        // Bevy draws this moment first, and then it hands over the picture.
        let result = SaveResult::default();
        commands
            .spawn(Screenshot::primary_window())
            .observe(save(path.clone(), Arc::clone(&result)));
        script.picture = Picture::Coming { since: Instant::now(), result };
    }
    session.script = Some(script);
}

/// Bevy's own `save_to_disk` doesn't say when it's done or what went wrong.
pub fn save(path: PathBuf, result: SaveResult) -> impl FnMut(On<ScreenshotCaptured>) {
    move |captured| {
        let saved = write(&captured.image, &path);
        if let Ok(mut result) = result.lock() {
            *result = Some(saved);
        }
    }
}

/// How it went with a few pictures, or nothing while one of them is still on its
/// way. A computer without a graphics card can take many seconds for one.
pub fn all_saved(pictures: &[SaveResult], waited: Duration) -> Option<Result<(), String>> {
    for picture in pictures {
        let result = picture.lock().map_or(None, |result| result.clone());
        match result {
            Some(Ok(())) => {}
            Some(problem) => return Some(problem),
            None if waited < LONGEST_WAIT => return None,
            None => return Some(Err("The picture didn't come.".into())),
        }
    }
    Some(Ok(()))
}

fn write(image: &Image, path: &Path) -> Result<(), String> {
    let image = image.clone().try_into_dynamic().map_err(|error| error.to_string())?;
    let saved = image.to_rgb8().save(path);
    saved.map_err(|error| format!("I can't write {}: {error}", path.display()))
}

/// The match on the screen, as a script plays it.
struct OnScreen<'a> {
    session: &'a mut Session,
    seats: &'a mut Seats,
    /// Width of the window divided by its height.
    aspect: f32,
    picture: &'a mut Picture,
    pads: &'a mut PretendPads,
    quit: &'a mut bool,
}

impl OnScreen<'_> {
    /// Moves everything on that's only there to look at: sparks, smoke, legs, the
    /// camera. Without this, a picture after ten frames at once would show them
    /// where they were ten frames ago.
    fn paint(&mut self, seconds: f32) {
        let session = &mut *self.session;
        let shown = session.shown();
        let (view, solids, room) = (shown.view(), shown.sim().solids(), shown.sim().room());
        let needed = shown.sim().wins_needed();
        let (swords, looks) = (shown.sim().swords().to_vec(), shown.looks());
        let (map, map_place) = (shown.sim().map().clone(), shown.sim().map_place());
        let (words, whose) = message(session);
        let note = banner::size(session, self.aspect);
        let pointers = vec![Some(Pointer::Stick); view.players.len()];
        session.stage.paint(&Scene {
            view: &view,
            solids: &solids,
            room,
            map: &map,
            map_place,
            next_webs: &[],
            pointers: &pointers,
            looks: &looks,
            swords: &swords,
            words: (&words, sign_colors(whose, &looks)),
            note,
            needed,
            has_names: false,
            aspect: self.aspect,
            camera: &session.game.data().camera,
            aim: &session.game.data().aim,
            paint: &session.game.data().paint,
            closeup: None,
            seconds,
            real_seconds: seconds,
            hide_fighters: false,
            comfort: session.menu.comfort,
        });
    }

    /// It's another moment now, and nothing that flew around belongs to it.
    fn settle(&mut self) {
        // A new stage gets its map and its air this way.
        self.paint(0.0);
        let session = &mut *self.session;
        session.stage_is_new = false;
        let (view, room) = (session.shown().view(), session.shown().sim().room());
        session.stage.settle(&view, room, &session.game.data().camera);
        session.follow_paint(true);
    }

    /// Another match comes onto the screen.
    fn change_match(&mut self) {
        let session = &mut *self.session;
        session.menu.show(Screen::Closed);
        (session.problem, session.news) = (None, None);
        session.clear_stage();
        self.settle();
    }
}

impl Table for OnScreen<'_> {
    fn kind(&self) -> Kind {
        let session = &*self.session;
        // Online comes first: from the lobby on, others count on this computer.
        if session.online.is_some() {
            Kind::Online
        } else if session.watching.is_some() {
            Kind::Replay
        } else if session.is_show() {
            // The fight behind the menu is only there to look at.
            Kind::Nothing
        } else if session.game.by_script {
            Kind::Script
        } else {
            Kind::People
        }
    }

    fn sim(&self) -> Option<&Sim> {
        match self.kind() {
            Kind::Nothing => None,
            Kind::Online => self.session.online.as_ref()?.session().map(net::Session::sim),
            Kind::Script | Kind::People | Kind::Replay => Some(self.session.shown().sim()),
        }
    }

    fn read_data(&mut self) -> Result<GameData, String> {
        self.session.folder.read()
    }

    fn start(&mut self, config: &MatchConfig, data: GameData) -> Result<(), String> {
        let game = Game::for_script(data, config).map_err(|error| error.to_string())?;
        self.session.game = game;
        self.session.watching = None;
        // Whoever plays after the script gets the values from the disk again.
        self.session.folder.forget();
        self.seats.clear();
        self.change_match();
        Ok(())
    }

    fn open_replay(&mut self, path: &Path, frame: u32) -> Result<(), String> {
        let mut watching = Watching::open(path)?;
        let frames = watching.frames();
        if frame > frames {
            return Err(format!("This replay only has {frames} frames."));
        }
        watching.by_script = true;
        watching.stand_at(frame);
        // `change_match` does everything that a jump needs.
        watching.take_jump();
        self.session.watching = Some(watching);
        self.change_match();
        Ok(())
    }

    fn play_frame(&mut self, inputs: Option<&[Input]>) -> Option<Vec<Event>> {
        let session = &mut *self.session;
        let events = match &mut session.watching {
            Some(watching) => watching.one_frame()?,
            // People play it, so it gets what they're pressing right now.
            None => session.game.one_frame(inputs.unwrap_or(&session.inputs)),
        };
        let view = session.shown().view();
        session.follow_paint(false);
        session.react(&events, &view);
        if self.is_paused() {
            self.paint(FRAME);
        }
        Some(events)
    }

    fn load(&mut self, snapshot: &Snapshot) {
        self.session.game.load(snapshot);
        self.settle();
    }

    fn is_paused(&self) -> bool {
        match (&self.session.online, &self.session.watching) {
            (Some(_), _) => false,
            (_, Some(watching)) => watching.is_paused(),
            _ => self.session.game.paused,
        }
    }

    fn set_paused(&mut self, paused: bool) {
        match &mut self.session.watching {
            Some(watching) => watching.set_paused(paused),
            None => self.session.game.paused = paused,
        }
    }

    fn take_picture(&mut self, path: &Path) -> Result<(), String> {
        *self.picture = Picture::Wanted(path.into());
        Ok(())
    }

    fn picture(&mut self) -> Option<Result<(), String>> {
        let result = match &*self.picture {
            Picture::Nothing => Err("There's no picture on its way.".into()),
            Picture::Wanted(_) => return None,
            Picture::Coming { since, result } => {
                let result = result.lock().ok().and_then(|mut result| result.take());
                match result {
                    Some(result) => result,
                    None if since.elapsed() < LONGEST_WAIT => return None,
                    None => Err("No picture came. Is the window visible?".into()),
                }
            }
        };
        *self.picture = Picture::Nothing;
        Some(result)
    }

    fn hold_pad(&mut self, number: usize, pad: Option<Pad>) -> Result<(), String> {
        self.pads.hold(number, pad);
        Ok(())
    }

    fn quit(&mut self) {
        *self.quit = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::PLAYERS;
    use crate::evening::Computer;
    use crate::menu::{Goal, Item};
    use crate::online::{How, Online, Plan};
    use crate::paint::Ink;
    use crate::picks::Picks;
    use crate::{Options, read_options, restart, start};
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
    use harness::control::PadButton;
    use harness::headless::Headless;
    use harness::{looks, picture};

    /// The game used to quit two seconds after the last picture was asked for. A
    /// computer without a graphics card takes longer than that, so it lost them.
    #[test]
    fn the_game_stays_until_its_pictures_are_saved() {
        let slow = Duration::from_secs(30);
        let (first, second) = (SaveResult::default(), SaveResult::default());
        let both = [first.clone(), second.clone()];
        assert_eq!(all_saved(&both, slow), None);
        *first.lock().unwrap() = Some(Ok(()));
        assert_eq!(all_saved(&both, slow), None);
        assert!(all_saved(&both, LONGEST_WAIT).unwrap().is_err());
        *second.lock().unwrap() = Some(Ok(()));
        assert_eq!(all_saved(&both, slow), Some(Ok(())));
        *second.lock().unwrap() = Some(Err("The disk is full.".into()));
        assert_eq!(all_saved(&both, slow), Some(Err("The disk is full.".into())));
    }

    /// The game right after it was started with these options, without a window.
    fn session(options: &str) -> Session {
        start(&options_from(options)).unwrap()
    }

    fn options_from(options: &str) -> Options {
        read_options(options.split_whitespace().map(String::from))
    }

    /// A picture that came out of the graphics card, more or less.
    fn image(session: &Session) -> Image {
        let png = picture::of(session.shown().sim());
        let kind = ImageType::Extension("png");
        let formats = CompressedImageFormats::NONE;
        let usage = RenderAssetUsages::default();
        Image::from_buffer(&png, kind, formats, true, ImageSampler::Default, usage).unwrap()
    }

    /// Gives commands to the game and returns the answers. Takes the place of
    /// Bevy: it lets the script work once per picture, and saves pictures.
    fn play(session: &mut Session, commands: &str) -> Vec<String> {
        let mut script = Script::new(std::io::Cursor::new(commands.to_string()));
        let mut seats = Seats::default();
        let mut answers = Vec::new();
        for _ in 0..20_000 {
            answers.extend(script.work(session, &mut seats, 16.0 / 9.0).answers);
            if answers.len() == commands.lines().count() {
                return answers;
            }
            if let Picture::Wanted(path) = &script.picture {
                let saved = write(&image(session), path);
                let result = Arc::new(Mutex::new(Some(saved)));
                script.picture = Picture::Coming { since: Instant::now(), result };
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("only {} answers", answers.len());
    }

    fn folder(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("spiders-{}-{test}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Word for word, and with that also the hashes. One of the steps takes longer
    /// than one picture.
    #[test]
    fn the_game_gives_the_same_answers_as_the_harness() {
        let folder = folder("script");
        let replay = folder.join("x.replay").display().to_string().replace('\\', "/");
        let commands = r#"{"do":"state"}
            {"do":"step"}
            {"do":"start","players":3,"seed":5,"bots":[1,2],"feel":{"web":{"pull":80}}}
            {"do":"input","player":0,"input":{"move":[1,0],"aim":[1,1],"hold":["jump"]}}
            {"do":"step","frames":100}
            {"do":"events"}
            {"do":"step","until":"landed","player":0}
            {"do":"save","slot":"a"}
            {"do":"step","frames":1000}
            {"do":"state"}
            {"do":"load","slot":"a"}
            {"do":"state"}
            {"do":"events"}
            {"do":"step","frames":1000}
            {"do":"save_replay","path":"REPLAY"}
            {"do":"start","players":9}
            {"do":"replay","path":"REPLAY","frame":300}
            {"do":"state"}
            {"do":"step","until":"clash"}
            {"do":"step","until":"match_over"}
            {"do":"events"}
            {"do":"pause"}
            {"do":"input","player":0,"input":{}}
            {"do":"replay","path":"REPLAY","frame":0}
            {"do":"step"}
            {"do":"events"}
            {"do":"replay","path":"REPLAY","frame":100000}
            {"do":"nonsense"}"#
            .replace("REPLAY", &replay);
        let mut session = session("");
        let answers = play(&mut session, &commands);
        let mut control = Control::default();
        let mut table = Headless::new(session.folder.path());
        for (command, answer) in commands.lines().zip(&answers) {
            let expected = control.answer(&Ok(command.into()), &mut table);
            assert_eq!(*answer, expected, "{command}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_picture_is_on_the_disk_when_the_answer_comes() {
        let folder = folder("pictures");
        let commands = r#"{"do":"start"}
            {"do":"screenshot","path":"FOLDER/a.png"}
            {"do":"screenshot","path":"FOLDER/no/b.png"}
            {"do":"step"}"#
            .replace("FOLDER", &folder.display().to_string().replace('\\', "/"));
        let answers = play(&mut session(""), &commands);
        assert!(answers[1].starts_with(r#"{"ok":true,"frame":0"#), "{}", answers[1]);
        assert!(std::fs::read(folder.join("a.png")).unwrap().starts_with(b"\x89PNG"));
        assert!(answers[2].contains("I can't write"), "{}", answers[2]);
        assert!(answers[3].contains(r#""frame":1"#));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn people_get_the_game_back_with_their_own_feel_values() {
        let mut session = session("--players 2 --seed 1");
        let from_files = session.folder.read().unwrap().hash();
        let start = r#"{"do":"start","seed":3,"feel":{"body":{"gravity":1}}}"#;
        play(&mut session, start);
        assert!(session.game.by_script && session.game.paused);
        assert_ne!(session.game.data().hash(), from_files);
        assert!(session.game.recording.is_none());
        restart(&mut session, 2, 0);
        assert!(!session.game.by_script && !session.game.paused);
        assert_eq!(session.game.data().hash(), from_files);

        // From now on the script can still stop time, but not play.
        let answers = play(
            &mut session,
            "{\"do\":\"step\",\"frames\":5}\n{\"do\":\"input\",\"player\":0,\"input\":{}}",
        );
        assert!(answers[0].contains(r#""frame":5"#) && session.game.paused);
        assert!(answers[1].contains("People play this match."));
    }

    /// Time that passes plays exactly the frames that are due, bots included.
    #[test]
    fn a_running_match_goes_the_same_way_as_a_stepped_one() {
        let mut session = session("");
        let mut script = Script::new(std::io::empty());
        let mut seats = Seats::default();
        let begin = |script: &mut Script, session: &mut Session, seats: &mut Seats, line: &str| {
            let (picture, pads, quit) = (&mut script.picture, &mut script.pads, &mut false);
            let mut table = OnScreen { session, seats, aspect: 1.5, picture, pads, quit };
            script.control.answer(&Ok(line.into()), &mut table)
        };
        let start = r#"{"do":"start","seed":8,"bots":[0,1]}"#;
        begin(&mut script, &mut session, &mut seats, start);
        begin(&mut script, &mut session, &mut seats, r#"{"do":"resume"}"#);
        for _ in 0..200 {
            script.let_time_pass(&mut session, &mut seats, 1.0 / 90.0);
        }
        let (frame, hash) = (session.game.sim().frame(), session.game.sim().hash());
        assert!((132..=134).contains(&frame), "{frame}");
        begin(&mut script, &mut session, &mut seats, start);
        let step = format!(r#"{{"do":"step","frames":{frame}}}"#);
        begin(&mut script, &mut session, &mut seats, &step);
        assert_eq!(session.game.sim().hash(), hash);
    }

    #[test]
    fn an_online_match_can_only_be_looked_at() {
        let mut session = session("--players 2 --seed 1");
        let (how, name) = (How::Open { port: 0 }, String::from("Ann"));
        let picks = Picks::default();
        let plan = Plan {
            how,
            name,
            players: 1,
            picks,
            seed: 1,
            again: false,
            back: None,
            settings: default(),
        };
        let data = session.game.data().clone();
        session.online = Some(Online::start(plan, data, Path::new("nowhere")));
        let commands = r#"{"do":"start"}
            {"do":"step","frames":5}
            {"do":"pause"}
            {"do":"resume"}
            {"do":"input","player":0,"input":{}}
            {"do":"bot","player":0}
            {"do":"save","slot":"a"}
            {"do":"load","slot":"a"}
            {"do":"replay","path":"x"}
            {"do":"save_replay","path":"x"}
            {"do":"pad","pad":0,"hold":["a"]}
            {"do":"quit"}"#;
        for answer in play(&mut session, commands) {
            assert!(answer.contains("This is an online match."), "{answer}");
        }
        assert!(session.online.is_some() && session.watching.is_none());
        assert!(!session.game.by_script && !session.game.paused);
        assert_eq!(session.game.sim().frame(), 0);
        let looks = play(&mut session, "{\"do\":\"state\"}\n{\"do\":\"events\"}");
        assert_eq!(looks, [r#"{"ok":true,"match":"online"}"#, r#"{"ok":true,"events":[]}"#]);
    }

    /// A script can use a pretend gamepad in the menu, but it can't take it along to
    /// where others play.
    #[test]
    fn pretend_gamepads_are_gone_from_the_lobby_on() {
        let mut computer = Computer::new("pretend");
        let line = r#"{"do":"pad","pad":3,"hold":["down"]}"#;
        computer.session_mut().script = Some(Script::new(std::io::Cursor::new(line)));
        std::thread::sleep(Duration::from_millis(50));
        computer.wait(0.2);
        let pads = |computer: &mut Computer| {
            let world = computer.app.world_mut();
            world.query::<&Gamepad>().iter(world).count()
        };
        assert_eq!(pads(&mut computer), 1);
        assert_eq!(computer.session_mut().menu.lit(), Some(Item::Open));
        // This one belongs to a person.
        computer.plug_in(0);
        computer.pick(0, Item::Join);
        computer.pick(0, Item::Address);
        "127.0.0.1".chars().for_each(|c| computer.pick(0, Item::Key(c)));
        computer.tap(0, PadButton::Start);
        assert_eq!(pads(&mut computer), 2);
        (0..2).for_each(|_| computer.tap(0, PadButton::A));
        computer.wait(1.0);
        computer.tap(0, PadButton::A);
        assert_eq!(*computer.screen(), Screen::Lobby(Goal::Join));
        computer.wait(0.1);
        assert_eq!(pads(&mut computer), 1);
    }

    #[test]
    fn only_one_option_turns_it_on() {
        assert!(options_from("--players 2 --control --seed 3").control);
        let others = "--demo --players 2 --seed 7 --open --join a --name --control \
            --replay --control --picture --control 3";
        assert!(!options_from(others).control);
        assert!(session("--players 2").script.is_none());
    }

    /// `state` says which color a player has, and both programs draw it that way.
    #[test]
    fn colors_are_the_same_in_both_programs() {
        for ((name, color), (here, ink)) in looks::COLORS.iter().zip(PLAYERS) {
            let [r, g, b] = color.map(u32::from);
            assert_eq!(*name, here.to_lowercase());
            assert_eq!(Ink::hex(r << 16 | g << 8 | b), ink, "{name}");
        }
        assert_eq!(looks::COLORS.len(), PLAYERS.len());
    }
}
