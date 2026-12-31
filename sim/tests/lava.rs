//! Lava: a touch is survivable, staying isn't.

mod common;

use common::*;
use sim::{Buttons, EventKind, GameData, Input, Phase, Sim, Vec2};

const BLADE: &str = include_str!("../../data/weapons/blade.toml");
const SPIDER: &str = include_str!("../../data/spiders/basic.toml");
const FEEL: &str = include_str!("fixtures/feel.toml");
const RULES: &str =
    "[lava]\nburns_out = 0.6\ncools = 2.0\nfloat = 200.0\ndamp = 20.0\nwade = 0.15\n";

/// A pool 10 m wide and 3 m deep between two rocks, 30 by 20 m around it. Its
/// surface is at y = -7.
const POOL: &str = "[[lava]]\nat = [0.0, -8.5]\nsize = [12.0, 3.0]\n\
    [[solid]]\nat = [-10.0, -8.0]\nsize = [10.0, 4.0]\n\
    [[solid]]\nat = [10.0, -8.0]\nsize = [10.0, 4.0]\n";

fn lava_data(spawns: &str, pools: &str, start_delay: f32) -> GameData {
    let feel = FEEL.split("[round]").next().unwrap();
    let round =
        format!("[round]\nwins_needed = 3\nstart_delay = {start_delay:?}\nend_delay = 0.5\n");
    let map = format!("name = \"Test\"\nroom = [30.0, 20.0]\nspawns = {spawns}\n{pools}");
    GameData::from_files(&[
        ("feel.toml", format!("{feel}{round}{RULES}")),
        ("spiders/basic.toml", SPIDER.to_string()),
        ("weapons/blade.toml", BLADE.to_string()),
        ("maps/test.toml", map),
    ])
    .unwrap()
}

/// One spider above the middle of the pool, and one who's safe on a rock.
fn above_the_pool() -> Sim {
    Sim::new(&config("test", 1, 1), &lava_data("[[0.0, -5.0]]", POOL, 0.0)).unwrap()
}

fn nothing() -> Input {
    input([0.0, 0.0], [0.0, 1.0], 0)
}

/// Steps until something happens, and says in which frame.
fn until(sim: &mut Sim, inputs: &[Input], is_it: impl Fn(&EventKind) -> bool) -> u32 {
    for _ in 0..600 {
        sim.step(inputs);
        if sim.events().iter().any(|event| is_it(&event.kind)) {
            return sim.frame();
        }
    }
    panic!("it never happened");
}

fn is_touch(kind: &EventKind) -> bool {
    matches!(kind, EventKind::TouchedLava { .. })
}

fn is_burnt(kind: &EventKind) -> bool {
    matches!(kind, EventKind::KnockedOut { spider: 0, by: None, burnt: true })
}

#[test]
fn whoever_stays_in_lava_is_out() {
    let mut sim = above_the_pool();
    let touch = until(&mut sim, &[nothing()], is_touch);
    let out = until(&mut sim, &[nothing()], is_burnt);
    // It bobs up once, so it may take a bit longer than the 36 frames.
    assert!((35..60).contains(&(out - touch)), "{}", out - touch);
    assert!(spider(&sim, 0).limp);
}

#[test]
fn a_web_gets_a_spider_out_in_time() {
    let mut sim = above_the_pool();
    let touch = until(&mut sim, &[nothing()], is_touch);
    // About as late as a person who sees it happen.
    run(&mut sim, 15, &[nothing()]);
    let hottest = spider(&sim, 0).heat;
    assert!((0.3..0.6).contains(&hottest), "{hottest}");
    let web = input([0.0, 0.0], [0.0, 1.0], Buttons::WEB);
    let events = run(&mut sim, 40, &[web]);
    assert!(!events.iter().any(is_burnt), "out after {} frames", sim.frame() - touch);
    let spider = spider(&sim, 0);
    assert!(!spider.limp && !spider.burns && spider.at.y > -5.0, "{:?}", spider.at);
}

#[test]
fn it_floats_and_nothing_holds_it_there() {
    let mut sim = above_the_pool();
    until(&mut sim, &[nothing()], is_touch);
    let mut lowest = f32::MAX;
    for _ in 0..30 {
        sim.step(&[input([1.0, 0.0], [0.0, 1.0], Buttons::JUMP)]);
        let spider = spider(&sim, 0);
        lowest = lowest.min(spider.at.y);
        assert!(spider.grip.is_none());
        assert!(!sim.events().iter().any(|event| matches!(event.kind, EventKind::Jumped { .. })));
    }
    // The body stays on top, where everybody can see it.
    assert!(lowest > -7.4, "{lowest}");
    let spider = spider(&sim, 0);
    assert!((-7.0..-6.5).contains(&spider.at.y), "{}", spider.at.y);
    assert!(spider.velocity.x > 3.0, "it slides");
}

/// A bigger pool. It lets go of a web, comes down flat and slides on.
#[test]
fn a_fast_spider_skims_across() {
    let pool = "[[lava]]\nat = [0.0, -8.5]\nsize = [32.0, 3.0]\n";
    let data = lava_data("[[-13.0, 0.0]]", pool, 0.0);
    let mut sim = Sim::new(&config("test", 1, 1), &data).unwrap();
    let mut events = run(&mut sim, 34, &[input([1.0, 0.0], [1.0, 0.3], Buttons::WEB)]);
    let fast = spider(&sim, 0).velocity.x;
    assert!(fast > 8.0, "{fast}");
    let start = until(&mut sim, &[input([0.0, 0.0], [1.0, 0.0], 0)], is_touch);
    let from = spider(&sim, 0).at.x;
    events.extend(run(&mut sim, 25, &[input([0.0, 0.0], [1.0, 0.0], 0)]));
    assert!(!events.iter().any(is_burnt), "out after {} frames", sim.frame() - start);
    let spider = spider(&sim, 0);
    assert!(spider.at.x > from + 3.0, "from {from} to {:?}", spider.at);
    assert!(spider.velocity.x > 0.9 * fast, "{fast} before, {} after", spider.velocity.x);
}

#[test]
fn a_spider_that_walks_in_can_walk_out_again() {
    // It stands on the left rock and goes right, then left again.
    let data = lava_data("[[-6.0, -5.5]]", POOL, 0.0);
    let mut sim = Sim::new(&config("test", 1, 1), &data).unwrap();
    until(&mut sim, &[input([1.0, -1.0], [0.0, 1.0], 0)], is_touch);
    let back = input([-1.0, 0.2], [0.0, 1.0], 0);
    let events = run(&mut sim, 60, &[back]);
    assert!(!events.iter().any(is_burnt));
    let spider = spider(&sim, 0);
    assert!(spider.grip.is_some() && spider.at.y > -6.8, "{:?}", spider.at);
}

#[test]
fn it_cools_down_again_but_slowly() {
    let mut sim = above_the_pool();
    until(&mut sim, &[nothing()], is_touch);
    run(&mut sim, 15, &[nothing()]);
    let web = input([0.0, 0.0], [0.0, 1.0], Buttons::WEB);
    while spider(&sim, 0).burns {
        sim.step(&[web]);
    }
    let hot = spider(&sim, 0).heat;
    run(&mut sim, 30, &[web]);
    let after = spider(&sim, 0).heat;
    assert!((hot - after - 0.25).abs() < 0.02, "from {hot} to {after}");
    run(&mut sim, 120, &[web]);
    assert_eq!(spider(&sim, 0).heat, 0.0);
}

/// A pit whose sides lean out, like most rocks do. The spider pushes against one.
#[test]
fn a_slope_is_no_trap() {
    for angle in [20.0, 35.0, 50.0, 65.0] {
        let pit = format!(
            "[[lava]]\nat = [0.0, -8.5]\nsize = [18.0, 3.0]\n[[solid]]\nat = [8.0, -7.0]\nsize = [14.0, 4.0]\nangle = {angle:?}\n"
        );
        let data = lava_data("[[0.0, -5.0]]", &pit, 0.0);
        let mut sim = Sim::new(&config("test", 1, 1), &data).unwrap();
        until(&mut sim, &[nothing()], is_touch);
        // Close to the rock first, and only then it counts.
        let mut events = Vec::new();
        for _ in 0..240 {
            events.extend(run(&mut sim, 1, &[input([1.0, 0.0], [0.0, 1.0], 0)]));
            if spider(&sim, 0).grip.is_some() {
                break;
            }
        }
        let spider = spider(&sim, 0);
        assert!(spider.grip.is_some(), "{angle}: {:?} {events:?}", spider.at);
    }
}

/// Webs go through lava and stick to what's behind it.
#[test]
fn a_web_goes_through_lava() {
    let mut sim = above_the_pool();
    let events = run(&mut sim, 1, &[input([0.0, 0.0], [0.0, -1.0], Buttons::WEB)]);
    let anchor = events.iter().find_map(|event| match event {
        EventKind::WebStuck { at, .. } => Some(*at),
        _ => None,
    });
    assert!(anchor.unwrap().distance(Vec2::new(0.0, -10.0)) < 0.05, "{anchor:?}");
}

/// Two in the same frame are both out, and nobody wins.
#[test]
fn two_who_burn_together_are_a_draw() {
    let data = lava_data("[[-3.0, -5.0], [3.0, -5.0]]", POOL, 0.0);
    let mut sim = Sim::new(&config("test", 2, 1), &data).unwrap();
    let away = [input([0.0, 0.0], [0.0, 1.0], 0); 2];
    until(&mut sim, &away, |kind| matches!(kind, EventKind::RoundOver { winner: None }));
    assert!(sim.view().spiders.iter().all(|spider| spider.limp));
}

/// Once the round is decided, the winner may take a bath.
#[test]
fn nobody_burns_after_the_round() {
    let data = lava_data("[[0.0, -5.0], [10.0, -5.5]]", POOL, 0.0);
    let mut sim = Sim::new(&config("test", 2, 1), &data).unwrap();
    let in_lava = usize::from(spider(&sim, 0).at.x > 5.0);
    let mut inputs = [nothing(); 2];
    inputs[1 - in_lava].buttons = Buttons::LEFT;
    sim.step(&inputs);
    assert!(matches!(sim.view().phase, Phase::RoundOver { winner, .. } if winner == Some(in_lava)));
    let events = run(&mut sim, 29, &inputs);
    assert!(!events.iter().any(|kind| matches!(kind, EventKind::KnockedOut { .. })), "{events:?}");
}

#[test]
fn whoever_is_out_floats_too() {
    let mut sim = above_the_pool();
    until(&mut sim, &[nothing()], is_burnt);
    run(&mut sim, 60, &[nothing()]);
    let spider = spider(&sim, 0);
    assert!((-7.0..-6.5).contains(&spider.at.y), "{:?}", spider.at);
}

/// Random play over a big pool, where most rounds end by burning. On every frame:
/// play it with a wrong guess for up to 5 frames, go back, and play it right.
#[test]
fn going_back_changes_nothing() {
    let spawns = "[[-10.0, -5.5], [10.0, -5.5], [-7.0, -5.5], [7.0, -5.5]]";
    let data = lava_data(spawns, POOL, 0.1);
    let new = || Sim::new(&config("test", 4, 5), &data).unwrap();
    let mut bots: Vec<Bot> = (0..4).map(Bot::new).collect();
    let mut wrong: Vec<Bot> = (90..94).map(Bot::new).collect();
    let (mut sim, mut other) = (new(), new());
    let mut burnt = 0;
    for frame in 0..1500 {
        let inputs: Vec<Input> = bots.iter_mut().map(|bot| bot.next()).collect();
        sim.step(&inputs);
        burnt += sim
            .events()
            .iter()
            .filter(|event| matches!(event.kind, EventKind::KnockedOut { burnt: true, .. }))
            .count();
        let moment = other.save();
        for _ in 0..1 + frame % 5 {
            let guess: Vec<Input> = wrong.iter_mut().map(|bot| bot.next()).collect();
            other.step(&guess);
        }
        other.load(&moment);
        other.step(&inputs);
        assert_eq!(sim.hash(), other.hash(), "frame {frame}");
    }
    assert!(burnt >= 3, "only {burnt} burnt, so this didn't test much");
}

#[test]
fn heat_is_saved_and_hashed() {
    let mut sim = above_the_pool();
    until(&mut sim, &[nothing()], is_touch);
    run(&mut sim, 10, &[nothing()]);
    let bytes = sim.save().to_bytes();
    let mut copy = above_the_pool();
    copy.load(&sim::Snapshot::from_bytes(&bytes).unwrap());
    assert_eq!(spider(&copy, 0).heat, spider(&sim, 0).heat);
    assert_eq!(copy.hash(), sim.hash());
}

/// The numbers of two matches with lava, on every computer. See `same_result.rs`
/// for what to do when they change.
#[test]
fn matches_the_known_numbers() {
    let spawns = "[[-10.0, -5.5], [10.0, -5.5], [-7.0, -5.5], [7.0, -5.5]]";
    let data = lava_data(spawns, POOL, 0.1);
    let got = [2, 4].map(|players| {
        let mut sim = Sim::new(&config("test", players, 3), &data).unwrap();
        let mut bots: Vec<Bot> = (0..players as u64).map(Bot::new).collect();
        let mut all = 0u64;
        for _ in 0..1500 {
            let inputs: Vec<Input> = bots.iter_mut().map(|bot| bot.next()).collect();
            sim.step(&inputs);
            all = all.rotate_left(5) ^ sim.hash();
        }
        format!("{all:016x}")
    });
    assert_eq!(got, ["dc97cedf006cd8ba", "d11d799cdf187fa0"]);
}

#[test]
fn mistakes_in_the_files_are_told() {
    let error = |feel: &str, map: &str| {
        let files = [
            ("feel.toml", feel.to_string()),
            ("spiders/basic.toml", SPIDER.to_string()),
            ("weapons/blade.toml", BLADE.to_string()),
            ("maps/test.toml", format!("name = \"T\"\nroom = [30.0, 20.0]\n{map}")),
        ];
        GameData::from_files(&files).unwrap_err().to_string()
    };
    let safe = format!("spawns = [[10.0, 0.0]]\n{POOL}");
    assert!(error(FEEL, &safe).contains("[lava] is missing"));
    let feel = format!("{FEEL}\n{RULES}");
    let hot = format!("spawns = [[0.0, -6.5]]\n{POOL}");
    assert!(error(&feel, &hot).contains("spawn number 1 is in lava number 1"));
    let flat = "spawns = [[10.0, 0.0]]\n[[lava]]\nat = [0.0, 0.0]\nsize = [3.0, 0.0]";
    assert!(error(&feel, flat).contains("lava number 1 needs"));
    let endless = feel.replace("burns_out = 0.6", "burns_out = -1.0");
    assert!(error(&endless, &safe).contains("burns_out"));
}
