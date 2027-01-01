//! What people pick before a match: the maps that take turns, and the weapons that appear.

mod common;

use common::{bots, config, next_inputs, real_data};
use sim::{
    Buttons, EventKind, FRAMES_PER_SECOND, GameData, Input, ItemKind, MatchConfig, Often, Sim,
    Snapshot, WeaponKind, WeaponPicks,
};
use std::collections::BTreeMap;

/// The real feel file with five small maps next to the two big ones.
fn many_maps() -> GameData {
    let small = |name: &str, wide: f32| {
        let text = format!(
            "name = \"{name}\"\nroom = [{wide:?}, 12.0]\nspawns = [[-4.0, -5.2], [4.0, -5.2]]"
        );
        (format!("maps/{name}.toml"), text)
    };
    let mut files = real_data().files;
    files.extend([("a", 12.0), ("b", 14.0), ("c", 16.0), ("d", 18.0)].map(|(n, w)| small(n, w)));
    GameData::from_files(&files).unwrap()
}

fn on_maps(maps: &[&str], players: usize, seed: u64) -> MatchConfig {
    let maps = maps.iter().map(|map| map.to_string()).collect();
    MatchConfig { maps, wins_needed: Some(10), ..config("", players, seed) }
}

/// Lets somebody win one round after the other, and says where each of them was.
fn tour(config: &MatchConfig, data: &GameData) -> Vec<String> {
    let mut sim = Sim::new(config, data).unwrap();
    let mut places = Vec::new();
    let left = Input { buttons: Buttons::LEFT, ..Input::default() };
    for frame in 0..60 * 300 {
        let round = sim.view().round as usize;
        if round > places.len() {
            places.push(sim.map_file().to_string());
            assert_eq!(sim.map().room, data.maps[sim.map_file()].room);
            assert_eq!(sim.view().lava.len(), data.maps[sim.map_file()].lava.len());
            // The walls around the room come on top.
            assert_eq!(sim.solids().len(), data.maps[sim.map_file()].solids.len() + 4);
        }
        // Everybody is gone for a moment, so nobody wins and it goes on for long.
        sim.step(&[if frame % 7 == 0 { left } else { Input::default() }; 2]);
    }
    places
}

#[test]
fn every_round_is_on_another_map_until_all_had_their_turn() {
    let data = many_maps();
    let all = ["a", "b", "bridge", "c", "d"];
    let mut firsts = BTreeMap::new();
    for seed in 1..=12 {
        let places = tour(&on_maps(&all, 2, seed), &data);
        assert!(places.len() > 20, "only {} rounds", places.len());
        for turn in places.chunks_exact(all.len()) {
            let mut turn = turn.to_vec();
            turn.sort();
            assert_eq!(turn, all);
        }
        assert!(places.windows(2).all(|two| two[0] != two[1]), "{places:?}");
        *firsts.entry(places[0].clone()).or_insert(0) += 1;
    }
    assert!(firsts.len() >= 4, "it begins on the same ones: {firsts:?}");
}

#[test]
fn two_maps_take_turns_and_one_stays() {
    let data = many_maps();
    for seed in 1..=4 {
        let places = tour(&on_maps(&["bridge", "a"], 2, seed), &data);
        assert!(places.windows(2).all(|two| two[0] != two[1]), "{places:?}");
        let places = tour(&on_maps(&["bridge"], 2, seed), &data);
        assert!(places.len() > 20 && places.iter().all(|it| it == "bridge"));
    }
}

/// Like online, where every wrong guess means to go back, also over the moment when the
/// map changes. Every snapshot goes through bytes too.
#[test]
fn going_back_over_a_change_of_maps_changes_nothing() {
    let data = real_data();
    let setup = on_maps(&["bridge", "switchback"], 3, 5);
    let mut real = Sim::new(&setup, &data).unwrap();
    let mut guess = Sim::new(&setup, &data).unwrap();
    let mut bots = bots(3, 5);
    let (mut saved, mut played, mut changes) = (real.save(), Vec::new(), 0);
    for frame in 0..60 * 100 {
        let (inputs, before) = (next_inputs(&mut bots), real.map_file().to_string());
        real.step(&inputs);
        changes += usize::from(real.map_file() != before);
        // The guess is that everybody lets go of everything.
        guess.step(&[]);
        played.push(inputs);
        if frame % 7 == 6 {
            guess.load(&Snapshot::from_bytes(&saved.to_bytes()).unwrap());
            played.drain(..).for_each(|inputs| guess.step(&inputs));
            assert_eq!((guess.hash(), guess.map_file()), (real.hash(), real.map_file()));
            saved = guess.save();
        }
    }
    assert!(changes > 2, "the map only changed {changes} times");
}

#[test]
fn maps_that_cant_be_are_refused() {
    let data = many_maps();
    for (maps, players, problem) in [
        (&[][..], 2, "at least one map"),
        (&["a", "b", "a"], 2, "\"a\" is in the match twice"),
        (&["bridge", "nowhere"], 2, "no map called \"nowhere\""),
        (&["bridge", "c"], 3, "\"c\" has 2 places to start, but there are 3"),
    ] {
        let error = Sim::new(&on_maps(maps, players, 1), &data).err().unwrap().to_string();
        assert!(error.contains(problem), "{error}");
    }
}

fn picks(often: Often, off: &[WeaponKind]) -> WeaponPicks {
    WeaponPicks { often, off: off.to_vec() }
}

/// What appears when everybody only stands there, in two minutes of fighting.
fn appears(weapons: WeaponPicks, seed: u64) -> Vec<(u32, WeaponKind)> {
    let setup = MatchConfig { weapons, ..config("bridge", 2, seed) };
    let mut sim = Sim::new(&setup, &real_data()).unwrap();
    let mut found = Vec::new();
    for _ in 0..120 * FRAMES_PER_SECOND {
        sim.step(&[]);
        for event in sim.events() {
            if let EventKind::Spawned { item, .. } = event.kind {
                let kind = match sim.view().items[item].blade.kind {
                    ItemKind::Sword => WeaponKind::Blade,
                    ItemKind::Spear => WeaponKind::Spear,
                    ItemKind::Pistol => WeaponKind::Pistol,
                    ItemKind::Shotgun => WeaponKind::Shotgun,
                    ItemKind::Grenade => WeaponKind::Grenade,
                };
                found.push((sim.frame(), kind));
            }
        }
    }
    found
}

#[test]
fn only_weapons_that_are_on_appear() {
    use WeaponKind::{Blade, Grenade, Pistol, Shotgun, Spear};
    for off in [&[Pistol][..], &[Blade, Grenade], &[Pistol, Shotgun, Spear, Grenade]] {
        let on: Vec<WeaponKind> =
            WeaponKind::ALL.into_iter().filter(|kind| !off.contains(kind)).collect();
        let mut seen = Vec::new();
        for seed in 1..=8 {
            seen.extend(appears(picks(Often::Many, off), seed).into_iter().map(|(_, kind)| kind));
        }
        assert!(seen.iter().all(|kind| on.contains(kind)), "{off:?} are off, but: {seen:?}");
        assert!(on.iter().all(|kind| seen.contains(kind)), "{off:?} are off, but only: {seen:?}");
    }
    assert!(appears(picks(Often::Many, &WeaponKind::ALL), 1).is_empty());
    assert!(appears(picks(Often::Never, &[]), 1).is_empty());
}

#[test]
fn few_and_many_change_how_many_lie_around() {
    let counts = [Often::Few, Often::Normal, Often::Many].map(|often| {
        let found = appears(picks(often, &[]), 3);
        (found.len(), found[0].0)
    });
    // Nobody picks anything up here, so it's as many as may lie around at once.
    let [few, normal, many] = counts;
    assert!(few.0 < normal.0 && normal.0 < many.0, "{counts:?}");
    assert!(few.1 > normal.1 && normal.1 > many.1, "the first comes at {counts:?}");
}

/// Otherwise somebody could end up with nothing at all in a round without new weapons.
#[test]
fn swords_dont_wear_out_when_nothing_else_appears() {
    for (weapons, stays) in [
        (WeaponPicks::default(), false),
        (picks(Often::Few, &[]), false),
        (picks(Often::Never, &[]), true),
        (picks(Often::Normal, &WeaponKind::ALL), true),
    ] {
        assert_eq!(weapons.is_swords_only(), stays);
        let setup = MatchConfig { weapons, wins_needed: Some(10), ..config("bridge", 4, 2) };
        let mut sim = Sim::new(&setup, &real_data()).unwrap();
        let (mut bots, mut least_left, mut clashes) = (bots(4, 2), 1.0, 0);
        for _ in 0..60 * 60 {
            sim.step(&next_inputs(&mut bots));
            let is_clash = |it: &&sim::Event| matches!(it.kind, EventKind::Clash { .. });
            clashes += sim.events().iter().filter(is_clash).count();
            least_left = sim.view().items.iter().map(|it| it.blade.wear).fold(least_left, f32::min);
        }
        assert!(clashes > 3, "only {clashes} clashes");
        assert_eq!(least_left == 1.0, stays, "{least_left} of a sword is left");
    }
}
