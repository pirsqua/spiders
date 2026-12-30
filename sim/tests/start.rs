//! Where people start on the real maps, with the real swords: nobody may already
//! be in somebody's reach when the round begins.

mod common;

use common::{config, run, spider};
use sim::{GameData, Input, PlayerSetup, Sim, Vec2};

fn live() -> GameData {
    GameData::from_files(&[
        ("feel.toml", include_str!("../../data/feel.toml")),
        ("spiders/basic.toml", include_str!("../../data/spiders/basic.toml")),
        ("spiders/short.toml", include_str!("../../data/spiders/short.toml")),
        ("spiders/long.toml", include_str!("../../data/spiders/long.toml")),
        ("weapons/blade.toml", include_str!("../../data/weapons/blade.toml")),
        ("maps/bridge.toml", include_str!("../../data/maps/bridge.toml")),
        ("maps/first.toml", include_str!("../../data/maps/first.toml")),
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
    for map in ["bridge", "first"] {
        for mix in mixes {
            // The small old room has places only 8.6 meters apart, and the long
            // sword reaches 7.6 from its spider. It's meant for the big map.
            if map == "first" && mix.contains(&"long") {
                continue;
            }
            for seed in 1..=6 {
                nobody_starts_in_reach_on(map, mix, seed);
            }
        }
    }
}

fn nobody_starts_in_reach_on(map: &str, spiders: &[&str], seed: u64) {
    // One player for every place on the map.
    let data = live();
    let mut config = config(map, 8, seed);
    for (i, player) in config.players.iter_mut().enumerate() {
        *player = PlayerSetup { spider: spiders[i % spiders.len()].into() };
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
                    far > reach + 1.5,
                    "{map} {spiders:?} {seed}, {} and {}: only {far} meters",
                    me.at,
                    other.at
                );
                let touching = gap(blade, [other.blade.handle, other.blade.tip]);
                assert!(
                    touching > 0.5,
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
    for (map, sword) in
        [("bridge", "basic"), ("bridge", "long"), ("bridge", "short"), ("first", "basic")]
    {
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
