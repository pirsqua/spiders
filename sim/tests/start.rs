//! Where people start on the real maps, with the real swords: nobody may already
//! be in somebody's reach when the round begins.

mod common;

use common::{config, run, spider};
use sim::{GameData, Input, Level, ModifierPick, PlayerSetup, Sim, Vec2};

fn live() -> GameData {
    GameData::from_files(&[
        ("feel.toml", include_str!("../../data/feel.toml")),
        ("spiders/basic.toml", include_str!("../../data/spiders/basic.toml")),
        ("spiders/short.toml", include_str!("../../data/spiders/short.toml")),
        ("spiders/long.toml", include_str!("../../data/spiders/long.toml")),
        ("weapons/blade.toml", include_str!("../../data/weapons/blade.toml")),
        ("modifiers/overgrown.toml", include_str!("../../data/modifiers/overgrown.toml")),
        ("maps/bridge.toml", include_str!("../../data/maps/bridge.toml")),
        ("maps/switchback.toml", include_str!("../../data/maps/switchback.toml")),
    ])
    .unwrap()
}

/// The shortest way between two blades, or between a blade and a spider, which
/// is a blade without length.
fn gap(a: [Vec2; 2], b: [Vec2; 2]) -> f32 {
    let spots = |[from, to]: [Vec2; 2]| (0..=60).map(move |i| from.lerp(to, i as f32 / 60.0));
    let gaps = spots(a).flat_map(|a| spots(b).map(move |b| a.distance(b)));
    gaps.fold(f32::MAX, f32::min)
}

#[test]
fn nobody_starts_in_reach_of_a_blade() {
    // Everyone with the same sword, and all three mixed in every order.
    let mixes: [&[&str]; 6] = [
        &["basic"],
        &["short"],
        &["long"],
        &["long", "basic", "short"],
        &["short", "long", "basic"],
        &["basic", "short", "long"],
    ];
    for map in ["bridge", "switchback"] {
        for mix in mixes {
            for seed in 1..=6 {
                nobody_starts_in_reach_on(map, mix, seed, 1.5);
            }
        }
    }
}

/// With giant swords the room is tighter. Two of them may touch, because that's no
/// harm to anybody.
#[test]
fn nobody_starts_in_reach_of_a_giant_blade() {
    for map in ["bridge", "switchback"] {
        for mix in [&["long"][..], &["long", "basic", "short"]] {
            (1..=6).for_each(|seed| nobody_starts_in_reach_on(map, mix, seed, 0.3));
        }
    }
}

/// `spare` is how much further away than in reach they have to be. With less than
/// a meter, it's about giant swords.
fn nobody_starts_in_reach_on(map: &str, spiders: &[&str], seed: u64, spare: f32) {
    // One player for every place on the map.
    let data = live();
    let mut config = config(map, 8, seed);
    for (i, player) in config.players.iter_mut().enumerate() {
        *player = PlayerSetup { spider: spiders[i % spiders.len()].into() };
    }
    if spare < 1.0 {
        config.modifiers =
            vec![ModifierPick { modifier: "overgrown".into(), level: Level::Strong }];
    }
    let mut sim = Sim::new(&config, &data).unwrap();
    // At once, and after everyone has found their feet.
    for frames in [0, 40] {
        run(&mut sim, frames, &[Input::default(); 8]);
        for i in 0..8 {
            let me = spider(&sim, i);
            let blade = [me.blade.handle, me.blade.tip];
            let reach = me.at.distance(me.blade.tip) + me.radius;
            for other in (0..8).filter(|other| *other != i).map(|other| spider(&sim, other)) {
                let far = me.at.distance(other.at);
                assert!(
                    far > reach + spare,
                    "{map} {spiders:?} {seed}, {} and {}: only {far} meters",
                    me.at,
                    other.at
                );
                let touching = gap(blade, [other.blade.handle, other.blade.tip]);
                assert!(
                    touching > 0.5 || spare < 1.0,
                    "{map} {spiders:?} {seed}, the blades from {} and {} touch",
                    me.at,
                    other.at
                );
            }
        }
    }
}

/// Everyone starts on their feet, also on an uneven island.
#[test]
fn everybody_starts_with_the_legs_on_something() {
    for (map, sword) in [
        ("bridge", "basic"),
        ("bridge", "long"),
        ("bridge", "short"),
        ("switchback", "basic"),
        ("switchback", "long"),
        ("switchback", "short"),
    ] {
        let mut config = config(map, 8, 3);
        config.players.iter_mut().for_each(|player| player.spider = sword.into());
        let mut sim = Sim::new(&config, &live()).unwrap();
        run(&mut sim, 60, &[Input::default(); 8]);
        for i in 0..8 {
            let me = spider(&sim, i);
            assert!(me.grip.is_some(), "{map} {sword}: nothing to hold at {}", me.at);
            assert!(
                me.velocity.length() < 0.3,
                "{map} {sword}: it slides away from {} at {}",
                me.at,
                me.velocity
            );
        }
    }
}

/// Lava has to be held by something: rock at both sides and below, or the end of the
/// room. And nobody may start right beside it.
#[test]
fn lava_lies_in_rock_and_away_from_everyone_who_starts() {
    let data = live();
    let mut pools = 0;
    for (name, map) in &data.maps {
        let sim = Sim::new(&config(name, 1, 1), &data).unwrap();
        let solids = sim.solids();
        let is_rock = |at: Vec2| {
            at.abs().cmpgt(map.room / 2.0).any()
                || solids.iter().any(|solid| {
                    let from = at - solid.at;
                    let up = Vec2::new(-solid.right.y, solid.right.x);
                    let inside = Vec2::new(from.dot(solid.right), from.dot(up)).abs();
                    inside.cmplt(solid.half_size + 0.01).all()
                })
        };
        for pool in &map.lava {
            pools += 1;
            let (low, high) = (pool.at - pool.size / 2.0, pool.at + pool.size / 2.0);
            for i in 0..=40 {
                let share = i as f32 / 40.0;
                let y = low.y + (high.y - low.y) * share;
                let x = low.x + (high.x - low.x) * share;
                for at in [Vec2::new(low.x, y), Vec2::new(high.x, y), Vec2::new(x, low.y)] {
                    assert!(is_rock(at), "{name}: lava runs out at {at}");
                }
            }
            let is_open = |x: f32| !is_rock(Vec2::new(x, high.y));
            for spawn in &map.spawns {
                let near = (0..400).map(|i| low.x + (high.x - low.x) * i as f32 / 400.0);
                let near =
                    near.filter(|x| is_open(*x)).map(|x| spawn.distance(Vec2::new(x, high.y)));
                let near = near.fold(f32::MAX, f32::min);
                assert!(near > 1.5, "{name}: {spawn} is only {near} m from lava");
            }
        }
    }
    assert_eq!(pools, 8);
}
