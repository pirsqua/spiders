//! Measures how the game moves, the way you'd measure a video of it: with a
//! spider that presses buttons, a ruler and a clock.
//!
//! The ruler is the spider's body: 1 bw is one body width. That makes the
//! numbers comparable with footage of other games, whatever their units are.
//!
//! To see the numbers for the feel file as it is now:
//!
//!     cargo test -p sim --test feel_numbers -- --nocapture the_feel_file

mod common;

use common::{config, input, run, spider, web_input};
use sim::{Buttons, EventKind, GameData, Sim, Vec2};

const REST: [f32; 2] = [0.0, 0.0];
const UP: [f32; 2] = [0.0, 1.0];
const DOWN: [f32; 2] = [0.0, -1.0];
const RIGHT: [f32; 2] = [1.0, 0.0];
const FRAME: f32 = 1.0 / 60.0;

/// The feel file that people play with, not the frozen copy.
fn live(map: &str) -> GameData {
    let feel =
        include_str!("../../data/feel.toml").replace("start_delay = 1.0", "start_delay = 0.0");
    GameData::from_files(&[
        ("feel.toml", feel),
        ("spiders/basic.toml", include_str!("../../data/spiders/basic.toml").to_string()),
        ("weapons/blade.toml", include_str!("../../data/weapons/blade.toml").to_string()),
        ("maps/test.toml", map.to_string()),
    ])
    .unwrap()
}

/// A room so big that nothing gets in the way, with one spider at `at`.
fn room(at: [f32; 2]) -> Sim {
    let map = format!("name = \"T\"\nroom = [400.0, 60.0]\nspawns = [{at:?}]");
    Sim::new(&config("test", 1, 1), &live(&map)).unwrap()
}

const FLOOR: f32 = -30.0;
const CEILING: f32 = 30.0;

fn standing() -> Sim {
    let mut sim = room([0.0, FLOOR + 0.8]);
    run(&mut sim, 60, &[input(REST, UP, 0)]);
    assert!(spider(&sim, 0).grip.is_some());
    sim
}

/// One line of the table.
fn say(name: &str, value: f32, unit: &str) {
    println!("{name:<44} {value:>8.2} {unit}");
}

#[test]
fn the_feel_file_in_body_widths() {
    let bw = 2.0 * spider(&room([0.0, 0.0]), 0).radius;
    println!();
    say("body width", bw, "m");

    // Falling, without touching anything. A spider starts with its blade
    // pointing at the middle of the room, which is down. In all the flights
    // here it stays that way, because a turning blade pushes the spider around.
    let mut sim = room([0.0, 28.0]);
    let from = spider(&sim, 0).velocity.y;
    run(&mut sim, 24, &[input(REST, DOWN, 0)]);
    say("falling", (from - spider(&sim, 0).velocity.y) / 0.4 / bw, "bw/s2");

    // A long fall from rest, like one of 20 bw in a clip.
    let mut sim = room([0.0, 28.0]);
    let (from, mut frames) = (spider(&sim, 0).at.y, 0);
    while from - spider(&sim, 0).at.y < 20.0 * bw && frames < 600 {
        run(&mut sim, 1, &[input(REST, DOWN, 0)]);
        frames += 1;
    }
    say("falling 20 bw: time", frames as f32 * FRAME, "s");
    say("falling 20 bw: speed at the end", -spider(&sim, 0).velocity.y / bw, "bw/s");

    // Standing and jumping.
    let sim = standing();
    let height = spider(&sim, 0).at.y - FLOOR;
    say("body middle above the ground", height / bw, "bw");
    for (name, frames) in [("tapped", 1), ("held", 60)] {
        let mut sim = standing();
        let (mut top, mut when) = (0.0, 0);
        for frame in 0..180 {
            let jump = if frame < frames { Buttons::JUMP } else { 0 };
            run(&mut sim, 1, &[input(REST, UP, jump)]);
            let y = spider(&sim, 0).at.y - FLOOR - height;
            if y > top {
                (top, when) = (y, frame);
            }
        }
        say(&format!("jump, {name}: height"), top / bw, "bw");
        say(&format!("jump, {name}: time to the top"), when as f32 * FRAME, "s");
    }

    // Running, and stopping.
    let mut sim = standing();
    let mut speeds = Vec::new();
    for _ in 0..180 {
        run(&mut sim, 1, &[input(RIGHT, UP, 0)]);
        speeds.push(spider(&sim, 0).velocity.x);
    }
    let top = speeds[179];
    let reached = speeds.iter().position(|speed| *speed > 0.95 * top).unwrap();
    say("crawling", top / bw, "bw/s");
    say("time to get there", (reached + 1) as f32 * FRAME, "s");
    let mut frames = 0;
    while spider(&sim, 0).velocity.x > 0.05 * top {
        run(&mut sim, 1, &[input(REST, UP, 0)]);
        frames += 1;
    }
    say("time to stop", frames as f32 * FRAME, "s");

    // Steering in the air, from rest.
    let mut sim = room([0.0, 28.0]);
    run(&mut sim, 12, &[input(RIGHT, DOWN, 0)]);
    say("steering in the air", spider(&sim, 0).velocity.x / 0.2 / bw, "bw/s2");
    let before = spider(&sim, 0).velocity.y;
    run(&mut sim, 12, &[input(DOWN, DOWN, 0)]);
    say("falling with the stick down", (before - spider(&sim, 0).velocity.y) / 0.2 / bw, "bw/s2");

    // Webs straight up to the ceiling, from different distances, starting at
    // rest.
    for length in [5.0, 10.0, 20.0, 33.0] {
        let mut sim = room([0.0, CEILING - length * bw]);
        let (mut frames, mut fastest, mut half) = (0, 0.0f32, None);
        while spider(&sim, 0).at.y < CEILING - 1.6 * bw && frames < 600 {
            let blade = if spider(&sim, 0).at.y > 0.0 { DOWN } else { UP };
            let events = run(&mut sim, 1, &[web_input(REST, blade, UP, Buttons::WEB)]);
            if events.iter().any(|event| matches!(event, EventKind::WebMissed { .. })) {
                break;
            }
            let speed = spider(&sim, 0).velocity.y;
            fastest = fastest.max(speed);
            frames += 1;
            if frames == 12 {
                half = Some(speed);
            }
        }
        if frames == 0 || frames >= 600 {
            println!("web of {length} bw: doesn't get there");
            continue;
        }
        if let Some(half) = half {
            say(&format!("web of {length} bw: speed after 0.2 s"), half / bw, "bw/s");
        }
        say(&format!("web of {length} bw: time to the anchor"), frames as f32 * FRAME, "s");
        say(&format!("web of {length} bw: top speed"), fastest / bw, "bw/s");
    }

    // How a pull feels: what it gains in each tenth of a second. The same number
    // again and again looks like a machine, growing numbers look like a whip.
    let mut sim = room([0.0, CEILING - 50.0 * bw]);
    let mut before = 0.0;
    let mut gains = Vec::new();
    for _ in 0..6 {
        run(&mut sim, 6, &[web_input(REST, UP, UP, Buttons::WEB)]);
        let speed = spider(&sim, 0).velocity.y;
        gains.push(format!("{:.0}", (speed - before) / bw));
        before = speed;
    }
    println!("gained in each tenth of a second of a pull:  {} bw/s", gains.join("  "));

    // Flying away from the anchor, and the web gets tight. The clip had 56 bw/s
    // before that, 48 right after it and more than 70 at the end.
    let mut sim = room([-168.5, FLOOR + 18.0]);
    let mut speed = 0.0;
    let mut frames = 0;
    while speed < 56.0 && frames < 120 {
        run(&mut sim, 1, &[web_input(REST, UP, [-1.0, 0.0], Buttons::WEB)]);
        speed = -spider(&sim, 0).velocity.x / bw;
        frames += 1;
    }
    say("flying away: speed", spider(&sim, 0).velocity.length() / bw, "bw/s");
    run(&mut sim, 1, &[input(REST, UP, 0)]);
    let back = [38.0 * bw, FLOOR - spider(&sim, 0).at.y];
    let mut speeds = Vec::new();
    for _ in 0..24 {
        run(&mut sim, 1, &[web_input(DOWN, UP, back, Buttons::WEB)]);
        speeds.push(spider(&sim, 0).velocity.length() / bw);
    }
    say("caught by a web: speed after 0.12 s", speeds[7], "bw/s");
    say(
        "caught by a web: top speed after that",
        speeds[7..].iter().copied().fold(0.0, f32::max),
        "bw/s",
    );

    // One swing from rest, with the web up and to the side.
    let mut sim = room([0.0, CEILING - 12.0 * bw]);
    let mut fastest = 0.0f32;
    for _ in 0..90 {
        run(&mut sim, 1, &[web_input(REST, DOWN, [1.0, 1.0], Buttons::WEB)]);
        fastest = fastest.max(spider(&sim, 0).velocity.length());
    }
    say("swing from a 17 bw web: top speed", fastest / bw, "bw/s");

    // The waits between webs in one flight, tapping as fast as possible.
    let mut sim = room([0.0, 0.0]);
    let mut shots = Vec::new();
    for frame in 0..360 {
        let web = if frame % 2 == 0 { Buttons::WEB } else { 0 };
        for event in run(&mut sim, 1, &[input(REST, UP, web)]) {
            if matches!(event, EventKind::WebStuck { .. } | EventKind::WebMissed { .. }) {
                shots.push(frame);
            }
        }
        if spider(&sim, 0).grip.is_some() {
            break;
        }
    }
    let waits: Vec<String> = shots
        .windows(2)
        .take(7)
        .map(|two| format!("{:.2}", (two[1] - two[0]) as f32 * FRAME))
        .collect();
    println!("seconds between webs in one flight:          {}", waits.join("  "));

    // The blade: a quarter turn and a half turn over the top.
    let mut sim = room([0.0, 20.0]);
    let length = (spider(&sim, 0).blade.tip - spider(&sim, 0).blade.handle).length();
    say("blade length", length / bw, "bw");
    say("tip from the body", (spider(&sim, 0).blade.tip - spider(&sim, 0).at).length() / bw, "bw");
    run(&mut sim, 30, &[input(REST, RIGHT, 0)]);
    for (name, to) in [("quarter", UP), ("half", DOWN)] {
        let mut frames = 0;
        let to = Vec2::from(to);
        while frames < 300 {
            run(&mut sim, 1, &[input(REST, to.into(), 0)]);
            frames += 1;
            let blade = spider(&sim, 0).blade;
            if (blade.tip - blade.handle).normalize().dot(to) > 0.995 {
                break;
            }
        }
        say(&format!("blade: {name} turn"), frames as f32 * FRAME, "s");
    }

    // The charged leap, along flat ground and straight up.
    for (name, aim) in [("along the ground", RIGHT), ("straight up", UP)] {
        let mut sim = standing();
        run(&mut sim, 90, &[input(REST, aim, Buttons::USE)]);
        let from = spider(&sim, 0).at;
        let mut fastest = 0.0f32;
        let mut furthest = 0.0f32;
        for _ in 0..120 {
            run(&mut sim, 1, &[input(REST, aim, 0)]);
            let spider = spider(&sim, 0);
            fastest = fastest.max(spider.velocity.length());
            furthest = furthest.max((spider.at - from).dot(Vec2::from(aim)));
        }
        say(&format!("full leap, {name}: speed"), fastest / bw, "bw/s");
        say(&format!("full leap, {name}: distance"), furthest / bw, "bw");
    }
}
