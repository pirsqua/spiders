//! Other feel values for one match, without touching the file on the disk.
//!
//! The text of the feel file gets changed, as if a person had edited it. So the
//! sim checks the new values like all others, and a replay of the match has
//! them too, because it holds a copy of that text.

use serde_json::Value;
use sim::GameData;

const FILE: &str = "feel.toml";

/// One value, like `pull` in `[web]`.
#[derive(Debug, PartialEq)]
pub struct Change {
    section: String,
    name: String,
    /// As it's written in the file.
    value: String,
}

impl Change {
    pub fn new(section: &str, name: &str, value: &Value) -> Result<Self, String> {
        let value = match value {
            Value::Number(number) => number.to_string(),
            Value::Bool(yes) => yes.to_string(),
            _ => return Err(format!("\"{name}\" has to be a number, true or false.")),
        };
        Ok(Change { section: section.into(), name: name.into(), value })
    }
}

pub fn change(data: GameData, changes: &[Change]) -> Result<GameData, String> {
    let mut files = data.files;
    let feel = files.iter_mut().find(|(path, _)| path == FILE);
    let (_, text) = feel.ok_or("There's no feel file.")?;
    for change in changes {
        *text = with(text, change)?;
    }
    GameData::from_files(&files).map_err(|error| error.to_string())
}

/// The same text with one other value. Comments stay.
fn with(text: &str, change: &Change) -> Result<String, String> {
    let Change { section, name, value } = change;
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let mut is_in_section = false;
    for line in &mut lines {
        let (code, comment) = line.split_once('#').unwrap_or((line, ""));
        if let Some(title) = code.trim().strip_prefix('[') {
            is_in_section = title.strip_suffix(']') == Some(section);
        }
        let Some((key, _)) = code.split_once('=') else { continue };
        if is_in_section && key.trim() == name {
            *line = format!("{key}= {value} # {}", comment.trim());
            return Ok(lines.join("\n"));
        }
    }
    Err(format!("{FILE} has no \"{name}\" in [{section}]."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn data() -> GameData {
        crate::data::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../data").as_ref()).unwrap()
    }

    fn changed(section: &str, name: &str, value: Value) -> Result<GameData, String> {
        change(data(), &[Change::new(section, name, &value)?])
    }

    #[test]
    fn a_value_changes_and_the_rest_stays() {
        let new = changed("web", "pull", json!(12.5)).unwrap();
        let mut expected = data().spiders["basic"].feel.clone();
        assert_ne!(expected.web.pull, 12.5);
        expected.web.pull = 12.5;
        assert_eq!(new.spiders["basic"].feel, expected);
        assert_eq!(new.round, data().round);
        // Whole numbers, true and the rules of a round.
        assert_eq!(
            changed("body", "weight", json!(2)).unwrap().spiders["basic"].feel.body.weight,
            2.0
        );
        assert!(
            changed("blade", "hits_walls", json!(true)).unwrap().spiders["basic"]
                .feel
                .blade
                .hits_walls
        );
        assert_eq!(changed("round", "wins_needed", json!(1)).unwrap().round.wins_needed, 1);
        // Both sections have a "speed".
        let new = changed("jump", "speed", json!(3)).unwrap().spiders["basic"].feel.clone();
        assert_eq!((new.jump.speed, new.crawl.speed), (3.0, expected.crawl.speed));
    }

    #[test]
    fn a_mistake_names_the_value() {
        let problem = |section, name, value| changed(section, name, value).unwrap_err();
        assert_eq!(problem("web", "pul", json!(1)), "feel.toml has no \"pul\" in [web].");
        assert_eq!(problem("wb", "pull", json!(1)), "feel.toml has no \"pull\" in [wb].");
        let too_much = problem("web", "pull", json!(1e30));
        assert!(too_much.contains("[web] pull is"), "{too_much}");
        assert!(too_much.contains("must be from 0 to 10000"), "{too_much}");
        assert!(problem("round", "wins_needed", json!(1.5)).starts_with("feel.toml, line"));
        assert!(problem("body", "weight", json!(true)).starts_with("feel.toml, line"));
        assert!(problem("web", "pull", json!([1])).contains("has to be a number"));
    }
}
