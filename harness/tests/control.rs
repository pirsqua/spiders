//! Plays the game the way a script does, and compares it with matches that go
//! straight through the sim.

use harness::control::{Control, Kind, Pad, Table};
use harness::headless::Headless;
use serde_json::{Value, json};
use sim::{About, Buttons, Event, GameData, Input, MatchConfig, Mode, Origin, PlayerSetup};
use sim::{Playback, Recorder, Replay, Sim, Snapshot};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../data");

/// A script and the match that it plays.
struct Script {
    control: Control,
    table: Headless,
}

impl Script {
    fn new() -> Self {
        Script { control: Control::default(), table: Headless::new(DATA) }
    }

    /// The answer to one command, good or bad.
    fn ask(&mut self, command: Value) -> Value {
        let answer = self.control.answer(&Ok(command.to_string()), &mut self.table);
        serde_json::from_str(&answer).unwrap()
    }

    /// The answer to a command that has to work.
    fn say(&mut self, command: Value) -> Value {
        let answer = self.ask(command.clone());
        assert_eq!(answer["ok"], true, "{command}: {answer}");
        answer
    }

    /// The sentence for a command that must not work.
    fn error(&mut self, command: Value) -> String {
        let answer = self.ask(command.clone());
        assert_eq!(answer["ok"], false, "{command}: {answer}");
        answer["error"].as_str().unwrap().into()
    }
}

/// An empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("control-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn config(players: usize, seed: u64) -> MatchConfig {
    let player = PlayerSetup::new("basic");
    MatchConfig {
        seed,
        mode: Mode::Versus,
        map: harness::data::MAP.into(),
        players: vec![player; players],
        modifiers: Vec::new(),
        wins_needed: None,
    }
}

fn data() -> GameData {
    harness::data::read(DATA.as_ref()).unwrap()
}

fn hash(sim: &Sim) -> Value {
    json!(format!("{:016x}", sim.hash()))
}

#[test]
fn a_script_gets_the_same_match_as_the_sim_alone() {
    let mut script = Script::new();
    let mut sim = Sim::new(&config(2, 9), &data()).unwrap();
    let answer = script.say(json!({ "do": "start", "players": 2, "seed": 9 }));
    assert_eq!((&answer["frame"], &answer["hash"]), (&json!(0), &hash(&sim)));

    // Blade and web up is what someone holds who touches nothing.
    let still = Input { aim: 256, web: 256, ..Input::default() };
    let right = Input { move_x: 127, aim: 128, buttons: Buttons::JUMP, ..still };
    let swing = Input { web: 128, buttons: Buttons::WEB | Buttons::USE, ..still };
    let mut play = |inputs: [Input; 2], frames| {
        for _ in 0..frames {
            sim.step(&inputs);
        }
        (sim.frame(), hash(&sim))
    };
    let of = |answer: Value| (answer["frame"].as_u64().unwrap() as u32, answer["hash"].clone());

    assert_eq!(of(script.say(json!({ "do": "step", "frames": 70 }))), play([still; 2], 70));
    let input = json!({ "move": [1, 0], "aim": [3, 3], "hold": ["jump"] });
    script.say(json!({ "do": "input", "player": 1, "input": input }));
    assert_eq!(of(script.say(json!({ "do": "step", "frames": 25 }))), play([still, right], 25));
    // It holds until the next one, and the other player goes on as before.
    assert_eq!(of(script.say(json!({ "do": "step" }))), play([still, right], 1));
    let input = json!({ "web": [0.1, 0.1], "hold": ["web", "use"] });
    script.say(json!({ "do": "input", "player": 0, "input": input }));
    assert_eq!(of(script.say(json!({ "do": "step", "frames": 90 }))), play([swing, right], 90));
}

#[test]
fn bots_play_the_same_match_as_in_a_recording() {
    let folder = folder("bots");
    let [recorded, played] = ["recorded", "played"].map(|name| folder.join(name));
    let result = Command::new(env!("CARGO_BIN_EXE_harness"))
        .arg("record")
        .arg(&recorded)
        .args([
            "players=3",
            "seed=12",
            "seconds=20",
            concat!("data=", env!("CARGO_MANIFEST_DIR"), "/../data"),
        ])
        .output();
    assert!(result.unwrap().status.success());

    let mut script = Script::new();
    script.say(json!({ "do": "start", "players": 3, "seed": 12, "bots": [0, 2] }));
    script.say(json!({ "do": "bot", "player": 1 }));
    script.say(json!({ "do": "step", "frames": 1200 }));
    script.say(json!({ "do": "save_replay", "path": played }));
    let hashes = |path: &Path| -> Vec<_> {
        Replay::from_bytes(&std::fs::read(path).unwrap()).unwrap().hashes().collect()
    };
    assert_eq!(hashes(&played).len(), 20);
    assert_eq!(hashes(&played), hashes(&recorded));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_step_waits_for_something_to_happen() {
    let mut script = Script::new();
    script.say(json!({ "do": "start", "players": 4, "seed": 3, "bots": [0, 1, 2, 3] }));
    let found = script.say(json!({ "do": "step", "until": "knocked_out" }));
    assert_eq!(found["event"]["event"], "knocked_out");
    assert_eq!((&found["event"]["frame"], &found["stepped"]), (&found["frame"], &found["frame"]));
    let down = found["event"]["player"].as_u64().unwrap() as usize;

    // The events tell the same story, and only once.
    let events = script.say(json!({ "do": "events" }));
    let events = events["events"].as_array().unwrap();
    assert_eq!(events[0], json!({ "event": "round_started", "frame": 0, "round": 1 }));
    assert_eq!(events.iter().filter(|it| it["event"] == "knocked_out").count(), 1);
    assert_eq!(script.say(json!({ "do": "events" }))["events"], json!([]));

    let state = script.say(json!({ "do": "state" }));
    for (player, theirs) in state["players"].as_array().unwrap().iter().enumerate() {
        assert_eq!(theirs["spider"]["down"], player == down);
        assert_eq!(theirs["player"], player);
    }

    // Somebody who's down doesn't land anymore, so the limit counts.
    let last = found["frame"].as_u64().unwrap();
    let until = json!({ "do": "step", "until": "landed", "player": down, "frames": 20 });
    let nothing = script.say(until);
    assert_eq!((&nothing["event"], &nothing["stepped"]), (&Value::Null, &json!(20)));
    assert_eq!(nothing["frame"], last + 20);

    let over = script.say(json!({ "do": "step", "until": "round_over" }));
    let round = script.say(json!({ "do": "state" }))["round"].as_u64().unwrap();
    let next = script.say(json!({ "do": "step", "until": "round_started" }));
    // The end of a round lasts 2 seconds.
    let wait = next["frame"].as_u64().unwrap() - over["frame"].as_u64().unwrap();
    assert_eq!((wait, &next["event"]["round"]), (121, &json!(round + 1)));
}

#[test]
fn a_saved_moment_comes_back_with_everything() {
    let mut script = Script::new();
    script.say(json!({ "do": "start", "players": 3, "seed": 5, "bots": [0, 1] }));
    let input = json!({ "do": "input", "player": 2, "input": { "move": [-1, 0] } });
    script.say(input.clone());
    script.say(json!({ "do": "step", "frames": 200 }));
    let saved = script.say(json!({ "do": "save", "slot": "a" }));
    let first = script.say(json!({ "do": "step", "frames": 300 }));
    script.say(json!({ "do": "save", "slot": "later" }));

    // The bots and the held input go back as well, so it's the same again.
    script.say(json!({ "do": "input", "player": 2, "input": {} }));
    script.say(json!({ "do": "step", "frames": 50 }));
    assert_eq!(script.say(json!({ "do": "load", "slot": "a" })), saved);
    assert_eq!(script.say(json!({ "do": "step", "frames": 300 })), first);

    // A replay only has the way that led here, whatever came in between.
    let folder = folder("saved");
    let path = folder.join("x.replay");
    script.say(json!({ "do": "load", "slot": "a" }));
    script.say(json!({ "do": "step", "frames": 10 }));
    script.say(json!({ "do": "load", "slot": "later" }));
    script.say(json!({ "do": "step", "frames": 7 }));
    script.say(json!({ "do": "save_replay", "path": path }));
    let replay = Replay::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!((replay.frames(), replay.is_finished()), (507, true));
    assert_eq!(Playback::new(replay).unwrap().verify(), Ok(()));
    std::fs::remove_dir_all(folder).unwrap();

    assert!(
        script.error(json!({ "do": "load", "slot": "b" })).contains("Nothing is saved as \"b\"")
    );
    // Another match can't use it.
    script.say(json!({ "do": "start", "players": 3, "seed": 6 }));
    assert!(script.error(json!({ "do": "load", "slot": "a" })).contains("Nothing is saved"));
}

#[test]
fn a_replay_opens_at_any_frame() {
    let folder = folder("replay");
    let path = folder.join("x.replay");
    let mut script = Script::new();
    script.say(json!({ "do": "start", "players": 2, "seed": 4, "bots": [0, 1] }));
    let middle = script.say(json!({ "do": "step", "frames": 333 }));
    let knockout = script.say(json!({ "do": "step", "until": "knocked_out" }));
    script.say(json!({ "do": "step", "frames": 5 }));
    script.say(json!({ "do": "save_replay", "path": path }));

    let opened = script.say(json!({ "do": "replay", "path": path, "frame": 333 }));
    assert_eq!((&opened["frame"], &opened["hash"]), (&middle["frame"], &middle["hash"]));
    let state = script.say(json!({ "do": "state" }));
    assert_eq!((&state["match"], &state["paused"]), (&json!("replay"), &json!(true)));
    assert_eq!(script.say(json!({ "do": "step", "until": "knocked_out" })), knockout);
    let end = script.say(json!({ "do": "step", "frames": 100 }));
    assert_eq!((&end["stepped"], &end["replay_is_over"]), (&json!(5), &json!(true)));

    let refused = [
        json!({ "do": "input", "player": 0, "input": {} }),
        json!({ "do": "bot", "player": 0 }),
        json!({ "do": "save", "slot": "a" }),
        json!({ "do": "load", "slot": "a" }),
        json!({ "do": "save_replay", "path": path }),
    ];
    for command in refused {
        assert!(script.error(command).starts_with("This is a replay."));
    }

    // Mistakes leave the old one open.
    let problem = script.error(json!({ "do": "replay", "path": path, "frame": 90_000 }));
    assert!(problem.starts_with("This replay only has"), "{problem}");
    script.error(json!({ "do": "replay", "path": folder.join("nothing") }));
    script.error(json!({ "do": "replay", "path": folder }));
    script.error(json!({ "do": "replay", "path": format!("{DATA}/feel.toml") }));
    assert_eq!(script.say(json!({ "do": "state" }))["hash"], end["hash"]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_match_can_have_its_own_feel_values() {
    let folder = folder("feel");
    let path = folder.join("x.replay");
    let mut script = Script::new();
    let usual = script.say(json!({ "do": "start", "seed": 2, "bots": [0, 1] }));
    let usual_later = script.say(json!({ "do": "step", "frames": 300 }));
    script.say(json!({ "do": "start", "wins_needed": 3 }));
    assert_eq!(script.say(json!({ "do": "state" }))["wins_needed"], 3);
    script.error(json!({ "do": "start", "wins_needed": 0 }));
    script.error(json!({ "do": "start", "wins_needed": 11 }));
    let feel = json!({ "body": { "gravity": 5 }, "round": { "wins_needed": 1 } });
    let light = script.say(json!({ "do": "start", "seed": 2, "bots": [0, 1], "feel": feel }));
    assert_eq!(light["frame"], usual["frame"]);
    assert_ne!(script.say(json!({ "do": "step", "frames": 300 }))["hash"], usual_later["hash"]);
    assert_eq!(script.say(json!({ "do": "state" }))["wins_needed"], 1);
    // The replay holds the values it was played with.
    script.say(json!({ "do": "save_replay", "path": path }));
    let replay = Replay::from_bytes(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(Playback::new(replay).unwrap().verify(), Ok(()));
    std::fs::remove_dir_all(folder).unwrap();

    // A match that can't start leaves the running one alone.
    let before = script.say(json!({ "do": "state" }));
    let wrong = [
        (json!({ "do": "start", "feel": { "body": { "weight": 0 } } }), "[body] weight is 0"),
        (json!({ "do": "start", "feel": { "body": { "wings": 2 } } }), "no \"wings\" in [body]"),
        (json!({ "do": "start", "map": "../maps/first" }), "no map called"),
        (json!({ "do": "start", "players": 9 }), "8 places to start"),
    ];
    for (command, part) in wrong {
        let problem = script.error(command);
        assert!(problem.contains(part), "{problem}");
    }
    assert_eq!(script.say(json!({ "do": "state" })), before);
    // And the next one has the values from the file again.
    assert_eq!(script.say(json!({ "do": "start", "seed": 2, "bots": [0, 1] })), usual);
}

/// Nobody is mistaken for somebody else, whatever the script asks for, and the match is
/// the same.
#[test]
fn a_script_can_pick_colors_and_heads() {
    let mut script = Script::new();
    let plain = script.say(json!({ "do": "start", "players": 3, "seed": 9 }));
    let start = json!({ "do": "start", "players": 3, "seed": 9,
        "colors": ["violet", "", "violet"], "heads": ["", "skull"] });
    assert_eq!(script.say(start)["hash"], plain["hash"]);
    let state = script.say(json!({ "do": "state" }));
    let seen = |what: &str| [0, 1, 2].map(|player| state["players"][player][what].clone());
    assert_eq!(seen("color"), ["violet", "cyan", "pink"]);
    assert_eq!(seen("head"), ["alien", "skull", "skull"]);
    for (field, name) in [("colors", "beige"), ("heads", "helmet")] {
        let error = script.error(json!({ "do": "start", field: [name] }));
        assert!(error.contains(name) && error.contains("These exist"), "{error}");
    }
}

#[test]
fn a_picture_is_on_the_disk_when_the_answer_comes() {
    let folder = folder("picture");
    let mut script = Script::new();
    let nothing = json!({ "do": "screenshot", "path": folder.join("0.png") });
    assert!(script.error(nothing).contains("no match"));
    script.say(json!({ "do": "start", "players": 4 }));
    let mut picture = |name: &str| {
        let path = folder.join(name);
        script.say(json!({ "do": "screenshot", "path": path }));
        script.say(json!({ "do": "step", "frames": 30 }));
        std::fs::read(path).unwrap()
    };
    let [first, second] = ["1.png", "2.PNG"].map(&mut picture);
    assert!(first.starts_with(b"\x89PNG") && first.len() > 100_000);
    assert_ne!(first, second);
    let nowhere = json!({ "do": "screenshot", "path": folder.join("no/folder.png") });
    assert!(script.error(nowhere).starts_with("I can't write"));
    std::fs::remove_dir_all(folder).unwrap();
}

/// A match that somebody else depends on. Everything that would change it is a
/// mistake that ends the test.
struct Online {
    inner: Headless,
    is_online: bool,
    /// Plays so many frames first, and then the online match begins.
    frames_before: u32,
}

impl Table for Online {
    fn kind(&self) -> Kind {
        if self.is_online { Kind::Online } else { self.inner.kind() }
    }
    fn sim(&self) -> Option<&Sim> {
        self.inner.sim()
    }
    fn read_data(&mut self) -> Result<GameData, String> {
        assert!(!self.is_online);
        self.inner.read_data()
    }
    fn start(&mut self, config: &MatchConfig, data: GameData) -> Result<(), String> {
        assert!(!self.is_online);
        self.inner.start(config, data)
    }
    fn open_replay(&mut self, _: &Path, _: u32) -> Result<(), String> {
        panic!("a replay instead of the online match");
    }
    fn play_frame(&mut self, inputs: Option<&[Input]>) -> Option<Vec<Event>> {
        assert!(!self.is_online);
        self.frames_before -= 1;
        self.is_online = self.frames_before == 0;
        self.inner.play_frame(inputs)
    }
    fn load(&mut self, _: &Snapshot) {
        panic!("back in time during an online match");
    }
    fn is_paused(&self) -> bool {
        false
    }
    fn set_paused(&mut self, _: bool) {
        assert!(!self.is_online);
    }
    fn take_picture(&mut self, path: &Path) -> Result<(), String> {
        self.inner.take_picture(path)
    }
    fn picture(&mut self) -> Option<Result<(), String>> {
        self.inner.picture()
    }
    fn hold_pad(&mut self, _: usize, _: Option<Pad>) -> Result<(), String> {
        panic!("a pretend gamepad in an online match");
    }
    fn quit(&mut self) {
        panic!("the end of the program during an online match");
    }
}

#[test]
fn an_online_match_can_only_be_looked_at() {
    let folder = folder("online");
    let mut control = Control::default();
    let mut table = Online { inner: Headless::new(DATA), is_online: false, frames_before: 10 };
    let mut ask = |command: Value| -> Value {
        let answer = control.answer(&Ok(command.to_string()), &mut table);
        serde_json::from_str(&answer).unwrap()
    };
    assert_eq!(ask(json!({ "do": "start", "bots": [0, 1] }))["ok"], true);
    // It begins in the middle of a step, and the step stops at once.
    let answer = ask(json!({ "do": "step", "frames": 500 }));
    assert_eq!(answer["error"], "The match ended in the middle of this step.");

    let path = folder.join("x.png");
    let before = ask(json!({ "do": "state" }));
    assert_eq!((&before["match"], &before["frame"]), (&json!("online"), &json!(10)));
    let refused = [
        json!({ "do": "start" }),
        json!({ "do": "start", "feel": { "web": { "pull": 1 } } }),
        json!({ "do": "step" }),
        json!({ "do": "pause" }),
        json!({ "do": "resume" }),
        json!({ "do": "input", "player": 0, "input": {} }),
        json!({ "do": "bot", "player": 0 }),
        json!({ "do": "save", "slot": "a" }),
        json!({ "do": "load", "slot": "a" }),
        json!({ "do": "replay", "path": path }),
        json!({ "do": "save_replay", "path": path }),
        json!({ "do": "pad", "pad": 0, "hold": ["a"] }),
        json!({ "do": "pad", "pad": 0, "plugged_in": false }),
        json!({ "do": "quit" }),
    ];
    for command in refused {
        let answer = ask(command.clone());
        assert_eq!(answer["ok"], false, "{command}");
        assert!(answer["error"].as_str().unwrap().starts_with("This is an online match."));
    }
    assert_eq!(ask(json!({ "do": "events" }))["ok"], true);
    assert_eq!(ask(json!({ "do": "screenshot", "path": path }))["ok"], true);
    assert!(path.is_file());
    assert_eq!(ask(json!({ "do": "state" })), before);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Replays come from other people. Nothing in them may lead to a file, and no
/// text in them may look like an answer.
#[test]
fn a_replay_cannot_reach_files_or_answers() {
    let folder = folder("evil");
    let mut data = data();
    let map = data.files.iter().find(|(path, _)| path == "maps/bridge.toml").unwrap().1.clone();
    data.files.push(("maps/../../evil.toml".into(), map));
    let evil = folder.join("evil.png").display().to_string();
    let names = vec![evil, "\",\"ok\":false} evil\n{\"do\":\"quit\"}".into()];
    let about = About { origin: Origin::here(), began: 0, names };
    let mut recorder = Recorder::new(about, &config(2, 1), &data).unwrap();
    let mut sim = Sim::new(&config(2, 1), &data).unwrap();
    for _ in 0..100 {
        sim.step(&[]);
        recorder.add(&[], sim.hash());
    }
    recorder.finish();
    let path = folder.join("x.replay");
    std::fs::write(&path, recorder.take()).unwrap();

    let mut script = Script::new();
    let mut answers = String::new();
    for command in [
        json!({ "do": "replay", "path": path, "frame": 50 }),
        json!({ "do": "step", "frames": 100 }),
        json!({ "do": "state" }),
        json!({ "do": "events" }),
        json!({ "do": "screenshot", "path": folder.join("mine.png") }),
    ] {
        answers += &script.say(command).to_string();
    }
    assert!(!answers.contains("evil"), "{answers}");
    let mut files: Vec<_> =
        std::fs::read_dir(&folder).unwrap().map(|it| it.unwrap().file_name()).collect();
    files.sort();
    assert_eq!(files, ["mine.png", "x.replay"]);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Starts the real program.
fn program() -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_harness"))
        .args(["control", concat!("data=", env!("CARGO_MANIFEST_DIR"), "/../data")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Gives the program all lines at once and returns its answers.
fn answers(lines: &[u8]) -> Vec<Value> {
    let mut program = program();
    program.stdin.take().unwrap().write_all(lines).unwrap();
    let output = program.wait_with_output().unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

#[test]
fn the_program_answers_every_line_and_survives_bad_ones() {
    assert_eq!(answers(b""), Vec::<Value>::new());
    let mut lines = b"{\"do\":\"step\"}\n{\"do\":\"start\"}\n\nnonsense\n\xff\xff\n".to_vec();
    lines.extend("[".repeat(200_000).bytes());
    lines.extend(b"\n{\"do\":\"input\",\"player\":7,\"input\":{}}\n{\"do\":\"bot\",\"player\":2}");
    lines.extend(b"\n{\"do\":\"step\",\"frames\":10}\n{\"do\":\"quit\"}\n{\"do\":\"state\"}\n");
    let answers = answers(&lines);
    let good: Vec<_> = answers.iter().map(|answer| answer["ok"].as_bool().unwrap()).collect();
    assert_eq!(good, [false, true, false, false, false, false, false, true, true]);
    let problem = |i: usize| answers[i]["error"].as_str().unwrap();
    assert!(problem(0).starts_with("There's no match yet."));
    assert!(problem(2).starts_with("This isn't JSON"));
    assert!(problem(3).contains("UTF-8"));
    assert!(problem(4).contains("longer than"));
    assert!(problem(5).starts_with("There's no player 7"));
    assert_eq!(answers[7]["frame"], 10);
}

#[test]
fn time_runs_by_itself_after_resume() {
    use std::io::{BufRead, BufReader};
    let mut program = program();
    let mut input = program.stdin.take().unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap()).lines();
    let mut say = |command: &str| -> Value {
        writeln!(input, "{{\"do\":\"{command}\"}}").unwrap();
        serde_json::from_str(&output.next().unwrap().unwrap()).unwrap()
    };
    say("start");
    let started = Instant::now();
    say("resume");
    std::thread::sleep(Duration::from_millis(500));
    let state = say("state");
    let most = started.elapsed().as_millis() as u64 * 60 / 1000 + 2;
    let frame = state["frame"].as_u64().unwrap();
    assert!(state["paused"] == false && (5..=most).contains(&frame), "{frame}, up to {most}");
    let stopped = say("pause");
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(say("state")["hash"], stopped["hash"]);
    say("quit");
    assert!(program.wait().unwrap().success());
}

/// While it waits for a command, every open file of the program is one of the
/// three that it was started with, or an ordinary one.
#[test]
#[cfg(target_os = "linux")]
fn the_program_opens_no_socket() {
    use std::io::{BufRead, BufReader};
    let mut program = program();
    let mut input = program.stdin.take().unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap()).lines();
    writeln!(input, "{{\"do\":\"start\"}}\n{{\"do\":\"resume\"}}").unwrap();
    output.next().unwrap().unwrap();
    output.next().unwrap().unwrap();
    let open = std::fs::read_dir(format!("/proc/{}/fd", program.id())).unwrap();
    let open: Vec<String> = open
        .flatten()
        .filter_map(|it| Some(std::fs::read_link(it.path()).ok()?.display().to_string()))
        .collect();
    assert!(open.len() >= 3, "{open:?}");
    assert!(!open.iter().any(|it| it.starts_with("socket:")), "{open:?}");
    drop(input);
    assert!(program.wait().unwrap().success());
}
