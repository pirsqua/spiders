//! What a script gets to see.
//!
//! Players are only numbers here. Their names come from other people, through a
//! replay or the network, and nothing like that belongs into an answer that a
//! program or an agent reads and acts on.

use super::{Answer, Kind, Table};
use crate::looks::{COLORS, colors_in, head, head_name};
use serde_json::{Map, Value, json};
use sim::{Event, EventKind, Level, Phase, Pool, SpiderView, Vec2, View};
use std::collections::VecDeque;

/// Everything that can happen in a match. `step` can wait for each of them.
pub const EVENTS: [&str; 24] = [
    "round_started",
    "jumped",
    "leapt",
    "landed",
    "web_stuck",
    "web_missed",
    "web_released",
    "touched_lava",
    "clash",
    "hit",
    "knocked_out",
    "round_over",
    "match_over",
    "grabbed",
    "thrown",
    "recalled",
    "broke",
    "armed",
    "stuck",
    "blast",
    "spawned",
    "shot",
    "shot_bounced",
    "shot_ended",
];

/// Events that nobody asks for don't fill the memory.
const MOST_EVENTS: usize = 10_000;

/// One line of JSON. A mistake is an answer like any other.
pub fn line(answer: Answer) -> String {
    let fields = answer.unwrap_or_else(|problem| {
        Map::from_iter([("ok".into(), json!(false)), ("error".into(), json!(problem))])
    });
    Value::Object(fields).to_string()
}

/// The beginning of every good answer. The hash covers the whole match: if two
/// programs have the same one, they're in exactly the same state. It's a text
/// because many languages can't hold a number that big.
pub fn done(table: &impl Table) -> Map<String, Value> {
    let mut answer = Map::from_iter([("ok".into(), json!(true))]);
    if let Some(sim) = table.sim() {
        answer.insert("frame".into(), json!(sim.frame()));
        answer.insert("hash".into(), json!(format!("{:016x}", sim.hash())));
    }
    answer
}

pub fn state(table: &impl Table) -> Map<String, Value> {
    let mut answer = done(table);
    let kind = match table.kind() {
        Kind::Nothing => "none",
        Kind::Script => "script",
        Kind::People => "people",
        Kind::Replay => "replay",
        Kind::Online => "online",
    };
    let mut add = |name: &str, value: Value| answer.insert(name.into(), value);
    add("match", json!(kind));
    let Some(sim) = table.sim() else { return answer };
    let view = sim.view();
    let (phase, frames_left) = match view.phase {
        Phase::GetReady { frames_left } => ("get_ready", Some(frames_left)),
        Phase::Fight => ("fight", None),
        Phase::RoundOver { frames_left, .. } => ("round_over", Some(frames_left)),
        Phase::MatchOver { .. } => ("match_over", None),
    };
    add("paused", json!(table.is_paused()));
    add("seed", json!(sim.config().seed));
    add("map", json!(sim.map_file()));
    add("weapons", json!(sim.config().weapons));
    let modifiers = sim.config().modifiers.iter();
    let modifiers = modifiers.map(|it| (it.modifier.clone(), json!(level_name(it.level))));
    add("modifiers", Value::Object(modifiers.collect()));
    add("wins_needed", json!(sim.wins_needed()));
    add("round", json!(view.round));
    add("phase", json!(phase));
    // Until the next phase, if that's certain.
    add("frames_left", json!(frames_left));
    let (setups, colors) = (&sim.config().players, colors_in(sim.config()));
    let players = view.players.iter().enumerate().map(|(number, player)| {
        let spider = player.spider.and_then(|spider| view.spiders.get(spider));
        json!({
            "player": number,
            "color": COLORS[colors[number]].0,
            "head": head_name(head(number, &setups[number].look.head)),
            "wins": player.wins,
            "gone": player.gone,
            "spider": spider.map(state_of),
        })
    });
    let players: Vec<Value> = players.collect();
    add("players", json!(players));
    let owner = |spider: Option<usize>| {
        spider.and_then(|spider| view.players.iter().position(|it| it.spider == Some(spider)))
    };
    let items = view.items.iter().map(|item| {
        json!({
            "kind": match item.blade.kind {
                sim::ItemKind::Sword => "sword",
                sim::ItemKind::Spear => "spear",
                sim::ItemKind::Pistol => "pistol",
                sim::ItemKind::Shotgun => "shotgun",
                sim::ItemKind::Grenade => "grenade",
            },
            "shots_left": item.blade.shots_left,
            "fuse": item.blade.fuse.map(number),
            "sword_of": item.blade.sword,
            "held_by": owner(item.holder),
            "thrown_by": owner(item.thrown_by),
            "called_by": owner(item.called_by),
            "handle": pair(item.blade.handle),
            "tip": pair(item.blade.tip),
            "velocity": pair(item.velocity),
            "wear": number(item.blade.wear),
            "broken": item.gone,
        })
    });
    add("items", items.collect());
    let shots = view.shots.iter().map(|shot| {
        json!({ "at": pair(shot.at), "velocity": pair(shot.velocity), "by": owner(Some(shot.by)) })
    });
    add("shots", shots.collect());
    if !view.lava.is_empty() {
        let pool = |pool: &Pool| json!({ "at": pair(pool.at), "size": pair(pool.size) });
        add("lava", view.lava.iter().map(pool).collect());
    }
    answer
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Normal => "normal",
        Level::Strong => "strong",
    }
}

fn state_of(spider: &SpiderView) -> Value {
    let grip = spider.grip.map(|(at, out)| json!({ "at": pair(at), "out": pair(out) }));
    json!({
        "at": pair(spider.at),
        "velocity": pair(spider.velocity),
        "aim": pair(spider.aim),
        // Where the legs hold on, and which way is away from that surface.
        "grip": grip,
        // Where the web sticks.
        "web": spider.web.map(pair),
        "web_wait": number(spider.web_wait),
        "blade": { "handle": pair(spider.blade.handle), "tip": pair(spider.blade.tip) },
        // Which of the items it holds, if any.
        "holds": spider.blade.armed.then_some(spider.blade.item),
        "charge": number(spider.blade.charge),
        "hits_left": spider.hits_left,
        // From 0 to 1, and at 1 lava has knocked it out.
        "heat": number(spider.heat),
        "in_lava": spider.burns,
        "down": spider.limp,
    })
}

/// Rounded to millimeters. That's for reading, and the hash is for comparing.
fn number(number: f32) -> Value {
    // Adding 0 turns "minus zero" into zero.
    json!((f64::from(number) * 1000.0).round() / 1000.0 + 0.0)
}

fn pair(at: Vec2) -> Value {
    json!([number(at.x), number(at.y)])
}

/// Who won the match in one of these frames, and when.
pub fn match_winner(events: &[Event]) -> Option<(usize, u32)> {
    events.iter().find_map(|event| match event.kind {
        EventKind::MatchOver { winner } => Some((winner, event.frame)),
        _ => None,
    })
}

/// What happened since a script asked for it the last time.
#[derive(Default)]
pub struct Log {
    events: VecDeque<Value>,
    /// How many are gone because there were too many.
    missed: u32,
}

impl Log {
    /// `view` says which spider is whose, and has to be from the same round.
    pub fn add(&mut self, events: &[Event], view: &View) -> Vec<Value> {
        let new: Vec<Value> = events.iter().map(|it| event(it, view)).collect();
        self.events.extend(new.iter().cloned());
        while self.events.len() > MOST_EVENTS {
            self.events.pop_front();
            self.missed += 1;
        }
        new
    }

    /// Adds everything to an answer, and forgets it.
    pub fn take(&mut self, mut answer: Map<String, Value>) -> Map<String, Value> {
        let Log { events, missed } = std::mem::take(self);
        if missed > 0 {
            answer.insert("missed".into(), json!(missed));
        }
        answer.insert("events".into(), events.into_iter().collect());
        answer
    }
}

fn event(event: &Event, view: &View) -> Value {
    let owner = |spider: usize| view.players.iter().position(|it| it.spider == Some(spider));
    let (name, details) = match event.kind {
        EventKind::RoundStarted { round } => ("round_started", json!({ "round": round })),
        EventKind::Jumped { spider } => ("jumped", json!({ "player": owner(spider) })),
        EventKind::Leapt { spider, power } => {
            ("leapt", json!({ "player": owner(spider), "power": number(power) }))
        }
        EventKind::Landed { spider, speed } => {
            ("landed", json!({ "player": owner(spider), "speed": number(speed) }))
        }
        EventKind::WebStuck { spider, at } => {
            ("web_stuck", json!({ "player": owner(spider), "at": pair(at) }))
        }
        EventKind::WebMissed { spider, .. } => ("web_missed", json!({ "player": owner(spider) })),
        EventKind::WebReleased { spider } => ("web_released", json!({ "player": owner(spider) })),
        EventKind::Clash { spiders, at, speed } => {
            let players = spiders.map(owner);
            ("clash", json!({ "players": players, "at": pair(at), "speed": number(speed) }))
        }
        EventKind::Hit { by, target, at, speed } => {
            let (player, by) = (owner(target), owner(by));
            let speed = number(speed);
            ("hit", json!({ "player": player, "by": by, "at": pair(at), "speed": speed }))
        }
        EventKind::TouchedLava { spider, at, speed } => {
            let speed = number(speed);
            ("touched_lava", json!({ "player": owner(spider), "at": pair(at), "speed": speed }))
        }
        EventKind::KnockedOut { spider, by, burnt } => {
            let by = by.and_then(owner);
            ("knocked_out", json!({ "player": owner(spider), "by": by, "burnt": burnt }))
        }
        EventKind::Grabbed { spider, item } => {
            ("grabbed", json!({ "player": owner(spider), "item": item }))
        }
        EventKind::Thrown { spider, item, at } => {
            ("thrown", json!({ "player": owner(spider), "item": item, "at": pair(at) }))
        }
        EventKind::Recalled { spider, item } => {
            ("recalled", json!({ "player": owner(spider), "item": item }))
        }
        EventKind::Broke { item, at } => ("broke", json!({ "item": item, "at": pair(at) })),
        EventKind::Armed { spider, item } => {
            ("armed", json!({ "player": owner(spider), "item": item }))
        }
        EventKind::Stuck { item, on } => ("stuck", json!({ "item": item, "on": on })),
        EventKind::Blast { item, at, by, .. } => {
            let by = by.and_then(owner);
            ("blast", json!({ "item": item, "at": pair(at), "by": by }))
        }
        EventKind::Spawned { item, at } => ("spawned", json!({ "item": item, "at": pair(at) })),
        EventKind::Shot { spider, at, towards, .. } => {
            ("shot", json!({ "player": owner(spider), "at": pair(at), "towards": pair(towards) }))
        }
        EventKind::ShotBounced { at, off_sword } => {
            ("shot_bounced", json!({ "at": pair(at), "off_sword": off_sword }))
        }
        EventKind::ShotEnded { at } => ("shot_ended", json!({ "at": pair(at) })),
        EventKind::RoundOver { winner } => ("round_over", json!({ "winner": winner })),
        EventKind::MatchOver { winner } => ("match_over", json!({ "winner": winner })),
    };
    let mut answer = json!({ "event": name, "frame": event.frame });
    if let (Some(answer), Value::Object(details)) = (answer.as_object_mut(), details) {
        answer.extend(details);
    }
    answer
}
