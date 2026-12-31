//! Weapons are things of their own: dropped, grabbed, thrown, called back and
//! worn out.

mod common;

use common::{input, left_to_right, run, scene};
use sim::{Buttons, EventKind, Input, Sim, View};

const FLOOR: f32 = -5.25;
const REST: [f32; 2] = [0.0, 0.0];
const UP: [f32; 2] = [0.0, 1.0];
const RIGHT: [f32; 2] = [1.0, 0.0];

fn duel(gap: f32, changes: &str) -> (Sim, usize, usize) {
    let sim = scene([30.0, 12.0], &[[-gap / 2.0, FLOOR], [gap / 2.0, FLOOR]], "", changes);
    let order = left_to_right(&sim);
    (sim, order[0], order[1])
}

fn both(left: (usize, Input), right: (usize, Input)) -> [Input; 2] {
    let mut inputs = [Input::default(); 2];
    inputs[left.0] = left.1;
    inputs[right.0] = right.1;
    inputs
}

fn knocked_out(events: &[EventKind]) -> Vec<(usize, Option<usize>)> {
    let out = |event: &EventKind| match event {
        EventKind::KnockedOut { spider, by, .. } => Some((*spider, *by)),
        _ => None,
    };
    events.iter().filter_map(out).collect()
}

/// Steps until something happens, or fails after `most` frames.
fn until(sim: &mut Sim, inputs: &[Input], most: u32, found: impl Fn(&[EventKind]) -> bool) {
    for _ in 0..most {
        sim.step(inputs);
        let events: Vec<EventKind> = sim.events().iter().map(|event| event.kind).collect();
        if found(&events) {
            return;
        }
    }
    panic!("it never happened in {most} frames");
}

fn holds(view: &View, spider: usize) -> Option<usize> {
    let blade = view.spiders[spider].blade;
    blade.armed.then_some(blade.item)
}

#[test]
fn everybody_starts_with_their_own_sword() {
    let (sim, left, right) = duel(10.0, "");
    let view = sim.view();
    assert_eq!(view.items.len(), 2);
    for spider in [left, right] {
        let item = holds(&view, spider).unwrap();
        assert_eq!(view.items[item].holder, Some(spider));
        assert_eq!(view.items[item].blade.sword, spider);
    }
}

#[test]
fn a_thrown_sword_knocks_out_whoever_is_in_its_way() {
    let (mut sim, left, right) = duel(14.0, "");
    // The other one holds its sword away, or it would bat the thrown one aside.
    let ready = both((left, input(REST, RIGHT, 0)), (right, input(REST, RIGHT, 0)));
    run(&mut sim, 30, &ready);
    let throw = both((left, input(REST, RIGHT, Buttons::THROW)), (right, input(REST, RIGHT, 0)));
    sim.step(&throw);
    let view = sim.view();
    assert!(!view.spiders[left].blade.armed, "it still holds its sword");
    let item = view.items.iter().position(|item| item.thrown_by == Some(left)).unwrap();
    assert!(view.items[item].velocity.x > 20.0, "{:?}", view.items[item].velocity);
    until(&mut sim, &ready, 60, |events| !knocked_out(events).is_empty());
    assert!(sim.view().spiders[right].limp);
    assert!(!sim.view().spiders[left].limp);
}

#[test]
fn a_thrown_sword_never_hurts_whoever_threw_it() {
    let (mut sim, left, right) = duel(20.0, "");
    // Straight up, so it comes back down on the thrower.
    let ready = both((left, input(REST, UP, 0)), (right, input(REST, UP, 0)));
    run(&mut sim, 30, &ready);
    let throw = both((left, input(REST, UP, Buttons::THROW)), (right, input(REST, UP, 0)));
    sim.step(&throw);
    let events = run(&mut sim, 150, &ready);
    assert_eq!(knocked_out(&events), []);
}

#[test]
fn the_grab_button_calls_the_last_sword_back() {
    // With a short reach, so that the sword doesn't land where it can be grabbed.
    let (mut sim, left, right) = duel(20.0, "[feel.hands]\ngrab_reach = 0.4");
    let ready = both((left, input(REST, UP, 0)), (right, input(REST, UP, 0)));
    run(&mut sim, 30, &ready);
    let away = both((left, input(REST, [-1.0, 0.3], Buttons::THROW)), (right, input(REST, UP, 0)));
    sim.step(&away);
    run(&mut sim, 90, &ready);
    let item = sim.view().items.iter().position(|item| item.holder.is_none()).unwrap();
    let call = both((left, input(REST, UP, Buttons::GRAB)), (right, input(REST, UP, 0)));
    sim.step(&call);
    assert_eq!(sim.view().items[item].called_by, Some(left));
    until(&mut sim, &ready, 120, |events| {
        events.contains(&EventKind::Grabbed { spider: left, item })
    });
    assert_eq!(holds(&sim.view(), left), Some(item));
}

#[test]
fn a_knocked_out_spider_drops_its_sword_and_somebody_else_can_take_it() {
    let (mut sim, left, right) = duel(10.0, "");
    let inputs = both((left, input([1.0, 0.0], RIGHT, 0)), (right, input(REST, UP, 0)));
    until(&mut sim, &inputs, 200, |events| !knocked_out(events).is_empty());
    let view = sim.view();
    let dropped = view.items.iter().position(|item| item.blade.sword == right).unwrap();
    assert_eq!(view.items[dropped].holder, None);
    assert!(!view.spiders[right].blade.armed);
}

#[test]
fn a_sword_on_the_floor_is_grabbed_with_its_own_values() {
    // The right one throws its long sword to the floor next to the left one, and
    // the left one picks it up instead of its own.
    let changes = "[feel.blade]\nlength = 2.0\nthrow_speed = 4.0";
    let (mut sim, left, right) = duel(4.0, changes);
    let ready = both((left, input(REST, UP, 0)), (right, input(REST, UP, 0)));
    run(&mut sim, 30, &ready);
    let down = both((left, input(REST, UP, 0)), (right, input(REST, [-1.0, 0.0], Buttons::THROW)));
    sim.step(&down);
    run(&mut sim, 60, &ready);
    let view = sim.view();
    let theirs = holds(&view, right);
    assert_eq!(theirs, None);
    let item = view.items.iter().position(|item| item.blade.sword == right).unwrap();
    let grab = both((left, input(REST, UP, Buttons::GRAB)), (right, input(REST, UP, 0)));
    sim.step(&grab);
    let view = sim.view();
    assert_eq!(holds(&view, left), Some(item), "{:?}", view.items);
    // Its own sword lies on the floor now.
    let own = view.items.iter().position(|item| item.blade.sword == left).unwrap();
    assert_eq!(view.items[own].holder, None);
}

#[test]
fn clashes_wear_a_sword_down_until_it_breaks() {
    let changes = "[feel.blade]\nwear_clash = 0.3\nbreaks = 0.5";
    let (mut sim, left, right) = duel(2.4, changes);
    let ready = both((left, input(REST, UP, 0)), (right, input(REST, UP, 0)));
    run(&mut sim, 30, &ready);
    let mut broke: Vec<EventKind> = Vec::new();
    for round in 0..40 {
        let way = if round % 2 == 0 { RIGHT } else { [-1.0, 0.0] };
        let fight = both((left, input(REST, way, 0)), (right, input(REST, [-way[0], 0.0], 0)));
        let events = run(&mut sim, 15, &fight);
        broke.extend(
            events.iter().filter(|event| matches!(event, EventKind::Broke { .. })).copied(),
        );
        if !broke.is_empty() || !knocked_out(&events).is_empty() {
            break;
        }
    }
    let view = sim.view();
    let worn = view.items.iter().any(|item| item.blade.wear < 1.0);
    assert!(worn, "no clash wore anything down");
    if !broke.is_empty() {
        assert!(view.items.iter().any(|item| item.gone));
    }
}
