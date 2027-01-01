//! Random matches with everything mixed: 1 to 4 spiders, every sword, weapons that
//! appear, modifiers, one map or all of them, people who drop out and come back, and
//! three kinds of players: bots, rivals and somebody who hammers on every button.
//! It looks for what should never happen:
//!
//! - a number that isn't one, a spider outside the room or deep in the rock
//! - a copy that leaves step, although it was loaded from bytes or guessed wrong
//! - a weapon that nobody can reach anymore, and a round that doesn't end
//! - a state that grows
//!
//! ```text
//! cargo run -p harness --release --example mixed_matches -- seeds=200 seconds=240
//! cargo run -p harness --release --example mixed_matches -- from=17 seeds=1 replay=/tmp/17.replay
//! ```
//!
//! The same seed is always the same match, so one that says something can be looked at
//! again. It fails when a copy leaves step, a replay doesn't verify or a place or a
//! speed is broken. Everything else are numbers to read.

use harness::bots::Bot;
use harness::data::{self, spider_with};
use harness::rivals::{Rival, Skills};
use sim::{AIM_STEPS, Buttons, EventKind, FRAMES_PER_SECOND, GameData, Level, Recorder, Replay};
use sim::{About, Input, MatchConfig, ModifierPick, Often, Origin, Phase, Playback, PlayerSetup};
use sim::{Sim, Snapshot, SolidView, Vec2, View, WeaponKind, WeaponPicks};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

fn main() -> Result<(), String> {
    let (mut from, mut seeds, mut seconds, mut replay) = (1u64, 40u64, 240u32, None);
    for word in std::env::args().skip(1) {
        let wrong =
            || format!("mixed_matches [from=1] [seeds=40] [seconds=240] [replay=FILE], not {word}");
        match word.split_once('=').ok_or_else(wrong)? {
            ("from", number) => from = number.parse().map_err(|_| wrong())?,
            ("seeds", number) => seeds = number.parse().map_err(|_| wrong())?,
            ("seconds", number) => seconds = number.parse().map_err(|_| wrong())?,
            ("replay", path) => replay = Some(path.to_string()),
            _ => return Err(wrong()),
        }
    }
    let data = data::read(Path::new("data"))?;
    let skills = std::fs::read_to_string("data/bots.toml").map_err(|error| error.to_string())?;
    let skills = Skills::read(&skills)?;
    let next = AtomicU64::new(from);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let mut all: Vec<Report> = std::thread::scope(|scope| {
        let work = || {
            let mut reports = Vec::new();
            loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed >= from + seeds {
                    return reports;
                }
                let report = std::panic::catch_unwind(|| play(seed, seconds, &data, &skills));
                let report = report.unwrap_or_else(|_| Report {
                    seed,
                    broken: vec!["it crashed".into()],
                    ..Report::default()
                });
                if let Some(path) = &replay {
                    let _ = std::fs::write(path, &report.replay);
                }
                reports.push(Report { replay: Vec::new(), ..report });
            }
        };
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads.into_iter().flat_map(|it| it.join().expect("a thread crashed")).collect()
    });
    all.sort_by_key(|report| report.seed);

    for report in all.iter().filter(|it| !it.broken.is_empty() || !it.odd.is_empty()) {
        println!("seed {}: {}", report.seed, report.setup);
        report.broken.iter().for_each(|what| println!("    BROKEN {what}"));
        report.odd.iter().take(6).for_each(|what| println!("    {what}"));
    }
    let most = |of: fn(&Report) -> f32| all.iter().map(of).fold(0.0, f32::max);
    let mut rounds: Vec<u32> = all.iter().flat_map(|it| it.rounds.clone()).collect();
    rounds.sort();
    let at = |share: f32| rounds.get((rounds.len() as f32 * share) as usize).copied().unwrap_or(0);
    println!(
        "{} matches, {} hours played, {} rounds: half under {} s, 99 in 100 under {} s, the longest {} s",
        all.len(),
        all.iter().map(|it| it.frames).sum::<u32>() / FRAMES_PER_SECOND / 3600,
        rounds.len(),
        at(0.5) / FRAMES_PER_SECOND,
        at(0.99) / FRAMES_PER_SECOND,
        rounds.last().copied().unwrap_or(0) / FRAMES_PER_SECOND,
    );
    println!(
        "at most: {} things in a round, a snapshot of {} bytes, {:.1} m/s",
        most(|it| it.items as f32),
        most(|it| it.bytes as f32),
        most(|it| it.fastest),
    );
    println!(
        "weapons nobody held: {} in rock for over a second, {} outside the room, {} seconds of loose ones",
        all.iter().map(|it| it.in_rock).sum::<u32>(),
        all.iter().map(|it| it.outside).sum::<u32>(),
        all.iter().map(|it| it.loose).sum::<u32>() / FRAMES_PER_SECOND,
    );
    let broken = all.iter().filter(|it| !it.broken.is_empty()).count();
    if broken > 0 { Err(format!("{broken} matches are broken")) } else { Ok(()) }
}

#[derive(Default)]
struct Report {
    seed: u64,
    setup: String,
    frames: u32,
    rounds: Vec<u32>,
    broken: Vec<String>,
    odd: Vec<String>,
    items: usize,
    bytes: usize,
    fastest: f32,
    in_rock: u32,
    outside: u32,
    loose: u32,
    replay: Vec<u8>,
}

/// Random numbers that only depend on the seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 24) % end
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len() as u64) as usize]
    }
}

enum Hand {
    Bot(Bot),
    Rival(Box<Rival>),
    /// Presses anything, and keeps some of it for a while.
    Anything(Input, u32),
}

impl Hand {
    fn next(
        &mut self,
        sim: &Sim,
        view: &View,
        solids: &[SolidView],
        seat: usize,
        dice: &mut Dice,
    ) -> Input {
        match self {
            Hand::Bot(bot) => bot.next(view, solids, seat),
            Hand::Rival(rival) => rival.next(sim, view, seat),
            Hand::Anything(input, until) => {
                if view.frame >= *until {
                    *until = view.frame + 1 + dice.below(25) as u32;
                    input.move_x = dice.below(256) as u8 as i8;
                    input.move_y = dice.below(256) as u8 as i8;
                    input.web = dice.below(65536) as u16;
                }
                if dice.below(3) == 0 {
                    input.aim = dice.below(65536) as u16;
                }
                input.buttons = (dice.below(65536) & dice.below(65536)) as u16 & !Buttons::LEFT;
                *input
            }
        }
    }
}

fn setup(dice: &mut Dice, seed: u64, data: &GameData) -> MatchConfig {
    let players = 1 + dice.below(4) as usize;
    let player = |_| PlayerSetup::new(spider_with(dice.one(&["regular", "short", "long"])));
    let players = (0..players).map(player).collect();
    let names: Vec<String> = data.maps.keys().cloned().collect();
    let maps = match dice.below(names.len() as u64 + 2) as usize {
        one if one < names.len() => vec![names[one].clone()],
        _ => names,
    };
    let mut modifiers = Vec::new();
    for modifier in data.modifiers.keys() {
        match dice.below(4) {
            0 => modifiers.push(ModifierPick { modifier: modifier.clone(), level: Level::Normal }),
            1 => modifiers.push(ModifierPick { modifier: modifier.clone(), level: Level::Strong }),
            _ => {}
        }
    }
    let often = dice.one(&[Often::Never, Often::Few, Often::Normal, Often::Many, Often::Many]);
    let off = WeaponKind::ALL.iter().copied().filter(|_| dice.below(4) == 0).collect();
    MatchConfig {
        maps,
        modifiers,
        wins_needed: Some(10),
        weapons: WeaponPicks { often, off },
        ..MatchConfig::new("", players, seed)
    }
}

/// How deep a point is in the rock, and 0 in the open.
fn depth(at: Vec2, solids: &[SolidView]) -> f32 {
    let deep = |solid: &SolidView| {
        let way = at - solid.at;
        let up = Vec2::new(-solid.right.y, solid.right.x);
        let x = solid.half_size.x - way.dot(solid.right).abs();
        let y = solid.half_size.y - way.dot(up).abs();
        x.min(y)
    };
    solids.iter().map(deep).fold(0.0, f32::max)
}

fn play(seed: u64, seconds: u32, data: &GameData, skills: &Skills) -> Report {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let config = setup(&mut dice, seed, data);
    let mut sim = Sim::new(&config, data).expect("the setup is right");
    // The copy gets loaded from bytes all the time, and guesses wrong like online.
    let mut copy = Sim::new(&config, data).expect("the setup is right");
    let levels: Vec<_> =
        ["Easy", "Normal", "Hard"].iter().filter_map(|it| skills.called(it)).collect();
    let mut hands: Vec<Hand> = (0..config.players.len())
        .map(|seat| match dice.below(4) {
            0 => Hand::Bot(Bot::new(seed * 31 + seat as u64)),
            1 => Hand::Anything(Input::default(), 0),
            _ => {
                let skill = levels[dice.below(levels.len() as u64) as usize];
                Hand::Rival(Box::new(Rival::new(skill, &sim, seed * 31 + seat as u64)))
            }
        })
        .collect();
    let who: Vec<String> = hands
        .iter()
        .zip(&config.players)
        .map(|(hand, player)| {
            let hand = match hand {
                Hand::Bot(_) => "bot",
                Hand::Rival(rival) => rival.skill(),
                Hand::Anything(..) => "anything",
            };
            format!("{hand} {}", player.spider)
        })
        .collect();
    let modifiers: Vec<String> =
        config.modifiers.iter().map(|it| format!("{} {:?}", it.modifier, it.level)).collect();
    let mut report = Report {
        seed,
        setup: format!(
            "{} on {}, {:?} without {:?}, {}",
            who.join(", "),
            config.maps.join("+"),
            config.weapons.often,
            config.weapons.off,
            modifiers.join(", ")
        ),
        ..Report::default()
    };
    let about = About { origin: Origin::here(), began: 0, names: vec![String::new(); who.len()] };
    let mut recorder = Recorder::new(about, &config, data).expect("the setup is right");
    // In some matches people drop out and come back.
    let drops = dice.below(3) == 0;
    let mut away = vec![0u32; who.len()];
    let mut solids = sim.solids();
    let (mut began, mut told_long) = (0, false);
    let mut buried: Vec<u32> = Vec::new();

    while sim.frame() < seconds * FRAMES_PER_SECOND
        && !matches!(sim.phase(), Phase::MatchOver { .. })
    {
        let view = sim.view();
        let mut inputs: Vec<Input> = hands
            .iter_mut()
            .enumerate()
            .map(|(seat, hand)| hand.next(&sim, &view, &solids, seat, &mut dice))
            .collect();
        for (seat, left) in away.iter_mut().enumerate() {
            if drops && *left == 0 && dice.below(60 * 20) == 0 {
                *left = 1 + dice.below(60 * 20) as u32;
            }
            // Who's back is only back when a round begins.
            if *left > 1 || *left == 1 && !sim.is_before_a_round() {
                *left = (*left - 1).max(1);
                inputs[seat] = Input { buttons: Buttons::LEFT, ..Input::default() };
            } else {
                *left = 0;
            }
        }
        if dice.below(20) == 0 {
            let bytes = sim.save().to_bytes();
            report.bytes = report.bytes.max(bytes.len());
            copy.load(&Snapshot::from_bytes(&bytes).expect("it's our own"));
        } else if dice.below(8) == 0 {
            let here = copy.save();
            let mut guess = inputs.clone();
            let seat = dice.below(guess.len() as u64) as usize;
            guess[seat] = Input {
                aim: dice.below(u64::from(AIM_STEPS)) as u16,
                buttons: dice.below(65536) as u16 & !Buttons::LEFT,
                ..guess[seat]
            };
            (0..1 + dice.below(7)).for_each(|_| copy.step(&guess));
            copy.load(&here);
        }
        sim.step(&inputs);
        copy.step(&inputs);
        recorder.add(&inputs, sim.hash());
        let frame = sim.frame();
        if sim.hash() != copy.hash() || sim.events() != copy.events() {
            report.broken.push(format!("the copy left step in frame {frame}"));
            break;
        }

        let view = sim.view();
        for event in sim.events() {
            match event.kind {
                EventKind::RoundStarted { .. } => {
                    (began, told_long) = (frame, false);
                    solids = sim.solids();
                    buried.clear();
                }
                EventKind::RoundOver { .. } => report.rounds.push(frame - began),
                _ => {}
            }
        }
        if view.phase == Phase::Fight && who.len() > 1 && frame - began > 120 * 60 && !told_long {
            told_long = true;
            let stands = view.spiders.iter().filter(|it| !it.limp);
            let stands: Vec<String> =
                stands.map(|it| format!("{:.1} {:?}", it.at, it.blade.kind)).collect();
            report.odd.push(format!("frame {frame}: 120 s without an end, {}", stands.join("; ")));
        }
        let half = sim.room() / 2.0;
        let is_out =
            |at: Vec2, extra: f32| !(at.x.abs() <= half.x + extra && at.y.abs() <= half.y + extra);
        for (i, spider) in view.spiders.iter().enumerate() {
            report.fastest = report.fastest.max(spider.velocity.length());
            let (at, speed) = (spider.at, spider.velocity);
            let deep = if spider.limp { 0.0 } else { depth(at, &solids) };
            if !(at.is_finite() && speed.is_finite()) || is_out(at, 0.0) || deep > 0.05 {
                let what = format!(
                    "frame {frame}: spider {i} at {at:.2} with {speed:.1}, {deep:.2} in rock, limp {}",
                    spider.limp
                );
                if report.broken.len() < 3 {
                    report.broken.push(what);
                }
            }
        }
        buried.resize(view.items.len(), 0);
        report.items = report.items.max(view.items.len());
        for (i, item) in view.items.iter().enumerate() {
            let middle = (item.blade.handle + item.blade.tip) / 2.0;
            if !(middle.is_finite() && item.velocity.is_finite()) {
                report.broken.push(format!("frame {frame}: weapon {i} is at {middle:?}"));
            }
            // An armed grenade may stick to a blade that somebody holds into the rock.
            let held =
                item.holder.is_some() || item.called_by.is_some() || item.blade.fuse.is_some();
            if item.gone || held {
                buried[i] = 0;
                continue;
            }
            report.loose += 1;
            let deep = depth(middle, &solids) > 0.1;
            buried[i] = if deep || is_out(middle, 0.0) { buried[i] + 1 } else { 0 };
            if buried[i] == 60 {
                if is_out(middle, 0.0) {
                    report.outside += 1
                } else {
                    report.in_rock += 1
                }
                report.odd.push(format!(
                    "frame {frame}: {:?} {i} stuck at {middle:.1}, {:.1} in rock, {:.1}",
                    item.blade.kind,
                    depth(middle, &solids),
                    item.velocity
                ));
            }
        }
        if report.broken.len() > 20 {
            break;
        }
    }
    report.frames = sim.frame();
    recorder.finish();
    report.replay = recorder.take();
    match Replay::from_bytes(&report.replay)
        .map_err(|error| format!("{error:?}"))
        .and_then(|replay| Playback::new(replay).map_err(|error| format!("{error:?}")))
    {
        Ok(mut playback) => {
            if let Err(difference) = playback.verify() {
                report.broken.push(format!("the replay differs: {difference:?}"));
            }
        }
        Err(error) => report.broken.push(format!("the replay doesn't open: {error}")),
    }
    report
}
