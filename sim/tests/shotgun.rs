//! The shotgun: each shot is a blast of pellets over a cone, that shoves the
//! shooter back hard and doesn't fly far.

mod common;

use common::{bots, config, files, input, next_inputs, run};
use sim::{Buttons, EventKind, GameData, ItemKind, Sim, Snapshot, Vec2};

const FLOOR: f32 = -5.25;
const REST: [f32; 2] = [0.0, 0.0];
const UP: [f32; 2] = [0.0, 1.0];

/// Spiders in a row on the floor, at these places. The one at the first place
/// starts with a shotgun, the others with swords. Says which spider has it.
fn with_a_shotgun(places: &[f32]) -> (Sim, usize) {
    let spawns: Vec<[f32; 2]> = places.iter().map(|x| [*x, FLOOR]).collect();
    let map = format!("name = \"Test\"\nroom = [50.0, 12.0]\nspawns = {spawns:?}");
    let mut files = files(&map, "");
    let basic = files.iter().find(|(name, _)| *name == "spiders/basic.toml").unwrap().1.clone();
    files.push((
        "spiders/shooter.toml",
        basic.replace("weapon = \"blade\"", "weapon = \"shotgun\""),
    ));
    let data = GameData::from_files(&files).unwrap();
    // Each player in turn, until the shotgun is at the first place.
    for player in 0..places.len() {
        let mut config = config("test", places.len(), 1);
        config.players[player] = sim::PlayerSetup::new("shooter");
        let sim = Sim::new(&config, &data).unwrap();
        let view = sim.view();
        let shooter =
            view.spiders.iter().position(|it| it.blade.kind == ItemKind::Shotgun).unwrap();
        if (view.spiders[shooter].at.x - places[0]).abs() < 0.5 {
            return (sim, shooter);
        }
    }
    panic!("the shotgun never started at the first place");
}

fn knocked_out(events: &[EventKind]) -> Vec<usize> {
    let out = |event: &EventKind| match event {
        EventKind::KnockedOut { spider, .. } => Some(*spider),
        _ => None,
    };
    events.iter().filter_map(out).collect()
}

/// Points the shotgun and fires once. Says what happened in the next second.
fn blast(sim: &mut Sim, shooter: usize, count: usize, towards: [f32; 2]) -> Vec<EventKind> {
    let mut aim = vec![input(REST, UP, 0); count];
    aim[shooter] = input(REST, towards, 0);
    run(sim, 40, &aim);
    let mut fire = aim.clone();
    fire[shooter] = input(REST, towards, Buttons::USE);
    let mut events = run(sim, 1, &fire);
    events.extend(run(sim, 60, &aim));
    events
}

#[test]
fn a_blast_is_pellets_spread_over_a_cone() {
    let (mut sim, shooter) = with_a_shotgun(&[-15.0, 15.0]);
    let mut aim = vec![input(REST, UP, 0); 2];
    aim[shooter] = input(REST, [1.0, 0.3], 0);
    run(&mut sim, 40, &aim);
    aim[shooter].buttons = Buttons::USE;
    sim.step(&aim);
    let shots = sim.view().shots;
    assert_eq!(shots.len(), 7);
    let ways: Vec<Vec2> = shots.iter().map(|shot| shot.velocity.normalize()).collect();
    // The two outermost pellets are 29 degrees apart: cos 29° is 0.875.
    let widest = ways.iter().flat_map(|a| ways.iter().map(move |b| a.dot(*b))).fold(1.0, f32::min);
    assert!((0.862..0.887).contains(&widest), "cosine {widest}");
    for shot in &shots {
        let speed = shot.velocity.length();
        assert!((25.0..=31.0).contains(&speed), "{speed}");
    }
}

#[test]
fn one_blast_takes_out_two() {
    let places = [-6.0, 0.0, 1.5];
    let (mut sim, shooter) = with_a_shotgun(&places);
    let events = blast(&mut sim, shooter, places.len(), [1.0, 0.0]);
    let mut out = knocked_out(&events);
    out.sort();
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(!out.contains(&shooter));
}

#[test]
fn pellets_fall_short_of_somebody_far_away() {
    let (mut sim, shooter) = with_a_shotgun(&[-12.0, 12.0]);
    let events = blast(&mut sim, shooter, 2, [1.0, 0.0]);
    assert_eq!(knocked_out(&events), []);
    assert!(events.iter().any(|event| matches!(event, EventKind::ShotEnded { .. })));
}

#[test]
fn a_blast_shoves_the_shooter_back_hard() {
    let (mut sim, shooter) = with_a_shotgun(&[-12.0, 12.0]);
    let mut aim = vec![input(REST, UP, 0); 2];
    aim[shooter] = input(REST, [-1.0, 0.0], 0);
    run(&mut sim, 40, &aim);
    aim[shooter].buttons = Buttons::USE;
    sim.step(&aim);
    let kicked = sim.view().spiders[shooter].velocity.x;
    assert!(kicked > 8.0, "{kicked}");
    let events: Vec<EventKind> = sim.events().iter().map(|event| event.kind).collect();
    assert!(events.iter().any(|event| matches!(event, EventKind::Shot { pellets: 7, .. })));
}

#[test]
fn an_empty_shotgun_is_gone_after_three_blasts() {
    let (mut sim, shooter) = with_a_shotgun(&[-15.0, 15.0]);
    let mut aim = vec![input(REST, UP, 0); 2];
    aim[shooter] = input(REST, UP, 0);
    let mut fire = aim.clone();
    fire[shooter] = input(REST, UP, Buttons::USE);
    let mut blasts = 0;
    for _ in 0..8 {
        run(&mut sim, 60, &aim);
        let events = run(&mut sim, 1, &fire);
        blasts += events.iter().filter(|event| matches!(event, EventKind::Shot { .. })).count();
    }
    assert_eq!(blasts, 3);
    assert!(!sim.view().spiders[shooter].blade.armed);
}

/// Many pellets at once stay part of a snapshot, also one that went through bytes.
#[test]
fn pellets_stay_in_step_through_bytes() {
    let places = [-10.0, -3.0, 4.0, 11.0];
    let (mut sim, shooter) = with_a_shotgun(&places);
    let (mut copy, _) = with_a_shotgun(&places);
    let mut bots = bots(places.len(), 5);
    for frame in 0..600 {
        copy.load(&Snapshot::from_bytes(&sim.save().to_bytes()).unwrap());
        let mut inputs = next_inputs(&mut bots);
        inputs[shooter].buttons = if frame % 50 == 0 { Buttons::USE } else { 0 };
        sim.step(&inputs);
        copy.step(&inputs);
        assert_eq!(sim.hash(), copy.hash(), "frame {frame}");
    }
}
