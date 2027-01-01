//! Helpers for the tests: small scenes, simple inputs, and bots.
#![allow(dead_code)] // every test file uses a different part of this

use sim::{Buttons, EventKind, GameData, Input, MatchConfig, PlayerSetup, Sim, SpiderView, Vec2};
use std::path::Path;

const FEEL: &str = include_str!("../fixtures/feel.toml");
const MAP: &str = include_str!("../fixtures/map.toml");
const SPIDER: &str = include_str!("../../../data/spiders/basic.toml");
const BLADE: &str = include_str!("../../../data/weapons/blade.toml");
const SPEAR: &str = include_str!("../../../data/weapons/spear.toml");
const SHOTGUN: &str = include_str!("../../../data/weapons/shotgun.toml");
const GRENADE: &str = include_str!("../../../data/weapons/grenade.toml");

/// No waiting before a round, so tests can start right away.
const ROUND: &str = "[round]\nwins_needed = 3\nstart_delay = 0.0\nend_delay = 0.5\n";

/// The frozen test data, with one map and changes to the feel values, like
/// `"[feel.web]\npull = 0.0"`.
pub fn data(map: &str, changes: &str) -> GameData {
    GameData::from_files(&files(map, changes)).unwrap()
}

/// The files that [`data`] reads, to change before reading them.
pub fn files(map: &str, changes: &str) -> Vec<(&'static str, String)> {
    let feel = FEEL.split("[round]").next().unwrap();
    vec![
        ("feel.toml", format!("{feel}{ROUND}")),
        ("spiders/basic.toml", format!("{SPIDER}\n{changes}")),
        ("weapons/blade.toml", BLADE.to_string()),
        ("weapons/spear.toml", SPEAR.to_string()),
        ("weapons/shotgun.toml", SHOTGUN.to_string()),
        ("weapons/grenade.toml", GRENADE.to_string()),
        ("maps/test.toml", map.to_string()),
        ("maps/first.toml", MAP.to_string()),
    ]
}

/// The real files, as the game reads them.
pub fn real_data() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let mut files = Vec::new();
    for folder in ["", "maps/", "modifiers/", "spiders/", "weapons/"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let name = path.file_name().unwrap().to_str().unwrap().to_string();
                files.push((format!("{folder}{name}"), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    GameData::from_files(&files).unwrap()
}

pub fn config(map: &str, players: usize, seed: u64) -> MatchConfig {
    let player = PlayerSetup::new("basic");
    let players = vec![player; players];
    MatchConfig::new(map, players, seed)
}

/// A match on a map written in the test itself. `spawns` decides how many play.
pub fn scene(room: [f32; 2], spawns: &[[f32; 2]], solids: &str, changes: &str) -> Sim {
    let map = format!("name = \"Test\"\nroom = {room:?}\nspawns = {spawns:?}\n{solids}");
    Sim::new(&config("test", spawns.len(), 1), &data(&map, changes)).unwrap()
}

/// Pulls and falls that get stronger, about like in the real game.
pub const WHIP: &str = "[feel.air]\nplunge = 0.7\n\
    [feel.web]\npull = 34.0\nwhip = 3.0\nwhip_time = 0.3\npull_speed = 42.0\ncatch = 0.6\n\
    [feel.body]\nmax_speed = 48.0";

/// A match on the frozen copy of the real map.
pub fn real_match(players: usize, seed: u64) -> Sim {
    Sim::new(&config("first", players, seed), &data(EMPTY_MAP, WHIP)).unwrap()
}

const EMPTY_MAP: &str = "name = \"Empty\"\nroom = [20.0, 20.0]\nspawns = [[0.0, 0.0]]";

/// Aims the weapon and the web in the same direction.
pub fn input(stick: [f32; 2], aim: [f32; 2], buttons: u16) -> Input {
    let aim = Input::steps(Vec2::from(aim), 0);
    Input::new(Vec2::from(stick), aim, aim, buttons)
}

/// Shoots webs in another direction than the weapon points.
pub fn web_input(stick: [f32; 2], aim: [f32; 2], web: [f32; 2], buttons: u16) -> Input {
    Input { web: Input::steps(Vec2::from(web), 0), ..input(stick, aim, buttons) }
}

pub fn spider(sim: &Sim, i: usize) -> SpiderView {
    sim.view().spiders[i].clone()
}

/// The numbers of the spiders from left to right. Rounds shuffle the places.
pub fn left_to_right(sim: &Sim) -> Vec<usize> {
    let spiders = sim.view().spiders;
    let mut order: Vec<usize> = (0..spiders.len()).collect();
    order.sort_by(|&a, &b| spiders[a].at.x.total_cmp(&spiders[b].at.x));
    order
}

/// Steps with the same inputs and collects what happened.
pub fn run(sim: &mut Sim, frames: u32, inputs: &[Input]) -> Vec<EventKind> {
    let mut events = Vec::new();
    for _ in 0..frames {
        sim.step(inputs);
        events.extend(sim.events().iter().map(|event| event.kind));
    }
    events
}

/// Presses random buttons, always the same ones for the same seed.
pub struct Bot {
    random: u64,
    now: Input,
    frames_left: u32,
}

impl Bot {
    pub fn new(seed: u64) -> Self {
        Bot {
            random: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            now: Input::default(),
            frames_left: 0,
        }
    }

    pub fn number(&mut self) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 16) as u32
    }

    pub fn next(&mut self) -> Input {
        if self.frames_left == 0 {
            self.frames_left = 3 + self.number() % 30;
            self.now.move_x = self.number() as i8;
            self.now.move_y = self.number() as i8;
            self.now.aim = self.number() as u16;
            self.now.web = self.number() as u16;
            // Webs are held more often than not, so bots get around.
            let jump = if self.number().is_multiple_of(3) { Buttons::JUMP } else { 0 };
            let web = if self.number() % 5 < 3 { Buttons::WEB } else { 0 };
            let attack = if self.number().is_multiple_of(4) { Buttons::USE } else { 0 };
            self.now.buttons = jump | web | attack;
        }
        self.frames_left -= 1;
        self.now.aim = self.now.aim.wrapping_add(9);
        self.now
    }
}

pub fn bots(count: usize, seed: u64) -> Vec<Bot> {
    (0..count as u64).map(|i| Bot::new(seed * 1000 + i + 1)).collect()
}

pub fn next_inputs(bots: &mut [Bot]) -> Vec<Input> {
    bots.iter_mut().map(Bot::next).collect()
}
