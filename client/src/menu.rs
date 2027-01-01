//! What the menu shows and how you move through it. No graphics and no
//! network in here: a press goes in, and sometimes an order comes out.

use crate::address::{Address, PORT};
use crate::comfort::{Amount, Comfort};
use crate::controls::MOST_PLAYERS;
use crate::picks::{self, BotPicks, Choices, LEVELS, OFTEN, turn_wins};
use crate::remembered::{NAME_LENGTH, can_be_shown, clean, clean_name, fits_in_name};
use crate::replays::Entry;
use crate::speaker::{LOUDEST, TO_START_WITH};
use sim::{MOST_WINS, ModifierPick, WeaponKind, WeaponPicks};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    /// No menu, the match is running.
    Closed,
    Start,
    /// Who plays on this screen.
    JoinHere,
    /// Where they fight.
    Map(Ahead),
    /// What makes the next match a different one.
    Modifiers(Ahead),
    /// What appears around the map in it.
    Weapons(Ahead),
    /// A match on this computer stands still.
    Paused,
    /// Name, and the address when joining.
    Form(Goal),
    /// Digits for people without a keyboard.
    Keypad,
    /// Letters for them, to write their name in this form.
    Letters(Goal),
    /// Matches from before, to watch them again.
    Replays,
    /// Which devices play at this computer.
    Players(Goal),
    /// Everyone comes together before the match.
    Lobby(Goal),
    /// Everybody else dropped out of the match, and the next round waits for them.
    Waiting,
    /// We did, and want back in.
    Returning,
    /// "Really leave?", while the match goes on.
    Leave,
    /// How much the picture shakes and flashes.
    Comfort(Behind),
    /// Why there's no match, or not anymore.
    Over(String),
}

/// The screen that somebody comes from and goes back to.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Behind {
    Start,
    Paused,
    Leave,
}

/// What comes after the map, or after the modifiers.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Ahead {
    /// The match on this screen.
    Match,
    /// Back to the lobby, where everyone sees it.
    Lobby,
}

/// The two ways into an online match.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Goal {
    Open,
    Join,
}

/// Something in the menu that can be picked.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// Into the last online match, if that one may still be running.
    BackToMatch,
    PlayHere,
    Open,
    Join,
    Replays,
    /// Left and right make everything softer or louder.
    Volume,
    /// Leads to the next two, from wherever the volume is.
    Comfort,
    /// Left and right turn these up and down.
    Shake,
    Flashes,
    Quit,
    /// Everyone on this screen has what they want.
    StartHere,
    /// How many bots play along, and how good they are. Left and right change them.
    Bots,
    Skill,
    /// One of the maps.
    Map(usize),
    /// Leads to them from the lobby.
    PickMap,
    /// How many won rounds a match takes. Left and right change it, below the maps.
    Wins,
    /// Leads to the modifiers, from the map and from the lobby.
    Modifiers,
    /// One of them. Left and right turn it up or down.
    Modifier(usize),
    /// Leads to the weapons, from the map and from the lobby.
    Weapons,
    /// How many of them appear. Left and right change it.
    Often,
    /// One kind, by its place in `WeaponKind::ALL`. Left and right switch it off and on.
    Weapon(usize),
    /// Begins a new one, because somebody wants to join.
    OneMore,
    GoOn,
    Restart,
    /// Back to everybody's picks and the maps, with the same players.
    PickAgain,
    Address,
    Name,
    /// From the form to the players.
    Next,
    /// From the players into the lobby.
    Connect,
    StartMatch,
    /// Stays in the running match.
    Stay,
    LeaveMatch,
    /// Opens or joins again after a match.
    Again,
    /// One from the list, counted from the newest.
    Replay(usize),
    /// The next page of the list, and the one before.
    Older,
    Newer,
    Key(char),
    Erase,
    Clear,
    Done,
    Back,
}

/// Something that the person at the screen did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    Confirm {
        gamepad: bool,
    },
    /// The button on a gamepad that begins, ends a pause and says "done".
    Start,
    Back,
    Type(char),
    Erase,
    /// The upper one of the four buttons on a gamepad.
    Upper,
    Paste(String),
    /// The mouse moved onto this item.
    Point(usize),
    Click(usize),
}

/// What the rest of the game has to do now.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// Begins a match on this screen, on the map that's picked.
    PlayHere,
    /// The map that's picked is the one for everybody in the lobby.
    TakeMap,
    /// Ends the pause.
    GoOn,
    /// The same players once more, from the first round on.
    Restart,
    OneMore,
    PickAgain,
    Quit,
    /// For whoever pressed it, and everybody else who played here.
    BackToMatch,
    Connect(Goal),
    StartMatch,
    /// Leaves whatever is running, here or online.
    Leave,
    Again,
    /// Looks for replays and shows the list.
    ListReplays,
    Watch(usize),
}

/// The place of the light when nothing is lit: one before the first item.
const NOWHERE: usize = usize::MAX;

/// How many replays fit on the screen.
pub const REPLAYS_PER_PAGE: usize = 6;

/// The digits as on a phone, and what an address needs besides them.
const KEYPAD: [Item; 15] = [
    Item::Key('1'),
    Item::Key('2'),
    Item::Key('3'),
    Item::Key('4'),
    Item::Key('5'),
    Item::Key('6'),
    Item::Key('7'),
    Item::Key('8'),
    Item::Key('9'),
    Item::Key('.'),
    Item::Key('0'),
    Item::Key(':'),
    Item::Erase,
    Item::Clear,
    Item::Done,
];

/// Everything that a name can have, and most of what it needs.
fn letters() -> Vec<Item> {
    let keys = ('A'..='Z').chain('0'..='9').chain([' ']).map(Item::Key);
    keys.chain([Item::Erase, Item::Clear, Item::Done]).collect()
}

/// The longest name that a computer on the internet can have.
const ADDRESS_LENGTH: usize = 253;

pub struct Menu {
    screen: Screen,
    /// Which item is lit up.
    at: usize,
    pub name: String,
    pub address: String,
    /// Where to open a match.
    pub port: u16,
    /// From 0, which is off, to `LOUDEST`.
    pub volume: u8,
    /// How much this screen shakes and flashes.
    pub comfort: Comfort,
    /// The swords and maps there are.
    pub choices: Choices,
    /// Which of the maps is picked.
    pub map: usize,
    /// Which modifiers are on.
    pub modifiers: Vec<ModifierPick>,
    /// Rounds that win, if somebody picked another number than the usual one.
    pub wins_needed: Option<u32>,
    /// Which weapons appear, and how often.
    pub weapons: WeaponPicks,
    /// Who else there is to fight against on this screen.
    pub bots: BotPicks,
    /// The names of what they can be, from the weakest to the strongest.
    pub skills: Vec<String>,
    /// How many people have a seat here.
    pub people: usize,
    /// There's an online match that may still be running.
    pub can_go_back: bool,
    pub replays: Vec<Entry>,
    /// Where they are.
    pub replay_folder: PathBuf,
    /// Which part of the list is on the screen, and which replay was picked.
    page: usize,
    picked: usize,
    /// What's wrong with what was typed.
    pub note: Option<String>,
    /// Someone wants to join a full match. That's how many would play then.
    pub one_more: Option<usize>,
}

impl Menu {
    pub fn new(name: &str, address: &str) -> Self {
        Menu {
            screen: Screen::Start,
            at: 0,
            name: clean_name(name),
            address: address.into(),
            port: PORT,
            volume: TO_START_WITH,
            comfort: Comfort::default(),
            choices: Choices::default(),
            map: 0,
            modifiers: Vec::new(),
            wins_needed: None,
            weapons: WeaponPicks::default(),
            bots: BotPicks::default(),
            skills: Vec::new(),
            people: 0,
            can_go_back: false,
            replays: Vec::new(),
            replay_folder: PathBuf::new(),
            page: 0,
            picked: 0,
            note: None,
            one_more: None,
        }
    }

    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    pub fn is_open(&self) -> bool {
        self.screen != Screen::Closed
    }

    /// Whether a match on this computer stands still behind the menu.
    pub fn is_paused(&self) -> bool {
        matches!(self.screen, Screen::Paused | Screen::Comfort(Behind::Paused))
    }

    pub fn show(&mut self, screen: Screen) {
        if self.screen != screen {
            self.screen = screen;
            // Guests in the lobby only wait, and people press buttons while they
            // do that. So nothing is lit there until somebody moves. The same goes for
            // whoever was just in the middle of a fight.
            self.at = match self.screen {
                Screen::Lobby(Goal::Join) | Screen::Waiting | Screen::Returning => NOWHERE,
                Screen::Map(_) => self.map,
                _ => 0,
            };
            self.note = None;
        }
        // Back from watching one, the light is still on it.
        if self.screen == Screen::Replays {
            self.at = self.picked.saturating_sub(self.page * REPLAYS_PER_PAGE);
        }
    }

    /// Puts the light on this item, if the screen has it.
    fn light(&mut self, item: Item) {
        self.at = self.items().iter().position(|other| *other == item).unwrap_or(0);
    }

    /// What there is to pick from, after the data files were read. The same map
    /// stays picked, whatever its number is now.
    pub fn offer(&mut self, choices: Choices) {
        let picked = self.choices.maps.get(self.map).map(|place| place.maps.clone());
        let was_all = picked.as_ref().is_some_and(|maps| maps.len() > 1);
        self.modifiers.retain(|pick| choices.modifiers.iter().any(|it| it.id == pick.modifier));
        self.choices = choices;
        match self.choices.maps.last() {
            Some(all) if was_all => self.pick_maps(&all.maps.clone()),
            _ => self.pick_maps(&picked.unwrap_or_default()),
        }
    }

    /// Picks this one, or all of them, if they're there.
    pub fn pick_maps(&mut self, maps: &[String]) {
        self.map = self.choices.map_number(maps).unwrap_or(0);
        if matches!(self.screen, Screen::Map(_)) {
            self.at = self.map;
        }
    }

    pub fn show_replays(&mut self, replays: Vec<Entry>, folder: PathBuf) {
        (self.replays, self.replay_folder) = (replays, folder);
        (self.page, self.picked) = (0, 0);
        self.show(Screen::Replays);
    }

    /// What can be picked on this screen, from top to bottom.
    pub fn items(&self) -> Vec<Item> {
        match self.screen {
            Screen::Closed => vec![],
            Screen::Start => {
                let back = self.can_go_back.then_some(Item::BackToMatch);
                let play = [Item::PlayHere, Item::Open, Item::Join, Item::Replays];
                let rest = [Item::Volume, Item::Comfort, Item::Quit];
                back.into_iter().chain(play).chain(rest).collect()
            }
            Screen::JoinHere => {
                let mut items = vec![Item::StartHere];
                if self.people < MOST_PLAYERS && !self.skills.is_empty() {
                    items.push(Item::Bots);
                    items.extend((self.bot_count() > 0).then_some(Item::Skill));
                }
                items.push(Item::Back);
                items
            }
            Screen::Map(_) => {
                let maps = (0..self.choices.maps.len()).map(Item::Map);
                // The lobby has its own way to the weapons and the modifiers.
                let is_here = self.screen == Screen::Map(Ahead::Match);
                let weapons = is_here.then_some(Item::Weapons);
                let leads_there = is_here && !self.choices.modifiers.is_empty();
                let more = weapons.into_iter().chain(leads_there.then_some(Item::Modifiers));
                maps.chain([Item::Wins]).chain(more).chain([Item::Back]).collect()
            }
            Screen::Modifiers(_) => {
                let all = (0..self.choices.modifiers.len()).map(Item::Modifier);
                all.chain([Item::Back]).collect()
            }
            Screen::Weapons(_) => {
                let kinds = (0..WeaponKind::ALL.len()).map(Item::Weapon);
                [Item::Often].into_iter().chain(kinds).chain([Item::Back]).collect()
            }
            Screen::Paused => {
                let mut items = vec![Item::GoOn, Item::Restart, Item::PickAgain];
                items.extend([Item::Volume, Item::Comfort, Item::LeaveMatch]);
                if self.one_more.is_some() {
                    items.insert(0, Item::OneMore);
                }
                items
            }
            Screen::Form(Goal::Open) => vec![Item::Name, Item::Next, Item::Back],
            Screen::Form(Goal::Join) => vec![Item::Address, Item::Name, Item::Next, Item::Back],
            Screen::Keypad => KEYPAD.to_vec(),
            Screen::Letters(_) => letters(),
            Screen::Replays => self.replay_items(),
            Screen::Players(_) => vec![Item::Connect, Item::Back],
            Screen::Lobby(Goal::Open) => {
                let modifiers = (!self.choices.modifiers.is_empty()).then_some(Item::Modifiers);
                let items = [Item::StartMatch, Item::PickMap, Item::Weapons];
                let items = items.into_iter().chain(modifiers);
                items.chain([Item::LeaveMatch]).collect()
            }
            Screen::Lobby(Goal::Join) | Screen::Waiting | Screen::Returning => {
                vec![Item::LeaveMatch]
            }
            Screen::Leave => vec![Item::Stay, Item::Volume, Item::Comfort, Item::LeaveMatch],
            Screen::Comfort(_) => vec![Item::Shake, Item::Flashes, Item::Back],
            Screen::Over(_) => vec![Item::Again, Item::Back],
        }
    }

    fn replay_items(&self) -> Vec<Item> {
        let first = self.page * REPLAYS_PER_PAGE;
        let end = self.replays.len().min(first + REPLAYS_PER_PAGE);
        let mut items: Vec<Item> = (first..end).map(Item::Replay).collect();
        items.extend((end < self.replays.len()).then_some(Item::Older));
        items.extend((self.page > 0).then_some(Item::Newer));
        items.push(Item::Back);
        items
    }

    /// The light stays on the button that turned the page, as long as it's there.
    fn turn_page(&mut self, by: isize) {
        let lit = self.lit();
        let last = self.replays.len().saturating_sub(1) / REPLAYS_PER_PAGE;
        self.page = self.page.saturating_add_signed(by).min(last);
        self.at = self.items().iter().position(|item| Some(*item) == lit).unwrap_or(0);
    }

    /// The item that's lit up, if there's a menu.
    pub fn lit(&self) -> Option<Item> {
        self.items().get(self.at).copied()
    }

    pub fn press(&mut self, press: Press) -> Option<Order> {
        let order = self.follow(press);
        if let Some(Item::Map(map)) = self.lit() {
            self.map = map;
        }
        order
    }

    fn follow(&mut self, press: Press) -> Option<Order> {
        match press {
            Press::Up => self.step(-1),
            Press::Down => self.step(1),
            Press::Left => self.step_sideways(-1),
            Press::Right => self.step_sideways(1),
            Press::Point(item) => self.at = item.min(self.items().len().saturating_sub(1)),
            Press::Click(item) => {
                self.press(Press::Point(item));
                // A click into a field is there to type in it.
                if !matches!(self.lit(), Some(Item::Address | Item::Name)) {
                    return self.pick(self.lit()?);
                }
            }
            Press::Confirm { gamepad: true } => return self.pick_by_gamepad(self.lit()?),
            Press::Confirm { gamepad: false } => return self.pick(self.lit()?),
            Press::Start => match self.screen {
                Screen::Paused | Screen::Leave => return self.go_back(),
                Screen::Keypad | Screen::Letters(_) => return self.pick(Item::Done),
                Screen::Modifiers(_) | Screen::Weapons(_) | Screen::Comfort(_) => {
                    return self.go_back();
                }
                Screen::Waiting | Screen::Returning if self.lit().is_none() => {
                    return self.go_back();
                }
                // It says "go on", and not "one more round".
                Screen::Map(_) if self.lit() == Some(Item::Wins) => {
                    return self.pick(Item::Map(self.map));
                }
                _ => return self.pick_by_gamepad(self.lit()?),
            },
            Press::Back => return self.go_back(),
            Press::Type(c) => self.write(c),
            Press::Erase => self.erase(),
            Press::Upper => {}
            Press::Paste(text) => self.paste(&text),
        }
        None
    }

    /// How many keys the keypad has in a row, if this is one.
    pub fn keypad_width(&self) -> Option<usize> {
        match self.screen {
            Screen::Keypad => Some(3),
            Screen::Letters(_) => Some(10),
            _ => None,
        }
    }

    /// Up and down go around. On the keypad they go from row to row.
    fn step(&mut self, by: isize) {
        // The maps are next to each other, so all of them are one step.
        if matches!(self.screen, Screen::Map(_)) {
            let maps = self.choices.maps.len();
            let below = self.items().len() - maps;
            let now = self.at.saturating_add(1).saturating_sub(maps);
            let next = (now as isize + by).rem_euclid(below as isize + 1) as usize;
            self.at = if next == 0 { self.map } else { maps + next - 1 };
            return;
        }
        self.move_by(by * self.keypad_width().unwrap_or(1) as isize);
    }

    fn step_sideways(&mut self, by: isize) {
        match self.screen {
            Screen::Keypad | Screen::Letters(_) => self.move_by(by),
            Screen::Replays => self.turn_page(by),
            Screen::Map(_) if matches!(self.lit(), Some(Item::Map(_))) => {
                let count = self.choices.maps.len() as isize;
                self.at = (self.at as isize + by).rem_euclid(count) as usize;
            }
            Screen::Map(_) if self.lit() == Some(Item::Wins) => {
                let usual = self.choices.usual_wins;
                self.wins_needed = turn_wins(self.wins_needed, usual, by as i32);
            }
            Screen::Modifiers(_) => {
                if let Some(Item::Modifier(number)) = self.lit()
                    && let Some(twist) = self.choices.modifiers.get(number)
                {
                    picks::turn_modifier(&mut self.modifiers, &twist.id, by);
                }
            }
            Screen::Weapons(_) => match self.lit() {
                Some(Item::Often) => picks::turn_often(&mut self.weapons, by),
                Some(Item::Weapon(number)) => self.switch_weapon(number, by > 0),
                _ => {}
            },
            Screen::Comfort(_) => {
                if let Some(amount) = self.lit_amount() {
                    *amount = amount.turned(by);
                }
            }
            _ if self.lit() == Some(Item::Bots) => self.turn_bots(by),
            _ if self.lit() == Some(Item::Skill) => self.turn_skill(by),
            _ if self.lit() == Some(Item::Volume) => {
                self.volume = self.volume.saturating_add_signed(by as i8).min(LOUDEST);
            }
            _ => {}
        }
    }

    fn switch_weapon(&mut self, number: usize, is_on: bool) {
        if let Some(kind) = WeaponKind::ALL.get(number) {
            picks::set_weapon(&mut self.weapons, *kind, is_on);
        }
    }

    /// What left and right change on the screen for shaking and flashes.
    fn lit_amount(&mut self) -> Option<&mut Amount> {
        match self.lit() {
            Some(Item::Shake) => Some(&mut self.comfort.shake),
            Some(Item::Flashes) => Some(&mut self.comfort.flashes),
            _ => None,
        }
    }

    /// How many bots there will be next to the people who have a seat.
    pub fn bot_count(&self) -> usize {
        if self.skills.is_empty() { 0 } else { self.bots.count(self.people) }
    }

    /// So many more or less.
    pub fn turn_bots(&mut self, by: isize) {
        self.bots.turn(self.people, by);
    }

    pub fn turn_skill(&mut self, by: isize) {
        self.bots.turn_skill(&self.skills, by);
    }

    /// What the bots can be, after the file was read. If theirs is gone, they're in the
    /// middle.
    pub fn offer_skills(&mut self, skills: Vec<String>) {
        if !skills.contains(&self.bots.skill) {
            self.bots.skill = skills.get(skills.len() / 2).cloned().unwrap_or_default();
        }
        self.skills = skills;
    }

    /// Rounds that win the next match.
    pub fn wins(&self) -> u32 {
        self.wins_needed.unwrap_or(self.choices.usual_wins)
    }

    fn move_by(&mut self, by: isize) {
        let count = self.items().len() as isize;
        if count > 0 {
            self.at = (self.at as isize + by).rem_euclid(count) as usize;
        }
    }

    /// A gamepad can't type, so it needs keys on the screen for that. And if
    /// everything is filled in from the last time, it goes on at once.
    fn pick_by_gamepad(&mut self, item: Item) -> Option<Order> {
        match (item, &self.screen) {
            (Item::Address, _) => self.show(Screen::Keypad),
            (Item::Name, Screen::Form(goal)) => self.show(Screen::Letters(*goal)),
            (Item::Open | Item::Join, _) => {
                self.pick(item);
                if self.unfinished().is_none() {
                    self.light(Item::Next);
                }
            }
            _ => return self.pick(item),
        }
        None
    }

    fn pick(&mut self, item: Item) -> Option<Order> {
        match item {
            Item::BackToMatch => return Some(Order::BackToMatch),
            Item::PlayHere => self.show(Screen::JoinHere),
            Item::StartHere => self.show(Screen::Map(Ahead::Match)),
            // For people with only a mouse. They go around.
            Item::Bots => self.turn_bots(1),
            Item::Skill => self.turn_skill(1),
            Item::PickMap => self.show(Screen::Map(Ahead::Lobby)),
            Item::Modifiers => match self.screen {
                Screen::Lobby(_) => self.show(Screen::Modifiers(Ahead::Lobby)),
                _ => self.show(Screen::Modifiers(Ahead::Match)),
            },
            Item::Weapons => match self.screen {
                Screen::Lobby(_) => self.show(Screen::Weapons(Ahead::Lobby)),
                _ => self.show(Screen::Weapons(Ahead::Match)),
            },
            // The same for these, and after "many" it's none again.
            Item::Often => {
                let next = (picks::often_step(&self.weapons) + 1) % OFTEN.len();
                self.weapons.often = OFTEN[next].0;
            }
            Item::Weapon(number) => {
                let kind = WeaponKind::ALL.get(number);
                let is_off = kind.is_some_and(|kind| self.weapons.off.contains(kind));
                self.switch_weapon(number, is_off);
            }
            // One more, for people with only a mouse, and after the most it's one again.
            Item::Wins => {
                let by = if self.wins() >= MOST_WINS { 1 - self.wins() as i32 } else { 1 };
                self.wins_needed = turn_wins(self.wins_needed, self.choices.usual_wins, by);
            }
            // The next level, for people with only a mouse, and off after the last one.
            Item::Modifier(number) => {
                if let Some(twist) = self.choices.modifiers.get(number) {
                    let level = picks::level_of(&self.modifiers, &twist.id);
                    let now = LEVELS.iter().position(|it| *it == level).unwrap_or(0);
                    let next = LEVELS[(now + 1) % LEVELS.len()];
                    picks::set_modifier(&mut self.modifiers, &twist.id, next);
                }
            }
            Item::Map(map) => {
                self.map = map;
                return Some(match self.screen {
                    Screen::Map(Ahead::Lobby) => Order::TakeMap,
                    _ => Order::PlayHere,
                });
            }
            Item::PickAgain => return Some(Order::PickAgain),
            Item::OneMore => return Some(Order::OneMore),
            Item::GoOn => return Some(Order::GoOn),
            Item::Restart => return Some(Order::Restart),
            Item::Quit => return Some(Order::Quit),
            // One step louder, for people with only a mouse. After the loudest one
            // it's off.
            Item::Volume => self.volume = (self.volume + 1) % (LOUDEST + 1),
            Item::Comfort => self.show(Screen::Comfort(match self.screen {
                Screen::Paused => Behind::Paused,
                Screen::Leave => Behind::Leave,
                _ => Behind::Start,
            })),
            // It goes around, like the modifiers.
            Item::Shake | Item::Flashes => {
                if let Some(amount) = self.lit_amount() {
                    *amount = amount.next();
                }
            }
            Item::Open => self.show(Screen::Form(Goal::Open)),
            Item::Join => self.show(Screen::Form(Goal::Join)),
            Item::Replays => return Some(Order::ListReplays),
            Item::Replay(replay) => {
                self.picked = replay;
                return Some(Order::Watch(replay));
            }
            Item::Older => self.turn_page(1),
            Item::Newer => self.turn_page(-1),
            // Enter in a field goes on to the next one.
            Item::Address => {
                self.note = Address::read(&self.address).err();
                if self.note.is_none() {
                    self.step(1);
                }
            }
            Item::Name => self.step(1),
            Item::Next => self.finish_form(),
            Item::Connect => {
                if let Screen::Players(goal) = self.screen {
                    return Some(Order::Connect(goal));
                }
            }
            Item::StartMatch => return Some(Order::StartMatch),
            Item::Stay => self.show(Screen::Closed),
            Item::LeaveMatch => return Some(Order::Leave),
            Item::Again => return Some(Order::Again),
            Item::Key(c) => {
                // Like people write names: a capital letter, and then small ones.
                let goes_on = self.name.ends_with(|last: char| last.is_ascii_alphabetic());
                let is_small = goes_on && matches!(self.screen, Screen::Letters(_));
                self.write(if is_small { c.to_ascii_lowercase() } else { c });
            }
            Item::Erase => self.erase(),
            Item::Clear => {
                if let Some((text, _)) = self.field() {
                    text.clear();
                }
            }
            Item::Done => {
                self.go_back();
                // What's still missing, or on to the next screen.
                match self.unfinished() {
                    Some((item, _)) => self.light(item),
                    None => self.light(Item::Next),
                }
            }
            Item::Back => return self.go_back(),
        }
        None
    }

    /// The field in the form that isn't right yet, and what's wrong with it.
    fn unfinished(&self) -> Option<(Item, String)> {
        if self.screen == Screen::Form(Goal::Join)
            && let Err(problem) = Address::read(&self.address)
        {
            return Some((Item::Address, problem));
        }
        let no_name = "Type a name first, so that the others know who you are.";
        clean_name(&self.name).is_empty().then(|| (Item::Name, no_name.into()))
    }

    fn finish_form(&mut self) {
        let Screen::Form(goal) = self.screen else { return };
        self.name = clean_name(&self.name);
        if let Some((item, problem)) = self.unfinished() {
            self.light(item);
            self.note = Some(problem);
        } else {
            self.show(Screen::Players(goal));
        }
    }

    /// From the map, for whoever opened the match. A stray press there doesn't start
    /// it.
    pub fn back_to_lobby(&mut self) {
        self.show(Screen::Lobby(Goal::Open));
        self.light(Item::PickMap);
    }

    fn go_back(&mut self) -> Option<Order> {
        match self.screen {
            // Escape doesn't quit by accident, but it shows the way out. Neither does it end
            // a match that somebody could still come back into.
            Screen::Start | Screen::Waiting | Screen::Returning => {
                self.at = self.items().len() - 1;
            }
            Screen::Form(_) | Screen::Replays | Screen::JoinHere => self.show(Screen::Start),
            Screen::Map(Ahead::Match) => self.show(Screen::JoinHere),
            Screen::Map(Ahead::Lobby) => self.back_to_lobby(),
            // The light is on the map again, because that's what comes next.
            Screen::Modifiers(Ahead::Match) | Screen::Weapons(Ahead::Match) => {
                self.show(Screen::Map(Ahead::Match));
            }
            Screen::Weapons(Ahead::Lobby) => {
                self.show(Screen::Lobby(Goal::Open));
                self.light(Item::Weapons);
            }
            Screen::Modifiers(Ahead::Lobby) => {
                self.show(Screen::Lobby(Goal::Open));
                self.light(Item::Modifiers);
            }
            Screen::Comfort(behind) => {
                self.show(match behind {
                    Behind::Start => Screen::Start,
                    Behind::Paused => Screen::Paused,
                    Behind::Leave => Screen::Leave,
                });
                self.light(Item::Comfort);
            }
            Screen::Paused => return Some(Order::GoOn),
            Screen::Keypad => self.show(Screen::Form(Goal::Join)),
            Screen::Letters(goal) => {
                self.show(Screen::Form(goal));
                self.light(Item::Name);
            }
            Screen::Players(goal) => self.show(Screen::Form(goal)),
            Screen::Leave => self.show(Screen::Closed),
            Screen::Closed | Screen::Lobby(_) | Screen::Over(_) => return Some(Order::Leave),
        }
        None
    }

    /// The text that's being typed into, and how long it can get.
    fn field(&mut self) -> Option<(&mut String, usize)> {
        match self.screen {
            Screen::Keypad => return Some((&mut self.address, ADDRESS_LENGTH)),
            Screen::Letters(_) => return Some((&mut self.name, NAME_LENGTH)),
            _ => {}
        }
        match self.lit() {
            Some(Item::Address) => Some((&mut self.address, ADDRESS_LENGTH)),
            Some(Item::Name) => Some((&mut self.name, NAME_LENGTH)),
            _ => None,
        }
    }

    /// Whether letters go into a text right now, and space with them.
    pub fn is_typing(&self) -> bool {
        matches!(self.lit(), Some(Item::Address | Item::Name))
    }

    fn write(&mut self, c: char) {
        let is_name = self.lit() == Some(Item::Name) || matches!(self.screen, Screen::Letters(_));
        let fits = if is_name { fits_in_name(c) } else { can_be_shown(c) };
        if let Some((text, longest)) = self.field()
            && fits
            && text.len() < longest
        {
            text.push(c);
            self.note = None;
        }
    }

    fn erase(&mut self) {
        if let Some((text, _)) = self.field() {
            text.pop();
            self.note = None;
        }
    }

    /// A pasted address replaces the old one. People copy more than they mean
    /// to, so only the first line counts.
    fn paste(&mut self, text: &str) {
        let line = clean(text.trim().lines().next().unwrap_or_default());
        if let Some((text, longest)) = self.field() {
            *text = line.trim().chars().take(longest).collect();
            self.note = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picks::{Place, Twist};
    use sim::{Level, Often};

    const ENTER: Press = Press::Confirm { gamepad: false };
    const A: Press = Press::Confirm { gamepad: true };

    fn menu() -> Menu {
        Menu::new("Sam", "")
    }

    fn write(menu: &mut Menu, text: &str) {
        for c in text.chars() {
            assert_eq!(menu.press(Press::Type(c)), None);
        }
    }

    #[test]
    fn up_and_down_go_around() {
        let mut menu = menu();
        assert_eq!(menu.lit(), Some(Item::PlayHere));
        menu.press(Press::Up);
        assert_eq!(menu.lit(), Some(Item::Quit));
        menu.press(Press::Down);
        assert_eq!(menu.press(ENTER), None);
        assert_eq!(*menu.screen(), Screen::JoinHere);
        assert_eq!(menu.press(ENTER), None);
        assert_eq!(*menu.screen(), Screen::Map(Ahead::Match));
    }

    fn maps(ids: &[&str]) -> Choices {
        let place = |id: &&str| Place { maps: vec![id.to_string()], ..Place::default() };
        Choices { maps: ids.iter().map(place).collect(), ..Choices::default() }
    }

    #[test]
    fn the_map_from_last_time_is_lit_and_the_others_are_next_to_it() {
        let mut menu = menu();
        menu.offer(maps(&["a", "b", "c"]));
        menu.pick_maps(&["b".into()]);
        menu.show(Screen::Map(Ahead::Match));
        assert_eq!(menu.lit(), Some(Item::Map(1)));
        assert_eq!(menu.press(A), Some(Order::PlayHere));
        menu.press(Press::Right);
        assert_eq!((menu.lit(), menu.map), (Some(Item::Map(2)), 2));
        menu.press(Press::Right);
        assert_eq!((menu.lit(), menu.map), (Some(Item::Map(0)), 0), "it goes around");
        menu.press(Press::Left);
        // Down and up again leads back to the same one.
        (0..3).for_each(|_| _ = menu.press(Press::Down));
        menu.press(Press::Right);
        assert_eq!((menu.lit(), menu.map), (Some(Item::Back), 2));
        (0..3).for_each(|_| _ = menu.press(Press::Up));
        assert_eq!(menu.lit(), Some(Item::Map(2)));
        // Somebody saves a new map in the folder meanwhile.
        menu.offer(maps(&["a", "aa", "b", "c"]));
        assert_eq!((menu.lit(), menu.map), (Some(Item::Map(3)), 3));
        assert_eq!(menu.press(Press::Click(0)), Some(Order::PlayHere));
        assert_eq!(menu.map, 0);
        menu.press(Press::Back);
        assert_eq!(*menu.screen(), Screen::JoinHere);
        menu.offer(maps(&[]));
        menu.show(Screen::Map(Ahead::Match));
        menu.press(Press::Right);
        assert_eq!(menu.items(), [Item::Wins, Item::Weapons, Item::Back]);
    }

    #[test]
    fn left_and_right_below_the_maps_make_a_match_longer_or_shorter() {
        for ahead in [Ahead::Match, Ahead::Lobby] {
            let mut menu = menu();
            menu.offer(Choices { usual_wins: 5, ..maps(&["a", "b"]) });
            menu.show(Screen::Map(ahead));
            menu.press(Press::Right);
            assert_eq!((menu.wins(), menu.wins_needed), (5, None), "only while it's lit");
            menu.press(Press::Down);
            assert_eq!(menu.lit(), Some(Item::Wins));
            menu.press(Press::Left);
            assert_eq!((menu.wins(), menu.wins_needed), (4, Some(4)));
            menu.press(Press::Right);
            assert_eq!((menu.wins(), menu.wins_needed), (5, None), "that's the usual one");
            (0..20).for_each(|_| _ = menu.press(Press::Left));
            assert_eq!(menu.wins(), 1);
            (0..20).for_each(|_| _ = menu.press(Press::Right));
            assert_eq!(menu.wins(), MOST_WINS);
            // With a mouse or a button it goes around instead.
            assert_eq!((menu.press(A), menu.wins()), (None, 1));
            assert_eq!((menu.press(Press::Click(2)), menu.wins()), (None, 2));
            // Start goes on with the map that's picked.
            let goes_on = if ahead == Ahead::Match { Order::PlayHere } else { Order::TakeMap };
            assert_eq!((menu.press(Press::Start), menu.map), (Some(goes_on), 1));
            assert_eq!(menu.wins(), 2);
        }
    }

    #[test]
    fn whoever_opened_the_match_picks_the_map_in_the_lobby() {
        let mut menu = menu();
        menu.offer(maps(&["a", "b"]));
        menu.show(Screen::Lobby(Goal::Open));
        menu.press(Press::Down);
        assert_eq!(menu.press(A), None);
        assert_eq!(*menu.screen(), Screen::Map(Ahead::Lobby));
        menu.press(Press::Right);
        assert_eq!((menu.press(A), menu.map), (Some(Order::TakeMap), 1));
        menu.press(Press::Back);
        // Not on the button that starts the match.
        assert_eq!(*menu.screen(), Screen::Lobby(Goal::Open));
        assert_eq!(menu.lit(), Some(Item::PickMap));
        menu.show(Screen::Lobby(Goal::Join));
        assert_eq!(menu.items(), [Item::LeaveMatch], "guests can't");
    }

    #[test]
    fn weapons_are_below_the_map_and_all_on_until_somebody_changes_them() {
        for ahead in [Ahead::Match, Ahead::Lobby] {
            let mut menu = menu();
            menu.offer(maps(&["a", "b"]));
            menu.show(match ahead {
                Ahead::Match => Screen::Map(ahead),
                Ahead::Lobby => Screen::Lobby(Goal::Open),
            });
            (0..2).for_each(|_| _ = menu.press(Press::Down));
            assert_eq!((menu.lit(), menu.press(A)), (Some(Item::Weapons), None));
            assert_eq!((menu.screen(), menu.lit()), (&Screen::Weapons(ahead), Some(Item::Often)));
            assert_eq!(menu.weapons, WeaponPicks::default());
            menu.press(Press::Right);
            assert_eq!(menu.weapons.often, Often::Many);
            (0..2).for_each(|_| _ = menu.press(Press::Left));
            assert_eq!(menu.weapons.often, Often::Few);
            menu.press(Press::Down);
            menu.press(Press::Right);
            assert_eq!(menu.weapons.off, [], "it's on already");
            menu.press(Press::Left);
            assert_eq!(menu.weapons.off, [WeaponKind::Pistol]);
            // With a mouse or a button they go around.
            menu.press(A);
            menu.press(Press::Click(5));
            assert_eq!(menu.weapons.off, [WeaponKind::Blade]);
            (0..3).for_each(|_| _ = menu.press(Press::Click(0)));
            assert_eq!(menu.weapons.often, Often::Never);
            assert_eq!(menu.press(Press::Start), None);
            let back = match ahead {
                Ahead::Match => (&Screen::Map(ahead), Some(Item::Map(0))),
                Ahead::Lobby => (&Screen::Lobby(Goal::Open), Some(Item::Weapons)),
            };
            assert_eq!((menu.screen(), menu.lit()), back);
        }
    }

    #[test]
    fn modifiers_are_below_the_map_and_change_with_left_and_right() {
        let mut menu = menu();
        let twist = |id: &str| Twist { id: id.into(), ..Twist::default() };
        let modifiers = vec![twist("dust"), twist("giant")];
        menu.offer(Choices { modifiers: modifiers.clone(), ..maps(&["a", "b"]) });
        menu.pick_maps(&["b".into()]);
        menu.show(Screen::Map(Ahead::Match));
        menu.press(Press::Up);
        assert_eq!(menu.lit(), Some(Item::Back));
        menu.press(Press::Up);
        assert_eq!(menu.lit(), Some(Item::Modifiers));
        (0..3).for_each(|_| _ = menu.press(Press::Up));
        assert_eq!(menu.lit(), Some(Item::Map(1)));
        (0..3).for_each(|_| _ = menu.press(Press::Down));
        assert_eq!(menu.press(A), None);
        assert_eq!((menu.screen(), menu.map), (&Screen::Modifiers(Ahead::Match), 1));
        let pick = |id: &str, level| ModifierPick { modifier: id.into(), level };
        menu.press(Press::Left);
        assert_eq!(menu.modifiers, [], "nothing is less than off");
        (0..4).for_each(|_| _ = menu.press(Press::Right));
        menu.press(Press::Down);
        // With a mouse or a button it goes around instead.
        menu.press(A);
        assert_eq!(menu.modifiers, [pick("dust", Level::Strong), pick("giant", Level::Normal)]);
        menu.press(A);
        menu.press(Press::Click(0));
        assert_eq!(menu.modifiers, [pick("giant", Level::Strong)]);
        // The light is on the map again, because that's what comes next.
        assert_eq!(menu.press(Press::Start), None);
        assert_eq!((menu.screen(), menu.lit()), (&Screen::Map(Ahead::Match), Some(Item::Map(1))));
        assert_eq!(menu.modifiers.len(), 1);
        // Somebody deletes the file meanwhile.
        menu.offer(Choices { modifiers: modifiers[..1].to_vec(), ..maps(&["a", "b"]) });
        assert_eq!(menu.modifiers, []);
    }

    #[test]
    fn left_and_right_change_the_volume() {
        let mut menu = menu();
        menu.press(Press::Left);
        assert_eq!(menu.volume, TO_START_WITH, "only while it's lit");
        menu.light(Item::Volume);
        menu.press(Press::Left);
        assert_eq!(menu.volume, TO_START_WITH - 1);
        (0..20).for_each(|_| _ = menu.press(Press::Left));
        assert_eq!(menu.volume, 0);
        (0..20).for_each(|_| _ = menu.press(Press::Right));
        assert_eq!(menu.volume, LOUDEST);
        assert_eq!(menu.press(ENTER), None);
        assert_eq!(menu.volume, 0);
        for screen in [Screen::Paused, Screen::Leave] {
            menu.show(screen);
            assert!(menu.items().contains(&Item::Volume));
        }
    }

    #[test]
    fn shaking_and_flashes_go_down_to_nothing() {
        for (screen, paused) in
            [(Screen::Start, false), (Screen::Paused, true), (Screen::Leave, false)]
        {
            let mut menu = menu();
            menu.show(screen.clone());
            menu.light(Item::Comfort);
            assert_eq!((menu.press(A), menu.lit()), (None, Some(Item::Shake)));
            assert_eq!(menu.is_paused(), paused, "behind {screen:?}");
            menu.press(Press::Right);
            assert_eq!(menu.comfort, Comfort::default(), "that's all there is");
            menu.press(Press::Left);
            menu.press(Press::Down);
            (0..3).for_each(|_| _ = menu.press(Press::Left));
            let wanted = Comfort { shake: Amount::Less, flashes: Amount::Off };
            assert_eq!(menu.comfort, wanted);
            // With a mouse or a button it goes around instead.
            (0..3).for_each(|_| _ = menu.press(A));
            menu.press(Press::Click(0));
            menu.press(Press::Click(0));
            assert_eq!(menu.comfort, Comfort { shake: Amount::Off, ..wanted });
            assert_eq!(menu.press(Press::Start), None);
            assert_eq!((menu.screen(), menu.lit()), (&screen, Some(Item::Comfort)));
        }
    }

    #[test]
    fn a_pause_ends_with_start_and_can_offer_a_seat() {
        let mut menu = menu();
        menu.show(Screen::Paused);
        let items = [Item::GoOn, Item::Restart, Item::PickAgain, Item::Volume, Item::Comfort];
        assert_eq!(menu.items(), [&items[..], &[Item::LeaveMatch]].concat());
        assert_eq!(menu.press(A), Some(Order::GoOn));
        menu.press(Press::Down);
        // Start always means the same here, wherever the light is.
        assert_eq!(menu.press(Press::Start), Some(Order::GoOn));
        assert_eq!(menu.press(Press::Back), Some(Order::GoOn));
        assert_eq!(menu.press(A), Some(Order::Restart));
        menu.press(Press::Down);
        assert_eq!(menu.press(A), Some(Order::PickAgain));
        (0..3).for_each(|_| _ = menu.press(Press::Down));
        assert_eq!(menu.press(A), Some(Order::Leave));
        menu.show(Screen::Closed);
        menu.one_more = Some(3);
        menu.show(Screen::Paused);
        assert_eq!(menu.press(A), Some(Order::OneMore));
    }

    #[test]
    fn opening_asks_for_a_name_and_who_plays() {
        let mut menu = menu();
        menu.press(Press::Click(1));
        assert_eq!(*menu.screen(), Screen::Form(Goal::Open));
        for _ in 0..3 {
            menu.press(Press::Erase);
        }
        menu.press(ENTER);
        menu.press(ENTER);
        assert_eq!(menu.lit(), Some(Item::Name), "it needs a name first");
        assert!(menu.note.is_some());
        write(&mut menu, "Bo B ");
        menu.press(ENTER);
        menu.press(ENTER);
        assert_eq!((menu.name.as_str(), menu.note.as_ref()), ("Bo B", None));
        assert_eq!(*menu.screen(), Screen::Players(Goal::Open));
        assert_eq!(menu.press(ENTER), Some(Order::Connect(Goal::Open)));
    }

    #[test]
    fn joining_needs_an_address_that_makes_sense() {
        let mut menu = menu();
        menu.press(Press::Click(2));
        write(&mut menu, "192.0.2.");
        menu.press(Press::Click(2));
        assert_eq!(*menu.screen(), Screen::Form(Goal::Join));
        assert_eq!(menu.lit(), Some(Item::Address));
        assert!(menu.note.is_some());
        write(&mut menu, "10");
        assert_eq!(menu.note, None);
        menu.press(Press::Click(2));
        assert_eq!(*menu.screen(), Screen::Players(Goal::Join));
        assert_eq!(menu.press(ENTER), Some(Order::Connect(Goal::Join)));
    }

    #[test]
    fn a_gamepad_enters_an_address_on_the_keypad() {
        let mut menu = menu();
        menu.press(Press::Click(2));
        menu.press(A);
        assert_eq!(*menu.screen(), Screen::Keypad);
        menu.press(A); // 1
        menu.press(Press::Down);
        menu.press(Press::Right);
        menu.press(A); // 5
        menu.press(Press::Down);
        menu.press(Press::Down);
        menu.press(Press::Right);
        menu.press(A); // the colon
        menu.press(Press::Left);
        menu.press(Press::Left);
        menu.press(A); // the dot
        assert_eq!(menu.address, "15:.");
        menu.press(Press::Erase);
        menu.press(Press::Up);
        menu.press(Press::Up);
        menu.press(Press::Up);
        assert_eq!(menu.lit(), Some(Item::Key('1')));
        menu.press(Press::Back);
        assert_eq!((menu.address.as_str(), menu.lit()), ("15:", Some(Item::Address)));
    }

    #[test]
    fn a_gamepad_writes_a_name_too() {
        let mut menu = Menu::new("", "192.0.2.10");
        menu.press(Press::Down);
        menu.press(A);
        assert_eq!((menu.screen(), menu.lit()), (&Screen::Form(Goal::Open), Some(Item::Name)));
        menu.press(A);
        assert_eq!(*menu.screen(), Screen::Letters(Goal::Open));
        menu.press(Press::Right);
        menu.press(A); // B
        menu.press(Press::Down);
        for _ in 0..3 {
            menu.press(Press::Right);
        }
        menu.press(A); // O
        assert_eq!(menu.name, "Bo");
        menu.press(Press::Up);
        menu.press(Press::Up);
        assert_eq!(menu.lit(), Some(Item::Key('8')));
        menu.press(A);
        menu.press(Press::Erase);
        menu.press(Press::Start);
        assert_eq!((menu.screen(), menu.lit()), (&Screen::Form(Goal::Open), Some(Item::Next)));
        // The next time, nothing is missing, so the light goes on to the end.
        menu.press(Press::Back);
        menu.press(Press::Down);
        menu.press(Press::Down);
        menu.press(A);
        assert_eq!((menu.screen(), menu.lit()), (&Screen::Form(Goal::Join), Some(Item::Next)));
        // With a keyboard it's quicker to type at once.
        menu.press(Press::Back);
        menu.press(Press::Down);
        menu.press(Press::Down);
        menu.press(ENTER);
        assert_eq!(menu.lit(), Some(Item::Address));
    }

    #[test]
    fn pasting_replaces_the_address_and_leaves_out_the_rest() {
        let mut menu = Menu::new("Sam", "192.0.2.99");
        menu.press(Press::Click(2));
        menu.press(Press::Paste("  192.0.2.10:9000 \r\nsee you there".into()));
        assert_eq!(menu.address, "192.0.2.10:9000");
        // Nothing to paste into.
        menu.press(Press::Click(3));
        menu.press(Press::Paste("192.0.2.11".into()));
        assert_eq!(menu.address, "192.0.2.10:9000");
    }

    #[test]
    fn a_name_has_a_longest_length() {
        let mut menu = menu();
        menu.press(Press::Click(1));
        write(&mut menu, " and the very long rest");
        assert_eq!(menu.name.len(), NAME_LENGTH);
        menu.press(Press::Erase);
        write(&mut menu, "\u{16}\u{e9}_&");
        assert_eq!(menu.name.len(), NAME_LENGTH - 1);
        write(&mut menu, "-!");
        assert_eq!(menu.name.len(), NAME_LENGTH);
    }

    #[test]
    fn back_leads_out_of_every_screen() {
        let ways_out = [
            (Screen::Form(Goal::Join), None, Screen::Start),
            (Screen::JoinHere, None, Screen::Start),
            (Screen::Map(Ahead::Match), None, Screen::JoinHere),
            (Screen::Map(Ahead::Lobby), None, Screen::Lobby(Goal::Open)),
            (Screen::Modifiers(Ahead::Match), None, Screen::Map(Ahead::Match)),
            (Screen::Modifiers(Ahead::Lobby), None, Screen::Lobby(Goal::Open)),
            (Screen::Weapons(Ahead::Match), None, Screen::Map(Ahead::Match)),
            (Screen::Weapons(Ahead::Lobby), None, Screen::Lobby(Goal::Open)),
            (Screen::Paused, Some(Order::GoOn), Screen::Paused),
            (Screen::Keypad, None, Screen::Form(Goal::Join)),
            (Screen::Letters(Goal::Open), None, Screen::Form(Goal::Open)),
            (Screen::Replays, None, Screen::Start),
            (Screen::Players(Goal::Open), None, Screen::Form(Goal::Open)),
            (Screen::Leave, None, Screen::Closed),
            (Screen::Comfort(Behind::Start), None, Screen::Start),
            (Screen::Comfort(Behind::Paused), None, Screen::Paused),
            (Screen::Comfort(Behind::Leave), None, Screen::Leave),
            (Screen::Lobby(Goal::Open), Some(Order::Leave), Screen::Lobby(Goal::Open)),
            (Screen::Over("Gone.".into()), Some(Order::Leave), Screen::Over("Gone.".into())),
            (Screen::Closed, Some(Order::Leave), Screen::Closed),
        ];
        for (screen, order, next) in ways_out {
            let mut menu = menu();
            menu.show(screen.clone());
            assert_eq!(menu.press(Press::Back), order, "{screen:?}");
            assert_eq!(*menu.screen(), next, "{screen:?}");
        }
        let mut menu = menu();
        assert_eq!(menu.press(Press::Back), None);
        assert_eq!(menu.lit(), Some(Item::Quit));
    }

    #[test]
    fn a_long_list_of_replays_has_pages() {
        let mut menu = menu();
        menu.press(Press::Click(3));
        assert_eq!(*menu.screen(), Screen::Start, "someone has to look for them first");
        let entry = Entry { path: "a.replay".into(), about: Err("It's empty.".into()) };
        let count = 2 * REPLAYS_PER_PAGE + 1;
        menu.show_replays(vec![entry; count], "replays".into());
        assert_eq!(menu.items()[REPLAYS_PER_PAGE..], [Item::Older, Item::Back]);
        menu.press(Press::Up);
        menu.press(Press::Up);
        menu.press(ENTER);
        assert_eq!(menu.lit(), Some(Item::Older), "so another press goes on");
        assert_eq!(menu.items()[REPLAYS_PER_PAGE..], [Item::Older, Item::Newer, Item::Back]);
        menu.press(ENTER);
        assert_eq!(menu.items(), [Item::Replay(count - 1), Item::Newer, Item::Back]);
        assert_eq!(menu.press(ENTER), Some(Order::Watch(count - 1)));
        // Watching closes the menu, and afterwards everything is as it was.
        menu.show(Screen::Closed);
        menu.show(Screen::Replays);
        assert_eq!(menu.lit(), Some(Item::Replay(count - 1)));
        for _ in 0..5 {
            menu.press(Press::Left);
        }
        assert_eq!(menu.lit(), Some(Item::Replay(0)));
        menu.show_replays(Vec::new(), "replays".into());
        assert_eq!(menu.items(), [Item::Back]);
        menu.press(Press::Right);
        assert_eq!(menu.press(ENTER), None);
        assert_eq!(*menu.screen(), Screen::Start);
    }

    #[test]
    fn waiting_guests_do_not_leave_by_accident() {
        let mut menu = menu();
        for press in [Press::Down, Press::Up, Press::Point(0)] {
            menu.show(Screen::Lobby(Goal::Join));
            assert_eq!((menu.lit(), menu.press(A)), (None, None));
            menu.press(press);
            assert_eq!(menu.press(A), Some(Order::Leave));
            menu.show(Screen::Closed);
        }
    }

    #[test]
    fn asking_before_leaving_starts_on_stay() {
        let mut menu = menu();
        menu.show(Screen::Leave);
        assert_eq!(menu.press(ENTER), None);
        assert_eq!(*menu.screen(), Screen::Closed);
        menu.show(Screen::Leave);
        // Past the volume and the shaking.
        (0..3).for_each(|_| _ = menu.press(Press::Down));
        assert_eq!(menu.press(ENTER), Some(Order::Leave));
        // Without a menu, nothing can be picked.
        menu.show(Screen::Closed);
        assert_eq!(menu.press(ENTER), None);
        assert_eq!(menu.press(Press::Click(0)), None);
    }
}
