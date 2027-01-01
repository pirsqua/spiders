//! Whole online matches in which everything goes wrong at random: connections that break
//! and stutter, computers that stop and come back, games that are closed and opened again,
//! with every weapon, modifier and map. In the end everybody has to be in the same match,
//! with the same game in every frame, and every replay has to verify.
//!
//! A few of them run with the other tests. For more:
//!
//! ```text
//! CHAOS=1000..1200 cargo test -p net --release --test chaos -- --nocapture
//! TELL=1 CHAOS=1042..1043 cargo test -p net --release --test chaos -- --nocapture
//! ```
//!
//! The second line tells everything that happens in one of them.

mod common;

use common::sim_tests::Bot;
use common::together::{all_are_here, assert_same_game, states};
use common::{BUILD, Conditions, FAIR, GOOD, Machine, Party, SHAFT, SHED, address, me_with, ms};
use net::{EndReason, Settings, Stage};
use sim::{EventKind, GameData, Level, ModifierPick, Often, Playback, WeaponPicks};
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

/// The real files, and two small maps, so that there are many rounds.
fn data() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let mut files: Vec<(String, String)> = Vec::new();
    for folder in ["", "maps/", "modifiers/", "spiders/", "weapons/"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let name = path.file_name().unwrap().to_str().unwrap();
                files.push((format!("{folder}{name}"), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    files.push(("maps/shed.toml".into(), SHED.into()));
    files.push(("maps/shaft.toml".into(), SHAFT.into()));
    GameData::from_files(&files).unwrap()
}

/// A random match that has just begun. Returns the numbers that everything else is
/// decided with, too.
fn begin(seed: u64, wins_needed: u32) -> (Party, Bot) {
    let mut dice = Bot::new(seed + 77);
    let data = data();
    let machines = 2 + dice.number() as usize % 3;
    let mut seats: Vec<usize> = vec![1; machines];
    if machines < 4 && dice.number().is_multiple_of(3) {
        seats[dice.number() as usize % machines] = 2;
    }
    let spider = |dice: &mut Bot| ["basic", "short", "long"][dice.number() as usize % 3];
    let mut party = Party::new(seed, if seed.is_multiple_of(2) { GOOD } else { FAIR });
    for (i, players) in seats.iter().enumerate() {
        let spiders: Vec<&str> = (0..*players).map(|_| spider(&mut dice)).collect();
        let me = me_with(&format!("Number {i}"), &spiders);
        if i == 0 {
            party.open_as(me, data.clone(), seats.iter().sum(), Settings::default());
        } else {
            party.join(me, data.clone(), Settings::default());
        }
        party.machines[i].throws = true;
        party.machines[i].clock = 1.0 + (i as f64 - 1.0) * 0.002;
    }
    party.run_until("everyone is in the lobby", |party| party.in_lobby() == seats.len());
    let maps: &[&str] = match dice.number() % 3 {
        0 => &["shed", "shaft", "bridge", "switchback"],
        1 => &["shed"],
        _ => &["shed", "shaft"],
    };
    let modifiers = data.modifiers.keys().filter_map(|modifier| {
        let level = [None, Some(Level::Normal), Some(Level::Strong)][dice.number() as usize % 3];
        Some(ModifierPick { modifier: modifier.clone(), level: level? })
    });
    let modifiers = modifiers.collect();
    let often = [Often::Never, Often::Normal, Often::Many, Often::Many][dice.number() as usize % 4];
    let game = &mut party.machines[0].game;
    game.set_maps(maps.iter().map(|map| map.to_string()).collect());
    game.set_modifiers(modifiers);
    game.set_weapons(WeaponPicks { often, off: Vec::new() });
    game.set_wins_needed(Some(wins_needed));
    game.start();
    party.run_until("the match has started", |party| {
        party.machines.iter().all(|it| matches!(it.game.stage(), Stage::Playing(_)))
    });
    (party, dice)
}

/// One more thing goes wrong, or is mended.
fn trouble(party: &mut Party, dice: &mut Bot, next_address: &mut usize) {
    let count = party.machines.len();
    let who = dice.number() as usize % count;
    let other = (who + 1 + dice.number() as usize % (count - 1)) % count;
    let what = dice.number() % 10;
    if std::env::var("TELL").is_ok() {
        let is_on: Vec<bool> = party.machines.iter().map(|it| it.on).collect();
        println!("{:?}: trouble {what} for {who} and {other}, on: {is_on:?}", party.now);
        println!("{}", states(party));
    }
    match what {
        0..=2 => party.machines[who].on ^= true,
        // Closed, and opened again at once or a moment later, often somewhere else.
        3 | 4 => {
            if party.machines[who].game.ticket().is_some() {
                party.machines[who].on = false;
                party.run(ms(u64::from(dice.number()) % 3000));
                *next_address += 1;
                let data = party.machines[who].data.clone();
                // Whoever opened the match comes back on the same port. Somebody has to, or
                // two who have both moved could never find each other.
                let new_address = if who == 0 { 0 } else { *next_address };
                party.restart(who, address(new_address), BUILD, data);
            }
        }
        5 => party.connect(who, other, false),
        6 => party.connect(who, other, true),
        // The Wi-Fi is gone for a moment.
        7 | 8 => {
            let gone = Conditions { loss: 1.0, ..GOOD };
            party.network.set_conditions(gone);
            party.run(ms(50 + u64::from(dice.number()) % 1500));
            party.network.set_conditions(FAIR);
        }
        _ => {
            let delay = ms(20 + u64::from(dice.number()) % 130);
            let loss = f64::from(dice.number() % 20) / 100.0;
            party.network.set_conditions(Conditions { delay, loss, ..FAIR });
        }
    }
}

fn mend(party: &mut Party) {
    let count = party.machines.len();
    for a in 0..count {
        for b in 0..count {
            if a != b {
                party.connect(a, b, true);
            }
        }
        party.machines[a].on = true;
    }
    party.network.set_conditions(GOOD);
}

fn assert_nothing_is_broken(party: &Party, seed: u64) {
    for machine in &party.machines {
        if let Some(why @ (EndReason::Drifted(_) | EndReason::Bug(_) | EndReason::BadSetup(_))) =
            machine.end()
        {
            panic!("seed {seed}: {why}\n{}", states(party));
        }
    }
}

fn assert_replays_are_right(party: &mut Party, seed: u64) {
    for (i, machine) in party.machines.iter_mut().enumerate() {
        let mut playback = Playback::new(machine.take_replay()).unwrap();
        assert_eq!(playback.verify(), Ok(()), "seed {seed}: the replay of number {i}");
    }
}

fn is_won(party: &Party) -> bool {
    party.machines.iter().any(|machine| {
        machine.events.iter().any(|it| matches!(it.kind, EventKind::MatchOver { .. }))
    })
}

/// Once everybody has closed their game, nobody knows the match anymore, and they can only
/// begin a new one.
fn somebody_has_it(party: &Party) -> bool {
    party.machines.iter().any(|it| matches!(it.game.stage(), Stage::Playing(_)))
}

/// Trouble for a while, and then everybody finds back together.
fn everybody_comes_together(seed: u64) {
    let (mut party, mut dice) = begin(seed, 10);
    let mut next_address = 10;
    for _ in 0..8 {
        party.run(ms(200 + u64::from(dice.number()) % 2500));
        trouble(&mut party, &mut dice, &mut next_address);
        assert_nothing_is_broken(&party, seed);
    }
    mend(&mut party);
    party.run(ms(3000));
    if !is_won(&party) && somebody_has_it(&party) {
        // A round on a big map can take a while, and before the next one nobody gets in.
        let end = party.now + Duration::from_secs(240);
        while !all_are_here(&party) && !is_won(&party) {
            assert!(party.now < end, "seed {seed}: somebody is still away\n{}", states(&party));
            party.tick();
        }
        party.run(ms(2000));
        assert_nothing_is_broken(&party, seed);
        if !is_won(&party) {
            assert!(all_are_here(&party), "seed {seed}:\n{}", states(&party));
            assert_same_game(&party);
        }
    }
    assert_replays_are_right(&mut party, seed);
}

/// The same around the end of a short match: whoever saw the end saw the same one, and
/// nobody waits forever for a match that's over.
fn everybody_agrees_who_won(seed: u64) {
    let (mut party, mut dice) = begin(seed, 2);
    let mut next_address = 10;
    for _ in 0..60 {
        party.run(ms(200 + u64::from(dice.number()) % 1000));
        if is_won(&party) {
            break;
        }
        if dice.number().is_multiple_of(2) {
            trouble(&mut party, &mut dice, &mut next_address);
        }
        assert_nothing_is_broken(&party, seed);
    }
    // Once more right in that moment.
    trouble(&mut party, &mut dice, &mut next_address);
    party.run(ms(1000));
    mend(&mut party);
    let end = party.now + Duration::from_secs(150);
    while party.machines.iter().any(|it| matches!(it.game.stage(), Stage::Returning(_)))
        || !is_won(&party) && somebody_has_it(&party)
    {
        assert!(party.now < end, "seed {seed}: it never ends\n{}", states(&party));
        party.run(ms(100));
    }
    party.run(ms(3000));
    assert_nothing_is_broken(&party, seed);
    let won = |machine: &Machine| {
        machine.events.iter().find_map(|event| match event.kind {
            EventKind::MatchOver { winner } => Some((event.frame, winner)),
            _ => None,
        })
    };
    // Two groups that never found each other again have each played their own match.
    let has_lost = |one: &Machine, other: &Machine| {
        let seat = |machine: &Machine| machine.game.session().map(|it| it.my_players().start);
        let Some(seat) = seat(other) else { return true };
        let left = one.departures.iter().filter(|it| it.players.start == seat).count();
        left > one.arrivals.iter().filter(|it| it.players.start == seat).count()
    };
    for one in &party.machines {
        for other in &party.machines {
            if let (Some(one_won), Some(other_won)) = (won(one), won(other))
                && !has_lost(one, other)
                && !has_lost(other, one)
            {
                assert_eq!(one_won, other_won, "seed {seed}:\n{}", states(&party));
            }
        }
    }
    assert_replays_are_right(&mut party, seed);
}

fn seeds(few: Range<u64>) -> Range<u64> {
    let Ok(more) = std::env::var("CHAOS") else { return few };
    let (from, until) = more.split_once("..").expect("CHAOS=FROM..UNTIL");
    from.parse().unwrap()..until.parse().unwrap()
}

/// Several at once, because each one takes a second or more.
fn play_all(seeds: Range<u64>, play: fn(u64)) {
    let next = std::sync::atomic::AtomicU64::new(seeds.start);
    let failed = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed >= seeds.end {
                        return;
                    }
                    if std::panic::catch_unwind(|| play(seed)).is_err() {
                        println!("seed {seed} failed");
                        failed.lock().unwrap().push(seed);
                    }
                }
            });
        }
    });
    assert_eq!(failed.into_inner().unwrap(), Vec::<u64>::new(), "these seeds failed");
}

#[test]
fn everybody_is_in_the_same_match_after_any_trouble() {
    play_all(seeds(0..6), everybody_comes_together);
}

#[test]
fn a_match_ends_the_same_for_everybody() {
    play_all(seeds(0..6), everybody_agrees_who_won);
}
