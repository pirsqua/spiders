//! Turns a line into a command. Every mistake gets a sentence, also a field
//! that doesn't exist, because that's mostly a typo.

use super::feel::Change;
use super::pad::{Pad, PadButton};
use crate::data::MAP;
use crate::looks;
use serde_json::{Map, Value};
use sim::{AIM_STEPS, Buttons, Input, Level, MOST_WINS, ModifierPick, Vec2, WeaponPicks};
use std::ops::RangeInclusive;
use std::path::PathBuf;

const NAMES: &str = "start, step, pause, resume, input, bot, state, events, screenshot, save, \
    load, replay, save_replay, pad, quit";

/// An hour. Nobody waits longer for one answer.
const MOST_FRAMES: u64 = 60 * 60 * sim::FRAMES_PER_SECOND as u64;
/// How long a step waits for something to happen, if the script doesn't say.
const A_MINUTE: u64 = 60 * sim::FRAMES_PER_SECOND as u64;
/// Far more than any map has room for. The map says how many really fit.
const MOST_PLAYERS: u64 = 100;
/// More gamepads than anybody plugs into one computer.
const MOST_PADS: u64 = 16;

#[derive(Debug, PartialEq)]
pub enum Command {
    Start(Start),
    Step {
        frames: u32,
        until: Option<Until>,
    },
    Pause,
    Resume,
    Input {
        player: usize,
        input: Input,
    },
    Bot {
        player: usize,
    },
    State,
    Events,
    Screenshot {
        path: PathBuf,
    },
    Save {
        slot: String,
    },
    Load {
        slot: String,
    },
    Replay {
        path: PathBuf,
        frame: u32,
    },
    SaveReplay {
        path: PathBuf,
    },
    /// Nothing means that it's pulled out.
    Pad {
        number: usize,
        pad: Option<Pad>,
    },
    Quit,
}

#[derive(Debug, PartialEq)]
pub struct Start {
    pub players: usize,
    pub seed: u64,
    /// More than one means another one each round.
    pub maps: Vec<String>,
    /// The seats that bots get.
    pub bots: Vec<usize>,
    /// Other values than in the feel file, for this match only.
    pub feel: Vec<Change>,
    /// The sword of each seat, like "short", "regular" or "long". Seats that
    /// aren't in the list get the regular one.
    pub swords: Vec<String>,
    /// The color and the head that each seat wishes for. An empty one, or none, is the
    /// seat's own.
    pub colors: Vec<String>,
    pub heads: Vec<String>,
    /// What's switched on, by file name.
    pub modifiers: Vec<ModifierPick>,
    /// Rounds that win the match, if it isn't the number in the feel file.
    pub wins_needed: Option<u32>,
    /// Which weapons appear, and how often.
    pub weapons: WeaponPicks,
}

/// Something to wait for.
#[derive(Debug, PartialEq)]
pub struct Until {
    /// One of `answers::EVENTS`.
    event: String,
    /// Only if it happens to this player.
    player: Option<usize>,
}

impl Until {
    /// Whether this is the one, as `answers::event` writes it.
    pub fn fits(&self, event: &Value) -> bool {
        let is_theirs = |player: usize| {
            let clash = event["players"].as_array();
            event["player"] == player
                || event["winner"] == player
                || clash.is_some_and(|players| players.iter().any(|it| *it == player))
        };
        event["event"] == *self.event && self.player.is_none_or(is_theirs)
    }
}

pub fn read(line: &str) -> Result<Command, String> {
    let value = serde_json::from_str(line).map_err(|error| format!("This isn't JSON: {error}."))?;
    let mut fields = Fields::of(value, "A command")?;
    let name = fields.text("do")?;
    let command = match name.as_str() {
        "start" => Command::Start(read_start(&mut fields)?),
        "step" => read_step(&mut fields)?,
        "pause" => Command::Pause,
        "resume" => Command::Resume,
        "input" => {
            let player = fields.whole("player", 0..=MOST_PLAYERS, None)? as usize;
            let input = fields.take("input").ok_or("\"input\" is missing.")?;
            Command::Input { player, input: read_input(input)? }
        }
        "bot" => Command::Bot { player: fields.whole("player", 0..=MOST_PLAYERS, None)? as usize },
        "state" => Command::State,
        "events" => Command::Events,
        "screenshot" => Command::Screenshot { path: picture_path(fields.text("path")?)? },
        "save" => Command::Save { slot: fields.text("slot")? },
        "load" => Command::Load { slot: fields.text("slot")? },
        "replay" => Command::Replay {
            path: fields.text("path")?.into(),
            frame: fields.whole("frame", 0..=u64::from(u32::MAX), Some(0))? as u32,
        },
        "save_replay" => Command::SaveReplay { path: fields.text("path")?.into() },
        "pad" => read_pad(&mut fields)?,
        "quit" => Command::Quit,
        _ => return Err(format!("There's no command \"{name}\". These exist: {NAMES}.")),
    };
    fields.finish()?;
    Ok(command)
}

fn read_start(fields: &mut Fields) -> Result<Start, String> {
    let players = fields.whole("players", 1..=MOST_PLAYERS, Some(2))? as usize;
    let seed = fields.whole("seed", 0..=u64::MAX, Some(1))?;
    let maps = read_maps(fields)?;
    let mut bots = Vec::new();
    for number in fields.list("bots")? {
        let number = number.as_u64().filter(|number| *number < players as u64);
        let wrong = || format!("\"bots\" is a list of players, from 0 to {}.", players - 1);
        bots.push(number.ok_or_else(wrong)? as usize);
    }
    let mut feel = Vec::new();
    if let Some(value) = fields.take("feel") {
        for (section, values) in Fields::of(value, "\"feel\"")?.0 {
            for (name, value) in Fields::of(values, &format!("\"{section}\" in \"feel\""))?.0 {
                feel.push(Change::new(&section, &name, &value)?);
            }
        }
    }
    let swords = read_names(fields, "swords", "[\"short\", \"regular\", \"long\"]", players)?;
    let colors = read_names(fields, "colors", "[\"violet\", \"mint\"]", players)?;
    let heads = read_names(fields, "heads", "[\"skull\", \"alien\"]", players)?;
    let is_unknown = |name: &&String| !name.is_empty() && looks::color_called(name).is_none();
    if let Some(name) = colors.iter().find(is_unknown) {
        let all: Vec<&str> = looks::COLORS.iter().map(|(color, _)| *color).collect();
        return Err(format!("There's no color \"{name}\". These exist: {}.", all.join(", ")));
    }
    let is_unknown = |name: &&String| !name.is_empty() && !looks::HEADS.contains(&name.as_str());
    if let Some(name) = heads.iter().find(is_unknown) {
        let all = looks::HEADS.join(", ");
        return Err(format!("There's no head \"{name}\". These exist: {all}."));
    }
    let mut modifiers = Vec::new();
    if let Some(value) = fields.take("modifiers") {
        for (modifier, level) in Fields::of(value, "\"modifiers\"")?.0 {
            let level = match level.as_str() {
                Some("normal") => Level::Normal,
                Some("strong") => Level::Strong,
                _ => {
                    return Err(format!("\"{modifier}\" can be \"normal\" or \"strong\"."));
                }
            };
            modifiers.push(ModifierPick { modifier, level });
        }
    }
    // The order in which the menu has them, too.
    modifiers.sort_by(|a, b| a.modifier.cmp(&b.modifier));
    let mut wins_needed = None;
    if fields.has("wins_needed") {
        wins_needed = Some(fields.whole("wins_needed", 1..=u64::from(MOST_WINS), None)? as u32);
    }
    let weapons = read_weapons(fields)?;
    Ok(Start {
        players,
        seed,
        maps,
        bots,
        feel,
        swords,
        colors,
        heads,
        modifiers,
        wins_needed,
        weapons,
    })
}

/// "bridge" for all rounds, or `["bridge", "switchback"]` for another one each round.
fn read_maps(fields: &mut Fields) -> Result<Vec<String>, String> {
    let help = "\"map\" has to be the name of a map, or a list of them";
    match fields.take("map") {
        None => Ok(vec![MAP.into()]),
        Some(Value::String(map)) => Ok(vec![map]),
        Some(maps) => serde_json::from_value(maps).map_err(|_| help.to_string()),
    }
}

/// `{"often": "few", "off": ["pistol"]}`. Both can be left out.
fn read_weapons(fields: &mut Fields) -> Result<WeaponPicks, String> {
    let mut weapons = WeaponPicks::default();
    let Some(value) = fields.take("weapons") else { return Ok(weapons) };
    let mut fields = Fields::of(value, "\"weapons\"")?;
    if let Some(often) = fields.take("often") {
        let help = "\"often\" has to be never, few, normal or many";
        weapons.often = serde_json::from_value(often).map_err(|_| help.to_string())?;
    }
    if let Some(off) = fields.take("off") {
        let help = "\"off\" has to be a list with pistol, shotgun, spear, grenade or blade";
        weapons.off = serde_json::from_value(off).map_err(|_| help.to_string())?;
    }
    fields.finish()?;
    Ok(weapons)
}

/// A list with a name for every seat, or for the first few of them.
fn read_names(
    fields: &mut Fields,
    what: &str,
    example: &str,
    players: usize,
) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for name in fields.list(what)? {
        let wrong = || format!("\"{what}\" is a list of names, like {example}.");
        names.push(name.as_str().ok_or_else(wrong)?.to_string());
    }
    if names.len() > players {
        let count = names.len();
        return Err(format!("\"{what}\" has {count} names, but there are {players} players."));
    }
    Ok(names)
}

fn read_step(fields: &mut Fields) -> Result<Command, String> {
    let until = if fields.has("until") {
        let event = fields.text("until")?;
        if !super::answers::EVENTS.contains(&event.as_str()) {
            let all = super::answers::EVENTS.join(", ");
            return Err(format!("Nothing is called \"{event}\". \"until\" can be: {all}."));
        }
        let player = match fields.has("player") {
            true => Some(fields.whole("player", 0..=MOST_PLAYERS, None)? as usize),
            false => None,
        };
        Some(Until { event, player })
    } else {
        None
    };
    let usual = if until.is_some() { A_MINUTE } else { 1 };
    let frames = fields.whole("frames", 1..=MOST_FRAMES, Some(usual))? as u32;
    Ok(Command::Step { frames, until })
}

/// Whatever this gamepad does, it gets plugged in for it.
fn read_pad(fields: &mut Fields) -> Result<Command, String> {
    let number = fields.whole("pad", 0..=MOST_PADS - 1, None)? as usize;
    if let Some(plugged_in) = fields.take("plugged_in") {
        return match plugged_in {
            Value::Bool(true) => Ok(Command::Pad { number, pad: Some(Pad::default()) }),
            Value::Bool(false) => Ok(Command::Pad { number, pad: None }),
            _ => Err("\"plugged_in\" has to be true or false.".into()),
        };
    }
    let mut hold = Vec::new();
    for name in fields.list("hold")? {
        let button = name.as_str().and_then(PadButton::read);
        hold.push(button.ok_or_else(|| {
            let all: Vec<_> = PadButton::ALL.iter().map(|(name, _)| *name).collect();
            format!("\"hold\" is a list of: {}.", all.join(", "))
        })?);
    }
    let left = fields.pair("left", 1.0)?.unwrap_or(Vec2::ZERO);
    let right = fields.pair("right", 1.0)?.unwrap_or(Vec2::ZERO);
    Ok(Command::Pad { number, pad: Some(Pad { hold, left, right }) })
}

/// Straight up, where a blade and a web go when nobody says anything else. It's
/// the same in the game.
const UP: Vec2 = Vec2::Y;

/// Someone who touches nothing.
pub fn still() -> Input {
    Input::new(Vec2::ZERO, steps(UP), steps(UP), 0)
}

/// What isn't mentioned is at rest.
fn read_input(value: Value) -> Result<Input, String> {
    let mut fields = Fields::of(value, "\"input\"")?;
    let movement = fields.pair("move", 1.0)?.unwrap_or(Vec2::ZERO);
    let aim = fields.pair("aim", 1000.0)?.unwrap_or(UP);
    let web = fields.pair("web", 1000.0)?.unwrap_or(UP);
    if aim == Vec2::ZERO || web == Vec2::ZERO {
        return Err("A direction can't be [0, 0].".into());
    }
    let mut buttons = 0;
    for name in fields.list("hold")? {
        buttons |= match name.as_str() {
            Some("jump") => Buttons::JUMP,
            Some("web") => Buttons::WEB,
            Some("use") => Buttons::USE,
            Some("throw") => Buttons::THROW,
            Some("grab") => Buttons::GRAB,
            _ => return Err("\"hold\" is a list of: jump, web, use, throw, grab.".into()),
        };
    }
    fields.finish()?;
    Ok(Input::new(movement, steps(aim), steps(web), buttons))
}

/// Only the direction counts, so even a very short one is as good as a stick
/// that's pushed all the way.
fn steps(direction: Vec2) -> u16 {
    let longest = direction.x.abs().max(direction.y.abs());
    Input::steps(direction / longest, AIM_STEPS / 4)
}

/// Both programs only write PNG files.
fn picture_path(text: String) -> Result<PathBuf, String> {
    let path = PathBuf::from(text);
    let is_png = path.extension().is_some_and(|it| it.eq_ignore_ascii_case("png"));
    if is_png { Ok(path) } else { Err("The name of a picture has to end in .png.".into()) }
}

/// What's inside the braces. Every field gets taken out, so whatever is still
/// there at the end doesn't belong there.
struct Fields(Map<String, Value>);

impl Fields {
    fn of(value: Value, what: &str) -> Result<Self, String> {
        match value {
            Value::Object(fields) => Ok(Fields(fields)),
            _ => Err(format!("{what} has to be in braces, like {{\"name\": value}}.")),
        }
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    fn take(&mut self, name: &str) -> Option<Value> {
        self.0.shift_remove(name)
    }

    fn text(&mut self, name: &str) -> Result<String, String> {
        match self.take(name) {
            Some(Value::String(text)) if !text.is_empty() => Ok(text),
            Some(_) => Err(format!("\"{name}\" has to be a text in quotes.")),
            None => Err(format!("\"{name}\" is missing.")),
        }
    }

    /// A number without a fraction. `usual` is for when it isn't there.
    fn whole(
        &mut self,
        name: &str,
        range: RangeInclusive<u64>,
        usual: Option<u64>,
    ) -> Result<u64, String> {
        let Some(value) = self.take(name) else {
            return usual.ok_or_else(|| format!("\"{name}\" is missing."));
        };
        let (from, to) = (range.start(), range.end());
        let wrong = || format!("\"{name}\" has to be a whole number from {from} to {to}.");
        value.as_u64().filter(|number| range.contains(number)).ok_or_else(wrong)
    }

    /// Two numbers, x and y, both from `-most` to `most`.
    fn pair(&mut self, name: &str, most: f32) -> Result<Option<Vec2>, String> {
        let Some(value) = self.take(name) else { return Ok(None) };
        let number = |value: &Value| {
            let number = value.as_f64()? as f32;
            (-most..=most).contains(&number).then_some(number)
        };
        let pair = match value.as_array().map(Vec::as_slice) {
            Some([x, y]) => number(x).zip(number(y)),
            _ => None,
        };
        let wrong = || format!("\"{name}\" has to be [x, y], both from -{most} to {most}.");
        pair.map(|(x, y)| Some(Vec2::new(x, y))).ok_or_else(wrong)
    }

    /// Empty if it isn't there.
    fn list(&mut self, name: &str) -> Result<Vec<Value>, String> {
        match self.take(name) {
            Some(Value::Array(list)) => Ok(list),
            Some(_) => Err(format!("\"{name}\" has to be a list in square brackets.")),
            None => Ok(Vec::new()),
        }
    }

    fn finish(self) -> Result<(), String> {
        match self.0.keys().next() {
            Some(name) => Err(format!("\"{name}\" doesn't belong here.")),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_have_usual_values() {
        let start = Start {
            players: 2,
            seed: 1,
            maps: vec![MAP.into()],
            bots: vec![],
            feel: Vec::new(),
            swords: Vec::new(),
            colors: vec![],
            heads: vec![],
            modifiers: Vec::new(),
            wins_needed: None,
            weapons: WeaponPicks::default(),
        };
        assert_eq!(read(r#"{"do":"start"}"#), Ok(Command::Start(start)));
        assert_eq!(read(r#"{"do":"step"}"#), Ok(Command::Step { frames: 1, until: None }));
        let until = Some(Until { event: "landed".into(), player: Some(1) });
        assert_eq!(
            read(r#" {"do":"step", "until":"landed", "player":1} "#),
            Ok(Command::Step { frames: 3600, until })
        );
    }

    #[test]
    fn an_input_is_what_a_gamepad_would_send() {
        let read = |text| match read(text) {
            Ok(Command::Input { player: 1, input }) => input,
            other => panic!("{other:?}"),
        };
        assert_eq!(read(r#"{"do":"input","player":1,"input":{}}"#), still());
        assert_eq!((still().aim, still().web), (256, 256));
        let input = read(
            r#"{"do":"input","player":1,"input":{"move":[1,-1],"aim":[-0.001,0],"web":[0,-900],
                "hold":["web","use"]}}"#,
        );
        assert_eq!((input.move_x, input.move_y), (90, -90));
        assert_eq!((input.aim, input.web), (512, 768));
        assert_eq!(input.buttons, Buttons::WEB | Buttons::USE);
    }

    #[test]
    fn a_pretend_gamepad_holds_things_or_is_gone() {
        let read = |text| read(text).unwrap();
        let pad = Pad { hold: vec![PadButton::A, PadButton::RT], left: -Vec2::X, ..Pad::default() };
        assert_eq!(
            read(r#"{"do":"pad","pad":2,"hold":["a","rt"],"left":[-1,0]}"#),
            Command::Pad { number: 2, pad: Some(pad) }
        );
        let at_rest = Command::Pad { number: 0, pad: Some(Pad::default()) };
        assert_eq!(read(r#"{"do":"pad","pad":0}"#), at_rest);
        assert_eq!(read(r#"{"do":"pad","pad":0,"plugged_in":true}"#), at_rest);
        assert_eq!(
            read(r#"{"do":"pad","pad":0,"plugged_in":false}"#),
            Command::Pad { number: 0, pad: None }
        );
    }

    #[test]
    fn nonsense_gets_a_sentence() {
        let deep = "[".repeat(50_000);
        let cases = [
            ("", "isn't JSON"),
            ("step", "isn't JSON"),
            ("{\"do\":\"state\"", "isn't JSON"),
            (r#"{"do":"state"} {"do":"state"}"#, "isn't JSON"),
            (&deep, "isn't JSON"),
            ("[1]", "in braces"),
            ("{}", "\"do\" is missing"),
            (r#"{"do":7}"#, "text in quotes"),
            (r#"{"do":"dance"}"#, "These exist: start, step"),
            (r#"{"do":"pause","now":true}"#, "\"now\" doesn't belong here"),
            (r#"{"do":"step","frames":0}"#, "from 1 to 216000"),
            (r#"{"do":"step","frames":-5}"#, "from 1 to 216000"),
            (r#"{"do":"step","frames":1.5}"#, "from 1 to 216000"),
            (r#"{"do":"step","frames":"10"}"#, "from 1 to 216000"),
            (r#"{"do":"step","frames":1e999}"#, "isn't JSON"),
            (r#"{"do":"step","frames":99999999999999999999999}"#, "from 1 to 216000"),
            (r#"{"do":"step","until":"lunch"}"#, "\"until\" can be: round_started"),
            (r#"{"do":"step","player":1}"#, "\"player\" doesn't belong here"),
            (r#"{"do":"start","players":0}"#, "from 1 to 100"),
            (r#"{"do":"start","seed":-1}"#, "whole number"),
            (r#"{"do":"start","bots":[2]}"#, "from 0 to 1"),
            (r#"{"do":"start","bots":1}"#, "has to be a list"),
            (r#"{"do":"start","feel":{"web":5}}"#, "\"web\" in \"feel\" has to be in braces"),
            (r#"{"do":"start","feel":{"web":{"pull":"a"}}}"#, "number, true or false"),
            (r#"{"do":"input","input":{}}"#, "\"player\" is missing"),
            (r#"{"do":"input","player":0}"#, "\"input\" is missing"),
            (r#"{"do":"input","player":0,"input":{"move":[2,0]}}"#, "from -1 to 1"),
            (r#"{"do":"input","player":0,"input":{"aim":[1]}}"#, "[x, y]"),
            (r#"{"do":"input","player":0,"input":{"aim":[1,1e300]}}"#, "from -1000 to 1000"),
            (r#"{"do":"input","player":0,"input":{"aim":[0,0]}}"#, "can't be [0, 0]"),
            (r#"{"do":"input","player":0,"input":{"hold":["fly"]}}"#, "a list of: jump"),
            (r#"{"do":"input","player":0,"input":{"jump":true}}"#, "doesn't belong here"),
            (r#"{"do":"screenshot","path":"feel.toml"}"#, "end in .png"),
            (r#"{"do":"screenshot","path":""}"#, "text in quotes"),
            (r#"{"do":"save"}"#, "\"slot\" is missing"),
            (r#"{"do":"replay","path":"x","frame":-1}"#, "whole number"),
            (r#"{"do":"pad"}"#, "\"pad\" is missing"),
            (r#"{"do":"pad","pad":16}"#, "from 0 to 15"),
            (r#"{"do":"pad","pad":0,"hold":["jump"]}"#, "a list of: a, b, x"),
            (r#"{"do":"pad","pad":0,"left":[2,0]}"#, "from -1 to 1"),
            (r#"{"do":"pad","pad":0,"plugged_in":1}"#, "true or false"),
            (r#"{"do":"pad","pad":0,"plugged_in":false,"hold":["a"]}"#, "doesn't belong here"),
        ];
        for (line, part) in cases {
            let problem = read(line).unwrap_err();
            assert!(problem.contains(part), "{line}: {problem}");
        }
    }
}
