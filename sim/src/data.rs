//! Data files, turned into typed values.
//!
//! The sim never opens a file. Whoever runs it reads the files and passes the
//! text in. A mistake in a file gives an error that names the file, the line
//! where possible, and the field.

use crate::Vec2;
use crate::modifiers::Modifier;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use toml::Table;

/// Everything read from the `data` folder.
#[derive(Clone, Debug, Serialize)]
pub struct GameData {
    pub round: RoundRules,
    /// By file name without `.toml`, like `basic`. The same goes for the rest.
    pub spiders: BTreeMap<String, SpiderType>,
    pub weapons: BTreeMap<String, WeaponType>,
    pub maps: BTreeMap<String, Map>,
    /// What lava does, from `[lava]` in the feel file. Feel files from before there
    /// was any don't have it, and without it their hash stays what it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lava: Option<LavaRules>,
    /// The pistol, from `[pistol]` in the feel file. The same for everybody, like
    /// lava, because it changes hands.
    pub pistol: GunRules,
    /// The shotgun, from `[shotgun]`, the same for everybody too.
    pub shotgun: GunRules,
    /// The grenade, from `[grenade]`, the same for everybody too.
    pub grenade: GrenadeRules,
    /// The spear, from `[spear]`: changes to `[blade]`, like a sword's, but the same
    /// for everybody.
    pub spear: BladeFeel,
    /// When weapons appear around the map, from `[spawns]`.
    pub spawns: SpawnRules,
    /// What can be switched on for a match. Data from before there were any has the
    /// same hash as then.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub modifiers: BTreeMap<String, Modifier>,
    /// How the camera moves, from `[camera]` in the feel file. The sim never uses
    /// it, and it doesn't count for the hash, because a camera can't change a
    /// match. So everyone may have their own.
    #[serde(skip)]
    pub camera: CameraFeel,
    /// The lines and dots that show where a weapon points, from `[aim]`. Only a
    /// picture, so everyone may have their own.
    #[serde(skip)]
    pub aim: AimFeel,
    /// How loud everything is, in the client. Like the camera, everyone may have
    /// their own.
    #[serde(skip)]
    pub sound: SoundFeel,
    /// How the last knockout of a match comes back in slow motion, from
    /// `[last_knockout]`. That's only a picture too, so everyone may have their own.
    #[serde(skip)]
    pub last_knockout: LastKnockoutFeel,
    /// The paint that a knockout leaves on the platforms, from `[paint]`. Another picture.
    #[serde(skip)]
    pub paint: PaintFeel,
    /// The files that all of this comes from, for replays. They don't count for
    /// the hash, because comments and spaces don't change a match.
    #[serde(skip)]
    pub files: DataFiles,
}

/// Data files as text: each with its path inside the `data` folder, with
/// forward slashes.
pub type DataFiles = Vec<(String, String)>;

/// How one spider feels to play. Each spider in a match has its own copy, so
/// one can be heavier or have a longer web than another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feel {
    pub body: BodyFeel,
    pub crawl: CrawlFeel,
    pub jump: JumpFeel,
    pub air: AirFeel,
    pub web: WebFeel,
    pub hands: HandsFeel,
    pub blade: BladeFeel,
}

// What each value means is explained in data/feel.toml, next to its number.

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyFeel {
    pub radius: f32,
    pub weight: f32,
    pub gravity: f32,
    pub max_speed: f32,
    pub hits: u8,
    pub hit_grace: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrawlFeel {
    pub speed: f32,
    pub accel: f32,
    pub slide_drag: f32,
    pub reach: f32,
    pub let_go: f32,
    pub ride: f32,
    pub grip: f32,
    pub grip_damp: f32,
    pub grip_max: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JumpFeel {
    pub speed: f32,
    pub tilt: f32,
    pub keep: f32,
    pub regrip: f32,
    pub late: f32,
    pub early: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirFeel {
    pub accel: f32,
    pub speed: f32,
    pub plunge: f32,
    pub plunge_speed: f32,
    pub dive: f32,
    pub drag: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebFeel {
    pub max_length: f32,
    pub min_length: f32,
    pub tug: f32,
    pub pull: f32,
    pub whip: f32,
    pub whip_time: f32,
    pub pull_speed: f32,
    pub catch: f32,
    pub arrive: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub stretch: f32,
    pub swing: f32,
    pub least: f32,
    pub wait: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BladeFeel {
    pub length: f32,
    pub width: f32,
    pub hold: f32,
    pub weight: f32,
    pub turn_speed: f32,
    pub turn_snap: f32,
    pub strength: f32,
    pub bounce: f32,
    pub hits_walls: bool,
    pub clash_push: f32,
    pub clash_min: f32,
    pub knockout_speed: f32,
    pub charge_time: f32,
    pub charge_length: f32,
    pub snap_time: f32,
    pub leap: f32,
    pub throw_speed: f32,
    pub throw_spin: f32,
    pub throw_time: f32,
    pub fall: f32,
    pub wear_clash: f32,
    pub wear_hit: f32,
    pub breaks: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandsFeel {
    pub grab_reach: f32,
    pub recall_speed: f32,
}

/// A gun: the pistol or the shotgun. Its first values say how it's held and turned,
/// like a sword's, and the rest how it shoots. What each one means is in
/// data/feel.toml.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GunRules {
    pub length: f32,
    pub width: f32,
    pub hold: f32,
    pub weight: f32,
    pub turn_speed: f32,
    pub turn_snap: f32,
    pub strength: f32,
    pub shots: u8,
    pub wait: f32,
    pub speed: f32,
    pub range: f32,
    pub kick: f32,
    pub bounces: u8,
    /// How many shots fly out at once, spread evenly over `spread` degrees.
    pub pellets: u8,
    pub spread: f32,
}

/// The grenade. Its first values say how it's held, like a sword's, and the rest
/// how it blows up. What each one means is in data/feel.toml.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrenadeRules {
    pub length: f32,
    pub width: f32,
    pub hold: f32,
    pub weight: f32,
    pub turn_speed: f32,
    pub turn_snap: f32,
    pub strength: f32,
    pub bounce: f32,
    pub throw_speed: f32,
    pub throw_spin: f32,
    pub fuse: f32,
    pub reach: f32,
    pub push: f32,
    pub push_speed: f32,
    pub chain: f32,
}

/// The weapons that are the same for everybody, as the rules of a match keep them.
#[derive(Clone, Debug, PartialEq)]
pub struct Arsenal {
    pub pistol: GunRules,
    pub shotgun: GunRules,
    pub spear: BladeFeel,
    pub grenade: GrenadeRules,
}

/// Weapons that appear around the map during a round.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnRules {
    pub first: f32,
    pub every: f32,
    pub most: u8,
    /// The same three for a match with few or many of them. Feel files from before
    /// anybody could pick that have neither, and without them their hash stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub few: Option<Pace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub many: Option<Pace>,
    pub pistols: u8,
    pub shotguns: u8,
    pub grenades: u8,
    pub spears: u8,
    pub swords: u8,
}

/// How quickly weapons appear.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pace {
    pub first: f32,
    pub every: f32,
    pub most: u8,
}

/// The rules of a match, from `[round]` in the feel file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundRules {
    pub wins_needed: u32,
    pub start_delay: f32,
    pub end_delay: f32,
}

/// What lava does to whoever touches it. It's the same for every spider.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LavaRules {
    pub burns_out: f32,
    pub cools: f32,
    pub float: f32,
    pub damp: f32,
    pub wade: f32,
}

/// How the camera follows the fight. Only the client uses it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraFeel {
    pub closest: f32,
    pub air: f32,
    pub swing: f32,
    pub ahead: f32,
    pub fast: f32,
    pub wider: f32,
    pub closer: f32,
    pub wait: f32,
    pub rest: f32,
    pub calm: f32,
}

/// For a feel file without a `[camera]`, like the ones in older replays.
impl Default for CameraFeel {
    fn default() -> Self {
        CameraFeel {
            closest: 13.0,
            air: 0.6,
            swing: 0.85,
            ahead: 0.5,
            fast: 8.0,
            wider: 0.2,
            closer: 0.4,
            rest: 0.1,
            wait: 0.5,
            calm: 1.2,
        }
    }
}

/// The lines and dots that show where a weapon points. Only the client uses it.
#[derive(Copy, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AimFeel {
    /// How far each weapon's line goes until it has faded away, in meters.
    pub pistol: f32,
    pub shotgun: f32,
    pub grenade: f32,
    pub spear: f32,
    pub bright: f32,
    pub thick: f32,
    /// From the tip of a sword to its dot, in meters.
    pub sword: f32,
    pub dot: f32,
}

/// For a feel file without an `[aim]`, like the ones in older replays.
impl Default for AimFeel {
    fn default() -> Self {
        AimFeel {
            pistol: 12.6,
            shotgun: 12.0,
            grenade: 7.2,
            spear: 9.0,
            bright: 1.0,
            thick: 0.06,
            sword: 0.9,
            dot: 0.2,
        }
    }
}

/// How the last knockout of a match comes back in slow motion. Only the client
/// uses it.
#[derive(Copy, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastKnockoutFeel {
    pub after: f32,
    pub before: f32,
    pub rest: f32,
    pub speed: f32,
    pub blow: f32,
    pub closeup: f32,
    pub around: f32,
    pub sound: f32,
}

/// For a feel file without a `[last_knockout]`, like the ones in older replays.
impl Default for LastKnockoutFeel {
    fn default() -> Self {
        LastKnockoutFeel {
            after: 3.0,
            before: 0.8,
            rest: 0.4,
            speed: 0.45,
            blow: 0.12,
            closeup: 9.0,
            around: 1.0,
            sound: -8.0,
        }
    }
}

/// The paint that a knockout leaves on the platforms around it. Only the client uses it.
#[derive(Copy, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaintFeel {
    pub patches: f32,
    pub size: f32,
    pub spray: f32,
    pub bright: f32,
}

/// For a feel file without a `[paint]`, like the ones in older replays.
impl Default for PaintFeel {
    fn default() -> Self {
        PaintFeel { patches: 7.0, size: 1.5, spray: 22.0, bright: 0.7 }
    }
}

/// How loud each kind of sound is, in decibels. Only the client uses it.
#[derive(Copy, Clone, Debug, PartialEq, Deserialize)]
// Feel files from before there was lava don't have all of these.
#[serde(deny_unknown_fields, default)]
pub struct SoundFeel {
    /// How loud everything is together.
    pub all: f32,
    pub knockout: f32,
    pub fall: f32,
    pub hit: f32,
    pub clash: f32,
    pub ring: f32,
    pub scrape: f32,
    pub swing: f32,
    pub leap: f32,
    pub charge: f32,
    pub charged: f32,
    pub jump: f32,
    pub land: f32,
    pub rush: f32,
    pub ready: f32,
    pub go: f32,
    pub round_won: f32,
    pub nobody_wins: f32,
    pub match_won: f32,
    pub firework: f32,
    pub menu: f32,
    pub join: f32,
    pub hiss: f32,
    pub burnt: f32,
    pub bubbles: f32,
    pub shot: f32,
    pub blast: f32,
    pub boom: f32,
    pub fuse: f32,
    pub armed: f32,
    pub throw: f32,
    pub grab: f32,
    pub recall: f32,
    pub appear: f32,
    pub ricochet: f32,
    pub wind: f32,
    pub step_back: f32,
    pub step_aside: f32,
    pub behind_menu: f32,
    pub hum: HumFeel,
    // Webs are silent. These three are only here because the feel files in older
    // replays still have them.
    pub web: f32,
    pub web_miss: f32,
    pub web_release: f32,
}

/// For a feel file without a `[sound]`, like the ones in older replays.
impl Default for SoundFeel {
    fn default() -> Self {
        SoundFeel {
            all: -9.0,
            knockout: 0.0,
            fall: -4.0,
            hit: -3.0,
            clash: -2.0,
            ring: -12.0,
            scrape: -13.0,
            swing: -14.0,
            leap: -7.0,
            charge: -16.0,
            charged: -14.0,
            jump: -15.0,
            land: -12.0,
            rush: -25.0,
            ready: -11.0,
            go: -9.5,
            round_won: -8.0,
            nobody_wins: -8.0,
            match_won: -6.0,
            firework: -11.0,
            menu: -14.0,
            join: -12.0,
            hiss: -9.0,
            burnt: -1.0,
            bubbles: -24.0,
            shot: -6.0,
            blast: -3.0,
            boom: -1.0,
            fuse: -17.0,
            armed: -14.0,
            throw: -15.0,
            grab: -18.0,
            recall: -18.0,
            appear: -19.0,
            ricochet: -13.0,
            wind: -34.0,
            step_back: -9.0,
            step_aside: -8.0,
            behind_menu: -14.0,
            hum: HumFeel::default(),
            web: -60.0,
            web_miss: -60.0,
            web_release: -60.0,
        }
    }
}

/// What a blade hums like. Only the client uses it.
#[derive(Copy, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HumFeel {
    /// How loud it is while the blade is still, in decibels like the others.
    pub rest: f32,
    /// How deep the regular sword hums at rest, in turns per second.
    pub note: f32,
    /// How many half steps higher the short sword is, and the long one.
    pub short: f32,
    pub long: f32,
    /// How far it drifts up and down by itself, in half steps.
    pub beat: f32,
    /// How many half steps a swing goes up, and how many more while the blade comes
    /// than while it goes.
    pub rise: f32,
    pub lean: f32,
    /// How far up its overtones reach, at rest and in the fastest swing.
    pub closed: f32,
    pub open: f32,
    /// How much of it is electricity and not a motor.
    pub buzz: f32,
    /// How much air a swing moves.
    pub air: f32,
    /// Seconds from one woosh to the next while a blade goes around as fast as it can.
    pub turn: f32,
    /// How many half steps higher or lower each of them is, at random.
    pub vary: f32,
    /// How far the hum steps back between them, from 0 to 1.
    pub pulse: f32,
    // Nothing uses these anymore. They were for a hum without recordings, and the feel
    // files in older replays still have them.
    pub second: f32,
    pub vowel: f32,
    pub growl: f32,
    pub flutter: f32,
}

impl Default for HumFeel {
    fn default() -> Self {
        HumFeel {
            rest: -29.0,
            note: 84.0,
            short: 5.0,
            long: -5.0,
            beat: 0.25,
            rise: 1.0,
            lean: 1.0,
            closed: 420.0,
            open: 760.0,
            buzz: 0.6,
            air: 0.6,
            turn: 0.26,
            vary: 2.5,
            pulse: 0.6,
            second: 7.0,
            vowel: 0.0,
            growl: 0.1,
            flutter: 14.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpiderType {
    pub name: String,
    /// The weapon it starts with, by file name.
    pub weapon: String,
    /// Which sword from the feel file it holds: "regular", or the name of a
    /// `[sword.NAME]` section. Its values are in `feel` already, so this is only
    /// for the drawing and doesn't count for the hash.
    #[serde(skip)]
    pub sword: String,
    /// What to say about that sword to somebody who picks one, in two or three
    /// words. It's for the menu only, so it doesn't count for the hash either.
    #[serde(skip)]
    pub good_at: String,
    pub body_color: String,
    pub eye_color: String,
    /// The feel file with this spider's own changes on top.
    pub feel: Feel,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeaponKind {
    Blade,
    Pistol,
    Shotgun,
    Spear,
    Grenade,
}

impl WeaponKind {
    /// All there are, in the order in which a menu shows them.
    pub const ALL: [WeaponKind; 5] = [
        WeaponKind::Pistol,
        WeaponKind::Shotgun,
        WeaponKind::Spear,
        WeaponKind::Grenade,
        WeaponKind::Blade,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponType {
    pub name: String,
    pub kind: WeaponKind,
    pub held: String,
    pub picture: String,
    pub sound: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Map {
    pub name: String,
    /// What the menu used to say about a map. Nothing shows it anymore, but maps in older
    /// replays have it. It doesn't count for the hash.
    #[serde(default, skip_serializing)]
    pub good_for: String,
    /// What's behind the fight and which colors the lamps have, by a name that the
    /// drawing knows. The sim never looks at it, and it doesn't count for the hash.
    #[serde(default, skip_serializing)]
    pub look: String,
    /// Width and height of the open space, centered on 0, 0.
    pub room: Vec2,
    #[serde(default)]
    pub floor: Floor,
    pub spawns: Vec<Vec2>,
    #[serde(default, rename = "solid")]
    pub solids: Vec<Solid>,
    /// Older maps have none, and then their hash stays what it was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lava: Vec<Pool>,
    /// Ways through the rock. To the sim they're just open space between solids, so
    /// this is only for the drawing, too.
    #[serde(default, skip_serializing, rename = "tunnel")]
    pub tunnels: Vec<Tunnel>,
}

/// A way through the rock, as the line along its middle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tunnel {
    /// From wall to wall, in meters.
    pub width: f32,
    /// Its two ends are where it opens.
    pub line: Vec<Vec2>,
}

/// What's at the bottom of the room.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Floor {
    /// A wall like the other three.
    #[default]
    Solid,
    /// Nothing. Whoever falls out there is knocked out.
    Open,
}

/// A box that nothing passes through.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Solid {
    /// Its middle.
    pub at: Vec2,
    /// Full width and height.
    pub size: Vec2,
    /// In degrees, counterclockwise.
    #[serde(default)]
    pub angle: f32,
}

/// A pool of lava. Its top is the surface, and the other three sides belong inside
/// of solids, because nothing holds it back there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pool {
    /// Its middle.
    pub at: Vec2,
    /// Full width and height.
    pub size: Vec2,
}

/// What's wrong in which data file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataError {
    pub file: String,
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}, line {line}: {}", self.file, self.message),
            None => write!(f, "{}: {}", self.file, self.message),
        }
    }
}

impl core::error::Error for DataError {}

impl DataError {
    pub(crate) fn new(file: &str, message: impl ToString) -> Self {
        DataError { file: file.to_string(), line: None, message: message.to_string() }
    }
}

impl GameData {
    /// Reads all data files at once. Each entry is a path inside the `data`
    /// folder, with forward slashes, and the text of that file.
    pub fn from_files<P: AsRef<str>, T: AsRef<str>>(files: &[(P, T)]) -> Result<Self, DataError> {
        let feel_file = files
            .iter()
            .find(|(path, _)| path.as_ref() == "feel.toml")
            .ok_or_else(|| DataError::new("feel.toml", "this file is missing"))?;
        let file = read_feel_file(feel_file.1.as_ref())?;
        let FeelFile { feel, swords, round, lava, pistol, shotgun, spear, spawns, .. } = file;
        let grenade = file.grenade;
        let (camera, sound) = (file.camera, file.sound);
        let (aim, last_knockout, paint) = (file.aim, file.last_knockout, file.paint);

        let mut data = GameData {
            round,
            spiders: BTreeMap::new(),
            weapons: BTreeMap::new(),
            maps: BTreeMap::new(),
            lava,
            pistol,
            shotgun,
            grenade,
            spear,
            spawns,
            modifiers: BTreeMap::new(),
            camera,
            aim,
            sound,
            last_knockout,
            paint,
            files: alloc::vec![("feel.toml".into(), feel_file.1.as_ref().into())],
        };
        for (path, text) in files {
            let (path, text) = (path.as_ref(), text.as_ref());
            let Some((folder, file)) = path.split_once('/') else { continue };
            let Some(name) = file.strip_suffix(".toml") else { continue };
            let name = name.to_string();
            match folder {
                "spiders" => {
                    data.spiders.insert(name, read_spider(path, text, &feel, &swords)?);
                }
                "weapons" => {
                    data.weapons.insert(name, read(path, text)?);
                }
                "maps" => {
                    data.maps.insert(name, read_map(path, text)?);
                }
                "modifiers" => {
                    data.modifiers.insert(name, Modifier::read(path, text)?);
                }
                _ => continue,
            }
            data.files.push((path.into(), text.into()));
        }
        for (name, spider) in &data.spiders {
            if !data.weapons.contains_key(&spider.weapon) {
                let file = format!("spiders/{name}.toml");
                let message = format!("there's no weapon called \"{}\"", spider.weapon);
                return Err(DataError::new(&file, message));
            }
            // Each one has to work with every sword, on both levels.
            for (name, modifier) in &data.modifiers {
                modifier.check(&format!("modifiers/{name}.toml"), &spider.feel)?;
            }
        }
        if data.lava.is_none()
            && let Some((name, _)) = data.maps.iter().find(|(_, map)| !map.lava.is_empty())
        {
            let message = format!("[lava] is missing, but maps/{name}.toml has some");
            return Err(DataError::new("feel.toml", message));
        }
        Ok(data)
    }

    /// Two machines with the same number here play by the same data.
    pub fn hash(&self) -> u64 {
        crate::hash::hash_of(self)
    }
}

/// Turns text into a typed value. Wrong types, missing fields and names that
/// don't exist are all errors.
pub(crate) fn read<T: DeserializeOwned>(file: &str, text: &str) -> Result<T, DataError> {
    toml::from_str(text).map_err(|error| DataError {
        file: file.to_string(),
        line: error.span().map(|span| text[..span.start].matches('\n').count() + 1),
        message: error.message().to_string(),
    })
}

/// The sword that a spider holds when its file names none.
pub const REGULAR_SWORD: &str = "regular";

/// What the feel file says.
struct FeelFile {
    /// Still as a table, so that spiders can put changes on top.
    feel: Table,
    /// The other swords, each as changes to `[blade]`, by name.
    swords: Table,
    round: RoundRules,
    lava: Option<LavaRules>,
    pistol: GunRules,
    shotgun: GunRules,
    grenade: GrenadeRules,
    spear: BladeFeel,
    spawns: SpawnRules,
    camera: CameraFeel,
    aim: AimFeel,
    sound: SoundFeel,
    last_knockout: LastKnockoutFeel,
    paint: PaintFeel,
}

fn read_feel_file(text: &str) -> Result<FeelFile, DataError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Sections {
        body: BodyFeel,
        crawl: CrawlFeel,
        jump: JumpFeel,
        air: AirFeel,
        web: WebFeel,
        hands: HandsFeel,
        blade: BladeFeel,
        round: RoundRules,
        #[serde(default)]
        lava: Option<LavaRules>,
        pistol: GunRules,
        shotgun: GunRules,
        grenade: GrenadeRules,
        spear: Table,
        spawns: SpawnRules,
        #[serde(default)]
        camera: CameraFeel,
        #[serde(default)]
        aim: AimFeel,
        #[serde(default)]
        sound: SoundFeel,
        #[serde(default)]
        last_knockout: LastKnockoutFeel,
        #[serde(default)]
        paint: PaintFeel,
        // Older feel files have none.
        #[serde(default)]
        sword: Table,
    }
    const FILE: &str = "feel.toml";
    // Reading it straight from the text first gives errors with line numbers.
    let sections: Sections = read(FILE, text)?;
    let Sections { body, crawl, jump, air, web, hands, blade, round, sword, .. } = sections;
    let Sections { lava, pistol, shotgun, spear, spawns, camera, sound, .. } = sections;
    let (last_knockout, grenade) = (sections.last_knockout, sections.grenade);
    let (aim, paint) = (sections.aim, sections.paint);
    let feel = Feel { body, crawl, jump, air, web, hands, blade };
    check_feel(FILE, &feel)?;
    if round.wins_needed == 0 {
        return Err(DataError::new(FILE, "[round] wins_needed must be at least 1"));
    }
    check_range(FILE, "round", "start_delay", round.start_delay, 0.0, 60.0)?;
    check_range(FILE, "round", "end_delay", round.end_delay, 0.0, 60.0)?;
    if let Some(lava) = &lava {
        check_range(FILE, "lava", "burns_out", lava.burns_out, 0.0, 60.0)?;
        check_range(FILE, "lava", "cools", lava.cools, 0.0, 60.0)?;
        check_range(FILE, "lava", "float", lava.float, 0.0, 5_000.0)?;
        check_range(FILE, "lava", "damp", lava.damp, 0.0, 100.0)?;
        check_range(FILE, "lava", "wade", lava.wade, 0.0, 10.0)?;
    }
    check_gun(FILE, "pistol", &pistol)?;
    check_gun(FILE, "shotgun", &shotgun)?;
    check_grenade(FILE, &grenade)?;
    let SpawnRules { first, every, most, pistols, shotguns, grenades, spears, swords, .. } =
        &spawns;
    let normal = Pace { first: *first, every: *every, most: *most };
    let paces = [("spawns.few", &spawns.few), ("spawns.many", &spawns.many)];
    let paces = paces.into_iter().filter_map(|(name, pace)| Some((name, pace.as_ref()?)));
    for (section, Pace { first, every, most }) in paces.chain([("spawns", &normal)]) {
        check_range(FILE, section, "first", *first, 0.0, 600.0)?;
        check_range(FILE, section, "every", *every, 0.1, 600.0)?;
        check_range(FILE, section, "most", f32::from(*most), 0.0, 20.0)?;
    }
    let kinds = [*pistols, *shotguns, *grenades, *spears, *swords];
    if *most > 0 && kinds.iter().all(|it| *it == 0) {
        let message = "[spawns] needs pistols, shotguns, grenades, spears or swords above 0";
        return Err(DataError::new(FILE, message));
    }
    check_camera(FILE, &camera)?;
    check_aim(FILE, &aim)?;
    check_sound(FILE, &sound)?;
    check_last_knockout(FILE, &last_knockout)?;
    check_paint(FILE, &paint)?;

    let mut table: Table = read(FILE, text)?;
    // A spider can't have its own rules, its own camera or its own loudness.
    let sections = ["round", "lava", "pistol", "shotgun", "grenade", "spear", "spawns"];
    let pictures = ["camera", "aim", "sound", "last_knockout", "paint", "sword"];
    for section in sections.into_iter().chain(pictures) {
        table.remove(section);
    }
    // Every sword has to work, also when no spider holds it yet.
    for name in sword.keys() {
        if name == REGULAR_SWORD {
            let message =
                format!("[sword.{REGULAR_SWORD}] is [blade], so it can't have its own section");
            return Err(DataError::new(FILE, message));
        }
        let mut changes = Table::new();
        changes.insert("blade".into(), sword[name].clone());
        let feel = changed(FILE, &table, &changes, &format!("[sword.{name}]"))?;
        check_feel(&format!("{FILE}, [sword.{name}]"), &feel)?;
    }
    let mut changes = Table::new();
    changes.insert("blade".into(), toml::Value::Table(spear));
    let spear = changed(FILE, &table, &changes, "[spear]")?;
    check_feel(&format!("{FILE}, [spear]"), &spear)?;
    Ok(FeelFile {
        feel: table,
        swords: sword,
        round,
        lava,
        pistol,
        shotgun,
        grenade,
        spear: spear.blade,
        spawns,
        camera,
        aim,
        sound,
        last_knockout,
        paint,
    })
}

/// `base` with the sections in `changes` on top. Each change has to name a
/// value that's there already, so that a typo is an error.
fn changed(file: &str, base: &Table, changes: &Table, what: &str) -> Result<Feel, DataError> {
    let merged = merged(file, base, changes)?;
    merged.try_into().map_err(|error: toml::de::Error| {
        DataError::new(file, format!("{what} {}", error.message()))
    })
}

fn merged(file: &str, base: &Table, changes: &Table) -> Result<Table, DataError> {
    let mut merged = base.clone();
    for (section, changes) in changes {
        let target = merged.get_mut(section).and_then(|value| value.as_table_mut());
        let (Some(target), Some(changes)) = (target, changes.as_table()) else {
            return Err(DataError::new(file, format!("feel.toml has no section [{section}]")));
        };
        for (name, value) in changes {
            if target.insert(name.clone(), value.clone()).is_none() {
                let message = format!("feel.toml has no \"{name}\" in [{section}]");
                return Err(DataError::new(file, message));
            }
        }
    }
    Ok(merged)
}

fn read_spider(
    file: &str,
    text: &str,
    base: &Table,
    swords: &Table,
) -> Result<SpiderType, DataError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct SpiderFile {
        name: String,
        weapon: String,
        #[serde(default)]
        sword: Option<String>,
        #[serde(default)]
        good_at: String,
        body_color: String,
        eye_color: String,
        #[serde(default)]
        feel: Table,
    }
    let spider: SpiderFile = read(file, text)?;
    let sword = spider.sword.clone().unwrap_or_else(|| REGULAR_SWORD.into());

    // First the sword, then whatever is this spider's own. Match modifiers come on
    // top of that, but only once a match begins (`modifiers.rs`).
    let mut base = base.clone();
    if sword != REGULAR_SWORD {
        let Some(changes) = swords.get(&sword) else {
            return Err(DataError::new(file, format!("feel.toml has no [sword.{sword}]")));
        };
        let mut on_top = Table::new();
        on_top.insert("blade".into(), changes.clone());
        base = merged(file, &base, &on_top)?;
    }
    let feel = changed(file, &base, &spider.feel, "[feel]")?;
    check_feel(file, &feel)?;

    let SpiderFile { name, weapon, good_at, body_color, eye_color, .. } = spider;
    Ok(SpiderType { name, weapon, sword, good_at, body_color, eye_color, feel })
}

fn read_map(file: &str, text: &str) -> Result<Map, DataError> {
    let map: Map = read(file, text)?;
    let positive = |v: Vec2| v.is_finite() && v.x > 0.0 && v.y > 0.0;
    if !positive(map.room) || map.room.x > 1000.0 || map.room.y > 1000.0 {
        return Err(DataError::new(file, "room must be a width and a height up to 1000"));
    }
    if map.spawns.is_empty() {
        return Err(DataError::new(file, "spawns needs at least one place"));
    }
    for (i, spawn) in map.spawns.iter().enumerate() {
        let inside = spawn.abs().cmplt(map.room / 2.0).all();
        if !inside {
            let message = format!("spawn number {} is outside the room", i + 1);
            return Err(DataError::new(file, message));
        }
    }
    for (i, solid) in map.solids.iter().enumerate() {
        if !positive(solid.size) || !solid.at.is_finite() || !solid.angle.is_finite() {
            let message = format!("solid number {} needs a place and a size above 0", i + 1);
            return Err(DataError::new(file, message));
        }
    }
    for (i, pool) in map.lava.iter().enumerate() {
        if !positive(pool.size) || !pool.at.is_finite() {
            let message = format!("lava number {} needs a place and a size above 0", i + 1);
            return Err(DataError::new(file, message));
        }
        // Nobody should burn before they can move.
        let is_in_it = |spawn: &Vec2| pool.depth(*spawn - Vec2::Y) > 0.0;
        if let Some(spawn) = map.spawns.iter().position(is_in_it) {
            let message = format!("spawn number {} is in lava number {}", spawn + 1, i + 1);
            return Err(DataError::new(file, message));
        }
    }
    for (i, tunnel) in map.tunnels.iter().enumerate() {
        let is_line = tunnel.line.len() >= 2 && tunnel.line.iter().all(|at| at.is_finite());
        if !is_line || !tunnel.width.is_finite() || tunnel.width <= 0.0 {
            let message = format!("tunnel number {} needs a width and at least two points", i + 1);
            return Err(DataError::new(file, message));
        }
    }
    Ok(map)
}

/// Stops values that would break the physics, like a weight of 0. Whether a
/// value plays well is not checked here.
pub(crate) fn check_feel(file: &str, feel: &Feel) -> Result<(), DataError> {
    let Feel { body, crawl, jump, air, web, hands, blade } = feel;
    let checks = [
        ("body", "radius", body.radius, 0.05, 5.0),
        ("body", "weight", body.weight, 0.01, 100.0),
        ("body", "gravity", body.gravity, -500.0, 500.0),
        ("body", "max_speed", body.max_speed, 1.0, 200.0),
        ("body", "hits", f32::from(body.hits), 1.0, 255.0),
        ("body", "hit_grace", body.hit_grace, 0.0, 60.0),
        ("crawl", "speed", crawl.speed, 0.0, 200.0),
        ("crawl", "accel", crawl.accel, 0.0, 10_000.0),
        ("crawl", "slide_drag", crawl.slide_drag, 0.0, 10_000.0),
        ("crawl", "reach", crawl.reach, 0.0, 20.0),
        ("crawl", "let_go", crawl.let_go, 0.0, 20.0),
        ("crawl", "ride", crawl.ride, 0.0, 20.0),
        ("crawl", "grip", crawl.grip, 0.0, 5_000.0),
        ("crawl", "grip_damp", crawl.grip_damp, 0.0, 100.0),
        ("crawl", "grip_max", crawl.grip_max, 0.0, 10_000.0),
        ("jump", "speed", jump.speed, 0.0, 200.0),
        ("jump", "tilt", jump.tilt, 0.0, 10.0),
        ("jump", "keep", jump.keep, 0.0, 2.0),
        ("jump", "regrip", jump.regrip, 0.0, 60.0),
        ("jump", "late", jump.late, 0.0, 60.0),
        ("jump", "early", jump.early, 0.0, 60.0),
        ("air", "accel", air.accel, 0.0, 10_000.0),
        ("air", "speed", air.speed, 0.0, 200.0),
        ("air", "plunge", air.plunge, 0.0, 100.0),
        ("air", "plunge_speed", air.plunge_speed, 0.0, 200.0),
        ("air", "dive", air.dive, 0.0, 10_000.0),
        ("air", "drag", air.drag, 0.0, 50.0),
        ("web", "max_length", web.max_length, 0.1, 1_000.0),
        ("web", "min_length", web.min_length, 0.0, 1_000.0),
        ("web", "tug", web.tug, 0.0, 200.0),
        ("web", "pull", web.pull, 0.0, 10_000.0),
        ("web", "whip", web.whip, 0.0, 100.0),
        ("web", "whip_time", web.whip_time, 0.0, 60.0),
        ("web", "pull_speed", web.pull_speed, 0.0, 200.0),
        ("web", "catch", web.catch, 0.0, 1.0),
        ("web", "arrive", web.arrive, 0.0, 200.0),
        ("web", "stiffness", web.stiffness, 0.0, 5_000.0),
        ("web", "damping", web.damping, 0.0, 100.0),
        ("web", "stretch", web.stretch, 0.01, 100.0),
        ("web", "swing", web.swing, 0.0, 10_000.0),
        ("web", "least", web.least, 0.0, 60.0),
        ("web", "wait", web.wait, 0.0, 60.0),
        ("blade", "length", blade.length, 0.1, 20.0),
        ("blade", "width", blade.width, 0.02, 5.0),
        ("blade", "hold", blade.hold, 0.0, 10.0),
        ("blade", "weight", blade.weight, 0.001, 100.0),
        ("blade", "turn_speed", blade.turn_speed, 0.0, 100.0),
        ("blade", "turn_snap", blade.turn_snap, 0.0, 100.0),
        ("blade", "strength", blade.strength, 0.0, 10_000.0),
        ("blade", "bounce", blade.bounce, 0.0, 1.0),
        ("blade", "clash_push", blade.clash_push, 0.0, 200.0),
        ("blade", "clash_min", blade.clash_min, 0.0, 1_000.0),
        ("blade", "knockout_speed", blade.knockout_speed, 0.0, 1_000.0),
        ("blade", "charge_time", blade.charge_time, 0.02, 60.0),
        ("blade", "charge_length", blade.charge_length, 0.05, 1.0),
        ("blade", "snap_time", blade.snap_time, 0.02, 60.0),
        ("blade", "leap", blade.leap, 0.0, 200.0),
        ("blade", "throw_speed", blade.throw_speed, 0.0, 200.0),
        ("blade", "throw_spin", blade.throw_spin, -100.0, 100.0),
        ("blade", "throw_time", blade.throw_time, 0.0, 60.0),
        ("blade", "fall", blade.fall, 0.0, 500.0),
        ("blade", "wear_clash", blade.wear_clash, 0.0, 1.0),
        ("blade", "wear_hit", blade.wear_hit, 0.0, 1.0),
        ("blade", "breaks", blade.breaks, 0.0, 1.0),
        ("hands", "grab_reach", hands.grab_reach, 0.0, 20.0),
        ("hands", "recall_speed", hands.recall_speed, 0.0, 200.0),
    ];
    for (section, name, value, min, max) in checks {
        check_range(file, section, name, value, min, max)?;
    }
    Ok(())
}

fn check_gun(file: &str, section: &str, pistol: &GunRules) -> Result<(), DataError> {
    let checks = [
        ("length", pistol.length, 0.1, 20.0),
        ("width", pistol.width, 0.02, 5.0),
        ("hold", pistol.hold, 0.0, 10.0),
        ("weight", pistol.weight, 0.001, 100.0),
        ("turn_speed", pistol.turn_speed, 0.0, 100.0),
        ("turn_snap", pistol.turn_snap, 0.0, 100.0),
        ("strength", pistol.strength, 0.0, 10_000.0),
        ("shots", f32::from(pistol.shots), 1.0, 255.0),
        ("wait", pistol.wait, 0.0, 60.0),
        ("speed", pistol.speed, 1.0, 1_000.0),
        ("range", pistol.range, 0.1, 10_000.0),
        ("kick", pistol.kick, 0.0, 200.0),
        ("bounces", f32::from(pistol.bounces), 0.0, 20.0),
        ("pellets", f32::from(pistol.pellets), 1.0, 32.0),
        ("spread", pistol.spread, 0.0, 180.0),
    ];
    for (name, value, min, max) in checks {
        check_range(file, section, name, value, min, max)?;
    }
    Ok(())
}

fn check_grenade(file: &str, grenade: &GrenadeRules) -> Result<(), DataError> {
    let checks = [
        ("length", grenade.length, 0.05, 10.0),
        ("width", grenade.width, 0.05, 10.0),
        ("hold", grenade.hold, 0.0, 10.0),
        ("weight", grenade.weight, 0.001, 100.0),
        ("turn_speed", grenade.turn_speed, 0.0, 100.0),
        ("turn_snap", grenade.turn_snap, 0.0, 100.0),
        ("strength", grenade.strength, 0.0, 10_000.0),
        ("bounce", grenade.bounce, 0.0, 1.0),
        ("throw_speed", grenade.throw_speed, 0.0, 200.0),
        ("throw_spin", grenade.throw_spin, -200.0, 200.0),
        ("fuse", grenade.fuse, 0.05, 60.0),
        ("reach", grenade.reach, 0.0, 100.0),
        ("push", grenade.push, 0.0, 200.0),
        ("push_speed", grenade.push_speed, 0.0, 500.0),
        ("chain", grenade.chain, 0.0, 10.0),
    ];
    for (name, value, min, max) in checks {
        check_range(file, "grenade", name, value, min, max)?;
    }
    if grenade.push < grenade.reach {
        return Err(DataError::new(file, "[grenade] push must be at least reach"));
    }
    Ok(())
}

fn check_camera(file: &str, camera: &CameraFeel) -> Result<(), DataError> {
    let checks = [
        ("closest", camera.closest, 1.0, 1_000.0),
        ("air", camera.air, 0.0, 100.0),
        ("swing", camera.swing, 0.0, 1.0),
        ("ahead", camera.ahead, 0.0, 2.0),
        ("fast", camera.fast, 0.0, 200.0),
        ("wider", camera.wider, 0.0, 10.0),
        ("closer", camera.closer, 0.0, 10.0),
        ("wait", camera.wait, 0.0, 10.0),
        ("rest", camera.rest, 0.0, 10.0),
        ("calm", camera.calm, 0.0, 10.0),
    ];
    for (name, value, min, max) in checks {
        check_range(file, "camera", name, value, min, max)?;
    }
    Ok(())
}

fn check_aim(file: &str, aim: &AimFeel) -> Result<(), DataError> {
    let checks = [
        ("pistol", aim.pistol, 0.0, 200.0),
        ("shotgun", aim.shotgun, 0.0, 200.0),
        ("grenade", aim.grenade, 0.0, 200.0),
        ("spear", aim.spear, 0.0, 200.0),
        ("bright", aim.bright, 0.0, 10.0),
        ("thick", aim.thick, 0.0, 1.0),
        ("sword", aim.sword, 0.0, 50.0),
        ("dot", aim.dot, 0.0, 2.0),
    ];
    checks
        .into_iter()
        .try_for_each(|(name, value, min, max)| check_range(file, "aim", name, value, min, max))
}

fn check_sound(file: &str, sound: &SoundFeel) -> Result<(), DataError> {
    let checks = [
        ("all", sound.all),
        ("knockout", sound.knockout),
        ("fall", sound.fall),
        ("hit", sound.hit),
        ("clash", sound.clash),
        ("ring", sound.ring),
        ("scrape", sound.scrape),
        ("swing", sound.swing),
        ("leap", sound.leap),
        ("charge", sound.charge),
        ("charged", sound.charged),
        ("jump", sound.jump),
        ("land", sound.land),
        ("rush", sound.rush),
        ("ready", sound.ready),
        ("go", sound.go),
        ("round_won", sound.round_won),
        ("nobody_wins", sound.nobody_wins),
        ("match_won", sound.match_won),
        ("firework", sound.firework),
        ("menu", sound.menu),
        ("join", sound.join),
        ("hiss", sound.hiss),
        ("burnt", sound.burnt),
        ("bubbles", sound.bubbles),
        ("wind", sound.wind),
        ("step_back", sound.step_back),
        ("step_aside", sound.step_aside),
        ("behind_menu", sound.behind_menu),
    ];
    // More than 12 would only push everything else down.
    for (name, value) in checks {
        check_range(file, "sound", name, value, -60.0, 12.0)?;
    }
    let hum = &sound.hum;
    let checks = [
        ("rest", hum.rest, -60.0, 12.0),
        ("note", hum.note, 20.0, 1_000.0),
        ("short", hum.short, -24.0, 24.0),
        ("long", hum.long, -24.0, 24.0),
        ("second", hum.second, -24.0, 24.0),
        ("beat", hum.beat, -50.0, 50.0),
        ("rise", hum.rise, -24.0, 24.0),
        ("lean", hum.lean, -12.0, 12.0),
        ("closed", hum.closed, 20.0, 20_000.0),
        ("open", hum.open, 20.0, 20_000.0),
        ("vowel", hum.vowel, 0.0, 4.0),
        ("growl", hum.growl, 0.0, 1.0),
        ("flutter", hum.flutter, 0.0, 100.0),
        ("air", hum.air, 0.0, 4.0),
        ("buzz", hum.buzz, 0.0, 4.0),
        ("turn", hum.turn, 0.05, 10.0),
        ("vary", hum.vary, 0.0, 24.0),
        ("pulse", hum.pulse, 0.0, 1.0),
    ];
    checks.into_iter().try_for_each(|(name, value, min, max)| {
        check_range(file, "sound.hum", name, value, min, max)
    })
}

fn check_last_knockout(file: &str, feel: &LastKnockoutFeel) -> Result<(), DataError> {
    // Online, only the last four seconds are kept, and nobody waits in the lobby
    // forever. That's where the first three limits come from.
    let checks = [
        ("after", feel.after, 0.0, 4.0),
        ("before", feel.before, 0.0, 2.0),
        ("rest", feel.rest, 0.0, 1.0),
        ("speed", feel.speed, 0.05, 1.0),
        ("blow", feel.blow, 0.02, 1.0),
        ("closeup", feel.closeup, 1.0, 1_000.0),
        ("around", feel.around, 0.0, 100.0),
        ("sound", feel.sound, -60.0, 12.0),
    ];
    checks.into_iter().try_for_each(|(name, value, min, max)| {
        check_range(file, "last_knockout", name, value, min, max)
    })
}

fn check_paint(file: &str, feel: &PaintFeel) -> Result<(), DataError> {
    let checks = [
        ("patches", feel.patches, 0.0, 30.0),
        ("size", feel.size, 0.1, 6.0),
        ("spray", feel.spray, 1.0, 60.0),
        ("bright", feel.bright, 0.0, 1.0),
    ];
    checks
        .into_iter()
        .try_for_each(|(name, value, min, max)| check_range(file, "paint", name, value, min, max))
}

fn check_range(
    file: &str,
    section: &str,
    name: &str,
    value: f32,
    min: f32,
    max: f32,
) -> Result<(), DataError> {
    // Written this way round so that "not a number" fails too.
    if value >= min && value <= max {
        return Ok(());
    }
    let message = format!("[{section}] {name} is {value}, but it must be from {min} to {max}");
    Err(DataError::new(file, message))
}
