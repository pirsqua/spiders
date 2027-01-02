//! What people pick before a match: a sword each, the map, how long it takes, and modifiers. What there
//! is to pick from comes from the data files, so a new sword, map or modifier there
//! shows up by itself.

use crate::controls::MOST_PLAYERS;
use crate::lettering::Sketch;
use crate::looks::from_names;
use harness::data::{MAP, SEAT_SWORDS, spider_with};
use harness::looks::BOT_HEAD;
use sim::{
    GameData, Level, Look, MOST_WINS, MatchConfig, Mode, ModifierPick, Often, PlayerSetup,
    WeaponKind, WeaponPicks,
};

/// What a match on this computer is played with.
#[derive(Clone, Debug, PartialEq)]
pub struct Picks {
    /// File names of the maps, without `.toml`. Either one, or all of them, and then
    /// every round is on another one.
    pub maps: Vec<String>,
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
    /// Which weapons appear, and how often.
    pub weapons: WeaponPicks,
    /// Who else there is to fight against, on this computer.
    pub bots: BotPicks,
}

/// How many bots play along on one screen, and how good they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BotPicks {
    /// Nothing, until somebody picks a number. Without one, there's a bot for whoever is
    /// alone, and none for two or more people.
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

    /// Somebody sat down, and now there are so many people. Next to others, the seats that
    /// are left stay empty until somebody adds a bot from then on: whoever picked some
    /// before did that for fewer people.
    pub fn sit_down(&mut self, people: usize) {
        if people > 1 {
            // Whoever wanted none still wants none, also when they're alone again.
            self.wanted = self.wanted.filter(|wanted| *wanted == 0);
        }
    }
}

impl Default for Picks {
    fn default() -> Self {
        let swords = SEAT_SWORDS.map(String::from).into();
        Picks {
            maps: vec![MAP.into()],
            swords,
            looks: Vec::new(),
            modifiers: Vec::new(),
            wins_needed: None,
            weapons: WeaponPicks::default(),
            bots: BotPicks::default(),
        }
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
        let Picks { maps, modifiers, wins_needed, weapons, .. } = self.clone();
        MatchConfig { seed, mode: Mode::Versus, maps, players, modifiers, wins_needed, weapons }
    }

    /// Replaces what isn't in the data files anymore. A match doesn't start with
    /// that, and it's no reason to keep somebody from playing.
    pub fn fit(mut self, data: &GameData) -> Self {
        if self.maps.len() > 1 || self.maps == [ALL_MAPS] {
            // There may be new ones since the last time.
            self.maps = data.maps.keys().cloned().collect();
        } else if self.maps.iter().all(|map| !data.maps.contains_key(map)) {
            self.maps = Picks::default().maps;
            // That one may be gone as well.
            if !data.maps.contains_key(MAP)
                && let Some(other) = data.maps.keys().next()
            {
                self.maps = vec![other.clone()];
            }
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

/// What `read_maps` calls all of them, when every round is on another one.
const ALL_MAPS: &str = "all";

/// "switchback" or "all", as it's written after `--map` and in the file that remembers.
/// Which ones these are is up to [`Picks::fit`].
pub fn read_maps(text: &str) -> Vec<String> {
    vec![text.trim().into()]
}

pub fn write_maps(maps: &[String]) -> String {
    match maps {
        [map] => map.clone(),
        _ => ALL_MAPS.into(),
    }
}

/// How many weapons can appear, from left to right.
pub const OFTEN: [(Often, &str); 4] =
    [(Often::Never, "none"), (Often::Few, "few"), (Often::Normal, "normal"), (Often::Many, "many")];

/// A weapon's name for people, and the one for files.
pub fn weapon_name(kind: WeaponKind) -> (&'static str, &'static str) {
    match kind {
        WeaponKind::Pistol => ("Pistol", "pistol"),
        WeaponKind::Shotgun => ("Shotgun", "shotgun"),
        WeaponKind::Spear => ("Spear", "spear"),
        WeaponKind::Grenade => ("Grenade", "grenade"),
        WeaponKind::Blade => ("Extra sword", "sword"),
    }
}

/// "few,-pistol,-sword", as it's written after `--weapons` and in the file that
/// remembers: how many there are, and which ones aren't.
pub fn read_weapons(text: &str) -> WeaponPicks {
    let mut picks = WeaponPicks::default();
    for word in text.split(',').map(str::trim) {
        if let Some((often, _)) = OFTEN.iter().find(|(_, name)| *name == word) {
            picks.often = *often;
        }
        let is_off = |kind: &WeaponKind| word.strip_prefix('-') == Some(weapon_name(*kind).1);
        picks.off.extend(WeaponKind::ALL.into_iter().find(is_off));
    }
    picks.off = WeaponKind::ALL.into_iter().filter(|kind| picks.off.contains(kind)).collect();
    picks
}

/// Left and right through how many there are. It ends at both ends.
pub fn turn_often(picks: &mut WeaponPicks, by: isize) {
    let now = often_step(picks);
    picks.often = OFTEN[now.saturating_add_signed(by).min(OFTEN.len() - 1)].0;
}

/// Which of the steps in `OFTEN` it is.
pub fn often_step(picks: &WeaponPicks) -> usize {
    OFTEN.iter().position(|(often, _)| *often == picks.often).unwrap_or(0)
}

/// Lets this kind appear, or not.
pub fn set_weapon(picks: &mut WeaponPicks, kind: WeaponKind, is_on: bool) {
    let is_off = |other: &WeaponKind| match *other == kind {
        true => !is_on,
        false => picks.off.contains(other),
    };
    // Always the same order, whatever somebody switched off first.
    picks.off = WeaponKind::ALL.into_iter().filter(is_off).collect();
}

/// For the button that leads to them, in very few words.
pub fn weapons_in_short(picks: &WeaponPicks) -> String {
    let (kinds, often) = (WeaponKind::ALL.len(), OFTEN[often_step(picks)].1);
    match picks.off.len() {
        _ if picks.is_swords_only() => OFTEN[0].1.into(),
        0 => often.into(),
        off => format!("{often}, {} of {kinds}", kinds - off),
    }
}

/// For people who can't change them. Nothing if it's all as usual.
pub fn weapons_in_words(picks: &WeaponPicks) -> Option<String> {
    if *picks == WeaponPicks::default() {
        return None;
    }
    if picks.is_swords_only() {
        return Some("Swords only".into());
    }
    let what = match picks.often {
        Often::Few => "Few weapons",
        Often::Many => "Many weapons",
        Often::Never | Often::Normal => "Weapons",
    };
    let names = |off: bool| {
        let kinds = WeaponKind::ALL.iter().filter(|kind| picks.off.contains(kind) == off);
        kinds.map(|kind| weapon_name(*kind).0.to_lowercase()).collect::<Vec<_>>().join(", ")
    };
    Some(match picks.off.len() {
        0 => what.into(),
        1 | 2 => format!("{what} without {}", names(true)),
        _ => format!("{what}, only {}", names(false)),
    })
}

pub fn write_weapons(picks: &WeaponPicks) -> String {
    let often = OFTEN.iter().filter(|(often, _)| *often == picks.often);
    let off = picks.off.iter().map(|kind| format!("-{}", weapon_name(*kind).1));
    often.map(|(_, name)| name.to_string()).chain(off).collect::<Vec<_>>().join(",")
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
    /// Its file name, without `.toml`, or all of them on the one that stands for every map.
    pub maps: Vec<String>,
    pub name: String,
    /// How many can start there.
    pub most_players: usize,
    /// One for each of them.
    pub sketches: Vec<Sketch>,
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
            maps: vec![file.clone()],
            name: map.name.clone(),
            most_players: map.spawns.len(),
            sketches: vec![Sketch::of(map)],
        };
        let twist = |(file, modifier): (&String, &sim::Modifier)| Twist {
            id: file.clone(),
            name: modifier.name.clone(),
            does: modifier.does.clone(),
        };
        let modifiers = data.modifiers.iter().map(twist).collect();
        let mut maps: Vec<Place> = data.maps.iter().map(map).collect();
        if maps.len() > 1 {
            maps.push(Place {
                maps: data.maps.keys().cloned().collect(),
                name: "All maps".into(),
                most_players: maps.iter().map(|map| map.most_players).min().unwrap_or(0),
                sketches: data.maps.values().map(Sketch::of).collect(),
            });
        }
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

    pub fn map_number(&self, maps: &[String]) -> Option<usize> {
        self.maps.iter().position(|place| place.maps == maps)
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
        let maps: Vec<_> = choices.maps.iter().map(|map| map.maps.join("+")).collect();
        assert_eq!(maps, ["bridge", "switchback", "bridge+switchback"]);
        assert_eq!(choices.map_number(&[MAP.into()]), Some(0));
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
        let picks = Picks { maps: vec!["switchback".into()], swords, looks, ..Picks::default() };
        let config = picks.config(3, 5);
        let looks = config.players.iter().map(|it| (it.look.color.as_str(), it.look.head.as_str()));
        assert_eq!(looks.collect::<Vec<_>>(), [("violet", ""), ("", "skull"), ("", "")]);
        let spiders: Vec<&str> = config.players.iter().map(|it| it.spider.as_str()).collect();
        assert_eq!(
            (config.maps[0].as_str(), &spiders[..]),
            ("switchback", &["long", "short", "long"][..])
        );
        assert_eq!(picks.clone().fit(&data), picks);
        // Somebody has written nonsense into the file that remembers.
        let endless = Picks { wins_needed: Some(1000), ..picks.clone() };
        assert_eq!(endless.fit(&data), picks);
        // This map was there once, and files still remember it.
        let swords = read_swords("spoon,spoon,long");
        let mut gone = Picks { maps: vec!["first".into()], swords, ..Picks::default() };
        turn_modifier(&mut gone.modifiers, "spoon", 1);
        gone.looks = vec![Look { color: "beige".into(), head: "alien".into() }];
        turn_modifier(&mut gone.modifiers, "dust", 5);
        let fits = gone.fit(&data);
        assert_eq!((fits.maps[0].as_str(), fits.sword(0), fits.sword(1)), (MAP, "regular", "long"));
        let strong_dust = ModifierPick { modifier: "dust".into(), level: Level::Strong };
        assert_eq!(fits.modifiers, [strong_dust]);
        assert_eq!(fits.looks, [Look { color: "".into(), head: "alien".into() }]);
        assert_eq!(Picks { swords: Vec::new(), ..fits }.sword(2), "short");
    }

    #[test]
    fn without_the_usual_map_any_other_one_does() {
        let mut data = data();
        data.maps.remove(MAP);
        assert_eq!(Picks::default().fit(&data).maps, ["switchback"]);
    }

    #[test]
    fn all_maps_are_the_ones_there_are_now() {
        let data = data();
        for maps in [read_maps("all"), vec!["bridge".into(), "gone".into()]] {
            let picks = Picks { maps, ..Picks::default() }.fit(&data);
            assert_eq!(picks.maps, ["bridge", "switchback"]);
            assert_eq!(write_maps(&picks.maps), "all");
            assert_eq!(Choices::new(&data).map_number(&picks.maps), Some(2));
        }
        assert_eq!(write_maps(&read_maps("bridge")), "bridge");
    }

    #[test]
    fn weapons_are_written_as_one_word_each() {
        assert_eq!(read_weapons(""), WeaponPicks::default());
        assert_eq!(read_weapons("nonsense,-spoon,"), WeaponPicks::default());
        let picks = read_weapons("-sword, many,-pistol");
        assert_eq!(picks.often, Often::Many);
        assert_eq!(picks.off, [WeaponKind::Pistol, WeaponKind::Blade]);
        assert_eq!(write_weapons(&picks), "many,-pistol,-sword");
        assert_eq!(write_weapons(&WeaponPicks::default()), "normal");
    }

    #[test]
    fn weapons_turn_on_and_off_and_say_so() {
        let mut picks = WeaponPicks::default();
        assert_eq!((weapons_in_short(&picks), weapons_in_words(&picks)), ("normal".into(), None));
        turn_often(&mut picks, 5);
        set_weapon(&mut picks, WeaponKind::Blade, false);
        set_weapon(&mut picks, WeaponKind::Pistol, false);
        set_weapon(&mut picks, WeaponKind::Pistol, false);
        assert_eq!(weapons_in_short(&picks), "many, 3 of 5");
        let words = "Many weapons without pistol, extra sword";
        assert_eq!(weapons_in_words(&picks).unwrap(), words);
        turn_often(&mut picks, -2);
        set_weapon(&mut picks, WeaponKind::Spear, false);
        assert_eq!(weapons_in_words(&picks).unwrap(), "Few weapons, only shotgun, grenade");
        set_weapon(&mut picks, WeaponKind::Spear, true);
        assert_eq!(picks.off, [WeaponKind::Pistol, WeaponKind::Blade]);
        WeaponKind::ALL.iter().for_each(|kind| set_weapon(&mut picks, *kind, false));
        assert_eq!(weapons_in_short(&picks), "none");
        assert_eq!(weapons_in_words(&picks).unwrap(), "Swords only");
        let mut none = WeaponPicks::default();
        turn_often(&mut none, -9);
        assert_eq!((none.often, weapons_in_short(&none)), (Often::Never, "none".into()));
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
