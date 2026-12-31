//! The spear: a long shaft with a short, wide blade at its end. It cuts and
//! clashes like a sword, and flies straight when it's thrown.

mod common;

use common::{config, files, input, left_to_right, run};
use sim::{Buttons, EventKind, GameData, Input, ItemKind, Sim, View};

const FLOOR: f32 = -5.25;
const REST: [f32; 2] = [0.0, 0.0];
const UP: [f32; 2] = [0.0, 1.0];
const RIGHT: [f32; 2] = [1.0, 0.0];

/// Two spiders on a floor. The left one starts with a spear, the right one with a
/// regular sword.
fn duel(gap: f32) -> (Sim, usize, usize) {
    let map = format!(
        "name = \"Test\"\nroom = [40.0, 12.0]\nspawns = [[{}, {FLOOR}], [{}, {FLOOR}]]",
        -gap / 2.0,
        gap / 2.0
    );
    let mut files = files(&map, "");
    let basic = files.iter().find(|(name, _)| *name == "spiders/basic.toml").unwrap().1.clone();
    let lancer = basic.replace("weapon = \"blade\"", "weapon = \"spear\"");
    files.push(("spiders/lancer.toml", lancer));
    let data = GameData::from_files(&files).unwrap();
    let mut config = config("test", 2, 1);
    let sim = Sim::new(&config, &data).unwrap();
    // Whoever stands on the left gets the spear.
    let left = left_to_right(&sim)[0];
    config.players[left] = sim::PlayerSetup::new("lancer");
    let sim = Sim::new(&config, &data).unwrap();
    let order = left_to_right(&sim);
    assert_eq!(sim.view().spiders[order[0]].blade.kind, ItemKind::Spear);
    (sim, order[0], order[1])
}

fn both(left: (usize, Input), right: (usize, Input)) -> [Input; 2] {
    let mut inputs = [Input::default(); 2];
    inputs[left.0] = left.1;
    inputs[right.0] = right.1;
    inputs
}

fn knocked_out(events: &[EventKind]) -> Vec<usize> {
    let out = |event: &EventKind| match event {
        EventKind::KnockedOut { spider, .. } => Some(*spider),
        _ => None,
    };
    events.iter().filter_map(out).collect()
}

fn reach(view: &View, spider: usize) -> f32 {
    let blade = view.spiders[spider].blade;
    blade.tip.distance(view.spiders[spider].at)
}

#[test]
fn a_spear_reaches_about_as_far_as_a_sword_with_most_of_it_shaft() {
    let (mut sim, left, right) = duel(16.0);
    run(&mut sim, 30, &both((left, input(REST, UP, 0)), (right, input(REST, UP, 0))));
    let view = sim.view();
    let (spear, sword) = (reach(&view, left), reach(&view, right));
    assert!((spear - sword).abs() < 1.2, "spear {spear}, sword {sword}");
    let blade = view.spiders[left].blade;
    let shaft = blade.butt.distance(blade.handle);
    assert!(shaft > blade.handle.distance(blade.tip), "shaft {shaft}");
}

#[test]
fn a_thrown_spear_flies_straight_and_knocks_out() {
    let (mut sim, left, right) = duel(16.0);
    // The other one holds its sword away, or it would bat the spear aside.
    // A little up, since it falls on the way.
    let aim = [1.0, 0.12];
    let ready = both((left, input(REST, aim, 0)), (right, input(REST, RIGHT, 0)));
    run(&mut sim, 40, &ready);
    let throw = both((left, input(REST, aim, Buttons::THROW)), (right, input(REST, RIGHT, 0)));
    sim.step(&throw);
    let item = sim.view().items.iter().position(|item| item.thrown_by == Some(left)).unwrap();
    let way = |view: &View| {
        let blade = view.items[item].blade;
        (blade.tip - blade.handle).normalize()
    };
    let first = way(&sim.view());
    let mut out = Vec::new();
    for _ in 0..60 {
        sim.step(&ready);
        let view = sim.view();
        if view.items[item].thrown_by.is_none() || !out.is_empty() {
            break;
        }
        // It turns a little at most, where a sword would spin around.
        assert!(way(&view).dot(first) > 0.9, "it turned to {:?}", way(&view));
        out.extend(knocked_out(&sim.events().iter().map(|event| event.kind).collect::<Vec<_>>()));
    }
    assert_eq!(out, [right]);
}

#[test]
fn a_spear_cuts_like_a_sword() {
    let (mut sim, left, right) = duel(9.0);
    let inputs = both((left, input([1.0, 0.0], RIGHT, 0)), (right, input(REST, UP, 0)));
    let events = run(&mut sim, 240, &inputs);
    assert!(knocked_out(&events).contains(&right), "{events:?}");
}

#[test]
fn spears_appear_around_the_map_when_asked_for() {
    let map = "name = \"Test\"\nroom = [40.0, 12.0]\nspawns = [[-8.0, -5.25], [8.0, -5.25]]";
    let mut files = files(map, "");
    let feel = &mut files.iter_mut().find(|(name, _)| *name == "feel.toml").unwrap().1;
    *feel = feel
        .replace("pistols    = 2", "pistols    = 0")
        .replace("spears     = 0", "spears     = 1");
    let data = GameData::from_files(&files).unwrap();
    let mut sim = Sim::new(&config("test", 2, 1), &data).unwrap();
    let events = run(&mut sim, 600, &[input(REST, UP, 0); 2]);
    let spawned = events.iter().find_map(|event| match event {
        EventKind::Spawned { item, .. } => Some(*item),
        _ => None,
    });
    let item = spawned.expect("no weapon appeared");
    assert_eq!(sim.view().items[item].blade.kind, ItemKind::Spear);
}
