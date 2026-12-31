//! Match modifiers: what can be switched on before a match to make it a different
//! one. Each is a file that changes some values from the feel file, for everybody,
//! after everything else about a spider is settled. There's no rule here for any
//! single one of them, so a new one only needs a new file.

use crate::data::{self, DataError, Feel, check_feel};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

/// What a file in `modifiers/` says.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Modifier {
    /// These two are for the menu only, so they don't count for the hash.
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub does: String,
    changes: Vec<Change>,
}

/// How much of it there is.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Normal,
    Strong,
}

/// One that's switched on in a match.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifierPick {
    /// Its file name, without `.toml`.
    pub modifier: String,
    pub level: Level,
}

/// What happens to one value from the feel file, like `gravity` in `[body]`.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Change {
    section: String,
    name: String,
    to: To,
}

/// For the normal and the strong level.
#[derive(Clone, Debug, PartialEq, Serialize)]
enum To {
    Times([f32; 2]),
    Set([Value; 2]),
}

impl Modifier {
    pub(crate) fn read(file: &str, text: &str) -> Result<Self, DataError> {
        type Changes<T> = BTreeMap<String, BTreeMap<String, [T; 2]>>;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ModifierFile {
            name: String,
            does: String,
            #[serde(default = "BTreeMap::new")]
            times: Changes<f32>,
            #[serde(default = "BTreeMap::new")]
            set: Changes<Value>,
        }
        let ModifierFile { name, does, times, set } = data::read(file, text)?;
        let mut changes = Vec::new();
        for (section, values) in times {
            changes.extend(values.into_iter().map(|(name, by)| {
                let section = section.clone();
                Change { section, name, to: To::Times(by) }
            }));
        }
        for (section, values) in set {
            changes.extend(values.into_iter().map(|(name, to)| {
                let section = section.clone();
                Change { section, name, to: To::Set(to) }
            }));
        }
        if changes.is_empty() {
            return Err(DataError::new(file, "it changes nothing. It needs [times] or [set]"));
        }
        Ok(Modifier { name, does, changes })
    }

    /// Whether both levels give this spider values that work.
    pub(crate) fn check(&self, file: &str, feel: &Feel) -> Result<(), DataError> {
        [Level::Normal, Level::Strong]
            .into_iter()
            .try_for_each(|level| check_feel(file, &self.on_top_of(file, feel, level)?))
    }

    /// The same values with this modifier on top.
    fn on_top_of(&self, file: &str, feel: &Feel, level: Level) -> Result<Feel, DataError> {
        // As a table, because there every value can be found by its name.
        let wrong = |error: String| DataError::new(file, error);
        let mut table = Table::try_from(feel).map_err(|error| wrong(format!("{error}")))?;
        for Change { section, name, to } in &self.changes {
            let place = table.get_mut(section).and_then(|values| values.get_mut(name));
            let Some(place) = place else {
                return Err(wrong(format!("feel.toml has no \"{name}\" in [{section}]")));
            };
            match to {
                To::Set(values) => *place = values[level as usize].clone(),
                To::Times(by) => {
                    let by = by[level as usize];
                    *place = match *place {
                        Value::Float(value) => Value::Float((value as f32 * by).into()),
                        Value::Integer(value) => {
                            Value::Integer(libm::roundf(value as f32 * by) as i64)
                        }
                        _ => {
                            let message = format!("[{section}] {name} isn't a number. Use [set]");
                            return Err(wrong(message));
                        }
                    };
                }
            }
        }
        table.try_into().map_err(|error: toml::de::Error| wrong(error.message().into()))
    }
}

/// The values of one spider in a match with these modifiers, one after the other.
pub(crate) fn modified(
    feel: &Feel,
    picks: &[ModifierPick],
    all: &BTreeMap<String, Modifier>,
) -> Result<Feel, String> {
    let mut feel = feel.clone();
    for (i, ModifierPick { modifier, level }) in picks.iter().enumerate() {
        let Some(found) = all.get(modifier) else {
            return Err(format!("there's no modifier called \"{modifier}\""));
        };
        if picks[..i].iter().any(|other| other.modifier == *modifier) {
            return Err(format!("the modifier \"{modifier}\" is in there twice"));
        }
        feel = found.on_top_of(modifier, &feel, *level).map_err(|error| format!("{error}"))?;
    }
    // Two that work alone can be too much together.
    check_feel("these modifiers together", &feel).map_err(|error| format!("{error}"))?;
    Ok(feel)
}
