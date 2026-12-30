mod common;

use common::{input, run, scene, spider};
use sim::{Buttons, EventKind, Vec2};

const AIM: [f32; 2] = [0.0, 1.0];

/// Follows the surface it's on, turning clockwise as seen from the spider.
fn along(normal: Vec2) -> [f32; 2] {
    [normal.y, -normal.x]
}

#[test]
fn circles_a_room_by_floor_wall_and_ceiling() {
    let mut sim = scene([20.0, 12.0], &[[-5.0, -5.25]], "", "");
    // A player steers in straight lines: right, up, left, down, and turns when
    // the next wall is close.
    type There = fn(Vec2) -> bool;
    let legs: [([f32; 2], There); 5] = [
        ([1.0, 0.0], |at| at.x > 9.0),
        ([0.0, 1.0], |at| at.y > 5.0),
        ([-1.0, 0.0], |at| at.x < -9.0),
        ([0.0, -1.0], |at| at.y < -5.0),
        ([1.0, 0.0], |at| at.x > -5.0),
    ];
    for (stick, there) in legs {
        let mut frames = 0;
        while !there(spider(&sim, 0).at) {
            run(&mut sim, 1, &[input(stick, AIM, 0)]);
            assert!(spider(&sim, 0).grip.is_some(), "fell off at {:?}", spider(&sim, 0).at);
            frames += 1;
            assert!(frames < 300, "stuck at {:?} going {stick:?}", spider(&sim, 0).at);
        }
    }
}

#[test]
fn walks_all_the_way_around_a_thin_shelf() {
    let shelf = "[[solid]]\nat = [0.0, 0.0]\nsize = [6.0, 0.6]\nangle = 20.0";
    let mut sim = scene([40.0, 30.0], &[[0.0, 1.2]], shelf, "");
    let mut sides = Vec::new();
    for _ in 0..600 {
        let normal = spider(&sim, 0).grip.map_or(Vec2::Y, |(_, normal)| normal);
        run(&mut sim, 1, &[input(along(normal), AIM, 0)]);
        let normal = spider(&sim, 0)
            .grip
            .unwrap_or_else(|| panic!("lost the shelf at {:?} after {sides:?}", spider(&sim, 0)))
            .1;
        for (name, direction) in
            [("top", Vec2::Y), ("right", Vec2::X), ("bottom", -Vec2::Y), ("left", -Vec2::X)]
        {
            if normal.dot(direction) > 0.9 && sides.last() != Some(&name) {
                sides.push(name);
            }
        }
    }
    let round = ["top", "right", "bottom", "left", "top"];
    assert!(sides.windows(5).any(|part| part == round), "went {sides:?}");
}

#[test]
fn stands_still_on_a_wall_without_input() {
    let mut sim = scene([20.0, 12.0], &[[-9.25, 0.0]], "", "");
    run(&mut sim, 60, &[input([0.0, 0.0], AIM, 0)]);
    let start = spider(&sim, 0).at;
    run(&mut sim, 600, &[input([0.0, 0.0], AIM, 0)]);
    let drift = (spider(&sim, 0).at - start).length();
    assert!(drift < 0.02, "drifted {drift} meters in 10 seconds");
}

#[test]
fn jumps_away_from_the_surface() {
    for (start, away) in [
        ([0.0, -5.25], Vec2::Y),
        ([-9.25, 0.0], Vec2::X),
        ([9.25, 0.0], -Vec2::X),
        ([0.0, 5.25], -Vec2::Y),
    ] {
        let mut sim = scene([20.0, 12.0], &[start], "", "");
        run(&mut sim, 10, &[input([0.0, 0.0], AIM, 0)]);
        let events = run(&mut sim, 1, &[input([0.0, 0.0], AIM, Buttons::JUMP)]);
        assert!(events.contains(&EventKind::Jumped { spider: 0 }));
        let speed = spider(&sim, 0).velocity.dot(away);
        assert!(speed > 11.0, "only {speed} away from the surface at {start:?}");
        assert!(spider(&sim, 0).grip.is_none());
    }
}

#[test]
fn a_jump_pressed_just_before_landing_counts() {
    let mut sim = scene([20.0, 12.0], &[[0.0, -3.0]], "", "");
    // Press while still in the air, a few frames before the legs can reach.
    while spider(&sim, 0).at.y > -4.3 {
        run(&mut sim, 1, &[input([0.0, 0.0], AIM, 0)]);
    }
    assert!(spider(&sim, 0).grip.is_none());
    let events = run(&mut sim, 6, &[input([0.0, 0.0], AIM, Buttons::JUMP)]);
    assert!(events.contains(&EventKind::Jumped { spider: 0 }), "{events:?}");
}

#[test]
fn a_jump_pressed_just_after_leaving_an_edge_counts() {
    // Without any pull on corners, it runs straight off the end of the shelf.
    let shelf = "[[solid]]\nat = [0.0, 0.0]\nsize = [6.0, 0.6]";
    let weak = "[feel.crawl]\ngrip_max = 27.0";
    let mut sim = scene([40.0, 30.0], &[[-2.0, 1.05]], shelf, weak);
    while spider(&sim, 0).at.x < 0.0 || spider(&sim, 0).grip.is_some() {
        run(&mut sim, 1, &[input([1.0, 0.0], AIM, 0)]);
        assert!(sim.frame() < 200, "never left the shelf");
    }
    let events = run(&mut sim, 1, &[input([1.0, 0.0], AIM, Buttons::JUMP)]);
    assert!(events.contains(&EventKind::Jumped { spider: 0 }), "{events:?}");
}

/// It hangs at the top for a moment, and then it drops.
#[test]
fn a_fall_builds_up() {
    let gains = |plunge: &str| {
        let feel = format!("[feel.air]\nplunge = {plunge}\ndrag = 0.0");
        let mut sim = scene([20.0, 60.0], &[[0.0, 25.0]], "", &feel);
        let mut speeds = vec![0.0];
        for _ in 0..4 {
            run(&mut sim, 9, &[input([0.0, 0.0], [0.0, -1.0], 0)]);
            speeds.push(-spider(&sim, 0).velocity.y);
        }
        [speeds[1] - speeds[0], speeds[4] - speeds[3]]
    };
    let [first, last] = gains("0.0");
    assert!((first - last).abs() < 0.3, "{first} and {last}");
    let [first, last] = gains("0.7");
    assert!(last > first * 1.3, "{first} and {last}");
}

#[test]
fn the_stick_makes_a_fall_faster_but_never_slower() {
    let fall = |stick: [f32; 2]| {
        let mut sim = scene([20.0, 60.0], &[[0.0, 25.0]], "", "");
        run(&mut sim, 60, &[input(stick, AIM, 0)]);
        -spider(&sim, 0).velocity.y
    };
    let normal = fall([0.0, 0.0]);
    assert!(fall([0.0, -1.0]) > normal + 8.0);
    assert!((fall([0.0, 1.0]) - normal).abs() < 0.1);
}
