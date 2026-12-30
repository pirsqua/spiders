//! What there is to draw: plain numbers, copied out of the sim. Nothing here
//! can change the match.

use crate::data::{Map, Pool};
use crate::weapons::Weapon;
use crate::{Phase, Sim, Vec2};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub frame: u32,
    pub round: u32,
    pub phase: Phase,
    pub players: Vec<PlayerView>,
    pub spiders: Vec<SpiderView>,
    /// The pools of lava. They don't move.
    pub lava: Vec<Pool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerView {
    /// Which spider is theirs in this round.
    pub spider: Option<usize>,
    pub wins: u32,
    pub gone: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpiderView {
    pub at: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    /// Length 1, where the player wants the weapon to point.
    pub aim: Vec2,
    /// Point and direction of the surface the legs hold, while they hold one.
    pub grip: Option<(Vec2, Vec2)>,
    /// How far the legs can reach.
    pub reach: f32,
    /// Where the web sticks, while there is one.
    pub web: Option<Vec2>,
    /// How far a web can shoot.
    pub web_range: f32,
    /// How long until the next web can go, from 1 (the longest wait) to 0.
    pub web_wait: f32,
    pub blade: BladeView,
    pub hits_left: u8,
    pub limp: bool,
    /// How hot lava has made it, from 0 to 1. At 1 it's out.
    pub heat: f32,
    /// Whether it touches lava right now.
    pub burns: bool,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BladeView {
    pub handle: Vec2,
    pub tip: Vec2,
    pub width: f32,
    /// How far it's charged, from 0 to 1. The blade gets shorter with it.
    pub charge: f32,
}

/// A box of the map.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SolidView {
    pub at: Vec2,
    pub half_size: Vec2,
    /// Which way its right side points.
    pub right: Vec2,
}

impl Sim {
    pub fn view(&self) -> View {
        let state = &self.state;
        let world = &state.world;
        let spiders = state.spiders.iter().enumerate().map(|(i, spider)| {
            let burn = state.burns.get(i);
            let Weapon::Blade(blade) = &spider.weapon;
            let [handle, tip] = blade.ends(world, &spider.feel);
            SpiderView {
                at: spider.position(world),
                velocity: spider.velocity(world),
                radius: spider.feel.body.radius,
                aim: spider.aim,
                grip: spider.grip.map(|grip| (grip.point, grip.normal)),
                reach: spider.feel.crawl.reach,
                web: spider.web.map(|web| web.anchor),
                web_range: spider.feel.web.max_length,
                web_wait: spider.web_wait(),
                blade: BladeView {
                    handle,
                    tip,
                    width: spider.feel.blade.width,
                    charge: blade.charged(),
                },
                hits_left: spider.hits_left,
                limp: spider.limp,
                heat: burn.map_or(0.0, |burn| burn.heat),
                burns: burn.is_some_and(|burn| burn.touches()),
            }
        });
        let players = state.players.iter().map(|player| PlayerView {
            spider: player.spider,
            wins: player.wins,
            gone: player.gone,
        });
        View {
            frame: state.frame,
            round: state.round,
            phase: state.phase,
            players: players.collect(),
            spiders: spiders.collect(),
            lava: self.rules.lava.pools().to_vec(),
        }
    }

    /// Width and height of the open space, centered on 0, 0.
    pub fn room(&self) -> Vec2 {
        self.rules.map.room
    }

    /// The map as its file describes it, for what the drawing wants to know and the
    /// match doesn't.
    pub fn map(&self) -> &Map {
        &self.rules.map
    }

    /// The boxes of the map, outer walls included. They don't move.
    pub fn solids(&self) -> Vec<SolidView> {
        let solid = |(at, half_size, right)| SolidView { at, half_size, right };
        self.state.world.solids().map(solid).collect()
    }
}
