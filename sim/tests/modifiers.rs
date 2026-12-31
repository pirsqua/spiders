//! Match modifiers: files that change feel values for everybody in a match.

mod common;

use common::{config, data, input, run, spider};
use sim::{GameData, Level, MatchConfig, ModifierPick, Sim};
use std::path::Path;

const FALL: &str = "name = \"T\"\nroom = [40.0, 60.0]\nspawns = [[0.0, 20.0]]";

fn pick(modifier: &str, level: Level) -> ModifierPick {
    ModifierPick { modifier: modifier.into(), level }
}

/// The frozen data with these modifiers.
fn with(modifiers: &[(&str, &str)]) -> Result<GameData, String> {
    let mut files = data(FALL, "").files;
    let file = |(name, text): &(&str, &str)| (format!("modifiers/{name}.toml"), text.to_string());
    files.extend(modifiers.iter().map(file));
    GameData::from_files(&files).map_err(|error| error.to_string())
}

fn setup(picks: &[ModifierPick]) -> MatchConfig {
    MatchConfig { modifiers: picks.to_vec(), ..config("test", 1, 1) }
}

const LIGHT: (&str, &str) =
    ("light", "name = \"L\"\ndoes = \"l\"\n[times]\nbody.gravity = [0.5, 0.25]");
const LONG: (&str, &str) =
    ("long", "name = \"B\"\ndoes = \"b\"\n[times]\nblade.length = [2.0, 3.0]");
const STUBBY: (&str, &str) =
    ("stubby", "name = \"S\"\ndoes = \"s\"\n[set]\nblade.length = [1.0, 0.5]");

#[test]
fn a_modifier_changes_the_match_and_a_strong_one_changes_it_more() {
    let data = with(&[LIGHT, LONG]).unwrap();
    let fallen = |picks: &[ModifierPick]| {
        let mut sim = Sim::new(&setup(picks), &data).unwrap();
        run(&mut sim, 60, &[]);
        20.0 - spider(&sim, 0).at.y
    };
    let [plain, normal, strong] =
        [&[][..], &[pick("light", Level::Normal)], &[pick("light", Level::Strong)]].map(fallen);
    assert!((normal / plain - 0.5).abs() < 0.05, "{plain} {normal}");
    assert!((strong / plain - 0.25).abs() < 0.05, "{plain} {strong}");
}

/// How long the blade is that somebody starts with.
fn blade(data: &GameData, picks: &[ModifierPick]) -> f32 {
    let blade = spider(&Sim::new(&setup(picks), data).unwrap(), 0).blade;
    blade.handle.distance(blade.tip)
}

#[test]
fn several_count_one_after_the_other() {
    let data = with(&[LIGHT, LONG, STUBBY]).unwrap();
    let plain = blade(&data, &[]);
    let (long, stubby) = (pick("long", Level::Normal), pick("stubby", Level::Normal));
    let is = |picks: &[ModifierPick], wanted: f32| {
        let length = blade(&data, picks);
        assert!((length - wanted).abs() < 0.001, "{picks:?}: {length}, not {wanted}");
    };
    is(&[pick("light", Level::Strong), long.clone()], plain * 2.0);
    is(&[stubby.clone(), long.clone()], 2.0);
    is(&[long, stubby], 1.0);
}

#[test]
fn a_new_round_and_new_feel_values_keep_them() {
    let data = with(&[LONG]).unwrap();
    let mut sim = Sim::new(&setup(&[pick("long", Level::Strong)]), &data).unwrap();
    let length = |sim: &Sim| {
        let blade = spider(sim, 0).blade;
        blade.handle.distance(blade.tip)
    };
    let before = length(&sim);
    sim.reload(&data).unwrap();
    run(&mut sim, 5, &[]);
    assert!((length(&sim) - before).abs() < 0.001);
}

/// Matches without modifiers have to stay what they were before there were any.
#[test]
fn files_that_nobody_picked_change_nothing() {
    let (plain, more) = (data(FALL, ""), with(&[LIGHT, LONG]).unwrap());
    let end = |data: &GameData, picks: &[ModifierPick]| {
        let mut sim = Sim::new(&setup(picks), data).unwrap();
        run(&mut sim, 90, &[input([1.0, 0.0], [0.0, 1.0], 0)]);
        sim.hash()
    };
    assert_eq!(end(&plain, &[]), end(&more, &[]));
    assert_ne!(end(&more, &[]), end(&more, &[pick("light", Level::Normal)]));
    // But two computers with different files don't start a match together.
    assert_ne!(plain.hash(), more.hash());
    assert_eq!(plain.hash(), with(&[]).unwrap().hash());
    let renamed = (LIGHT.0, "name = \"M\"\ndoes = \"m\"\n[times]\nbody.gravity = [0.5, 0.25]");
    assert_eq!(with(&[LIGHT]).unwrap().hash(), with(&[renamed]).unwrap().hash());
}

#[test]
fn mistakes_are_a_sentence() {
    let wrong = |change: &str, says: &str| {
        let text = format!("name = \"X\"\ndoes = \"x\"\n{change}");
        let error = with(&[("odd", &text)]).unwrap_err();
        assert!(error.starts_with("modifiers/odd.toml"), "{error}");
        assert!(error.contains(says), "{error}");
    };
    wrong("[times]\nbody.gravty = [0.5, 0.2]", "\"gravty\" in [body]");
    wrong("[times]\nbod.gravity = [0.5, 0.2]", "[bod]");
    wrong("[times]\nbody.gravity = 0.5", "line 4");
    wrong("[times]\nblade.hits_walls = [2.0, 2.0]", "isn't a number");
    wrong("[set]\nblade.hits_walls = [true, 7]", "boolean");
    wrong("[times]\nblade.length = [1.0, 100.0]", "length is");
    wrong("[times]\nweb.pull = [nan, 1.0]", "pull is");
    wrong("", "changes nothing");

    let data = with(&[LONG, STUBBY]).unwrap();
    let refused = |picks: &[ModifierPick]| match Sim::new(&setup(picks), &data) {
        Err(error) => error.to_string(),
        Ok(_) => panic!("{picks:?} works"),
    };
    assert!(refused(&[pick("spoon", Level::Normal)]).contains("spoon"));
    let long = pick("long", Level::Normal);
    assert!(refused(&[long.clone(), long]).contains("twice"));
}

fn real_data() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let mut files = Vec::new();
    for folder in ["", "maps/", "modifiers/", "spiders/", "weapons/"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let name = path.file_name().unwrap().to_str().unwrap();
                files.push((format!("{folder}{name}"), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    GameData::from_files(&files).unwrap()
}

/// Two that work alone could be too much together. That would only show up once
/// somebody picks both, so every mix of the real ones is tried here.
#[test]
fn every_mix_of_the_real_ones_can_be_played() {
    let data = real_data();
    let all: Vec<&String> = data.modifiers.keys().collect();
    assert!(all.len() >= 5);
    for mix in 0..3u32.pow(all.len() as u32) {
        let level = |i: usize| match mix / 3u32.pow(i as u32) % 3 {
            0 => None,
            1 => Some(Level::Normal),
            _ => Some(Level::Strong),
        };
        let picks = all.iter().enumerate().filter_map(|(i, id)| Some(pick(id, level(i)?)));
        let mut setup = MatchConfig { modifiers: picks.collect(), ..config("bridge", 3, 2) };
        for (player, spider) in setup.players.iter_mut().zip(["short", "basic", "long"]) {
            player.spider = spider.into();
        }
        if let Err(error) = Sim::new(&setup, &data) {
            panic!("{:?}: {error}", setup.modifiers);
        }
    }
}
