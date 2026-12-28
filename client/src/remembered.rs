//! What the menu remembers until the next time: your name and the last address.
//! It's a small text file next to the data folder.

use std::path::PathBuf;

/// The longest name that fits under the score, and on the sign that names the
/// winner.
pub const NAME_LENGTH: usize = 12;

pub struct Remembered {
    path: PathBuf,
    pub name: String,
    pub address: String,
}

impl Remembered {
    /// Reads the file. Without one, or with nonsense in it, there's a default
    /// for everything.
    pub fn read(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let value = |key: &str| {
            let line = text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('='));
            line.unwrap_or_default().trim()
        };
        let name = Some(clean_name(value("name"))).filter(|name| !name.is_empty());
        let address = clean(value("address"));
        Remembered { path, name: name.unwrap_or_else(default_name), address }
    }

    /// Saves the file if something is new. It's only a convenience, so nothing
    /// happens when it can't be written.
    pub fn keep(&mut self, name: &str, address: &str) {
        if (self.name.as_str(), self.address.as_str()) == (name, address) {
            return;
        }
        (self.name, self.address) = (name.into(), address.into());
        let text = format!("name={name}\naddress={address}\n");
        if let Err(error) = std::fs::write(&self.path, text) {
            eprintln!("I can't remember the name and address: {}: {error}", self.path.display());
        }
    }
}

/// The name of the account on this computer, until someone types another one.
fn default_name() -> String {
    let account = std::env::var("USERNAME").or_else(|_| std::env::var("USER"));
    let name = clean_name(&account.unwrap_or_default());
    if name.is_empty() { "Player".into() } else { name }
}

/// A name that fits, with nothing in it that can't be shown.
pub fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| fits_in_name(*c)).collect();
    name.trim_start().chars().take(NAME_LENGTH).collect::<String>().trim_end().into()
}

/// Only what `sign.rs` can write in neon.
pub fn fits_in_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || " .!-".contains(c)
}

/// Only what the game's font can show.
pub fn clean(text: &str) -> String {
    text.chars().filter(|c| can_be_shown(*c)).collect()
}

pub fn can_be_shown(c: char) -> bool {
    c.is_ascii_graphic() || c == ' '
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("spiders-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn name_and_address_are_there_the_next_time() {
        let path = file("kept");
        let mut first = Remembered::read(path.clone());
        assert!(!first.name.is_empty());
        assert_eq!(first.address, "");
        first.keep("Sam 2.0", "192.0.2.10:9000");
        let next = Remembered::read(path.clone());
        assert_eq!((next.name.as_str(), next.address.as_str()), ("Sam 2.0", "192.0.2.10:9000"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_broken_file_does_no_harm() {
        let path = file("broken");
        std::fs::write(&path, [0xff, 0x00, 0x80]).unwrap();
        assert_eq!(Remembered::read(path.clone()).address, "");
        std::fs::write(&path, "address\nname=\u{7}  \u{e9}A very_long name\nname=B").unwrap();
        let read = Remembered::read(path.clone());
        assert_eq!((read.name.as_str(), read.address.as_str()), ("A verylong n", ""));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_written_does_no_harm() {
        let mut remembered = Remembered::read(file("missing-folder").join("online.txt"));
        remembered.keep("Sam", "192.0.2.10");
        assert_eq!(remembered.name, "Sam");
    }
}
