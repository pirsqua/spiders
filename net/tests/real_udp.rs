//! Real packets between separate programs on this computer.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};

const PROGRAM: &str = env!("CARGO_BIN_EXE_bot_match");
/// Ten seconds of play, four times as fast.
const OPTIONS: [&str; 3] = ["frames=600", "speed=4", "give_up_after=60"];

fn start(arguments: &[&str]) -> Child {
    let mut command = Command::new(PROGRAM);
    command.args(arguments).args(OPTIONS);
    command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
}

/// Starts this many programs, lets them play and compares what they got.
fn play(machines: usize) {
    // The system picks a free port, and the program says which one.
    let mut opener = start(&["open", "127.0.0.1:0", &format!("machines={machines}")]);
    let mut output = BufReader::new(opener.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    let address = line.trim().strip_prefix("open at ").expect("no address").to_string();

    let guests: Vec<Child> = (1..machines).map(|_| start(&["join", &address])).collect();
    let mut results = Vec::new();
    for guest in guests {
        let done = guest.wait_with_output().unwrap();
        let problem = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "a guest stopped: {problem}");
        results.push(String::from_utf8_lossy(&done.stdout).into_owned());
    }
    let mut text = String::new();
    output.read_to_string(&mut text).unwrap();
    results.push(text);
    assert!(opener.wait().unwrap().success(), "the opener stopped");

    let last_line = |text: &String| text.lines().last().unwrap_or_default().to_string();
    let first = last_line(&results[0]);
    assert!(first.starts_with("after 600 frames: "), "{results:?}");
    for result in &results {
        assert_eq!(last_line(result), first);
        // Nobody dropped out before that. Afterwards they all leave.
        let gone = result.lines().filter_map(|line| line.split_once(" is gone since frame "));
        for (_, frame) in gone {
            assert!(frame.parse::<u32>().unwrap() > 600, "{result}");
        }
    }
}

#[test]
fn two_programs_play_the_same_match() {
    play(2);
}

#[test]
fn four_programs_play_the_same_match() {
    play(4);
}
