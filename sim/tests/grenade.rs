//! The grenade: armed by the attack button or by throwing it, it blows up after
//! its fuse wherever it is, sticks to blades it touches, and sets off other
//! grenades near it. Until then it's a weapon that lies around.

mod common;

use common::{bots, config, files, input, next_inputs, run};
use sim::{Buttons, EventKind, GameData, Input, ItemKind, Sim, Snapshot, Vec2};

const FLOOR: f32 = -5.25;
const REST: [f32; 2] = [0.0, 0.0];
const UP: [f32; 2] = [0.0, 1.0];
const REACH: f32 = 4.5;

/// Spiders in a row on the floor. Those in `grenades` start with a grenade, the
/// others with a sword. Says which spider stands at each place.
fn scene(places: &[f32], grenades: &[usize]) -> (Sim, Vec<usize>) {
    let spawns: Vec<[f32; 2]> = places.iter().map(|x| [*x, FLOOR]).collect();
    let map = format!("name = \"Test\"\nroom = [50.0, 12.0]\nspawns = {spawns:?}");
    let mut files = files(&map, "");
    let basic = files.iter().find(|(name, _)| *name == "spiders/basic.toml").unwrap().1.clone();
    let grenadier = basic.replace("weapon = \"blade\"", "weapon = \"grenade\"");
    files.push(("spiders/grenadier.toml", grenadier));
    let data = GameData::from_files(&files).unwrap();
    // Spiders start at the places in some order. Find it with swords first, then
    // give the grenades to the players who stand at the places asked for.
    let plain = Sim::new(&config("test", places.len(), 1), &data).unwrap();
    let at = |sim: &Sim, place: f32| {
        let view = sim.view();
        (0..places.len()).find(|&i| (view.spiders[i].at.x - place).abs() < 0.5).unwrap()
    };
    let order: Vec<usize> = places.iter().map(|&place| at(&plain, place)).collect();
    let mut config = config("test", places.len(), 1);
    for &place in grenades {
        config.players[order[place]] = sim::PlayerSetup::new("grenadier");
    }
    let sim = Sim::new(&config, &data).unwrap();
    let order: Vec<usize> = places.iter().map(|&place| at(&sim, place)).collect();
    for &place in grenades {
        assert_eq!(sim.view().spiders[order[place]].blade.kind, ItemKind::Grenade);
    }
    (sim, order)
}

fn knocked_out(events: &[EventKind]) -> Vec<usize> {
    let out = |event: &EventKind| match event {
        EventKind::KnockedOut { spider, .. } => Some(*spider),
        _ => None,
    };
    events.iter().filter_map(out).collect()
}

fn blasts(events: &[EventKind]) -> Vec<Vec2> {
    let at = |event: &EventKind| match event {
        EventKind::Blast { at, .. } => Some(*at),
        _ => None,
    };
    events.iter().filter_map(at).collect()
}

fn with(count: usize, spider: usize, input: Input) -> Vec<Input> {
    let mut inputs = vec![common::input(REST, UP, 0); count];
    inputs[spider] = input;
    inputs
}

#[test]
fn an_armed_grenade_blows_up_in_the_hand_after_its_fuse() {
    let (mut sim, order) = scene(&[-6.0, 12.0], &[0]);
    let me = order[0];
    run(&mut sim, 20, &with(2, me, input(REST, [1.0, 0.0], 0)));
    sim.step(&with(2, me, input(REST, [1.0, 0.0], Buttons::USE)));
    let armed: Vec<EventKind> = sim.events().iter().map(|event| event.kind).collect();
    assert!(armed.iter().any(|event| matches!(event, EventKind::Armed { .. })), "{armed:?}");
    let fuse = sim.view().spiders[me].blade.fuse.unwrap();
    assert!((fuse - 3.0).abs() < 0.05, "{fuse}");
    let quiet = run(&mut sim, 170, &with(2, me, input(REST, [1.0, 0.0], 0)));
    assert!(blasts(&quiet).is_empty(), "too early");
    let events = run(&mut sim, 20, &with(2, me, input(REST, [1.0, 0.0], 0)));
    assert_eq!(blasts(&events).len(), 1);
    // Whoever held it is out, and nobody gets the credit. The other one is too far.
    assert_eq!(knocked_out(&events), [me]);
    let by_nobody = events.iter().any(
        |event| matches!(event, EventKind::KnockedOut { spider, by: None, .. } if *spider == me),
    );
    assert!(by_nobody, "{events:?}");
}

#[test]
fn a_blast_knocks_out_everybody_in_reach_and_pushes_the_rest() {
    let (mut sim, order) = scene(&[-10.0, -3.0, 4.0, 14.0], &[0]);
    let me = order[0];
    let aim = [1.0, 0.45];
    run(&mut sim, 20, &with(4, me, input(REST, aim, 0)));
    sim.step(&with(4, me, input(REST, aim, Buttons::THROW)));
    let mut before = sim.view();
    let mut events = Vec::new();
    for _ in 0..240 {
        before = sim.view();
        sim.step(&with(4, me, input(REST, aim, 0)));
        events = sim.events().iter().map(|event| event.kind).collect();
        if !blasts(&events).is_empty() {
            break;
        }
    }
    let at = *blasts(&events).first().expect("it never blew up");
    let out = knocked_out(&events);
    for (spider, view) in before.spiders.iter().enumerate() {
        let near = view.at.distance(at) <= REACH;
        assert_eq!(out.contains(&spider), near, "spider {spider} at {:?}, blast {at:?}", view.at);
        if !near && view.at.distance(at) < 10.0 {
            let after = sim.view().spiders[spider].velocity;
            let away = (view.at - at).normalize();
            assert!((after - view.velocity).dot(away) > 0.5, "spider {spider} wasn't pushed");
        }
    }
    assert!(!out.is_empty(), "nobody was close enough, blast at {at:?}");
}

#[test]
fn a_thrown_grenade_sticks_to_a_blade_and_rides_along() {
    let (mut sim, order) = scene(&[-6.0, 2.0], &[0]);
    let (me, other) = (order[0], order[1]);
    // The other one points its sword back along the throw.
    let ready = |buttons| {
        let mut inputs = vec![input(REST, [-1.0, 0.25], 0); 2];
        inputs[me] = input(REST, [1.0, 0.25], buttons);
        inputs
    };
    run(&mut sim, 30, &ready(0));
    sim.step(&ready(Buttons::THROW));
    let item = sim.view().spiders[other].blade.item;
    let mut stuck = None;
    for _ in 0..60 {
        sim.step(&ready(0));
        stuck = sim.events().iter().find_map(|event| match event.kind {
            EventKind::Stuck { item, on } => Some((item, on)),
            _ => None,
        });
        if stuck.is_some() {
            break;
        }
    }
    let (grenade, on) = stuck.expect("it never stuck");
    assert_eq!(on, item);
    // Now it goes where the sword goes.
    let swing = |way: [f32; 2]| {
        let mut inputs = vec![input(REST, way, 0); 2];
        inputs[me] = input(REST, UP, 0);
        inputs
    };
    run(&mut sim, 20, &swing(UP));
    let view = sim.view();
    let (ball, sword) = (view.items[grenade].blade, view.items[item].blade);
    let middle = (ball.handle + ball.tip) * 0.5;
    assert!(middle.y > view.spiders[other].at.y + 1.0, "it stayed behind: {middle:?}");
    let to_sword = middle.distance(sword.handle.lerp(sword.tip, 0.5));
    assert!(to_sword < sword.handle.distance(sword.tip), "{to_sword}");
    let events = run(&mut sim, 200, &swing(UP));
    assert!(knocked_out(&events).contains(&other), "{events:?}");
}

/// Somebody with a grenade that isn't armed gets knocked out, right where the sword is. Then
/// the one with the sword goes on through it, and takes it.
#[test]
fn a_grenade_that_isnt_armed_sticks_to_no_blade_and_can_be_grabbed() {
    let (mut sim, order) = scene(&[-6.0, 2.0, 20.0], &[1]);
    let (me, other) = (order[0], order[1]);
    let go = |buttons| with(3, me, input([1.0, 0.0], [1.0, 0.0], buttons));
    let bomb = sim.view().spiders[other].blade.item;
    let sword = sim.view().spiders[me].blade.item;
    let middle = |blade: &sim::BladeView| (blade.handle + blade.tip) * 0.5;
    let (mut dropped, mut touched) = (false, false);
    for _ in 0..240 {
        sim.step(&go(0));
        let events: Vec<EventKind> = sim.events().iter().map(|event| event.kind).collect();
        assert!(!events.iter().any(|it| matches!(it, EventKind::Stuck { .. })), "{events:?}");
        dropped |= knocked_out(&events).contains(&other);
        let view = sim.view();
        let (ball, blade) = (view.items[bomb].blade, view.items[sword].blade);
        assert_eq!((ball.kind, ball.fuse), (ItemKind::Grenade, None));
        let along = blade.tip - blade.handle;
        let share = (middle(&ball) - blade.handle).dot(along) / along.length_squared();
        let nearest = blade.handle + along * share.clamp(0.0, 1.0);
        touched |= dropped && middle(&ball).distance(nearest) < ball.width / 2.0;
        if dropped && middle(&ball).distance(view.spiders[me].at) < 1.0 {
            break;
        }
    }
    assert!(dropped && touched, "dropped: {dropped}, touched by the sword: {touched}");
    sim.step(&go(Buttons::GRAB));
    let held = sim.view().spiders[me].blade;
    assert_eq!((held.item, held.armed, held.fuse), (bomb, true, None));
}

#[test]
fn a_blast_sets_off_another_grenade_near_it() {
    let (mut sim, order) = scene(&[-1.5, 1.5, 14.0], &[0, 1]);
    let first = order[0];
    run(&mut sim, 20, &with(3, first, input(REST, UP, 0)));
    let mut events = run(&mut sim, 1, &with(3, first, input(REST, UP, Buttons::USE)));
    events.extend(run(&mut sim, 240, &with(3, first, input(REST, UP, 0))));
    assert_eq!(blasts(&events).len(), 2, "{events:?}");
    let mut out = knocked_out(&events);
    out.sort();
    let mut both = vec![order[0], order[1]];
    both.sort();
    assert_eq!(out, both);
}

#[test]
fn grenades_stay_in_step_through_bytes() {
    let places = [-10.0, -3.0, 4.0, 11.0];
    let (mut sim, _) = scene(&places, &[0, 1, 2, 3]);
    let (mut copy, _) = scene(&places, &[0, 1, 2, 3]);
    let mut bots = bots(places.len(), 9);
    for frame in 0..600 {
        copy.load(&Snapshot::from_bytes(&sim.save().to_bytes()).unwrap());
        let mut inputs = next_inputs(&mut bots);
        for input in &mut inputs {
            input.buttons |= match frame % 90 {
                0 => Buttons::USE,
                30 => Buttons::THROW,
                60 => Buttons::GRAB,
                _ => 0,
            };
        }
        sim.step(&inputs);
        copy.step(&inputs);
        assert_eq!(sim.hash(), copy.hash(), "frame {frame}");
    }
}

#[test]
fn a_shot_sets_off_a_grenade_at_once() {
    // One spider with a shotgun, one with a grenade it hasn't armed, 12 m apart.
    let places = [-6.0, 6.0];
    let spawns: Vec<[f32; 2]> = places.iter().map(|x| [*x, FLOOR]).collect();
    let map = format!("name = \"Test\"\nroom = [50.0, 12.0]\nspawns = {spawns:?}");
    let mut files = files(&map, "");
    let basic = files.iter().find(|(name, _)| *name == "spiders/basic.toml").unwrap().1.clone();
    files.push((
        "spiders/grenadier.toml",
        basic.replace("weapon = \"blade\"", "weapon = \"grenade\""),
    ));
    files
        .push(("spiders/gunner.toml", basic.replace("weapon = \"blade\"", "weapon = \"shotgun\"")));
    let data = GameData::from_files(&files).unwrap();
    let mut config = config("test", 2, 1);
    config.players[0] = sim::PlayerSetup::new("gunner");
    config.players[1] = sim::PlayerSetup::new("grenadier");
    let mut sim = Sim::new(&config, &data).unwrap();
    let view = sim.view();
    let (gun, bomb) = (view.spiders[0].at, view.spiders[1].at);
    let towards = (bomb - gun).normalize();
    let aim = [towards.x, towards.y];
    let wait = [input(REST, aim, 0), common::input(REST, UP, 0)];
    run(&mut sim, 60, &wait);
    let grenade = sim.view().spiders[1].blade;
    assert_eq!(grenade.kind, ItemKind::Grenade);
    assert!(grenade.fuse.is_none(), "not armed yet");
    let mut events = Vec::new();
    let fire = [input(REST, aim, Buttons::USE), common::input(REST, UP, 0)];
    for _ in 0..40 {
        sim.step(&fire);
        events.extend(sim.events().iter().map(|event| event.kind));
    }
    let shot = events.iter().any(|event| matches!(event, EventKind::Shot { .. }));
    assert!(shot, "{events:?}");
    assert_eq!(blasts(&events).len(), 1, "{events:?}");
}
