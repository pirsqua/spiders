//! What there is to draw: plain numbers, copied out of the sim. Nothing here
//! can change the match.

use crate::data::{Map, Pool};
use crate::weapons::Kind;
use crate::{Phase, Sim, Vec2};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub frame: u32,
    pub round: u32,
    pub phase: Phase,
    pub players: Vec<PlayerView>,
    pub spiders: Vec<SpiderView>,
    /// Every weapon of the round, held or not, in the order that events name them.
    /// Broken ones are still in the list, as `gone`.
    pub items: Vec<ItemView>,
    pub shots: Vec<ShotView>,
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

/// The blade a spider holds. A spider with empty hands has one of length 0 in its
/// middle, with `armed` false.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BladeView {
    pub handle: Vec2,
    pub tip: Vec2,
    pub width: f32,
    /// How far it's charged, from 0 to 1. The blade gets shorter with it.
    pub charge: f32,
    pub armed: bool,
    /// The player whose sword it was at the start of the round, so the drawing can
    /// give it that sword's color.
    pub sword: usize,
    /// How much of it is left, from 1 to 0.
    pub wear: f32,
    /// Its place in `View::items`.
    pub item: usize,
    pub kind: ItemKind,
    /// Shots left in a gun. A sword has none.
    pub shots_left: u8,
    /// Where the hinge is: the middle of the spider that holds it. A spear's shaft
    /// goes from here to the handle.
    pub butt: Vec2,
    /// Seconds until an armed grenade blows up. Anything else has none.
    pub fuse: Option<f32>,
}

/// What a weapon is, for the drawing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Sword,
    Spear,
    Pistol,
    Shotgun,
    Grenade,
}

impl ItemKind {
    /// The pistol or the shotgun.
    pub fn is_gun(self) -> bool {
        matches!(self, ItemKind::Pistol | ItemKind::Shotgun)
    }
}

/// A shot on its way.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ShotView {
    pub at: Vec2,
    pub velocity: Vec2,
    /// The spider it belongs to now.
    pub by: usize,
}

/// A weapon anywhere in the match.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ItemView {
    pub blade: BladeView,
    /// The spider that holds it.
    pub holder: Option<usize>,
    /// Thrown, and still dangerous. By whom.
    pub thrown_by: Option<usize>,
    /// Called back by this spider, and on its way.
    pub called_by: Option<usize>,
    pub velocity: Vec2,
    pub gone: bool,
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
        let blade_of = |i: usize| {
            let item = &state.items[i];
            let blade = item.blade();
            let [handle, tip] = blade.ends(world);
            let (kind, shots_left, fuse) = match item.kind {
                Kind::Sword => (ItemKind::Sword, 0, None),
                Kind::Spear => (ItemKind::Spear, 0, None),
                Kind::Pistol { shots_left, .. } => (ItemKind::Pistol, shots_left, None),
                Kind::Shotgun { shots_left, .. } => (ItemKind::Shotgun, shots_left, None),
                Kind::Grenade { fuse, .. } => {
                    let seconds =
                        fuse.map(|frames| f32::from(frames) / crate::FRAMES_PER_SECOND as f32);
                    (ItemKind::Grenade, 0, seconds)
                }
            };
            BladeView {
                handle,
                tip,
                width: blade.values.width,
                charge: blade.charged(),
                armed: true,
                sword: item.origin,
                wear: blade.wear,
                item: i,
                kind,
                shots_left,
                butt: world.bodies[blade.body].translation(),
                fuse,
            }
        };
        let items = (0..state.items.len()).map(|i| {
            let item = &state.items[i];
            ItemView {
                blade: blade_of(i),
                holder: item.holder,
                thrown_by: item.flight.map(|flight| flight.by),
                called_by: item.called_by,
                velocity: world.bodies[item.blade().body].linvel(),
                gone: item.gone,
            }
        });
        let spiders = state.spiders.iter().enumerate().map(|(i, spider)| {
            let burn = state.burns.get(i);
            // Empty hands reach out where it aims. The arm is drawn to there.
            let hand = spider.position(world) + spider.aim * (spider.feel.blade.hold * 0.7);
            let player = state.players.iter().position(|player| player.spider == Some(i));
            let empty = BladeView {
                handle: hand,
                tip: hand + spider.aim * 0.01,
                width: 0.0,
                charge: 0.0,
                armed: false,
                sword: player.unwrap_or(0),
                wear: 0.0,
                item: usize::MAX,
                kind: ItemKind::Sword,
                shots_left: 0,
                butt: hand,
                fuse: None,
            };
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
                blade: spider.holding.map_or(empty, blade_of),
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
            items: items.collect(),
            shots: state
                .shots
                .iter()
                .map(|shot| ShotView { at: shot.at, velocity: shot.velocity, by: shot.by })
                .collect(),
            lava: self.rules.place(&state.maps).lava.pools().to_vec(),
        }
    }

    /// Width and height of the open space, centered on 0, 0. Like the next two, it can be
    /// another one in the next round.
    pub fn room(&self) -> Vec2 {
        self.map().room
    }

    /// The map of this round as its file describes it, for what the drawing wants to know and the
    /// match doesn't.
    pub fn map(&self) -> &Map {
        &self.rules.place(&self.state.maps).map
    }

    /// The boxes of the map, outer walls included. They don't move.
    pub fn solids(&self) -> Vec<SolidView> {
        let solid = |(at, half_size, right)| SolidView { at, half_size, right };
        self.state.world.solids().map(solid).collect()
    }
}
