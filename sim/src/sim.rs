//! The match as a whole: one call moves it forward by one frame.

use crate::appearing::{Appearing, WeaponPicks};
use crate::data::{Arsenal, Feel, GameData, Map, RoundRules};
use crate::event::{Event, EventKind};
use crate::input::{Buttons, Input};
use crate::lava::{Burn, Lava};
use crate::map_order::MapOrder;
use crate::modes::{Mode, Outcome};
use crate::modifiers::{Level, ModifierPick, modified};
use crate::rng::Rng;
use crate::round::{Phase, Player};
use crate::spider::Spider;
use crate::weapons::{self, Arms, Before, Item, Make, Shot};
use crate::world::{Scratch, World};
use crate::{STEPS_PER_FRAME, Vec2, WeaponKind, hash, math};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use serde::{Deserialize, Serialize};

/// What everyone agrees on before a match. Together with the data files and
/// the inputs, this decides everything that happens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchConfig {
    pub seed: u64,
    pub mode: Mode,
    /// File names of the maps, without `.toml`, and none of them twice. With more than
    /// one, every round is on another one (`map_order.rs`).
    pub maps: Vec<String>,
    /// One entry per player, in the order of the inputs. Any number works.
    pub players: Vec<PlayerSetup>,
    /// What's switched on, for everybody. They count in this order, and none may be
    /// in it twice.
    pub modifiers: Vec<ModifierPick>,
    /// Rounds that win this match, up to `MOST_WINS`. If nobody picked a number, it's
    /// the one in the feel file.
    pub wins_needed: Option<u32>,
    /// What appears around the map, and how often.
    pub weapons: WeaponPicks,
}

impl MatchConfig {
    /// A versus match on one map where nobody has picked anything special.
    pub fn new(map: impl Into<String>, players: Vec<PlayerSetup>, seed: u64) -> Self {
        MatchConfig {
            seed,
            mode: Mode::Versus,
            maps: alloc::vec![map.into()],
            players,
            modifiers: Vec::new(),
            wins_needed: None,
            weapons: WeaponPicks::default(),
        }
    }
}

/// The longest match that people can pick. The marks that count wins still fit next to
/// each other then, for four players on any screen.
pub const MOST_WINS: u32 = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSetup {
    /// File name of the spider, without `.toml`.
    pub spider: String,
    pub look: Look,
}

/// How a player would like to look. It's in the setup so that everybody online and
/// everybody who watches a replay sees the same. The sim only hands it on: nothing in
/// a match depends on it, and it isn't part of the hash.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// Both by name, and empty for somebody who takes what their seat gives them.
    /// Which ones there are, and who gets one that two want, is the business of the
    /// programs that draw.
    pub color: String,
    pub head: String,
}

impl PlayerSetup {
    /// Somebody with this spider, who looks like their seat does.
    pub fn new(spider: impl Into<String>) -> Self {
        PlayerSetup { spider: spider.into(), look: Look::default() }
    }
}

/// Why a match can't start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupError(pub String);

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::error::Error for SetupError {}

/// Everything that can change during a match. If it matters for what happens
/// next, it has to be in here, because this is what gets saved, hashed and
/// rolled back.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct State {
    pub frame: u32,
    pub rng: Rng,
    pub phase: Phase,
    pub round: u32,
    pub world: World,
    pub players: Vec<Player>,
    pub spiders: Vec<Spider>,
    /// Every weapon in the round: held, thrown, lying around or broken.
    pub items: Vec<Item>,
    /// Shots on their way.
    pub shots: Vec<Shot>,
    /// The frame when the next weapon appears.
    pub next_spawn: u32,
    /// One per spider on a map with lava, and none on others. It's saved and hashed
    /// apart from the rest (`State::hash`).
    #[serde(skip)]
    pub burns: Vec<Burn>,
    /// Which map this round is on, and which ones are next. Saved and hashed apart, too.
    #[serde(skip)]
    pub maps: MapOrder,
}

impl State {
    /// Without lava it's the same number as before there was any, and the same goes for
    /// more than one map. So old replays still match.
    fn hash(&self) -> u64 {
        if self.maps != MapOrder::default() {
            hash::hash_of(&(self, &self.burns, &self.maps))
        } else if self.burns.is_empty() {
            hash::hash_of(self)
        } else {
            hash::hash_of(&(self, &self.burns))
        }
    }
}

/// A copy of a match at one moment. Loading it goes back to that moment.
#[derive(Clone)]
pub struct Snapshot(State);

impl Snapshot {
    pub fn frame(&self) -> u32 {
        self.0.frame
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        postcard::to_allocvec(&(&self.0, &self.0.burns, &self.0.maps))
            .expect("writing to memory never fails")
    }

    /// Only for bytes from the same version of the game.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SetupError> {
        let (state, burns, maps): (State, Vec<Burn>, MapOrder) = postcard::from_bytes(bytes)
            .map_err(|error| SetupError(format!("not a usable snapshot: {error}")))?;
        Ok(Snapshot(State { burns, maps, ..state }))
    }
}

/// The parts of the data that this match uses. They don't change during a
/// match, except when a feel file is reloaded offline.
#[derive(Clone)]
pub(crate) struct Rules {
    /// The maps of this match, in the order of the setup.
    places: Vec<Place>,
    round: RoundRules,
    pub arsenal: Arsenal,
    appearing: Appearing,
    /// One per player.
    spiders: Vec<(Feel, WeaponKind)>,
    /// The name of each player's sword, only for the drawing.
    swords: Vec<String>,
    /// What people call the modifiers, for the drawing as well.
    modifiers: Vec<(String, Level)>,
}

/// A map, with its lava as the rules need it.
#[derive(Clone)]
pub(crate) struct Place {
    pub map: Map,
    pub lava: Lava,
}

impl Rules {
    /// Where this round is.
    pub fn place(&self, maps: &MapOrder) -> &Place {
        &self.places[maps.now()]
    }

    pub fn new(config: &MatchConfig, data: &GameData) -> Result<Self, SetupError> {
        if config.players.is_empty() {
            return Err(SetupError("a match needs at least one player".into()));
        }
        if config.maps.is_empty() {
            return Err(SetupError("a match needs at least one map".into()));
        }
        let mut places = Vec::new();
        for (i, name) in config.maps.iter().enumerate() {
            let map = data
                .maps
                .get(name)
                .ok_or_else(|| SetupError(format!("there's no map called \"{name}\"")))?;
            if config.maps[..i].contains(name) {
                return Err(SetupError(format!("the map \"{name}\" is in the match twice")));
            }
            let (spawns, players) = (map.spawns.len(), config.players.len());
            if players > spawns {
                return Err(SetupError(format!(
                    "the map \"{name}\" has {spawns} places to start, but there are {players} players"
                )));
            }
            places.push(Place { map: map.clone(), lava: Lava::new(map, data) });
        }
        let appearing = Appearing::new(&data.spawns, &config.weapons);
        // When nothing new ever comes, a sword that wears out would leave somebody with
        // nothing, and a round that can't end.
        let keeps_swords = appearing.most == 0 && config.weapons != WeaponPicks::default();
        let mut round = data.round.clone();
        if let Some(wins) = config.wins_needed {
            if !(1..=MOST_WINS).contains(&wins) {
                let message = format!("a match takes 1 to {MOST_WINS} won rounds, not {wins}");
                return Err(SetupError(message));
            }
            round.wins_needed = wins;
        }
        let spider = |player: &PlayerSetup| {
            let spider = data.spiders.get(&player.spider).ok_or_else(|| {
                SetupError(format!("there's no spider called \"{}\"", player.spider))
            })?;
            let weapon = data.weapons.get(&spider.weapon).ok_or_else(|| {
                SetupError(format!("there's no weapon called \"{}\"", spider.weapon))
            })?;
            let mut feel = if config.modifiers.is_empty() {
                spider.feel.clone()
            } else {
                modified(&spider.feel, &config.modifiers, &data.modifiers).map_err(SetupError)?
            };
            if keeps_swords {
                (feel.blade.wear_clash, feel.blade.wear_hit) = (0.0, 0.0);
            }
            Ok((feel, weapon.kind))
        };
        let swords = config.players.iter().map(|player| {
            data.spiders.get(&player.spider).map_or_else(String::new, |spider| spider.sword.clone())
        });
        let modifiers = config.modifiers.iter().filter_map(|ModifierPick { modifier, level }| {
            Some((data.modifiers.get(modifier)?.name.clone(), *level))
        });
        Ok(Rules {
            places,
            arsenal: Arsenal {
                pistol: data.pistol.clone(),
                shotgun: data.shotgun.clone(),
                spear: data.spear.clone(),
                grenade: data.grenade.clone(),
            },
            appearing,
            round,
            spiders: config.players.iter().map(spider).collect::<Result<_, _>>()?,
            swords: swords.collect(),
            modifiers: modifiers.collect(),
        })
    }
}

/// A running match.
pub struct Sim {
    config: MatchConfig,
    pub(crate) rules: Rules,
    pub(crate) state: State,
    scratch: Scratch,
    events: Vec<Event>,
}

impl Sim {
    pub fn new(config: &MatchConfig, data: &GameData) -> Result<Self, SetupError> {
        let rules = Rules::new(config, data)?;
        let player = Player { spider: None, wins: 0, gone: false };
        let state = State {
            frame: 0,
            rng: Rng::new(config.seed),
            phase: Phase::Fight,
            round: 0,
            world: World::new(&rules.place(&MapOrder::default()).map),
            players: alloc::vec![player; config.players.len()],
            spiders: Vec::new(),
            items: Vec::new(),
            shots: Vec::new(),
            next_spawn: 0,
            burns: Vec::new(),
            maps: MapOrder::default(),
        };
        let mut sim = Sim {
            config: config.clone(),
            rules,
            state,
            scratch: Scratch::new(),
            events: Vec::new(),
        };
        let mut events = Vec::new();
        sim.start_round(&mut events);
        sim.keep_events(events);
        Ok(sim)
    }

    /// Moves the match forward by one frame. `inputs` has one entry per player.
    /// A missing one counts as "touches nothing".
    pub fn step(&mut self, inputs: &[Input]) {
        self.state.frame += 1;
        let mut events = Vec::new();
        // Before a round begins, it has to be known who gets a spider.
        for (i, player) in self.state.players.iter_mut().enumerate() {
            player.gone = inputs.get(i).is_some_and(|input| input.holds(Buttons::LEFT));
        }
        self.advance_phase(&mut events);
        self.spawn(&mut events);
        self.read_inputs(inputs, &mut events);
        for _ in 0..STEPS_PER_FRAME {
            self.step_physics(&mut events);
        }
        self.remove_escaped(&mut events);
        self.burn(&mut events);
        self.decide_round(&mut events);
        self.keep_events(events);
    }

    /// A copy of everything, to come back to later.
    pub fn save(&self) -> Snapshot {
        Snapshot(self.state.clone())
    }

    /// Goes back to a saved moment. The snapshot has to come from a match with
    /// the same setup and data.
    pub fn load(&mut self, snapshot: &Snapshot) {
        self.state = snapshot.0.clone();
        self.scratch = Scratch::new();
        self.events.clear();
    }

    /// One number for the complete state. Two machines in the same match have
    /// to get the same number on every frame.
    pub fn hash(&self) -> u64 {
        self.state.hash()
    }

    pub fn frame(&self) -> u32 {
        self.state.frame
    }

    /// What the match is doing right now.
    pub fn phase(&self) -> Phase {
        self.state.phase
    }

    pub fn config(&self) -> &MatchConfig {
        &self.config
    }

    /// Which sword each player holds, by its name in the feel file, like
    /// "regular". It's only for the drawing: the values are in the match already.
    pub fn swords(&self) -> &[String] {
        &self.rules.swords
    }

    /// The place of the map that this round is on in the setup of the match.
    pub fn map_place(&self) -> usize {
        self.state.maps.now()
    }

    /// The file name of that map, without `.toml`.
    pub fn map_file(&self) -> &str {
        &self.config.maps[self.state.maps.now()]
    }

    /// What's switched on in this match, by the names for people.
    pub fn modifiers(&self) -> &[(String, Level)] {
        &self.rules.modifiers
    }

    /// Rounds that win the match.
    pub fn wins_needed(&self) -> u32 {
        self.rules.round.wins_needed
    }

    /// What happened during the last step.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Swaps in new data while the match runs, to try out feel values. Offline
    /// only: online, everyone would have to do it on the same frame. A changed
    /// map shows up in the next round.
    pub fn reload(&mut self, data: &GameData) -> Result<(), SetupError> {
        self.adopt(Rules::new(&self.config, data)?);
        Ok(())
    }

    /// Goes on with other rules. They have to be made for this match.
    pub(crate) fn adopt(&mut self, rules: Rules) {
        self.rules = rules;
        for (player, (feel, _)) in self.state.players.iter().zip(&self.rules.spiders) {
            if let Some(spider) = player.spider {
                self.state.spiders[spider].retune(&mut self.state.world, feel);
            }
        }
        for item in &mut self.state.items {
            let (feel, _) = &self.rules.spiders[item.origin.min(self.rules.spiders.len() - 1)];
            let values = match item.kind {
                weapons::Kind::Sword => feel.blade.clone(),
                weapons::Kind::Spear => self.rules.arsenal.spear.clone(),
                weapons::Kind::Grenade { .. } => {
                    weapons::grenade_values(&self.rules.arsenal.grenade, &feel.blade)
                }
                weapons::Kind::Pistol { .. } => {
                    weapons::gun_values(&self.rules.arsenal.pistol, &feel.blade)
                }
                weapons::Kind::Shotgun { .. } => {
                    weapons::gun_values(&self.rules.arsenal.shotgun, &feel.blade)
                }
            };
            item.retune(&mut self.state.world, &values);
        }
    }

    pub(crate) fn forget_events(&mut self) {
        self.events.clear();
    }

    fn keep_events(&mut self, events: Vec<EventKind>) {
        let frame = self.state.frame;
        let number = |(i, kind)| Event { frame, number: i as u16, kind };
        self.events = events.into_iter().enumerate().map(number).collect();
    }

    fn start_round(&mut self, events: &mut Vec<EventKind>) {
        let state = &mut self.state;
        state.round += 1;
        state.phase = Phase::GetReady { frames_left: math::frames(self.rules.round.start_delay) };
        state.maps.next(self.rules.places.len(), state.round == 1, &mut state.rng);
        let Place { map, lava } = self.rules.place(&state.maps);
        state.world = World::new(map);
        state.spiders.clear();
        state.items.clear();
        state.shots.clear();
        state.next_spawn = state.frame
            + u32::from(math::frames(self.rules.round.start_delay))
            + u32::from(math::frames(self.rules.appearing.first));
        self.scratch = Scratch::new();

        let mut places = map.spawns.clone();
        state.rng.shuffle(&mut places);
        for (i, player) in state.players.iter_mut().enumerate() {
            player.spider = None;
            if player.gone {
                continue;
            }
            let (feel, weapon) = &self.rules.spiders[i];
            // Look towards the middle of the map.
            let aim = math::unit_or(-places[i], Vec2::X);
            let mut spider = Spider::new(&mut state.world, feel, places[i], aim);
            let me = state.spiders.len();
            let holder = (me, spider.body);
            let make = Make { kind: *weapon, origin: i, feel, arsenal: &self.rules.arsenal };
            let item = Item::held(make, &mut state.world, holder, places[i], aim);
            spider.holding = Some(state.items.len());
            spider.last_held = spider.holding;
            state.items.push(item);
            player.spider = Some(me);
            state.spiders.push(spider);
        }
        let burning = if lava.is_empty() { 0 } else { state.spiders.len() };
        state.burns = alloc::vec![Burn::cold(); burning];
        events.push(EventKind::RoundStarted { round: state.round });
    }

    /// Counts down whatever the match is waiting for.
    fn advance_phase(&mut self, events: &mut Vec<EventKind>) {
        match &mut self.state.phase {
            Phase::GetReady { frames_left: 0 } => self.state.phase = Phase::Fight,
            Phase::RoundOver { frames_left: 0, .. } => self.start_round(events),
            Phase::GetReady { frames_left } | Phase::RoundOver { frames_left, .. } => {
                *frames_left -= 1;
            }
            Phase::Fight | Phase::MatchOver { .. } => {}
        }
    }

    /// Now and then a weapon appears above a place where spiders start, as long as
    /// not too many lie around.
    fn spawn(&mut self, events: &mut Vec<EventKind>) {
        let rules = &self.rules.appearing;
        let state = &mut self.state;
        if state.phase != Phase::Fight || state.frame < state.next_spawn || rules.most == 0 {
            return;
        }
        state.next_spawn = state.frame + u32::from(math::frames(rules.every).max(1));
        let lying = state.items.iter().filter(|item| item.is_loose()).count();
        if lying >= usize::from(rules.most) || state.spiders.is_empty() {
            return;
        }
        let kind = rules.kind(state.rng.below(rules.sum()));
        // A sword like one that somebody in this match began with.
        let origin = state.rng.below(self.rules.spiders.len());
        let places = &self.rules.place(&state.maps).map.spawns;
        let place = places[state.rng.below(places.len())];
        let at = place + Vec2::Y * 2.5;
        let feel = &self.rules.spiders[origin].0;
        let make = Make { kind, origin, feel, arsenal: &self.rules.arsenal };
        let item = Item::new(make, &mut state.world, None, at, Vec2::X);
        events.push(EventKind::Spawned { item: state.items.len(), at });
        state.items.push(item);
    }

    fn read_inputs(&mut self, inputs: &[Input], events: &mut Vec<EventKind>) {
        let waiting = matches!(self.state.phase, Phase::GetReady { .. });
        for item in &mut self.state.items {
            item.start_frame();
        }
        for i in 0..self.state.players.len() {
            let mut input = inputs.get(i).copied().unwrap_or_default();
            if waiting {
                input = Input {
                    aim: input.aim,
                    buttons: input.buttons & Buttons::LEFT,
                    ..Input::default()
                };
            }
            let Some(spider) = self.state.players[i].spider else { continue };
            if self.state.players[i].gone {
                self.knock_out(spider, None, false, events);
            }
            let State { spiders, world, items, shots, .. } = &mut self.state;
            let pressed = spiders[spider].start_frame(spider, input, world, items, events);
            let arms = Arms { arsenal: &self.rules.arsenal, shots };
            weapons::hands(spider, (&input, pressed), spiders, items, arms, world, events);
        }
    }

    fn step_physics(&mut self, events: &mut Vec<EventKind>) {
        let State { spiders, world, phase, items, shots, maps, .. } = &mut self.state;
        let Place { map, lava } = self.rules.place(maps);
        for (i, spider) in spiders.iter_mut().enumerate() {
            spider.push(i, world, items, lava, events);
        }
        weapons::move_loose(spiders, items, world, events);
        weapons::bring_back(world, items, map);
        let before = Before::new(world, spiders, items);
        world.step(&mut self.scratch);
        weapons::grenade::follow(world, items);
        if matches!(phase, Phase::GetReady { .. }) {
            return;
        }
        weapons::clashes(world, spiders, items, &before, events);
        let shot = weapons::shots(world, spiders, items, shots, events);
        let shot = shot.into_iter().map(|hit| weapons::Hit {
            by: hit.by,
            target: hit.target,
            at: hit.at,
            speed: hit.speed,
            item: usize::MAX,
        });
        let State { spiders, world, items, .. } = &mut self.state;
        let cut = weapons::hits(world, spiders, items, &before, events);
        for hit in cut.into_iter().chain(shot) {
            let weapons::Hit { by, target, at, speed, .. } = hit;
            events.push(EventKind::Hit { by, target, at, speed });
            if self.state.spiders[target].take_hit() {
                self.knock_out(target, Some(by), false, events);
            }
        }
        let State { spiders, world, items, maps, .. } = &mut self.state;
        let (rules, lava) = (&self.rules.arsenal.grenade, &self.rules.place(maps).lava);
        weapons::grenade::stick(world, items, events);
        weapons::grenade::sink(world, spiders, items, lava, events);
        let blasted = weapons::grenade::blasts(world, spiders, items, rules, events);
        // A blast knocks out everybody it reaches at once, whatever the spider's hits.
        for (target, by) in blasted {
            self.knock_out(target, by, false, events);
        }
    }

    fn knock_out(
        &mut self,
        spider: usize,
        by: Option<usize>,
        burnt: bool,
        events: &mut Vec<EventKind>,
    ) {
        let State { spiders, world, items, .. } = &mut self.state;
        if !spiders[spider].limp {
            spiders[spider].go_limp(world, items);
            events.push(EventKind::KnockedOut { spider, by, burnt });
        }
    }

    /// Whoever falls out of a map without a floor is knocked out. In a closed one
    /// this shouldn't happen, but if it does, a spider that nobody can reach must
    /// not keep the round going forever.
    fn remove_escaped(&mut self, events: &mut Vec<EventKind>) {
        for i in 0..self.state.spiders.len() {
            let at = self.state.spiders[i].position(&self.state.world);
            if self.state.world.is_outside(at) {
                self.knock_out(i, None, false, events);
            }
        }
    }

    /// Whoever touches lava gets hotter, and is out when they're as hot as they can
    /// get. That only counts during the fight, so nobody burns after they've won.
    /// Everybody has their turn before the round is decided, so two who burn in the
    /// same frame are out together.
    fn burn(&mut self, events: &mut Vec<EventKind>) {
        for i in 0..self.state.burns.len() {
            let State { spiders, world, burns, maps, .. } = &mut self.state;
            let lava = &self.rules.place(maps).lava;
            let spider = &spiders[i];
            if spider.limp {
                continue;
            }
            let (at, radius) = (spider.position(world), spider.feel.body.radius);
            let depth = lava.depth(at, radius);
            if lava.burn(&mut burns[i], depth) {
                let speed = math::length(spider.velocity(world));
                let at = at + Vec2::Y * (depth - radius);
                events.push(EventKind::TouchedLava { spider: i, at, speed });
            }
            if burns[i].is_out() && self.state.phase == Phase::Fight {
                self.knock_out(i, None, true, events);
            }
        }
    }

    fn decide_round(&mut self, events: &mut Vec<EventKind>) {
        if self.state.phase != Phase::Fight {
            return;
        }
        let State { players, spiders, .. } = &mut self.state;
        let is_standing = |(i, player): (usize, &Player)| {
            let spider = &spiders[player.spider?];
            (!spider.limp).then_some(i)
        };
        let standing: Vec<usize> = players.iter().enumerate().filter_map(is_standing).collect();
        let here = players.iter().filter(|player| !player.gone).count();
        let winner = match self.config.mode.decide(&standing, here, players.len()) {
            None => return,
            Some(Outcome::Won(player)) => Some(player),
            Some(Outcome::Draw) => None,
        };
        events.push(EventKind::RoundOver { winner });
        if let Some(winner) = winner {
            players[winner].wins += 1;
            if players[winner].wins >= self.rules.round.wins_needed {
                self.state.phase = Phase::MatchOver { winner };
                events.push(EventKind::MatchOver { winner });
                return;
            }
        }
        let frames_left = math::frames(self.rules.round.end_delay);
        self.state.phase = Phase::RoundOver { winner, frames_left };
    }
}
