mod common;

use common::{input, run, scene, spider};
use sim::{Buttons, EventKind, Vec2};

const HOLD: u16 = Buttons::WEB;

/// A web that only hangs there: no reeling in, no drag, no first tug.
const PLAIN_ROPE: &str = "[feel.web]\nreel_speed = 0.0\ntug = 0.0\n[feel.air]\ndrag = 0.0";

#[test]
fn a_swing_keeps_its_height() {
    let mut sim = scene([60.0, 24.0], &[[0.0, 4.0]], "", PLAIN_ROPE);
    let up_right = input([0.0, 0.0], [1.0, 1.0], HOLD);
    let mut heights = Vec::new();
    for _ in 0..1200 {
        run(&mut sim, 1, &[up_right]);
        heights.push(spider(&sim, 0).at.y);
    }
    // The highest point of every swing, 20 seconds long.
    let tops: Vec<f32> = heights
        .windows(3)
        .filter(|three| three[1] >= three[0] && three[1] > three[2] && three[1] > 0.0)
        .map(|three| three[1])
        .collect();
    assert!(tops.len() >= 8, "it didn't swing: {tops:?}");
    let lost = tops[0] - tops[tops.len() - 1];
    assert!(lost.abs() < 0.1, "tops went from {} to {}", tops[0], tops[tops.len() - 1]);
}

#[test]
fn letting_go_keeps_the_speed() {
    let mut sim = scene([60.0, 24.0], &[[0.0, 4.0]], "", "");
    run(&mut sim, 45, &[input([0.0, 0.0], [1.0, 1.0], HOLD)]);
    let before = spider(&sim, 0).velocity;
    assert!(before.length() > 8.0, "too slow to tell: {before:?}");
    let events = run(&mut sim, 1, &[input([0.0, 0.0], [1.0, 1.0], 0)]);
    assert!(events.contains(&EventKind::WebReleased { spider: 0 }));
    let change = (spider(&sim, 0).velocity - before).length();
    assert!(change < 1.0, "speed changed by {change}");
}

#[test]
fn a_loose_web_does_nothing() {
    // Straight down onto a point below: the web is never tight while falling.
    let fall = |buttons| {
        let mut sim = scene([60.0, 40.0], &[[0.0, 10.0]], "", PLAIN_ROPE);
        run(&mut sim, 30, &[input([0.0, 0.0], [0.0, -1.0], buttons)]);
        (spider(&sim, 0).web, spider(&sim, 0).at)
    };
    let range = "[feel.web]\nmax_length = 24.0";
    let _ = range;
    let (_, without) = fall(0);
    let (web, with) = fall(HOLD);
    assert!(web.is_some() || with == without);
    assert_eq!(with, without);
}

#[test]
fn reeling_in_makes_it_faster() {
    let top_speed = |changes: &str| {
        let mut sim = scene([60.0, 24.0], &[[0.0, 4.0]], "", changes);
        let mut fastest: f32 = 0.0;
        for _ in 0..90 {
            run(&mut sim, 1, &[input([0.0, 0.0], [1.0, 1.0], HOLD)]);
            fastest = fastest.max(spider(&sim, 0).velocity.length());
        }
        fastest
    };
    let reeled = PLAIN_ROPE.replace("reel_speed = 0.0", "reel_speed = 4.0");
    assert!(top_speed(&reeled) > top_speed(PLAIN_ROPE) + 1.0);
}

#[test]
fn webs_only_reach_so_far_and_stop_at_the_first_solid() {
    let short = "[feel.web]\nmax_length = 10.0";
    let up = input([0.0, 0.0], [0.0, 1.0], HOLD);
    let mut sim = scene([40.0, 30.0], &[[0.0, 0.0]], "", short);
    let events = run(&mut sim, 1, &[up]);
    assert!(matches!(events[..], [EventKind::WebMissed { .. }]), "{events:?}");
    assert!(spider(&sim, 0).web.is_none());

    let beam = "[[solid]]\nat = [0.0, 8.0]\nsize = [4.0, 1.0]";
    let mut sim = scene([40.0, 30.0], &[[0.0, 0.0]], beam, short);
    run(&mut sim, 1, &[up]);
    let anchor = spider(&sim, 0).web.expect("the beam is in range");
    assert!((anchor - Vec2::new(0.0, 7.5)).length() < 0.01, "stuck to {anchor:?}");
}

#[test]
fn a_reeled_in_web_does_not_pull_through_a_ceiling() {
    let shelf = "[[solid]]\nat = [0.0, 4.0]\nsize = [8.0, 0.5]";
    // The web passes the end of the shelf, so reeling in presses against it.
    let mut sim = scene([40.0, 24.0], &[[3.0, 0.0]], shelf, "[feel.web]\nreel_speed = 20.0");
    run(&mut sim, 1, &[input([0.0, 0.0], [0.25, 1.0], HOLD)]);
    for _ in 0..600 {
        run(&mut sim, 1, &[input([-1.0, 0.0], [0.0, 1.0], HOLD)]);
        let at = spider(&sim, 0).at;
        let inside = at.x.abs() < 4.0 && (at.y - 4.0).abs() < 0.25;
        assert!(!inside, "inside the shelf at {at:?}");
    }
}
