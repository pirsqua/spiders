mod common;

use common::{WHIP, input, run, scene, spider, web_input};
use sim::{Buttons, EventKind, Vec2};

const HOLD: u16 = Buttons::WEB;

/// A web that only hangs there: no pull, no drag, no first tug.
const PLAIN_ROPE: &str = "[feel.web]\npull = 0.0\ntug = 0.0\n[feel.air]\ndrag = 0.0";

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

/// You need to be able to keep the weapon on an enemy while you web away.
#[test]
fn a_web_never_moves_the_weapon() {
    weapon_stays_while_webbing("");
    weapon_stays_while_webbing(WHIP);
}

fn weapon_stays_while_webbing(feel: &str) {
    let mut sim = scene([110.0, 16.0], &[[45.0, 0.0]], "", feel);
    let to_the_enemy = Vec2::X;
    // It starts pointing at the middle of the room, so let it turn first.
    run(&mut sim, 30, &[input([0.0, 0.0], [1.0, 0.0], 0)]);
    let mut stuck = 0;
    // Hitting a wall that fast shakes the blade for a moment. The web doesn't.
    let (mut before, mut shaken) = (Vec2::ZERO, 0);
    for frame in 0..240 {
        // Shoots, gets pulled and lets go, again and again, to the upper left.
        let buttons = if frame % 55 < 40 { HOLD } else { 0 };
        let away = web_input([-1.0, 0.0], [1.0, 0.0], [-1.0, 1.0], buttons);
        for event in run(&mut sim, 1, &[away]) {
            if let EventKind::WebStuck { at, .. } = event {
                assert!(at.x < spider(&sim, 0).at.x, "the web went the wrong way");
                stuck += 1;
            }
        }
        let spider = spider(&sim, 0);
        assert_eq!(spider.aim, to_the_enemy);
        let blade = (spider.blade.tip - spider.blade.handle).normalize();
        let off = blade.dot(to_the_enemy).clamp(-1.0, 1.0).acos();
        shaken = if (spider.velocity - before).length() > 8.0 { 12 } else { shaken - 1 };
        before = spider.velocity;
        assert!(off < 0.06 || shaken > 0, "the blade was {off} off in frame {frame}");
    }
    assert!(stuck >= 3, "only {stuck} webs");
    assert!(spider(&sim, 0).at.x < 25.0, "it should be far away by now");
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

/// The whip: with every tenth of a second it gains more speed than before.
#[test]
fn a_pull_gets_stronger_while_it_winds_up() {
    let up = web_input([0.0, 0.0], [0.0, -1.0], [0.0, 1.0], HOLD);
    let gains = |feel: &str| {
        let mut sim = scene([60.0, 60.0], &[[0.0, 10.0]], "", feel);
        run(&mut sim, 1, &[up]);
        let mut speed = spider(&sim, 0).velocity.y;
        let mut gains = Vec::new();
        for _ in 0..3 {
            run(&mut sim, 6, &[up]);
            let now = spider(&sim, 0).velocity.y;
            gains.push(now - speed);
            speed = now;
        }
        gains
    };
    let steady = gains("");
    assert!((steady[2] - steady[0]).abs() < 0.5, "{steady:?}");
    let whip = gains(WHIP);
    assert!(whip[1] > whip[0] + 1.2 && whip[2] > whip[1] + 1.2, "{whip:?}");
}

/// A spider flies away from the anchor, and the web gets tight. How fast is it
/// afterwards?
#[test]
fn a_web_that_catches_a_fast_spider_whips_it_around() {
    let after = |catch: &str| {
        let feel =
            format!("[feel.body]\ngravity = 0.0\n[feel.web]\nmax_length = 90.0\ncatch = {catch}");
        let mut sim = scene([160.0, 40.0], &[[-8.0, 0.0]], "", &feel);
        // One web gets it going to the right.
        let mut fast = 0.0;
        for _ in 0..60 {
            run(&mut sim, 1, &[input([0.0, 0.0], [1.0, 0.0], HOLD)]);
            fast = spider(&sim, 0).velocity.x;
        }
        assert!(fast > 25.0, "{fast}");
        run(&mut sim, 1, &[input([0.0, 0.0], [1.0, 0.0], 0)]);
        // The next one sticks to the floor behind it.
        run(&mut sim, 9, &[input([0.0, 0.0], [-1.0, -0.6], HOLD)]);
        let spider = spider(&sim, 0);
        let anchor = spider.web.expect("the second web is out");
        let towards = (anchor - spider.at).normalize();
        assert!(spider.velocity.dot(towards) > -3.0, "it still flies away: {spider:?}");
        spider.velocity.length()
    };
    let (stopped, whipped) = (after("0.0"), after("0.6"));
    assert!(whipped > stopped + 4.0, "{stopped} without, {whipped} with");
    assert!(whipped < 30.0, "it can't get faster than it was: {whipped}");
}

#[test]
fn a_loose_web_does_nothing() {
    // Straight down onto a point below: the web is never tight while falling.
    let fall = |buttons| {
        let mut sim = scene([60.0, 40.0], &[[0.0, 10.0]], "", PLAIN_ROPE);
        run(&mut sim, 30, &[input([0.0, 0.0], [0.0, -1.0], buttons)]);
        (spider(&sim, 0).web, spider(&sim, 0).at)
    };
    let (_, without) = fall(0);
    let (web, with) = fall(HOLD);
    assert!(web.is_some() || with == without);
    assert_eq!(with, without);
}

#[test]
fn a_pull_makes_a_swing_faster() {
    let top_speed = |changes: &str| {
        let mut sim = scene([60.0, 24.0], &[[0.0, 4.0]], "", changes);
        let mut fastest: f32 = 0.0;
        for _ in 0..90 {
            run(&mut sim, 1, &[input([0.0, 0.0], [1.0, 1.0], HOLD)]);
            fastest = fastest.max(spider(&sim, 0).velocity.length());
        }
        fastest
    };
    let pulled = PLAIN_ROPE.replace("pull = 0.0", "pull = 30.0");
    assert!(top_speed(&pulled) > top_speed(PLAIN_ROPE) + 1.0);
}

/// The strongest feature of the web: a steady pull, whether it's long or short.
#[test]
fn a_web_pulls_equally_hard_at_any_length() {
    // It starts with the blade pointing at the middle of the room, which is
    // down from there. It stays that way, because a turning blade pushes back.
    let up = web_input([0.0, 0.0], [0.0, -1.0], [0.0, 1.0], HOLD);
    let pull = |length: f32| {
        let mut sim = scene([60.0, 60.0], &[[0.0, 30.0 - length]], "", "[feel.air]\ndrag = 0.0");
        run(&mut sim, 2, &[up]);
        let before = spider(&sim, 0).velocity.y;
        run(&mut sim, 6, &[up]);
        (spider(&sim, 0).velocity.y - before) / 0.1
    };
    let (short, long) = (pull(5.0), pull(22.0));
    // The frozen feel file has a pull of 40 and a gravity of 26.
    assert!((short - 14.0).abs() < 1.5, "a short one pulls {short}");
    assert!((long - 14.0).abs() < 1.5, "a long one pulls {long}");
}

#[test]
fn a_web_stops_pulling_at_its_top_speed() {
    let slow = "[feel.web]\npull_speed = 8.0\ntug = 0.0";
    let mut sim = scene([60.0, 60.0], &[[0.0, 6.0]], "", slow);
    let mut fastest: f32 = 0.0;
    for _ in 0..90 {
        run(&mut sim, 1, &[input([0.0, 0.0], [0.0, 1.0], HOLD)]);
        fastest = fastest.max(spider(&sim, 0).velocity.y);
    }
    assert!((6.5..8.5).contains(&fastest), "it went {fastest}");
}

/// The legs take over when the web has done its job, even if the button is
/// still held. Letting go in time isn't something a player should have to do.
#[test]
fn a_web_brings_the_spider_to_the_wall_and_the_legs_grab_it() {
    // The last two hit the wall below the anchor first, and slide up.
    for (web, wall) in [([0.0, 1.0], -Vec2::Y), ([1.0, 0.4], -Vec2::X), ([-1.0, 0.4], Vec2::X)] {
        let mut sim = scene([24.0, 20.0], &[[0.0, 0.0]], "", "");
        let events = run(&mut sim, 120, &[input([0.0, 0.0], web, HOLD)]);
        let landed = events.iter().find_map(|event| match event {
            EventKind::Landed { speed, .. } => Some(*speed),
            _ => None,
        });
        assert!(landed.is_some_and(|speed| speed > 10.0), "{web:?}: {events:?}");
        assert!(events.contains(&EventKind::WebReleased { spider: 0 }));
        let spider = spider(&sim, 0);
        assert!(spider.web.is_none());
        assert!(spider.grip.is_some_and(|(_, normal)| normal.dot(wall) > 0.9), "{spider:?}");
    }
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
fn a_web_does_not_pull_through_a_shelf() {
    let shelf = "[[solid]]\nat = [0.0, 4.0]\nsize = [8.0, 0.5]";
    // The web passes the end of the shelf, so the pull presses it against the shelf.
    let mut sim = scene([40.0, 24.0], &[[3.0, 0.0]], shelf, "[feel.web]\npull = 200.0");
    run(&mut sim, 1, &[input([0.0, 0.0], [0.25, 1.0], HOLD)]);
    for _ in 0..600 {
        run(&mut sim, 1, &[input([-1.0, 0.0], [0.0, 1.0], HOLD)]);
        let at = spider(&sim, 0).at;
        let inside = at.x.abs() < 4.0 && (at.y - 4.0).abs() < 0.25;
        assert!(!inside, "inside the shelf at {at:?}");
    }
}

/// Taps the button on every other frame and says when a web went out.
fn shots(sim: &mut sim::Sim, frames: u32, web: [f32; 2]) -> Vec<u32> {
    let mut shots = Vec::new();
    for frame in 0..frames {
        let tap = if frame % 2 == 0 { HOLD } else { 0 };
        for event in run(sim, 1, &[input([0.0, 0.0], web, tap)]) {
            if matches!(event, EventKind::WebStuck { .. } | EventKind::WebMissed { .. }) {
                shots.push(sim.frame());
            }
        }
    }
    shots
}

fn gaps(shots: &[u32]) -> Vec<u32> {
    shots.windows(2).map(|two| two[1] - two[0]).collect()
}

/// A tap lasts longer than the wait here, and still doesn't hold up the next web.
const WAIT: &str = "[feel.web]\nwait = 0.15\nleast = 0.25";

#[test]
fn the_wait_between_webs_is_always_the_same() {
    // Ten webs in one flight that all stick, and then ten that all miss.
    for max_length in ["60.0", "5.0"] {
        let changes = format!("{WAIT}\nmax_length = {max_length}\npull = 20.0");
        let mut sim = scene([80.0, 80.0], &[[0.0, 0.0]], "", &changes);
        let shots = shots(&mut sim, 91, [1.0, 1.0]);
        assert_eq!(gaps(&shots), [9; 10]);
        assert!(spider(&sim, 0).grip.is_none(), "it's still in the air");
    }
}

#[test]
fn landing_changes_nothing_about_the_wait() {
    let changes = format!("{WAIT}\nmax_length = 2.0");
    let mut sim = scene([60.0, 60.0], &[[0.0, -26.0]], "", &changes);
    let shots = shots(&mut sim, 91, [0.0, 1.0]);
    assert!(spider(&sim, 0).grip.is_some(), "it landed on the way");
    assert_eq!(gaps(&shots), [9; 10]);
}

/// Whether a web goes out in the next frame when the button is pressed.
fn shoots(sim: &mut sim::Sim, others: u16) -> bool {
    let events = run(sim, 1, &[input([0.0, 0.0], [0.0, 1.0], HOLD | others)]);
    events.iter().any(|event| matches!(event, EventKind::WebStuck { spider: 0, .. }))
}

#[test]
fn a_press_gives_a_web_whatever_the_spider_does() {
    let press =
        |others, web| [input([0.0, 0.0], [0.0, 1.0], if web { HOLD | others } else { others })];
    let on_the_floor = || {
        let mut sim = scene([40.0, 24.0], &[[0.0, -11.25]], "", WAIT);
        run(&mut sim, 40, &press(0, false));
        assert!(spider(&sim, 0).grip.is_some());
        sim
    };
    assert!(shoots(&mut on_the_floor(), 0), "standing");

    let mut sim = on_the_floor();
    run(&mut sim, 20, &[input([1.0, 0.0], [0.0, 1.0], 0)]);
    assert!(shoots(&mut sim, 0), "crawling");

    assert!(shoots(&mut on_the_floor(), Buttons::JUMP), "in the frame of a jump");
    let mut sim = on_the_floor();
    run(&mut sim, 1, &press(Buttons::JUMP, false));
    assert!(shoots(&mut sim, Buttons::JUMP), "right after a jump");

    let mut sim = on_the_floor();
    run(&mut sim, 20, &press(Buttons::USE, false));
    assert!(shoots(&mut sim, Buttons::USE), "charging a leap");
    let mut sim = on_the_floor();
    run(&mut sim, 20, &press(Buttons::USE, false));
    assert!(shoots(&mut sim, 0), "in the frame of a leap");
    let mut sim = on_the_floor();
    run(&mut sim, 20, &press(Buttons::USE, false));
    run(&mut sim, 1, &press(0, false));
    assert!(shoots(&mut sim, 0), "right after a leap");

    let mut sim = on_the_floor();
    run(&mut sim, 20, &press(0, true));
    run(&mut sim, 1, &press(0, false));
    assert!(shoots(&mut sim, 0), "right after letting go of a web");
    let mut sim = on_the_floor();
    run(&mut sim, 1, &press(0, true));
    run(&mut sim, 9, &press(0, false));
    assert!(spider(&sim, 0).web.is_some(), "a tap lasts longer than that");
    assert!(shoots(&mut sim, 0), "still hanging on the web of a tap");
}

#[test]
fn a_press_that_comes_too_soon_is_only_late() {
    let mut sim = scene([40.0, 40.0], &[[0.0, 0.0]], "", WAIT);
    let up = input([0.0, 0.0], [0.0, 1.0], HOLD);
    let left = input([0.0, 0.0], [-1.0, 0.0], HOLD);
    let nothing = input([0.0, 0.0], [0.0, 1.0], 0);
    run(&mut sim, 1, &[up]);
    run(&mut sim, 2, &[nothing]);
    run(&mut sim, 1, &[left]);
    run(&mut sim, 5, &[nothing]);
    assert!(spider(&sim, 0).web.unwrap().y > 19.0, "still the first one");
    run(&mut sim, 1, &[nothing]);
    let anchor = spider(&sim, 0).web.unwrap();
    assert!(anchor.x < -19.0, "where the stick was when the button went down, not {anchor:?}");
}

#[test]
fn many_quick_webs_are_not_faster_than_one() {
    let climb = |holds: bool| {
        let mut sim =
            scene([40.0, 200.0], &[[0.0, -60.0]], "", &format!("{WAIT}\nmax_length = 200.0"));
        for frame in 0..60 {
            let web = if holds || frame % 2 == 0 { HOLD } else { 0 };
            run(&mut sim, 1, &[input([0.0, 0.0], [0.0, 1.0], web)]);
        }
        spider(&sim, 0).velocity.y
    };
    let (one, many) = (climb(true), climb(false));
    assert!(one > 15.0 && many < one + 0.5, "{one} with one web, {many} with many");
}

#[test]
fn a_short_tap_still_gives_a_real_pull() {
    let tap = |least: &str| {
        let changes = format!("[feel.web]\npull = 80.0\ntug = 0.0\nleast = {least}");
        let mut sim = scene([60.0, 60.0], &[[0.0, 8.0]], "", &changes);
        run(&mut sim, 1, &[input([0.0, 0.0], [0.0, 1.0], HOLD)]);
        run(&mut sim, 20, &[input([0.0, 0.0], [0.0, 1.0], 0)]);
        assert!(spider(&sim, 0).web.is_none());
        spider(&sim, 0).velocity.y
    };
    assert!(tap("0.3") > tap("0.0") + 15.0);
}
