//! Writes sounds into files, to listen to them without the game.
//!
//! ```text
//! cargo run -p sound --release --bin listen -- tour tour.wav
//! cargo run -p sound --release --bin listen -- fight fight.wav 7 20 short,regular,long
//! cargo run -p sound --release --bin listen -- parts folder 7 20 short,regular,long
//! cargo run -p sound --release --bin listen -- hum hum.wav regular
//! cargo run -p sound --release --bin listen -- same same.wav regular
//! cargo run -p sound --release --bin listen -- replay file.wav some.replay 0 10
//! cargo run -p sound --release --bin listen -- weapons folder
//! ```
//!
//! `tour` plays one sound after another and prints when each one comes. `fight`
//! is what a match between bots sounds like: the same match that the game plays
//! with `--demo --seed 7`, so it fits under a film of it. `parts` writes what's
//! needed to measure all of it. `weapons` writes each sound of the weapons six times
//! in a row, the way a match plays them, and a sword's clash and hit to compare.

use harness::bots::Bot;
use harness::data;
use sim::{MatchConfig, Mode, Playback, PlayerSetup, Replay, Sim, SoundFeel};
use sound::bank::{Bank, SEATS, Sound, Sword};
use sound::director::{Director, ears_without_camera};
use sound::mixer::{Mixer, Motion, Order, Play};
use sound::wav::write;
use sound::{RATE, SECOND, decibels};
use std::path::Path;
use std::sync::Arc;

const FRAME: usize = RATE as usize / 60;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["tour", file] => tour(file),
        ["fight", file, seed, seconds, swords] => fight(file, seed, seconds, swords),
        ["parts", folder, seed, seconds, swords] => parts(folder, seed, seconds, swords),
        ["hum", file, sword] => hum(file, Sword::named(sword)),
        ["same", file, sword] => same(file, Sword::named(sword)),
        ["replay", file, name, from, to] => replay(file, name, from, to),
        ["weapons", folder] => weapons(folder),
        _ => {
            Err("Say tour, fight, parts, hum, same, replay or weapons, as at listen.rs's top."
                .into())
        }
    };
    if let Err(problem) = done {
        eprintln!("{problem}");
        std::process::exit(1);
    }
}

/// How loud everything is, from the feel file.
fn feel() -> Result<SoundFeel, String> {
    Ok(data::read(Path::new("data"))?.sound)
}

/// Orders with their frame, and the number of frames.
type Score = (Vec<(usize, Order)>, usize);

fn mix(bank: &Arc<Bank>, feel: &SoundFeel, (orders, frames): &Score) -> Vec<[f32; 2]> {
    let mut mixer = Mixer::new(bank.clone());
    mixer.obey(Order::Tune(*feel));
    let mut orders = orders.iter().peekable();
    let mut sound = Vec::with_capacity(frames * FRAME);
    for frame in 0..*frames {
        while let Some((_, order)) = orders.next_if(|(at, _)| *at <= frame) {
            mixer.obey(*order);
        }
        sound.extend((0..FRAME).map(|_| mixer.both()));
    }
    sound
}

fn listen_to(seed: &str, seconds: &str, swords: &str) -> Result<Score, String> {
    let seed: u64 = seed.parse().map_err(|_| "The seed isn't a number.")?;
    let seconds: usize = seconds.parse().map_err(|_| "The seconds aren't a number.")?;
    let swords: Vec<String> = swords.split(',').map(String::from).collect();
    let data = data::read(Path::new("data"))?;
    let player = |name: &String| PlayerSetup::new(data::spider_with(name));
    let config = MatchConfig {
        seed,
        mode: Mode::Versus,
        map: data::MAP.into(),
        players: swords.iter().map(player).collect(),
        modifiers: Vec::new(),
        wins_needed: None,
    };
    let mut sim = Sim::new(&config, &data).map_err(|error| error.to_string())?;
    let mut bots: Vec<Bot> = (1..=swords.len() as u64).map(|i| Bot::new(seed * 1000 + i)).collect();
    let solids = sim.solids();
    let mut director = Director::default();
    let mut orders = Vec::new();
    let frames = seconds * 60;
    let mut before = sim.view();
    for frame in 0..frames {
        // While filming, the game shows its bots where everybody was one frame
        // ago. Without that they'd fight another match than in the film.
        let mut view = sim.view();
        if before.round == view.round {
            for (spider, before) in view.spiders.iter_mut().zip(&before.spiders) {
                spider.at = before.at;
                (spider.blade.handle, spider.blade.tip) = (before.blade.handle, before.blade.tip);
            }
        }
        before = sim.view();
        let inputs = bots.iter_mut().enumerate().map(|(i, bot)| bot.next(&view, &solids, i));
        let inputs: Vec<_> = inputs.collect();
        sim.step(&inputs);
        let view = sim.view();
        let ears = ears_without_camera(&view.spiders);
        let new = director.hear(sim.events(), &view, &swords, ears);
        orders.extend(new.into_iter().map(|order| (frame, order)));
    }
    Ok((orders, frames))
}

fn fight(file: &str, seed: &str, seconds: &str, swords: &str) -> Result<(), String> {
    let score = listen_to(seed, seconds, swords)?;
    write(Path::new(file), &mix(&Arc::new(Bank::new()), &feel()?, &score))
}

/// What a replay sounds like between two seconds, with today's sounds.
fn replay(file: &str, replay: &str, from: &str, to: &str) -> Result<(), String> {
    let bytes = std::fs::read(replay).map_err(|error| format!("{replay}: {error}"))?;
    let replay = Replay::from_bytes(&bytes).map_err(|error| error.to_string())?;
    let mut playback = Playback::new(replay).map_err(|error| error.to_string())?;
    let second = |text: &str| text.parse::<f32>().map_err(|_| format!("{text} isn't a number."));
    let (from, to) = (second(from)?, second(to)?);
    let mut director = Director::default();
    let mut orders = Vec::new();
    let mut frame = 0;
    while (frame as f32) < to * 60.0 && playback.step() {
        let sim = playback.sim();
        let view = sim.view();
        let ears = ears_without_camera(&view.spiders);
        let new = director.hear(sim.events(), &view, sim.swords(), ears);
        orders.extend(new.into_iter().map(|order| (frame, order)));
        frame += 1;
    }
    let sound = mix(&Arc::new(Bank::new()), &feel()?, &(orders, frame));
    write(Path::new(file), &sound[((from * 60.0) as usize * FRAME).min(sound.len())..])
}

/// Every sound by itself, and every moment of a fight with and without the rest.
fn parts(folder: &str, seed: &str, seconds: &str, swords: &str) -> Result<(), String> {
    let folder = Path::new(folder);
    // Without the wind, or it would be in every part.
    let (with_wind, feel) = (feel()?, SoundFeel { wind: -60.0, ..feel()? });
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let bank = Arc::new(Bank::new());
    for sound in Sound::ALL {
        for hard in [0.1, 0.4, 0.7, 1.0] {
            let loud = decibels(sound.level(&feel));
            let made: Vec<_> =
                bank.get(sound, hard, 0).iter().map(|value| [*value * loud; 2]).collect();
            write(&folder.join(format!("bank {sound:?} {hard}.wav")), &made)?;
        }
    }
    let score = listen_to(seed, seconds, swords)?;
    write(&folder.join("all.wav"), &mix(&bank, &with_wind, &score))?;
    let moves = score.0.iter().filter(|(_, order)| matches!(order, Order::Move(..)));
    write(&folder.join("moves.wav"), &mix(&bank, &feel, &(moves.copied().collect(), score.1)))?;
    let mut list = String::new();
    for (i, (frame, order)) in score.0.iter().enumerate() {
        let Order::Play(play) = order else { continue };
        let alone = mix(&bank, &feel, &(vec![(0, *order)], 90));
        write(&folder.join(format!("play {i}.wav")), &alone)?;
        let at = *frame as f32 / 60.0;
        list += &format!("{i}\t{at:.4}\t{:?}\t{:.2}\t{:.1}\n", play.sound, play.hard, play.gain);
    }
    let mut moves = String::new();
    for (frame, order) in &score.0 {
        let Order::Move(i, it) = order else { continue };
        moves += &format!("{frame}\t{i}\t{:.3}\t{:.3}\t{:.3}\n", it.swing, it.spin, it.charge);
    }
    std::fs::write(folder.join("moves.tsv"), moves).map_err(|error| error.to_string())?;
    std::fs::write(folder.join("plays.tsv"), list).map_err(|error| error.to_string())
}

/// One blade by itself: 1.5 seconds at rest, a slow swing, a fast one, and from 3.5
/// seconds on back and forth.
fn hum(file: &str, sword: Sword) -> Result<(), String> {
    let feel = SoundFeel { wind: -60.0, ..feel()? };
    let half_turn = [0.14, 0.28, 0.58][sword as usize];
    let swing = |begin: f32, seconds: f32, most: f32, way: f32| {
        let still = Motion { sword, is_on: true, ..Motion::default() };
        bump(begin, seconds, move |much| Motion { swing: most * much, spin: way * much, ..still })
    };
    let mut moves = swing(0.0, 0.1, 0.0, 1.0);
    moves.extend(swing(1.5, 0.8, 0.4, 1.0));
    moves.extend(swing(2.6, half_turn, 1.0, 1.0));
    for i in 0..4 {
        let way = if i % 2 == 0 { 1.0 } else { -1.0 };
        moves.extend(swing(3.5 + i as f32 * (half_turn + 0.05), half_turn, 1.0, way));
    }
    let moves = moves.into_iter().map(|(at, it)| ((at * 60.0) as usize, Order::Move(0, it)));
    write(Path::new(file), &mix(&Arc::new(Bank::new()), &feel, &(moves.collect(), 60 * 7)))
}

/// The very same swing eight times, one every 0.8 seconds. No two of them should sound
/// the same.
fn same(file: &str, sword: Sword) -> Result<(), String> {
    let still = Motion { sword, is_on: true, ..Motion::default() };
    let swing = |much: f32| Motion { swing: 0.9 * much, spin: much, ..still };
    let moves = (0..8).flat_map(|i| bump(0.2 + 0.8 * i as f32, 0.36, swing));
    let moves = moves.map(|(at, it)| ((at * 60.0) as usize, Order::Move(0, it))).collect();
    write(Path::new(file), &mix(&Arc::new(Bank::new()), &feel()?, &(moves, 60 * 7)))
}

/// Seconds between two sounds in the tour.
const GAP: f32 = 0.55;

fn tour(file: &str) -> Result<(), String> {
    let feel = feel()?;
    let bank = Arc::new(Bank::new());
    let mut orders = Vec::new();
    let mut now = 0.4_f32;
    // One line for each, with what to play and how long to wait before the next.
    let mut part = |words: &str, plays: &[(f32, Play)], seconds: f32| {
        println!("{now:.3}\t{:.3}\t{words}", now + seconds);
        for (wait, play) in plays {
            orders.push((((now + wait) * 60.0) as usize, Order::Play(*play)));
        }
        now += seconds + GAP;
        now - seconds - GAP
    };
    let new = Play::new;
    let harder = |sound: Sound, softest: f32| -> Vec<(f32, Play)> {
        let one = |(i, hard): (usize, f32)| {
            (i as f32 * 0.55, Play { hard, gain: softest * (1.0 - hard), ..new(sound) })
        };
        [0.1, 0.5, 1.0].into_iter().enumerate().map(one).collect()
    };
    part(
        "Get ready, get ready, go",
        &[(0.0, new(Sound::Ready)), (0.5, new(Sound::Ready)), (1.0, new(Sound::Go))],
        1.5,
    );
    part("Jump", &[(0.0, new(Sound::Jump)), (0.35, new(Sound::Jump))], 0.7);
    part("Landing: soft, medium, hard", &harder(Sound::Land, -13.0), 1.6);
    let mut moves: Vec<(f32, Motion)> = Vec::new();
    let begin = part("Air rushing past a fast spider", &[], 1.3);
    moves.extend(bump(begin, 1.3, |much| Motion { rush: much, ..Motion::default() }));
    let humming = Motion { is_on: true, ..Motion::default() };
    for (sword, name) in Sword::ALL.into_iter().zip(["short", "regular", "extra long"]) {
        let begin = part(&format!("Swing, {name} sword: slow, fast"), &[], 1.5);
        let swing = |most: f32| move |much| Motion { sword, swing: most * much, ..humming };
        // How long a real swing takes: about as long as half a turn, and a bit.
        let long = [0.20, 0.38, 0.65][sword as usize];
        moves.extend(bump(begin, long * 1.3, swing(0.35)));
        moves.extend(bump(begin + 0.85, long, swing(1.0)));
    }
    for (sword, name) in Sword::ALL.into_iter().zip(["Short", "Regular", "Extra long"]) {
        let blow = [0.15, 0.5, 1.0].into_iter().enumerate().flat_map(|(i, hard)| {
            let gain = -11.0 * (1.0 - hard);
            let mut all = vec![Sound::Clash, Sound::Ring(Sword::Regular), Sound::Ring(sword)];
            all.dedup();
            all.into_iter().map(move |sound| (i as f32 * 0.7, Play { hard, gain, ..new(sound) }))
        });
        let words = format!("{name} sword against regular: soft, medium, hard");
        part(&words, &blow.collect::<Vec<_>>(), 2.1);
    }
    let locked = (0..6).flat_map(|i| {
        let at = i as f32 * 0.143;
        [
            (at, Play { gain: -5.0, twin: i, ..new(Sound::Scrape) }),
            (at, Play { gain: -12.0, twin: i, hard: 0.2, ..new(Sound::Clash) }),
        ]
    });
    part("Locked blades", &locked.collect::<Vec<_>>(), 1.0);
    let begin = part(
        "Charging a leap, full, leap",
        &[(0.6, new(Sound::Charged)), (1.0, new(Sound::Leap))],
        1.5,
    );
    moves.extend((0..60).map(|i| {
        let charge = (i as f32 / 36.0).min(1.0);
        (begin + i as f32 / 60.0, Motion { charge, ..humming })
    }));
    moves.push((begin + 1.0, Motion::default()));
    part("Hit", &[(0.0, new(Sound::Hit)), (0.5, Play { twin: 1, ..new(Sound::Hit) })], 0.9);
    part("Knockout", &[(0.0, new(Sound::Knockout))], 1.5);
    part(
        "Hit and knockout, as in a fight",
        &[(0.0, new(Sound::Hit)), (0.05, Play { twin: 1, ..new(Sound::Knockout) })],
        1.5,
    );
    part("Falling out of the map", &[(0.0, new(Sound::FallsOut))], 1.2);
    let touch =
        |at: f32, gain: f32| (at, Play { gain, twin: (at * 9.0) as u32, ..new(Sound::Hiss) });
    part("Lava touched: softly, hard", &[touch(0.0, -7.0), touch(0.8, 0.0)], 1.6);
    part("Knockout in lava", &[(0.0, new(Sound::Burnt))], 1.6);
    let bubble = |i: u32| {
        let (at, higher) = (0.27 * i as f32, [0.0, 2.0, -2.0, 1.0][i as usize % 4]);
        (at, Play { twin: i, higher, gain: 12.0, ..new(Sound::Bubble) })
    };
    part("Lava bubbles, four times as loud", &(0..8).map(bubble).collect::<Vec<_>>(), 2.4);
    part("Round won", &[(0.0, new(Sound::RoundWon))], 1.0);
    part("Nobody wins", &[(0.0, new(Sound::NobodyWins))], 1.1);
    part(
        "Match won, with fireworks",
        &[
            (0.0, new(Sound::MatchWon)),
            (0.9, Play { side: -0.6, ..new(Sound::Firework) }),
            (1.4, Play { side: 0.6, twin: 1, ..new(Sound::Firework) }),
            (1.8, Play { side: 0.1, twin: 2, ..new(Sound::Firework) }),
        ],
        2.8,
    );
    part(
        "Menu: move, move, choose, back",
        &[
            (0.0, new(Sound::MenuMove)),
            (0.2, new(Sound::MenuMove)),
            (0.5, new(Sound::MenuChoose)),
            (1.0, new(Sound::MenuBack)),
        ],
        1.3,
    );
    let join = |i: usize| (i as f32 * 0.5, Play { higher: SEATS[i], ..new(Sound::Join) });
    part("Joining: player 1, 2, 3, 4", &[join(0), join(1), join(2), join(3)], 2.1);
    let frames = (now * 60.0) as usize;
    let moves =
        moves.into_iter().map(|(at, motion)| ((at * 60.0) as usize, Order::Move(0, motion)));
    orders.extend(moves);
    orders.sort_by_key(|(frame, _)| *frame);
    let sound = mix(&bank, &feel, &(orders, frames));
    println!("{:.3}\tend", sound.len() as f32 / SECOND);
    write(Path::new(file), &sound)
}

/// Something that comes and goes, frame by frame.
fn bump(begin: f32, seconds: f32, of: impl Fn(f32) -> Motion) -> Vec<(f32, Motion)> {
    let frames = (seconds * 60.0) as usize;
    let one = |i: usize| {
        let share = i as f32 / frames as f32;
        (begin + i as f32 / 60.0, of((share * std::f32::consts::PI).sin().max(0.0)))
    };
    (0..=frames).map(one).collect()
}

/// Each sound of the weapons six times, a little higher or lower and another mixture
/// each time, as a match plays them, and a sword's clash and hit beside them.
fn weapons(folder: &str) -> Result<(), String> {
    let folder = Path::new(folder);
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let feel = SoundFeel { wind: -60.0, ..feel()? };
    let bank = Arc::new(Bank::new());
    let sounds = [
        Sound::Shot,
        Sound::Blast,
        Sound::Boom,
        Sound::Fuse,
        Sound::Armed,
        Sound::Throw,
        Sound::Grab,
        Sound::Recall,
        Sound::Appear,
        Sound::Ricochet,
        Sound::Clash,
        Sound::Hit,
    ];
    let mut dice = sound::synth::Noise::new(11);
    for sound in sounds {
        let every = if sound == Sound::Boom { 120 } else { 60 };
        // Six of its mixtures, as the mixer never plays the same one twice in a row.
        let plays = (0..6).map(|i| {
            let twin = i as u32;
            let higher = 0.6 * dice.value();
            (i * every, Order::Play(Play { twin, higher, ..Play::new(sound) }))
        });
        let score = (plays.collect(), 6 * every + 60);
        write(&folder.join(format!("{sound:?}.wav")), &mix(&bank, &feel, &score))?;
    }
    Ok(())
}
