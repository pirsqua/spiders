//! What people pick before a match: a sword each, and the map. What there is to
//! pick from comes from the data files, so a new sword or map there shows up by
//! itself.

use crate::lettering::Sketch;
use harness::data::{MAP, SEAT_SWORDS, spider_with};
use sim::{GameData, MatchConfig, Mode, PlayerSetup};

/// What a match on this computer is played with.
#[derive(Clone, Debug, PartialEq)]
pub struct Picks {
    /// File name of the map, without `.toml`.
    pub map: String,
    /// By the names in the feel file, in seat order. If there are more players, it
    /// begins again from the start.
    pub swords: Vec<String>,
}

impl Default for Picks {
    fn default() -> Self {
        Picks { map: MAP.into(), swords: SEAT_SWORDS.map(String::from).into() }
    }
}

impl Picks {
    pub fn sword(&self, seat: usize) -> &str {
        sword_at(&self.swords, seat)
    }

    pub fn config(&self, players: usize, seed: u64) -> MatchConfig {
        let player = |seat| PlayerSetup { spider: spider_with(self.sword(seat)) };
        let players = (0..players).map(player).collect();
        MatchConfig { seed, mode: Mode::Versus, map: self.map.clone(), players }
    }

    /// Replaces what isn't in the data files anymore. A match doesn't start with
    /// that, and it's no reason to keep somebody from playing.
    pub fn fit(mut self, data: &GameData) -> Self {
        if !data.maps.contains_key(&self.map) {
            self.map = Picks::default().map;
        }
        for (seat, sword) in self.swords.iter_mut().enumerate() {
            if !data.spiders.contains_key(&spider_with(sword)) {
                *sword = sword_at(&[], seat).into();
            }
        }
        self
    }
}

/// The sword of this seat in a list like the one in `Picks`.
pub fn sword_at(swords: &[String], seat: usize) -> &str {
    match swords.len() {
        0 => SEAT_SWORDS[seat % SEAT_SWORDS.len()],
        count => &swords[seat % count],
    }
}

/// "short,regular", as it's written after `--swords` and in the file that
/// remembers.
pub fn read_swords(text: &str) -> Vec<String> {
    let names = text.split(',').map(str::trim).filter(|name| !name.is_empty());
    names.map(String::from).collect()
}

/// Everything there is to pick from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    /// From the shortest to the longest.
    pub swords: Vec<Sword>,
    pub maps: Vec<Place>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sword {
    /// Its name in the feel file.
    pub id: String,
    /// What people call it.
    pub name: String,
    pub good_at: String,
    /// In meters.
    pub length: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// Its file name, without `.toml`.
    pub id: String,
    pub name: String,
    pub good_for: String,
    /// How many can start there.
    pub most_players: usize,
    pub sketch: Sketch,
}

impl Choices {
    pub fn new(data: &GameData) -> Self {
        let sword = |(file, spider): (&String, &sim::SpiderType)| {
            // Other spiders can hold the same sword, but only one is there for it.
            (*file == spider_with(&spider.sword)).then(|| Sword {
                id: spider.sword.clone(),
                name: spider.name.clone(),
                good_at: spider.good_at.clone(),
                length: spider.feel.blade.length,
            })
        };
        let mut swords: Vec<Sword> = data.spiders.iter().filter_map(sword).collect();
        swords.sort_by(|a, b| a.length.total_cmp(&b.length));
        let map = |(file, map): (&String, &sim::Map)| Place {
            id: file.clone(),
            name: map.name.clone(),
            good_for: map.good_for.clone(),
            most_players: map.spawns.len(),
            sketch: Sketch::of(map),
        };
        Choices { swords, maps: data.maps.iter().map(map).collect() }
    }

    pub fn sword(&self, id: &str) -> Option<&Sword> {
        self.swords.iter().find(|sword| sword.id == id)
    }

    /// The sword of a spider file.
    pub fn held_by(&self, spider: &str) -> Option<&Sword> {
        self.swords.iter().find(|sword| spider_with(&sword.id) == spider)
    }

    /// The sword so many places after this one. It goes around at both ends.
    pub fn next_sword(&self, id: &str, by: isize) -> Option<&Sword> {
        let at = self.swords.iter().position(|sword| sword.id == id).unwrap_or(0);
        let count = self.swords.len() as isize;
        (count > 0).then(|| &self.swords[(at as isize + by).rem_euclid(count) as usize])
    }

    pub fn map_number(&self, id: &str) -> Option<usize> {
        self.maps.iter().position(|map| map.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DataFolder;

    fn data() -> GameData {
        DataFolder::find().unwrap().read().unwrap()
    }

    #[test]
    fn there_are_three_swords_and_two_maps() {
        let choices = Choices::new(&data());
        let swords: Vec<&str> = choices.swords.iter().map(|sword| sword.name.as_str()).collect();
        assert_eq!(swords, ["Short", "Regular", "Extra long"]);
        assert!(choices.swords.iter().all(|sword| !sword.good_at.is_empty()));
        assert!(choices.maps.iter().all(|map| !map.good_for.is_empty() && map.most_players >= 4));
        let maps: Vec<&str> = choices.maps.iter().map(|map| map.id.as_str()).collect();
        assert_eq!(maps, ["bridge", "switchback"]);
        assert_eq!(choices.map_number(MAP), Some(0));
        let next = |id, by| choices.next_sword(id, by).unwrap().id.as_str();
        assert_eq!(
            (next("short", 1), next("long", 1), next("short", -1)),
            ("regular", "short", "long")
        );
    }

    #[test]
    fn a_match_gets_what_was_picked() {
        let data = data();
        let picks = Picks { map: "switchback".into(), swords: read_swords(" long , short,") };
        let config = picks.config(3, 5);
        let spiders: Vec<&str> = config.players.iter().map(|it| it.spider.as_str()).collect();
        assert_eq!(
            (config.map.as_str(), &spiders[..]),
            ("switchback", &["long", "short", "long"][..])
        );
        assert_eq!(picks.clone().fit(&data), picks);
        // This map was there once, and files still remember it.
        let gone = Picks { map: "first".into(), swords: read_swords("spoon,spoon,long") };
        let fits = gone.fit(&data);
        assert_eq!((fits.map.as_str(), fits.sword(0), fits.sword(1)), (MAP, "regular", "long"));
        assert_eq!(Picks { swords: Vec::new(), ..fits }.sword(2), "short");
    }
}
