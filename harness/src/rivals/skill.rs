//! How good a bot is, as it's written in `data/bots.toml`.

use serde::Deserialize;

/// The name of the file in the data folder. The sim never reads it: to it, a bot is a
/// player like any other.
pub const FILE: &str = "bots.toml";

/// What's in the file says what each of them means.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub name: String,
    pub reaction: f32,
    pub aim_error: f32,
}

/// All of them, from the weakest to the strongest.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skills {
    #[serde(default)]
    bots: Vec<Skill>,
}

impl Skills {
    /// Reads the file, and says what's wrong in words for whoever edits it.
    pub fn read(text: &str) -> Result<Self, String> {
        let skills: Skills = toml::from_str(text).map_err(|error| format!("{FILE}: {error}"))?;
        for skill in &skills.bots {
            let Skill { name, reaction, aim_error } = skill;
            let allowed =
                [("reaction", *reaction, 0.0..=2.0), ("aim_error", *aim_error, 0.0..=180.0)];
            for (what, value, range) in allowed {
                if !range.contains(&value) {
                    let (from, to) = range.into_inner();
                    return Err(format!("{FILE}: {name}: {what} has to be from {from} to {to}"));
                }
            }
        }
        if skills.bots.is_empty() {
            return Err(format!("{FILE}: there has to be at least one [[bots]]"));
        }
        Ok(skills)
    }

    pub fn names(&self) -> Vec<String> {
        self.bots.iter().map(|skill| skill.name.clone()).collect()
    }

    pub fn called(&self, name: &str) -> Option<&Skill> {
        self.bots.iter().find(|skill| skill.name == name)
    }

    /// The one with this name, or the one in the middle if it's gone.
    pub fn nearest(&self, name: &str) -> Option<&Skill> {
        self.called(name).or(self.bots.get(self.bots.len() / 2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_get_a_sentence() {
        let easy = "[[bots]]\nname = \"Easy\"\nreaction = 0.3\naim_error = 9.0\n";
        let skills = Skills::read(easy).unwrap();
        assert_eq!(skills.names(), ["Easy"]);
        assert_eq!(skills.nearest("Mean").unwrap().name, "Easy");
        let wrong = [
            ("", "at least one"),
            ("[[bots]]\nname = \"Easy\"", "reaction"),
            (&easy.replace("0.3", "-1.0"), "Easy: reaction has to be from 0 to 2"),
            (&format!("{easy}luck = 1.0"), "luck"),
        ];
        for (text, says) in wrong {
            let error = Skills::read(text).unwrap_err();
            assert!(error.contains(says), "{error}");
        }
    }
}
