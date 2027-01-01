//! What people pick before a match: a sword each, the map, how long it takes, and modifiers. What there
//! is to pick from comes from the data files, so a new sword, map or modifier there
//! shows up by itself.

use crate::controls::MOST_PLAYERS;
use crate::lettering::Sketch;
use crate::looks::from_names;
use harness::data::{MAP, SEAT_SWORDS, spider_with};
use harness::looks::BOT_HEAD;
use sim::{GameData, Level, Look, MOST_WINS, MatchConfig, Mode, ModifierPick, PlayerSetup};

/// What a match on this computer is played with.
#[derive(Clone, Debug, PartialEq)]
pub struct Picks {
    /// File name of the map, without `.toml`.
    pub map: String,
    /// By the names in the feel file, in seat order. If there are more players, it
    /// begins again from the start.
    pub swords: Vec<String>,
    /// The color and head that everybody wishes for, in seat order. Seats that aren't in
    /// here have no wish.
    pub looks: Vec<Look>,
    /// What's switched on. Nothing, until somebody does.
    pub modifiers: Vec<ModifierPick>,
    /// Rounds that win a match, once somebody wants another number than the usual one.
    pub wins_needed: Option<u32>,
    /// Who else there is to fight against, on this computer.
    pub bots: BotPicks,
}

/// How many bots play along on one screen, and how good they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BotPicks {
    /// Nothing, until somebody picks a number. Then there's one for whoever is alone, and
    /// none for two or more people.
    pub wanted: Option<usize>,
    /// The name of their skill in `data/bots.toml`.
    pub skill: String,
}

impl BotPicks {
    /// How many there are next to so many people. They only get seats that nobody has.
    pub fn count(&self, people: usize) -> usize {
        let usual = usize::from(people <= 1);
        self.wanted.unwrap_or(usual).min(MOST_PLAYERS - people.clamp(1, MOST_PLAYERS))
    }

    /// One more or less. It goes around at both ends.
    pub fn turn(&mut self, people: usize, by: isize) {
        let most = MOST_PLAYERS - people.clamp(1, MOST_PLAYERS);
        let next = self.count(people) as isize + by;
        self.wanted = Some(next.rem_euclid(most as isize + 1) as usize);
    }

    /// The next of these skills, or the one before.
    pub fn turn_skill(&mut self, names: &[String], by: isize) {
        let now = names.iter().position(|name| *name == self.skill).unwrap_or(0);
        if !names.is_empty() {
            let next = (now as isize + by).rem_euclid(names.len() as isize);
            self.skill.clone_from(&names[next as usize]);
        }
    }

    /// A person sat down where a bot was, so there's one less from now on.
    pub fn lose_one(&mut self) {
        self.wanted = self.wanted.map(|wanted| wanted.saturating_sub(1));
    }
}

impl Default for Picks {
    fn default() -> Self {
        let swords = SEAT_SWORDS.map(String::from).into();
        let (map, looks, modifiers) = (MAP.into(), Vec::new(), Vec::new());
        Picks { map, swords, looks, modifiers, wins_needed: None, bots: BotPicks::default() }
    }
}

impl Picks {
    pub fn sword(&self, seat: usize) -> &str {
        sword_at(&self.swords, seat)
    }

    pub fn colors(&self) -> Vec<String> {
        self.looks.iter().map(|look| look.color.clone()).collect()
    }

    pub fn heads(&self) -> Vec<String> {
        self.looks.iter().map(|look| look.head.clone()).collect()
    }

    /// The same with bots in the seats after the people. They look like bots, in the color
    /// that whoever sits down there would have, and every match they get other swords.
    pub fn with_bots(
        &self,
        people: usize,
        bots: usize,
        seed: u64,
        swords: &[Sword],
    ) -> MatchConfig {
        let mut config = self.config(people + bots, seed);
        for (seat, player) in config.players.iter_mut().enumerate().skip(people) {
            player.look.head = BOT_HEAD.into();
            let dice = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(17 * seat as u32);
            if let Some(sword) = swords.get(dice as usize % swords.len().max(1)) {
                player.spider = spider_with(&sword.id);
            }
        }
        config
    }

    pub fn config(&self, players: usize, seed: u64) -> MatchConfig {
        let look = |seat: usize| self.looks.get(seat).cloned().unwrap_or_default();
        let player = |seat| PlayerSetup { spider: spider_with(self.sword(seat)), look: look(seat) };
        let players = (0..players).map(player).collect();
        let Picks { map, modifiers, wins_needed, .. } = self.clone();
        MatchConfig { seed, mode: Mode::Versus, map, players, modifiers, wins_needed }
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
        self.looks = from_names(&self.colors(), &self.heads());
        self.modifiers.retain(|pick| data.modifiers.contains_key(&pick.modifier));
        self.wins_needed = self.wins_needed.filter(|wins| (1..=MOST_WINS).contains(wins));
        self
    }
}

/// What a modifier can be, from left to right.
pub const LEVELS: [Option<Level>; 3] = [None, Some(Level::Normal), Some(Level::Strong)];

/// How much of this modifier is on, if it is.
pub fn level_of(picks: &[ModifierPick], modifier: &str) -> Option<Level> {
    picks.iter().find(|pick| pick.modifier == modifier).map(|pick| pick.level)
}

/// Turns it up or down by one. It ends at both ends.
pub fn turn_modifier(picks: &mut Vec<ModifierPick>, modifier: &str, by: isize) {
    let level = level_of(picks, modifier);
    let now = LEVELS.iter().position(|it| *it == level).unwrap_or(0);
    let next = now.saturating_add_signed(by).min(LEVELS.len() - 1);
    set_modifier(picks, modifier, LEVELS[next]);
}

pub fn set_modifier(picks: &mut Vec<ModifierPick>, modifier: &str, level: Option<Level>) {
    picks.retain(|pick| pick.modifier != modifier);
    picks.extend(level.map(|level| ModifierPick { modifier: modifier.into(), level }));
    // Always the same order, whoever switched on what first.
    picks.sort_by(|a, b| a.modifier.cmp(&b.modifier));
}

/// "dust,overgrown=strong", as it's written after `--modifiers`.
pub fn read_modifiers(text: &str) -> Vec<ModifierPick> {
    let mut picks = Vec::new();
    for word in text.split(',').map(str::trim).filter(|word| !word.is_empty()) {
        let (name, level) = word.split_once('=').unwrap_or((word, "normal"));
        let level = if level == "strong" { Level::Strong } else { Level::Normal };
        set_modifier(&mut picks, name, Some(level));
    }
    picks
}

/// What to call a modifier that's on. A strong one says so.
pub fn called(name: &str, level: Level) -> String {
    match level {
        Level::Normal => name.into(),
        Level::Strong => format!("Strong {name}"),
    }
}

/// One more or less round to win, from 1 to `MOST_WINS`. The usual number is no pick, so
/// it stays the usual one when somebody changes the feel file.
pub fn turn_wins(picked: Option<u32>, usual: u32, by: i32) -> Option<u32> {
    let next = picked.unwrap_or(usual).saturating_add_signed(by).clamp(1, MOST_WINS);
    Some(next).filter(|wins| *wins != usual)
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
    pub modifiers: Vec<Twist>,
    /// Rounds that win a match, as the feel file has it.
    pub usual_wins: u32,
}

/// A match modifier.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Twist {
    /// Its file name, without `.toml`.
    pub id: String,
    pub name: String,
    pub does: String,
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
            most_players: map.spawns.len(),
            sketch: Sketch::of(map),
        };
        let twist = |(file, modifier): (&String, &sim::Modifier)| Twist {
            id: file.clone(),
            name: modifier.name.clone(),
            does: modifier.does.clone(),
        };
        let modifiers = data.modifiers.iter().map(twist).collect();
        let maps = data.maps.iter().map(map).collect();
        Choices { swords, maps, modifiers, usual_wins: data.round.wins_needed }
    }

    /// What to call the ones that are on.
    pub fn names_of(&self, picks: &[ModifierPick]) -> Vec<String> {
        let name = |pick: &ModifierPick| {
            let twist = self.modifiers.iter().find(|it| it.id == pick.modifier);
            called(twist.map_or(&pick.modifier, |it| &it.name), pick.level)
        };
        picks.iter().map(name).collect()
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
        assert!(choices.maps.iter().all(|map| map.most_players >= 4));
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
        let swords = read_swords(" long , short,");
        let looks = from_names(&["violet".into()], &["".into(), "skull".into()]);
        let picks = Picks { map: "switchback".into(), swords, looks, ..Picks::default() };
        let config = picks.config(3, 5);
        let looks = config.players.iter().map(|it| (it.look.color.as_str(), it.look.head.as_str()));
        assert_eq!(looks.collect::<Vec<_>>(), [("violet", ""), ("", "skull"), ("", "")]);
        let spiders: Vec<&str> = config.players.iter().map(|it| it.spider.as_str()).collect();
        assert_eq!(
            (config.map.as_str(), &spiders[..]),
            ("switchback", &["long", "short", "long"][..])
        );
        assert_eq!(picks.clone().fit(&data), picks);
        // Somebody has written nonsense into the file that remembers.
        let endless = Picks { wins_needed: Some(1000), ..picks.clone() };
        assert_eq!(endless.fit(&data), picks);
        // This map was there once, and files still remember it.
        let swords = read_swords("spoon,spoon,long");
        let mut gone = Picks { map: "first".into(), swords, ..Picks::default() };
        turn_modifier(&mut gone.modifiers, "spoon", 1);
        gone.looks = vec![Look { color: "beige".into(), head: "alien".into() }];
        turn_modifier(&mut gone.modifiers, "dust", 5);
        let fits = gone.fit(&data);
        assert_eq!((fits.map.as_str(), fits.sword(0), fits.sword(1)), (MAP, "regular", "long"));
        let strong_dust = ModifierPick { modifier: "dust".into(), level: Level::Strong };
        assert_eq!(fits.modifiers, [strong_dust]);
        assert_eq!(fits.looks, [Look { color: "".into(), head: "alien".into() }]);
        assert_eq!(Picks { swords: Vec::new(), ..fits }.sword(2), "short");
    }

    #[test]
    fn modifiers_go_from_off_to_strong_and_stay_in_order() {
        let choices = Choices::new(&data());
        assert!(choices.modifiers.iter().all(|it| !it.name.is_empty() && !it.does.is_empty()));
        let mut picks = Picks::default().modifiers;
        assert!(picks.is_empty(), "everything is off by default");
        for (modifier, by) in [("overgrown", 1), ("dust", 1), ("dust", 1), ("dust", 1)] {
            turn_modifier(&mut picks, modifier, by);
        }
        assert_eq!(choices.names_of(&picks), ["Strong Light as Dust", "Overgrown"]);
        for (modifier, by) in [("overgrown", -1), ("overgrown", -1), ("dust", -1)] {
            turn_modifier(&mut picks, modifier, by);
        }
        assert_eq!(choices.names_of(&picks), ["Light as Dust"]);
        assert_eq!(level_of(&picks, "overgrown"), None);
        let written = read_modifiers("overgrown=strong, dust,overgrown,");
        assert_eq!(choices.names_of(&written), ["Light as Dust", "Overgrown"]);
    }
}
