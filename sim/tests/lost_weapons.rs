//! A weapon that nobody holds has to lie somewhere where somebody can get it. Held ones go
//! through rock, and so do called-back ones, so they get let go in the worst places.

mod common;

use common::{Bot, config, real_data};
use sim::{Buttons, Input, MatchConfig, Often, Sim, SolidView, Vec2, WeaponPicks};

/// How deep a point is in the rock, and 0 in the open.
fn depth(at: Vec2, solids: &[SolidView]) -> f32 {
    let deep = |solid: &SolidView| {
        let way = at - solid.at;
        let up = Vec2::new(-solid.right.y, solid.right.x);
        let x = solid.half_size.x - way.dot(solid.right).abs();
        x.min(solid.half_size.y - way.dot(up).abs())
    };
    solids.iter().map(deep).fold(0.0, f32::max)
}

/// Players who throw, grab and call back all the time. Says where weapons stayed in the
/// rock or out of the map for half a second.
fn lost(map: &str, seed: u64, frames: u32) -> Vec<String> {
    let config = MatchConfig {
        weapons: WeaponPicks { often: Often::Many, off: Vec::new() },
        wins_needed: Some(10),
        ..config(map, 4, seed)
    };
    let mut sim = Sim::new(&config, &real_data()).unwrap();
    let mut bots: Vec<Bot> = (0..4).map(|i| Bot::new(seed * 10 + i)).collect();
    let mut dice = Bot::new(seed + 1000);
    let (solids, half) = (sim.solids(), sim.room() / 2.0);
    let (mut lost, mut since) = (Vec::new(), Vec::new());
    for _ in 0..frames {
        let mut press = |bot: &mut Bot| {
            let input = bot.next();
            let hands = match dice.number() % 24 {
                0 => Buttons::THROW,
                1 | 2 => Buttons::GRAB,
                _ => 0,
            };
            Input { buttons: input.buttons | hands, ..input }
        };
        let inputs: Vec<Input> = bots.iter_mut().map(&mut press).collect();
        sim.step(&inputs);
        let items = sim.view().items;
        since.resize(items.len(), 0);
        for (i, item) in items.iter().enumerate() {
            let at = (item.blade.handle + item.blade.tip) / 2.0;
            let is_out = at.x.abs() > half.x || at.y.abs() > half.y;
            // A grenade may stick to a blade that somebody holds into the rock.
            let is_held = item.holder.or(item.called_by).is_some() || item.velocity == Vec2::ZERO;
            let is_lost = !item.gone && !is_held && (is_out || depth(at, &solids) > 0.3);
            since[i] = if is_lost { since[i] + 1 } else { 0 };
            if since[i] == 30 {
                let frame = sim.frame();
                lost.push(format!("{map} {seed}, frame {frame}: {:?} at {at:.1}", item.blade.kind));
            }
        }
    }
    lost
}

#[test]
fn no_weapon_gets_lost() {
    for (map, seeds) in [("bridge", 1..=5), ("switchback", 1..=5)] {
        for seed in seeds {
            assert_eq!(lost(map, seed, 1800), Vec::<String>::new());
        }
    }
}
