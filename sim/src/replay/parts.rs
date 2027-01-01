//! The parts of a replay as bytes. Each one comes with its length and two
//! hashes. That tells apart a part that isn't complete, because the game
//! crashed, and one where a byte has changed.

use super::About;
use crate::data::DataFiles;
use crate::{MatchConfig, Mode, ModifierPick, PlayerSetup, WeaponPicks, hash};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

// There's only ever one at a time, so it doesn't matter that the first one is big.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Part {
    Start(Start),
    Play(Play),
    Reload(Reload),
    End(End),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub about: About,
    pub config: MatchConfig,
    pub files: DataFiles,
    /// What `trial_match` gave where this was made.
    pub trial: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Play {
    /// How many frames were played before these.
    pub after: u32,
    pub frames: u32,
    /// As `inputs::pack` writes them.
    pub inputs: Vec<u8>,
    /// The hash of the state after the last of these frames.
    pub hash: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reload {
    /// How many frames were played before the files changed.
    pub after: u32,
    pub files: DataFiles,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct End {
    pub frames: u32,
    pub winner: Option<usize>,
}

/// How the first part looked in an older format, with the match setup from back then.
/// Everything after it is the same as today.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
pub enum StartBefore<C> {
    Start { about: About, config: C, files: DataFiles, trial: u64 },
}

/// The match setup in format 1, before there were modifiers.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
pub struct FirstConfig {
    pub seed: u64,
    pub mode: Mode,
    pub map: String,
    pub players: Vec<PlayerBefore>,
}

/// And in format 2, before anybody picked how they look.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
pub struct SecondConfig {
    pub seed: u64,
    pub mode: Mode,
    pub map: String,
    pub players: Vec<PlayerBefore>,
    pub modifiers: Vec<ModifierPick>,
}

/// And in format 3, before anybody picked how many rounds win.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
pub struct ThirdConfig {
    pub seed: u64,
    pub mode: Mode,
    pub map: String,
    pub players: Vec<PlayerSetup>,
    pub modifiers: Vec<ModifierPick>,
}

/// And in format 4, before anybody picked the weapons, and with one map for all rounds.
#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
pub struct FourthConfig {
    pub seed: u64,
    pub mode: Mode,
    pub map: String,
    pub players: Vec<PlayerSetup>,
    pub modifiers: Vec<ModifierPick>,
    pub wins_needed: Option<u32>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(Serialize))]
pub struct PlayerBefore {
    pub spider: String,
}

impl From<FirstConfig> for MatchConfig {
    fn from(FirstConfig { seed, mode, map, players }: FirstConfig) -> Self {
        SecondConfig { seed, mode, map, players, modifiers: Vec::new() }.into()
    }
}

impl From<SecondConfig> for MatchConfig {
    fn from(SecondConfig { seed, mode, map, players, modifiers }: SecondConfig) -> Self {
        let players = players.into_iter().map(|player| PlayerSetup::new(player.spider)).collect();
        ThirdConfig { seed, mode, map, players, modifiers }.into()
    }
}

impl From<ThirdConfig> for MatchConfig {
    fn from(ThirdConfig { seed, mode, map, players, modifiers }: ThirdConfig) -> Self {
        FourthConfig { seed, mode, map, players, modifiers, wins_needed: None }.into()
    }
}

impl From<FourthConfig> for MatchConfig {
    fn from(before: FourthConfig) -> Self {
        let FourthConfig { seed, mode, map, players, modifiers, wins_needed } = before;
        let (maps, weapons) = (vec![map], WeaponPicks::default());
        MatchConfig { seed, mode, maps, players, modifiers, wins_needed, weapons }
    }
}

/// Something doesn't fit together.
#[derive(Debug, PartialEq)]
pub struct Damaged;

pub fn write(part: &Part, out: &mut Vec<u8>) {
    let body = postcard::to_allocvec(part).expect("writing to memory never fails");
    out.extend(head(body.len() as u32, hash::hash_of(&body)));
    out.extend(body);
}

/// Length and hash of what follows, and a hash of these two. Without that last
/// one, a wrong length would look like a file with its end missing.
fn head(length: u32, hash: u64) -> [u8; 20] {
    let mut head = [0; 20];
    head[..4].copy_from_slice(&length.to_le_bytes());
    head[4..12].copy_from_slice(&hash.to_le_bytes());
    head[12..].copy_from_slice(&hash::hash_of(&(length, hash)).to_le_bytes());
    head
}

/// Takes the first part off `rest`. Nothing if it isn't all there.
pub fn read(rest: &mut &[u8]) -> Result<Option<Part>, Damaged> {
    read_as(rest)
}

/// The same for the first part of a file in an older format.
pub fn read_start<C>(rest: &mut &[u8]) -> Result<Option<Part>, Damaged>
where
    C: DeserializeOwned + Into<MatchConfig>,
{
    let start = read_as::<StartBefore<C>>(rest)?;
    Ok(start.map(|StartBefore::Start { about, config, files, trial }| {
        Part::Start(Start { about, config: config.into(), files, trial })
    }))
}

fn read_as<T: DeserializeOwned>(rest: &mut &[u8]) -> Result<Option<T>, Damaged> {
    let Some((start, body)) = rest.split_first_chunk::<20>() else { return Ok(None) };
    let [l0, l1, l2, l3, h0, h1, h2, h3, h4, h5, h6, h7, ..] = *start;
    let length = u32::from_le_bytes([l0, l1, l2, l3]);
    let hash = u64::from_le_bytes([h0, h1, h2, h3, h4, h5, h6, h7]);
    if *start != head(length, hash) {
        return Err(Damaged);
    }
    let Some((body, after)) = body.split_at_checked(length as usize) else { return Ok(None) };
    if hash != hash::hash_of(body) {
        return Err(Damaged);
    }
    let (part, unread) = postcard::take_from_bytes(body).map_err(|_| Damaged)?;
    if !unread.is_empty() {
        return Err(Damaged);
    }
    *rest = after;
    Ok(Some(part))
}
