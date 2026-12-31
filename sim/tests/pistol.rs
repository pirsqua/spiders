//! The pistol: it appears around the map, shoots through everybody in its way,
//! bounces off walls and swords, and kicks whoever shoots it.

mod common;

use common::{bots, input, next_inputs, run, scene};
use sim::Snapshot;
use sim::{Buttons, EventKind, Input, ItemKind, Sim, View};

const FLOOR: f32 = -5.25;
const REST: [f32; 2] = [0.0, 0.0];
const UP: [f32; 2] = [0.0, 1.0];

fn knocked_out(events: &[EventKind]) -> Vec<(usize, Option<usize>)> {
    let out = |event: &EventKind| match event {
        EventKind::KnockedOut { spider, by, .. } => Some((*spider, *by)),
        _ => None,
    };
    events.iter().filter_map(out).collect()
}

fn holds(view: &View, spider: usize) -> Option<ItemKind> {
    let blade = view.spiders[spider].blade;
    blade.armed.then_some(blade.kind)
}

/// Spiders in a row on the floor, from left to right. Waits until the first pistol
/// has fallen down near one of them, and lets that one pick it up. Says which one.
fn with_a_pistol(places: &[f32]) -> (Sim, usize) {
    let spawns: Vec<[f32; 2]> = places.iter().map(|x| [*x, FLOOR]).collect();
    let mut sim = scene([40.0, 12.0], &spawns, "", "");
    let rest = vec![input(REST, UP, 0); places.len()];
    let mut spawned = None;
    for _ in 0..600 {
        sim.step(&rest);
        if spawned.is_none() {
            spawned = sim.events().iter().find_map(|event| match event.kind {
                EventKind::Spawned { item, .. } => Some(item),
                _ => None,
            });
        }
        if spawned.is_some_and(|item| sim.view().items[item].velocity.length() < 0.1) {
            break;
        }
    }
    let item = spawned.expect("no weapon appeared");
    let view = sim.view();
    assert_eq!(view.items[item].blade.kind, ItemKind::Pistol);
    let at = view.items[item].blade.handle;
    let nearest = (0..places.len())
        .min_by(|&a, &b| {
            let far = |i: usize| view.spiders[i].at.distance(at);
            far(a).total_cmp(&far(b))
        })
        .unwrap();
    let mut grab = rest.clone();
    grab[nearest] = input(REST, UP, Buttons::GRAB);
    sim.step(&grab);
    assert_eq!(holds(&sim.view(), nearest), Some(ItemKind::Pistol), "{:?}", sim.view().items);
    (sim, nearest)
}

/// Aims everybody's weapon along the floor towards `towards`, and the shooter fires.
fn shoot(sim: &mut Sim, shooter: usize, count: usize, towards: [f32; 2]) -> Vec<EventKind> {
    let mut aim = vec![input(REST, UP, 0); count];
    aim[shooter] = input(REST, towards, 0);
    run(sim, 30, &aim);
    let mut fire = aim.clone();
    fire[shooter] = input(REST, towards, Buttons::USE);
    let mut events = run(sim, 1, &fire);
    events.extend(run(sim, 90, &aim));
    events
}

#[test]
fn weapons_appear_around_the_map() {
    let (sim, _) = with_a_pistol(&[-8.0, 8.0]);
    assert!(sim.view().items.len() >= 3);
}

#[test]
fn a_shot_goes_through_everybody_in_its_way() {
    let places = [-12.0, -4.0, 4.0, 12.0];
    let (mut sim, shooter) = with_a_pistol(&places);
    let x = sim.view().spiders[shooter].at.x;
    let towards = if x < 0.0 { [1.0, 0.0] } else { [-1.0, 0.0] };
    let speed_before = sim.view().spiders[shooter].velocity.x;
    let events = shoot(&mut sim, shooter, places.len(), towards);
    assert!(events.iter().any(|event| matches!(event, EventKind::Shot { .. })));
    let out = knocked_out(&events);
    // Everybody on the other side of the shooter, and nobody behind.
    let ahead = (0..places.len()).filter(|&i| {
        let other = sim.view().spiders[i].at.x;
        i != shooter && (other - x).signum() == towards[0].signum()
    });
    let ahead: Vec<usize> = ahead.collect();
    assert!(ahead.len() >= 2, "{ahead:?}");
    for spider in ahead {
        assert!(out.contains(&(spider, Some(shooter))), "{spider} wasn't hit: {out:?}");
    }
    let _ = speed_before;
}

#[test]
fn a_shot_kicks_the_shooter_back() {
    let (mut sim, shooter) = with_a_pistol(&[-12.0, 12.0]);
    // Away from the middle, so the kick goes towards it.
    let x = sim.view().spiders[shooter].at.x;
    let towards = [x.signum(), 0.0];
    let mut aim = vec![input(REST, UP, 0); 2];
    aim[shooter] = input(REST, towards, 0);
    run(&mut sim, 30, &aim);
    let mut fire = aim.clone();
    fire[shooter] = input(REST, towards, Buttons::USE);
    sim.step(&fire);
    let kicked = sim.view().spiders[shooter].velocity.x * -x.signum();
    assert!(kicked > 5.0, "{:?}", sim.view().spiders[shooter]);
}

#[test]
fn a_held_sword_sends_a_shot_back() {
    let (mut sim, shooter) = with_a_pistol(&[-8.0, 8.0]);
    let other = 1 - shooter;
    let x = sim.view().spiders[shooter].at.x;
    // A little upwards, so that the shot goes over the other one's head and meets
    // its sword, which it holds straight up.
    let towards = if x < sim.view().spiders[other].at.x { [1.0, 0.1] } else { [-1.0, 0.1] };
    let mut aim = vec![input(REST, UP, 0); 2];
    aim[shooter] = input(REST, towards, 0);
    run(&mut sim, 30, &aim);
    let mut fire = aim.clone();
    fire[shooter] = input(REST, towards, Buttons::USE);
    let mut events = run(&mut sim, 1, &fire);
    let bounced =
        |event: &EventKind| matches!(event, EventKind::ShotBounced { off_sword: true, .. });
    for _ in 0..60 {
        events.extend(run(&mut sim, 1, &aim));
        if events.iter().any(bounced) {
            break;
        }
    }
    assert!(events.iter().any(bounced), "{events:?}");
    // From now on the shot is the other one's, and could hit the shooter.
    let shot = sim.view().shots[0];
    assert_eq!(shot.by, other);
    assert!(shot.velocity.x * towards[0] < 0.0, "it didn't turn around: {shot:?}");
    assert_eq!(knocked_out(&events), []);
}

#[test]
fn an_empty_pistol_is_gone() {
    let (mut sim, shooter) = with_a_pistol(&[-12.0, 12.0]);
    let mut aim = vec![input(REST, UP, 0); 2];
    aim[shooter] = input(REST, UP, 0);
    let mut fire = aim.clone();
    fire[shooter] = input(REST, UP, Buttons::USE);
    let mut shots = 0;
    for _ in 0..12 {
        run(&mut sim, 40, &aim);
        let events = run(&mut sim, 1, &fire);
        shots += events.iter().filter(|event| matches!(event, EventKind::Shot { .. })).count();
    }
    assert_eq!(shots, 5);
    assert_eq!(holds(&sim.view(), shooter), None);
}

#[test]
fn a_pistol_never_cuts() {
    let (mut sim, shooter) = with_a_pistol(&[-1.5, 1.5]);
    let mut swing = vec![input(REST, UP, 0); 2];
    let events: Vec<EventKind> = (0..20)
        .flat_map(|turn| {
            let way = if turn % 2 == 0 { [1.0, 0.0] } else { [-1.0, 0.0] };
            swing[shooter] = input(REST, way, 0);
            run(&mut sim, 10, &swing.clone())
        })
        .collect();
    let by_shooter = knocked_out(&events).into_iter().filter(|(_, by)| *by == Some(shooter));
    assert_eq!(by_shooter.count(), 0);
    let _ = Input::default();
}

/// Shots and their bounces are part of a snapshot, also one that went through bytes.
#[test]
fn shots_stay_in_step_through_bytes() {
    let places = [-12.0, -4.0, 4.0, 12.0];
    let (mut sim, shooter) = with_a_pistol(&places);
    let spawns: Vec<[f32; 2]> = places.iter().map(|x| [*x, FLOOR]).collect();
    let mut copy = scene([40.0, 12.0], &spawns, "", "");
    let mut bots = bots(places.len(), 3);
    for frame in 0..900 {
        copy.load(&Snapshot::from_bytes(&sim.save().to_bytes()).unwrap());
        let mut inputs = next_inputs(&mut bots);
        inputs[shooter].buttons = if frame % 25 == 0 { Buttons::USE } else { 0 };
        sim.step(&inputs);
        copy.step(&inputs);
        assert_eq!(sim.hash(), copy.hash(), "frame {frame}");
    }
}
