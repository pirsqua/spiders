//! What the menu remembers until the next time: your name, the last address, how
//! loud you like it, how much a hit shakes and flashes, what was picked for the last match,
//! and the way back into an online match that still runs.
//! It's a small text file next to the data folder.

use crate::comfort::{Amount, Comfort};
use crate::looks::{from_names, read_names};
use crate::picks::{Picks, read_maps, read_swords, read_weapons, write_maps, write_weapons};
use crate::speaker::{LOUDEST, TO_START_WITH};
use crate::way_back::WayBack;
use std::path::PathBuf;

/// The longest name that fits under the score, and on the sign that names the
/// winner.
pub const NAME_LENGTH: usize = 12;

pub struct Remembered {
    path: PathBuf,
    pub name: String,
    pub address: String,
    pub volume: u8,
    pub comfort: Comfort,
    pub picks: Picks,
    /// Into the last online match, unless that one is over.
    pub way_back: Option<WayBack>,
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
        let volume = value("volume").parse().map_or(TO_START_WITH, |step: u8| step.min(LOUDEST));
        let [shake, flashes] = ["shake", "flashes"].map(|key| Amount::read(value(key)));
        let comfort = Comfort { shake, flashes };
        let mut picks = Picks::default();
        if !value("map").is_empty() {
            picks.maps = read_maps(value("map"));
        }
        // Whoever sat further back last time isn't in the file.
        for (sword, last) in picks.swords.iter_mut().zip(read_swords(value("swords"))) {
            *sword = last;
        }
        picks.wins_needed = value("wins").parse().ok();
        picks.weapons = read_weapons(value("weapons"));
        picks.bots.skill = clean(value("bots"));
        picks.looks = from_names(&read_names(value("colors")), &read_names(value("heads")));
        let name = name.unwrap_or_else(default_name);
        let way_back = value("back").parse().ok();
        Remembered { path, name, address, volume, comfort, picks, way_back }
    }

    /// Saves the file if something is new. It's only a convenience, so nothing
    /// happens when it can't be written.
    pub fn keep(&mut self, name: &str, address: &str) {
        if (self.name.as_str(), self.address.as_str()) == (name, address) {
            return;
        }
        (self.name, self.address) = (name.into(), address.into());
        self.write();
    }

    /// The same for the volume.
    pub fn keep_volume(&mut self, volume: u8) {
        if std::mem::replace(&mut self.volume, volume) != volume {
            self.write();
        }
    }

    /// And for how much the picture shakes and flashes.
    pub fn keep_comfort(&mut self, comfort: Comfort) {
        if std::mem::replace(&mut self.comfort, comfort) != comfort {
            self.write();
        }
    }

    /// The same for the map, how long a match takes, the weapons, and everybody's sword and look.
    pub fn keep_picks(&mut self, picks: &Picks) {
        if self.picks != *picks {
            self.picks = picks.clone();
            self.write();
        }
    }

    /// And for the way back into a match, with one line in the file while it runs.
    pub fn keep_way_back(&mut self, way_back: Option<WayBack>) {
        let is_news = match (&way_back, &self.way_back) {
            (Some(new), Some(old)) => new.is_news_after(old),
            (new, old) => new.is_some() != old.is_some(),
        };
        if is_news {
            self.way_back = way_back;
            self.write();
        }
    }

    fn write(&self) {
        let Remembered { path, name, address, volume, comfort, picks, way_back } = self;
        let [shake, flashes] = [comfort.shake, comfort.flashes].map(Amount::name);
        let Picks { maps, swords, wins_needed, weapons, bots, .. } = picks;
        let (map, weapons) = (write_maps(maps), write_weapons(weapons));
        let skill = &bots.skill;
        let wins = wins_needed.map_or(String::new(), |wins| wins.to_string());
        let [swords, colors, heads] =
            [swords, &picks.colors(), &picks.heads()].map(|names| names.join(","));
        let text = format!(
            "name={name}\naddress={address}\nvolume={volume}\nmap={map}\nswords={swords}\n\
             colors={colors}\nheads={heads}\nwins={wins}\nweapons={weapons}\nbots={skill}\nshake={shake}\n\
             flashes={flashes}\n"
        );
        let back = way_back.as_ref().map_or(String::new(), |way| format!("back={way}\n"));
        let text = text + &back;
        if let Err(error) = std::fs::write(path, text) {
            eprintln!("I can't remember what's in the menu: {}: {error}", path.display());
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
        assert_eq!(next.volume, TO_START_WITH);
        first.keep_volume(0);
        let next = Remembered::read(path.clone());
        assert_eq!((next.name.as_str(), next.volume), ("Sam 2.0", 0));
        assert_eq!(next.picks, Picks::default());
        let swords = read_swords("long,long,short,regular");
        let names = |text| read_names(text);
        let looks = from_names(&names("violet,,mint,"), &names(",skull,,"));
        let maps = vec!["switchback".into()];
        let weapons = read_weapons("few,-pistol,-sword");
        let picks =
            Picks { maps, swords, looks, wins_needed: Some(3), weapons, ..Picks::default() };
        first.keep_picks(&picks);
        let next = Remembered::read(path.clone());
        assert_eq!((next.picks, next.volume), (picks, 0));
        assert_eq!(next.comfort, Comfort::default());
        let comfort = Comfort { shake: Amount::Off, flashes: Amount::Less };
        first.keep_comfort(comfort);
        let next = Remembered::read(path.clone());
        assert_eq!((next.comfort, next.volume, &next.way_back), (comfort, 0, &None));
        let way: WayBack = "1700000000 7777 1 ff 0 - 192.0.2.10:7777".parse().unwrap();
        first.keep_way_back(Some(way.clone()));
        assert_eq!(Remembered::read(path.clone()).way_back, Some(way));
        first.keep_way_back(None);
        assert_eq!(Remembered::read(path.clone()).way_back, None);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_broken_file_does_no_harm() {
        let path = file("broken");
        std::fs::write(&path, [0xff, 0x00, 0x80]).unwrap();
        assert_eq!(Remembered::read(path.clone()).address, "");
        std::fs::write(&path, "address\nname=\u{7}  \u{e9}A very_long name\nname=B\nvolume=99")
            .unwrap();
        let read = Remembered::read(path.clone());
        assert_eq!((read.name.as_str(), read.address.as_str()), ("A verylong n", ""));
        assert_eq!(read.volume, LOUDEST);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_written_does_no_harm() {
        let mut remembered = Remembered::read(file("missing-folder").join("online.txt"));
        remembered.keep("Sam", "192.0.2.10");
        assert_eq!(remembered.name, "Sam");
    }
}
