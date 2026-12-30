//! The charged attack: hold and the blade gets shorter, let go and it snaps out
//! and throws the spider where it points.

mod common;

use common::{input, left_to_right, run, scene, spider};
use sim::{Buttons, EventKind, Vec2};

const REST: [f32; 2] = [0.0, 0.0];
const UP: [f32; 2] = [0.0, 1.0];
const RIGHT: [f32; 2] = [1.0, 0.0];
const HOLD: u16 = Buttons::USE;

fn length(sim: &sim::Sim, i: usize) -> f32 {
    let blade = spider(sim, i).blade;
    (blade.tip - blade.handle).length()
}

/// Stands on the floor with the blade up, charges for so many frames and lets go.
fn leap_after(frames: u32) -> (f32, Vec<EventKind>) {
    let mut sim = scene([40.0, 60.0], &[[0.0, -29.25]], "", "");
    run(&mut sim, 40, &[input(REST, UP, 0)]);
    run(&mut sim, frames, &[input(REST, UP, HOLD)]);
    assert!(spider(&sim, 0).grip.is_some(), "charging doesn't move it");
    let events = run(&mut sim, 1, &[input(REST, UP, 0)]);
    (spider(&sim, 0).velocity.y, events)
}

#[test]
fn a_charge_shortens_the_blade_and_letting_go_snaps_it_out() {
    let mut sim = scene([40.0, 60.0], &[[0.0, -29.25]], "", "");
    run(&mut sim, 40, &[input(REST, UP, 0)]);
    assert!((length(&sim, 0) - 1.7).abs() < 0.01);
    run(&mut sim, 18, &[input(REST, UP, HOLD)]);
    let half = length(&sim, 0);
    run(&mut sim, 30, &[input(REST, UP, HOLD)]);
    let full = length(&sim, 0);
    assert!(half < 1.3 && (full - 1.7 * 0.35).abs() < 0.02, "{half} and then {full}");
    assert_eq!(spider(&sim, 0).blade.charge, 1.0);
    run(&mut sim, 4, &[input(REST, UP, 0)]);
    assert!((length(&sim, 0) - 1.7).abs() < 0.01);
    assert_eq!(spider(&sim, 0).blade.charge, 0.0);
}

#[test]
fn a_longer_charge_leaps_faster_up_to_a_limit() {
    let (short, events) = leap_after(12);
    assert!(events.iter().any(|event| matches!(event, EventKind::Leapt { spider: 0, .. })));
    let ((full, _), (longer, _)) = (leap_after(36), leap_after(90));
    assert!((3.0..7.0).contains(&short), "{short}");
    assert!((12.0..14.5).contains(&full), "{full}");
    assert!((longer - full).abs() < 0.1, "{longer}");
}

#[test]
fn a_leap_right_after_a_jump_adds_up() {
    let mut sim = scene([40.0, 60.0], &[[0.0, -29.25]], "", "");
    run(&mut sim, 60, &[input(REST, UP, HOLD)]);
    run(&mut sim, 1, &[input(REST, UP, HOLD | Buttons::JUMP)]);
    let jump = spider(&sim, 0).velocity.y;
    run(&mut sim, 1, &[input(REST, UP, 0)]);
    assert!(jump > 11.0 && spider(&sim, 0).velocity.y > jump + 12.0);
}

#[test]
fn tapping_quickly_does_not_charge_anything() {
    let mut sim = scene([40.0, 60.0], &[[0.0, -29.25]], "", "");
    run(&mut sim, 40, &[input(REST, UP, 0)]);
    for frame in 0..120 {
        let tap = if frame % 2 == 0 { HOLD } else { 0 };
        run(&mut sim, 1, &[input(REST, UP, tap)]);
        assert!(spider(&sim, 0).velocity.y < 1.0 && spider(&sim, 0).grip.is_some());
    }
}

/// The body is 4 meters away, much further than the blade is long.
#[test]
fn a_leap_stabs_whoever_is_in_front() {
    let mut sim = scene([40.0, 12.0], &[[-2.0, -5.25], [2.0, -5.25]], "", "");
    let order = left_to_right(&sim);
    let hold = |button| {
        let mut inputs = [input(REST, UP, 0); 2];
        inputs[order[0]] = input(REST, RIGHT, button);
        inputs
    };
    let before = run(&mut sim, 60, &hold(HOLD));
    let after = run(&mut sim, 30, &hold(0));
    let out = EventKind::KnockedOut { spider: order[1], by: Some(order[0]), burnt: false };
    assert!(!before.contains(&out) && after.contains(&out), "{after:?}");
}

/// A snap is over in 3 frames, and nobody may stand in the gaps between them.
#[test]
fn the_snap_itself_stabs_at_any_distance() {
    for gap in 0..12 {
        let gap = 1.6 + 0.1 * gap as f32;
        let still = "[feel.blade]\nleap = 0.0";
        let mut sim = scene([40.0, 12.0], &[[0.0, -5.25], [gap, -5.25]], "", still);
        let order = left_to_right(&sim);
        let mut inputs = [input(REST, UP, 0); 2];
        // Charge while pointing up, then point at the other one.
        inputs[order[0]] = input(REST, UP, HOLD);
        run(&mut sim, 60, &inputs);
        inputs[order[0]] = input(REST, RIGHT, HOLD);
        let turning = run(&mut sim, 30, &inputs);
        inputs[order[0]] = input(REST, RIGHT, 0);
        let snapping = run(&mut sim, 10, &inputs);
        let out = EventKind::KnockedOut { spider: order[1], by: Some(order[0]), burnt: false };
        let hit = turning.contains(&out) || snapping.contains(&out);
        assert!(hit, "nothing happened at {gap} meters");
    }
}

#[test]
fn a_web_and_a_charge_work_together() {
    let mut sim = scene([40.0, 60.0], &[[0.0, 8.0]], "", "");
    let both = common::web_input(REST, RIGHT, UP, HOLD | Buttons::WEB);
    run(&mut sim, 40, &[both]);
    assert!(spider(&sim, 0).web.is_some());
    let before = spider(&sim, 0).velocity;
    run(&mut sim, 1, &[common::web_input(REST, RIGHT, UP, Buttons::WEB)]);
    let gained = spider(&sim, 0).velocity - before;
    assert!(gained.x > 11.0 && spider(&sim, 0).web.is_some(), "{gained:?}");
    assert_eq!(spider(&sim, 0).aim, Vec2::X);
}
