//! How good the bots are that people fight against, and how they move. Each fights the
//! others and two stand-ins for people: a beginner, who reacts slowly, aims badly and
//! walks a lot, and somebody who only stands there.
//!
//! ```text
//! cargo run -p harness --release --example rivals                      every pair, 100 rounds each
//! cargo run -p harness --release --example rivals -- rounds=400 only=Hard,Normal
//! cargo run -p harness --release --example rivals -- map=switchback only=Hard,Normal,Easy,Easy
//! cargo run -p harness --release --example rivals -- file=/tmp/bots.toml
//! cargo run -p harness --release --example rivals -- data=/tmp/data
//! cargo run -p harness --release --example rivals -- only=Beginner,Hard seed=7 replay=fight.replay
//! ```
//!
//! `data=` takes another folder like `data`, to try other feel values with. `replay=` plays
//! one whole match, says what happens when, and writes it down. The game shows it with
//! `--replay fight.replay`.

use harness::data;
use harness::looks::BOT_HEAD;
use harness::rivals::{Rival, Skills};
use sim::{AIM_STEPS, About, Buttons, EventKind, FRAMES_PER_SECOND, GameData, Input, ItemKind};
use sim::{MatchConfig, Often, Origin, PlayerSetup, Recorder, Sim, Vec2, View, WeaponPicks};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// A round that takes longer than this is a draw, in seconds.
const LONGEST: u32 = 180;

/// Somebody who has never played this. They know what the buttons do, run at the other
/// one with the sword ahead, jump and web without much of a plan, and notice everything
/// late.
struct Beginner {
    random: u64,
    seen: VecDeque<View>,
    plan: Input,
    until: u32,
    off: f32,
}

impl Beginner {
    fn new(seed: u64) -> Self {
        let random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let seen = VecDeque::new();
        Beginner { random, seen, plan: Input::default(), until: 0, off: 0.0 }
    }

    fn roll(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 40) as f32 / (1u64 << 24) as f32
    }

    fn next(&mut self, now: &View, player: usize) -> Input {
        self.seen.push_back(now.clone());
        while self.seen.len() > 25 {
            self.seen.pop_front();
        }
        let mine = now.players[player].spider.unwrap_or(0);
        let me = now.spiders[mine].at;
        let old = &self.seen[0];
        let others = old.spiders.iter().enumerate();
        let others = others.filter(|(i, _)| *i != mine && !now.spiders[*i].limp);
        let ways = others.map(|(_, other)| other.at - me);
        let way = ways.min_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or(Vec2::X);
        if now.frame >= self.until {
            self.until = now.frame + 15 + (self.roll() * 45.0) as u32;
            let mut buttons = if self.roll() < 0.35 { Buttons::JUMP } else { 0 };
            if self.roll() < 0.3 {
                buttons |= Buttons::WEB;
            }
            if self.roll() < 0.2 {
                buttons |= Buttons::USE;
            }
            if !now.spiders[mine].blade.armed {
                buttons |= Buttons::GRAB;
            }
            let side = Vec2::new(way.x.signum(), 1.0) + Vec2::new(self.roll() - 0.5, 0.0);
            let walk = Vec2::new(way.x.signum(), way.y.signum() * 0.5);
            let walk = if self.roll() < 0.2 { -walk } else { walk };
            self.plan = Input::new(walk, 0, Input::steps(side, 0), buttons);
            // About 30 degrees to either side.
            self.off = (self.roll() + self.roll() - 1.0) * 200.0;
        }
        // Lava hurts, and everybody learns that in the first round: up and out, if they
        // can think of it in time.
        if now.spiders[mine].heat > 0.35 && self.plan.buttons & Buttons::WEB == 0 {
            self.plan = Input::new(Vec2::Y, 0, AIM_STEPS / 4, Buttons::WEB | Buttons::JUMP);
            self.until = now.frame + 25;
        }
        let aim = f32::from(Input::steps(way.normalize_or_zero(), 0)) + self.off;
        Input { aim: aim.rem_euclid(f32::from(AIM_STEPS)) as u16 % AIM_STEPS, ..self.plan }
    }
}

enum Mind {
    Rival(Box<Rival>),
    Beginner(Beginner),
    Still,
}

impl Mind {
    fn new(name: &str, skills: &Skills, sim: &Sim, seed: u64) -> Self {
        match name {
            "Beginner" => Mind::Beginner(Beginner::new(seed)),
            "Still" => Mind::Still,
            _ => match skills.called(name) {
                Some(skill) => Mind::Rival(Box::new(Rival::new(skill, sim, seed))),
                None => panic!("nobody is called {name}"),
            },
        }
    }

    fn next(&mut self, sim: &Sim, view: &View, player: usize) -> Input {
        match self {
            Mind::Rival(rival) => rival.next(sim, view, player),
            Mind::Beginner(beginner) => beginner.next(view, player),
            Mind::Still => Input { aim: AIM_STEPS / 4, ..Input::default() },
        }
    }
}

/// What one of them did, over all its rounds.
#[derive(Clone, Default)]
struct Notes {
    wins: u32,
    rounds: u32,
    seconds: Vec<f32>,
    frames: u32,
    webs: u32,
    /// How long webs were held, and the time from one to the next, in frames.
    held: Vec<u32>,
    between: Vec<u32>,
    leaps: u32,
    throws: u32,
    shots: u32,
    jumps: u32,
    speed: f32,
    lava: u32,
}

fn round(
    data: &GameData,
    skills: &Skills,
    (map, weapons): (&str, &WeaponPicks),
    names: &[&str],
    seed: u64,
    all: &mut [Notes],
) {
    let count = names.len();
    let who = |seat: usize| (seat + seed as usize) % count;
    let swords = ["basic", "long", "short"];
    let sword = |seat: usize| swords[(seed as usize / count + seat * (seed as usize % 3)) % 3];
    let config = MatchConfig {
        wins_needed: Some(1),
        weapons: weapons.clone(),
        ..MatchConfig::new(
            map,
            (0..count).map(|seat| PlayerSetup::new(sword(seat))).collect(),
            seed,
        )
    };
    let mut sim = Sim::new(&config, data).expect("a match that can't start");
    let mind = |seat| Mind::new(names[who(seat)], skills, &sim, seed * 10 + seat as u64);
    let mut minds: Vec<Mind> = (0..count).map(mind).collect();
    let (mut since, mut ended) = (vec![None; count], vec![None; count]);
    for frame in 0..LONGEST * FRAMES_PER_SECOND {
        let view = sim.view();
        let inputs: Vec<Input> =
            minds.iter_mut().enumerate().map(|(seat, mind)| mind.next(&sim, &view, seat)).collect();
        sim.step(&inputs);
        let view = sim.view();
        for (seat, spider) in view.spiders.iter().enumerate().filter(|(_, it)| !it.limp) {
            let notes = &mut all[who(seat)];
            notes.frames += 1;
            notes.speed += spider.velocity.length();
            match (since[seat], spider.web) {
                (None, Some(_)) => {
                    notes.webs += 1;
                    since[seat] = Some(frame);
                    notes.between.extend(ended[seat].map(|end: u32| frame - end));
                }
                (Some(start), None) => {
                    notes.held.push(frame - start);
                    (since[seat], ended[seat]) = (None, Some(frame));
                }
                _ => {}
            }
        }
        for event in sim.events() {
            match event.kind {
                EventKind::Leapt { spider, .. } => all[who(spider)].leaps += 1,
                EventKind::Jumped { spider } => all[who(spider)].jumps += 1,
                EventKind::Thrown { spider, .. } => all[who(spider)].throws += 1,
                EventKind::Shot { spider, .. } => all[who(spider)].shots += 1,
                EventKind::KnockedOut { spider, by: None, .. } => all[who(spider)].lava += 1,
                EventKind::RoundOver { winner } => {
                    for (seat, name) in (0..count).map(who).enumerate() {
                        all[name].rounds += 1;
                        all[name].wins += u32::from(winner == Some(seat));
                        all[name].seconds.push(frame as f32 / FRAMES_PER_SECOND as f32);
                    }
                    return;
                }
                _ => {}
            }
        }
    }
    for notes in all {
        notes.rounds += 1;
        notes.seconds.push(LONGEST as f32);
    }
}

/// Plays one whole match in this seat order and returns its replay. On the way it says who
/// knocked out whom, and when.
fn record(data: &GameData, skills: &Skills, map: &str, names: &[&str], seed: u64) -> Vec<u8> {
    let setup = |name: &&str| {
        let mut setup = PlayerSetup::new("basic");
        if skills.called(name).is_some() {
            setup.look.head = BOT_HEAD.into();
        }
        setup
    };
    let config = MatchConfig::new(map, names.iter().map(setup).collect(), seed);
    let mut sim = Sim::new(&config, data).expect("a match that can't start");
    let about = About {
        origin: Origin::here(),
        began: 0,
        names: names.iter().map(|name| name.to_string()).collect(),
    };
    let mut recorder = Recorder::new(about, &config, data).expect("a replay that can't start");
    let mind =
        |(seat, name): (usize, &&str)| Mind::new(name, skills, &sim, seed * 10 + seat as u64);
    let mut minds: Vec<Mind> = names.iter().enumerate().map(mind).collect();
    // Who threw what last, and when.
    let mut thrown: Vec<Option<(ItemKind, u32)>> = vec![None; names.len()];
    while sim.frame() < 15 * 60 * FRAMES_PER_SECOND && !recorder.is_finished() {
        let view = sim.view();
        let inputs: Vec<Input> =
            minds.iter_mut().enumerate().map(|(seat, mind)| mind.next(&sim, &view, seat)).collect();
        sim.step(&inputs);
        recorder.add(&inputs, sim.hash());
        let seconds = sim.frame() as f32 / FRAMES_PER_SECOND as f32;
        for event in sim.events() {
            match event.kind {
                EventKind::Thrown { spider, item, .. } => {
                    let kind = sim.view().items[item].blade.kind;
                    thrown[spider] = Some((kind, sim.frame()));
                }
                EventKind::KnockedOut { spider, by: Some(by), .. } => {
                    let held = view.spiders[by].blade;
                    let recent = thrown[by].filter(|(_, at)| sim.frame() - at < 90 && !held.armed);
                    let with = match recent {
                        Some((kind, _)) => format!("a thrown {kind:?}"),
                        None => format!("a {:?}", held.kind),
                    };
                    println!(
                        "{seconds:6.1} s  {} knocks out {} with {with}",
                        names[by], names[spider]
                    );
                }
                EventKind::KnockedOut { spider, burnt, .. } => {
                    let how = if burnt { " in the lava" } else { "" };
                    println!("{seconds:6.1} s  {} is out{how}", names[spider]);
                }
                EventKind::RoundOver { winner } => {
                    let who = winner.map_or("nobody", |winner| names[winner]);
                    println!("{seconds:6.1} s  the round goes to {who}");
                }
                EventKind::MatchOver { winner } => recorder.decided(winner, event.frame),
                _ => {}
            }
        }
    }
    recorder.finish();
    recorder.take()
}

/// Plays so many rounds on all cores.
fn play(
    data: &GameData,
    skills: &Skills,
    place: (&str, &WeaponPicks),
    names: &[&str],
    rounds: u64,
) -> Vec<Notes> {
    let (next, cores) =
        (AtomicU64::new(0), std::thread::available_parallelism().map_or(4, usize::from));
    let work = || {
        let mut all = vec![Notes::default(); names.len()];
        loop {
            let seed = next.fetch_add(1, Ordering::Relaxed);
            if seed >= rounds {
                return all;
            }
            round(data, skills, place, names, seed + 1, &mut all);
        }
    };
    let mut total = vec![Notes::default(); names.len()];
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..cores).map(|_| scope.spawn(work)).collect();
        for worker in workers {
            for (sum, one) in total.iter_mut().zip(worker.join().expect("a worker stopped")) {
                sum.wins += one.wins;
                sum.rounds += one.rounds;
                sum.seconds.extend(one.seconds);
                sum.frames += one.frames;
                sum.webs += one.webs;
                sum.held.extend(one.held);
                sum.between.extend(one.between);
                sum.leaps += one.leaps;
                sum.throws += one.throws;
                sum.shots += one.shots;
                sum.jumps += one.jumps;
                sum.speed += one.speed;
                sum.lava += one.lava;
            }
        }
    });
    total
}

/// The value that this share of them stays below.
fn at<T: Copy + PartialOrd>(all: &mut [T], share: f32) -> Option<T> {
    all.sort_by(|a, b| a.partial_cmp(b).expect("a number"));
    all.get((all.len() as f32 * share) as usize).copied()
}

fn main() {
    let options: Vec<String> = std::env::args().skip(1).collect();
    let option =
        |name: &str| options.iter().find_map(|it| it.strip_prefix(name)?.strip_prefix('='));
    let folder = option("data").unwrap_or(concat!(env!("CARGO_MANIFEST_DIR"), "/../data"));
    let data = data::read(Path::new(folder)).expect("the data folder");
    let file = option("file").map_or(format!("{folder}/bots.toml"), String::from);
    let skills = std::fs::read_to_string(&file).map_err(|error| error.to_string());
    let skills =
        skills.and_then(|text| Skills::read(&text)).unwrap_or_else(|error| panic!("{error}"));
    let rounds = option("rounds").map_or(100, |text| text.parse().expect("a number"));
    let (map, known) = (option("map").unwrap_or(data::MAP), skills.names());
    let often = match option("weapons").unwrap_or("normal") {
        "never" => Often::Never,
        "few" => Often::Few,
        "normal" => Often::Normal,
        "many" => Often::Many,
        other => panic!("weapons is never, few, normal or many, not {other}"),
    };
    let weapons = WeaponPicks { often, off: Vec::new() };
    let mut pairs: Vec<Vec<&str>> = Vec::new();
    if let Some(names) = option("only") {
        pairs.push(names.split(',').collect());
    } else {
        for (i, name) in known.iter().enumerate() {
            pairs.push(vec!["Beginner", name]);
            pairs.extend(known[i + 1..].iter().map(|better| vec![name.as_str(), better]));
        }
        pairs.push(vec!["Still", &known[0]]);
    }
    if let Some(file) = option("replay") {
        let seed = option("seed").map_or(1, |text| text.parse().expect("a number"));
        let replay = record(&data, &skills, map, &pairs[0], seed);
        std::fs::write(file, replay).unwrap_or_else(|error| panic!("{file}: {error}"));
        return;
    }
    for names in &pairs {
        let mut all = play(&data, &skills, (map, &weapons), names, rounds);
        let seconds = &mut all[0].seconds;
        let long = [0.5, 0.9, 0.999].map(|share| at(seconds, share).unwrap_or(0.0));
        println!(
            "{}: {} rounds, half under {:.0} s, 9 in 10 under {:.0} s, longest {:.0} s",
            names.join(" against "),
            rounds,
            long[0],
            long[1],
            long[2]
        );
        for (name, notes) in names.iter().zip(&mut all) {
            let minutes = notes.frames as f32 / FRAMES_PER_SECOND as f32 / 60.0;
            let a_minute = |count: u32| count as f32 / minutes.max(0.01);
            let second =
                |frames: Option<u32>| frames.unwrap_or(0) as f32 / FRAMES_PER_SECOND as f32;
            println!(
                "  {name:<9} wins {:>3.0}%   a minute: {:.0} webs, {:.0} jumps, {:.1} leaps, {:.1} throws, \
                 {:.1} shots   webs held {:.2} s, {:.2} s apart   {:.0} bw/s   {:.0}% out without anybody",
                notes.wins as f32 / notes.rounds as f32 * 100.0,
                a_minute(notes.webs),
                a_minute(notes.jumps),
                a_minute(notes.leaps),
                a_minute(notes.throws),
                a_minute(notes.shots),
                second(at(&mut notes.held, 0.5)),
                second(at(&mut notes.between, 0.5)),
                // The body is 0.6 meters wide.
                notes.speed / notes.frames.max(1) as f32 / 0.6,
                notes.lava as f32 / notes.rounds as f32 * 100.0,
            );
        }
    }
}
