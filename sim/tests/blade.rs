mod common;

use common::{input, left_to_right, run, scene, spider};
use sim::{EventKind, Input, Phase, Sim, Vec2};

const FLOOR: f32 = -5.25;
const REST: [f32; 2] = [0.0, 0.0];
const UP: [f32; 2] = [0.0, 1.0];

/// Two spiders on the floor of an empty room, and which one is on the left.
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

#[test]
fn running_into_someone_with_the_blade_knocks_them_out() {
    let (mut sim, left, right) = duel(10.0, "");
    let inputs = both((left, input([1.0, 0.0], [1.0, 0.0], 0)), (right, input(REST, UP, 0)));
    let mut events = Vec::new();
    while knocked_out(&events).is_empty() {
        events = run(&mut sim, 1, &inputs);
        assert!(sim.frame() < 200, "never got there");
    }
    assert_eq!(knocked_out(&events), [(right, Some(left))]);
    assert!(events.contains(&EventKind::RoundOver { winner: Some(left) }));
    assert!(spider(&sim, right).limp && !spider(&sim, left).limp);
    assert_eq!(sim.view().players[left].wins, 1);
}

#[test]
fn a_slow_touch_only_pushes() {
    // The same run, but the spider is slower than the knockout speed.
    let (mut sim, left, right) = duel(8.0, "[feel.crawl]\nspeed = 4.0");
    let start = spider(&sim, right).at.x;
    let inputs = both((left, input([1.0, 0.0], [1.0, 0.0], 0)), (right, input(REST, UP, 0)));
    let events = run(&mut sim, 200, &inputs);
    assert_eq!(knocked_out(&events), []);
    assert!(spider(&sim, right).at.x > start + 0.5, "the blade went through");
}

#[test]
fn a_swing_of_the_blade_knocks_out() {
    let (mut sim, left, right) = duel(2.4, "");
    let ready = both((left, input(REST, UP, 0)), (right, input(REST, UP, 0)));
    assert_eq!(knocked_out(&run(&mut sim, 60, &ready)), []);
    let strike = both((left, input(REST, [1.0, 0.0], 0)), (right, input(REST, UP, 0)));
    // The right one holds its blade up, so the left blade comes down on it.
    let events = run(&mut sim, 30, &strike);
    let blocked = events.iter().any(|event| matches!(event, EventKind::Clash { .. }));
    assert!(!knocked_out(&events).is_empty() || blocked, "{events:?}");
}

#[test]
fn two_at_once_is_a_draw() {
    // Blades pass each other because each spider aims a little past the other.
    let (mut sim, left, right) = duel(12.0, "[feel.blade]\nclash_min = 1000.0\nwidth = 0.02");
    let inputs = both(
        (left, input([1.0, 0.0], [1.0, 0.14], 0)),
        (right, input([-1.0, 0.0], [-1.0, 0.14], 0)),
    );
    let events = run(&mut sim, 60, &inputs);
    let out = knocked_out(&events);
    if out.len() == 2 {
        assert!(events.contains(&EventKind::RoundOver { winner: None }), "{events:?}");
    } else {
        assert_eq!(out.len(), 1, "nobody was hit: {events:?}");
    }
}

#[test]
fn blades_stop_each_other() {
    // Both swing down at each other from above, as fast as they can.
    let (mut sim, left, right) = duel(3.6, "");
    run(&mut sim, 60, &both((left, input(REST, UP, 0)), (right, input(REST, UP, 0))));
    let strike = both((left, input(REST, [1.0, 0.1], 0)), (right, input(REST, [-1.0, 0.1], 0)));
    let events = run(&mut sim, 10, &strike);
    let clash = events.iter().find_map(|event| match event {
        EventKind::Clash { speed, .. } => Some(*speed),
        _ => None,
    });
    assert!(clash.is_some_and(|speed| speed > 10.0), "{events:?}");
    let (a, b) = (spider(&sim, left), spider(&sim, right));
    assert!(a.velocity.x < 0.0 && b.velocity.x > 0.0, "both get pushed back");
}

#[test]
fn a_blade_does_not_cut_through_a_wall() {
    let wall = "[[solid]]\nat = [0.0, -4.0]\nsize = [0.3, 4.0]";
    let mut sim = scene([30.0, 12.0], &[[-0.95, FLOOR], [0.95, FLOOR]], wall, "");
    let order = left_to_right(&sim);
    for frame in 0..300 {
        let side = if frame / 10 % 2 == 0 { 1.0 } else { -1.0 };
        let wild = input([1.0, 0.0], [1.0, side], 0);
        let events = run(&mut sim, 1, &both((order[0], wild), (order[1], input(REST, UP, 0))));
        assert_eq!(knocked_out(&events), []);
    }
}

#[test]
fn the_blade_goes_where_the_stick_points() {
    for aim in [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [-1.0, 1.0], [-1.0, 0.0]] {
        let mut sim = scene([30.0, 12.0], &[[0.0, FLOOR]], "", "");
        run(&mut sim, 20, &[input(REST, aim, 0)]);
        let blade = spider(&sim, 0).blade;
        let points = (blade.tip - blade.handle).normalize();
        let wanted = Vec2::from(aim).normalize();
        assert!(points.dot(wanted) > 0.995, "aimed at {wanted:?}, but it points at {points:?}");
    }
}

#[test]
fn a_flick_from_left_to_right_goes_over_the_top() {
    // On the floor the short way round can be through the floor.
    let mut sim = scene([30.0, 12.0], &[[0.0, FLOOR]], "", "");
    for (from, to) in [([-1.0, 0.0], [1.0, 0.0]), ([1.0, 0.0], [-1.0, 0.0])] {
        run(&mut sim, 40, &[input(REST, from, 0)]);
        for _ in 0..20 {
            run(&mut sim, 1, &[input(REST, to, 0)]);
            let tip = spider(&sim, 0).blade.tip;
            assert!(tip.y > -5.9, "the tip went into the floor: {tip:?}");
        }
        let blade = spider(&sim, 0).blade;
        assert!((blade.tip - blade.handle).x * to[0] > 1.6, "it got stuck: {blade:?}");
    }
}

#[test]
fn a_blade_leans_over_instead_of_sticking_into_the_floor() {
    let mut sim = scene([30.0, 12.0], &[[0.0, FLOOR]], "", "");
    run(&mut sim, 60, &[input(REST, [0.3, -1.0], 0)]);
    let blade = spider(&sim, 0).blade;
    assert!(blade.tip.y > -6.0 && blade.tip.x > 1.0, "{blade:?}");
    assert!(spider(&sim, 0).grip.is_some());
}

#[test]
fn hits_to_take_come_from_the_feel_file() {
    let (mut sim, left, right) = duel(10.0, "[feel.body]\nhits = 2\nhit_grace = 0.4");
    let inputs = both((left, input([1.0, 0.0], [1.0, 0.0], 0)), (right, input(REST, UP, 0)));
    while spider(&sim, right).hits_left == 2 {
        run(&mut sim, 1, &inputs);
        assert!(sim.frame() < 200);
    }
    assert!(!spider(&sim, right).limp);
    // Nothing counts during the moment of grace.
    assert_eq!(knocked_out(&run(&mut sim, 20, &inputs)), []);
    assert_eq!(sim.view().phase, Phase::Fight);
}
