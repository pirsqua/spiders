//! What the menu shows and how you move through it. No graphics and no
//! network in here: a press goes in, and sometimes an order comes out.

use crate::address::{Address, PORT};
use crate::remembered::{NAME_LENGTH, can_be_shown, clean, clean_name, fits_in_name};
use crate::replays::Entry;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    /// No menu, the match is running.
    Closed,
    Start,
    /// Name, and the address when joining.
    Form(Goal),
    /// Digits for people without a keyboard.
    Keypad,
    /// Matches from before, to watch them again.
    Replays,
    /// Which devices play at this computer.
    Players(Goal),
    /// Everyone comes together before the match.
    Lobby(Goal),
    /// "Really leave?", while the match goes on.
    Leave,
    /// Why there's no match, or not anymore.
    Over(String),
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
    PlayHere,
    Open,
    Join,
    Replays,
    Quit,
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
    Back,
    Type(char),
    Erase,
    Paste(String),
    /// The mouse moved onto this item.
    Point(usize),
    Click(usize),
}

/// What the rest of the game has to do now.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Order {
    PlayHere,
    Quit,
    Connect(Goal),
    StartMatch,
    /// Leaves whatever is running, here or online.
    Leave,
    Again,
    /// Looks for replays and shows the list.
    ListReplays,
    Watch(usize),
}

/// How many replays fit on the screen.
pub const REPLAYS_PER_PAGE: usize = 7;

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
/// Keys next to each other on the keypad.
pub const KEYPAD_WIDTH: usize = 3;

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
    pub replays: Vec<Entry>,
    /// Where they are.
    pub replay_folder: PathBuf,
    /// Which part of the list is on the screen, and which replay was picked.
    page: usize,
    picked: usize,
    /// What's wrong with what was typed.
    pub note: Option<String>,
}

impl Menu {
    pub fn new(name: &str, address: &str) -> Self {
        Menu {
            screen: Screen::Start,
            at: 0,
            name: clean_name(name),
            address: address.into(),
            port: PORT,
            replays: Vec::new(),
            replay_folder: PathBuf::new(),
            page: 0,
            picked: 0,
            note: None,
        }
    }

    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    pub fn is_open(&self) -> bool {
        self.screen != Screen::Closed
    }

    pub fn show(&mut self, screen: Screen) {
        if self.screen != screen {
            self.screen = screen;
            self.at = 0;
            self.note = None;
        }
        // Back from watching one, the light is still on it.
        if self.screen == Screen::Replays {
            self.at = self.picked.saturating_sub(self.page * REPLAYS_PER_PAGE);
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
                vec![Item::PlayHere, Item::Open, Item::Join, Item::Replays, Item::Quit]
            }
            Screen::Form(Goal::Open) => vec![Item::Name, Item::Next, Item::Back],
            Screen::Form(Goal::Join) => vec![Item::Address, Item::Name, Item::Next, Item::Back],
            Screen::Keypad => KEYPAD.to_vec(),
            Screen::Replays => self.replay_items(),
            Screen::Players(_) => vec![Item::Connect, Item::Back],
            Screen::Lobby(Goal::Open) => vec![Item::StartMatch, Item::LeaveMatch],
            Screen::Lobby(Goal::Join) => vec![Item::LeaveMatch],
            Screen::Leave => vec![Item::Stay, Item::LeaveMatch],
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
            Press::Confirm { gamepad: true } if self.lit() == Some(Item::Address) => {
                self.show(Screen::Keypad);
            }
            Press::Confirm { .. } => return self.pick(self.lit()?),
            Press::Back => return self.go_back(),
            Press::Type(c) => self.write(c),
            Press::Erase => self.erase(),
            Press::Paste(text) => self.paste(&text),
        }
        None
    }

    /// Up and down go around. On the keypad they go from row to row.
    fn step(&mut self, by: isize) {
        let width = if self.screen == Screen::Keypad { KEYPAD_WIDTH } else { 1 };
        self.move_by(by * width as isize);
    }

    fn step_sideways(&mut self, by: isize) {
        match self.screen {
            Screen::Keypad => self.move_by(by),
            Screen::Replays => self.turn_page(by),
            _ => {}
        }
    }

    fn move_by(&mut self, by: isize) {
        let count = self.items().len() as isize;
        if count > 0 {
            self.at = (self.at as isize + by).rem_euclid(count) as usize;
        }
    }

    fn pick(&mut self, item: Item) -> Option<Order> {
        match item {
            Item::PlayHere => return Some(Order::PlayHere),
            Item::Quit => return Some(Order::Quit),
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
            Item::Key(c) => self.write(c),
            Item::Erase => self.erase(),
            Item::Clear => self.address.clear(),
            Item::Done => self.show(Screen::Form(Goal::Join)),
            Item::Back => return self.go_back(),
        }
        None
    }

    fn finish_form(&mut self) {
        let Screen::Form(goal) = self.screen else { return };
        self.name = clean_name(&self.name);
        if goal == Goal::Join
            && let Err(problem) = Address::read(&self.address)
        {
            self.at = 0;
            self.note = Some(problem);
        } else if self.name.is_empty() {
            self.at = self.items().iter().position(|item| *item == Item::Name).unwrap_or(0);
            self.note = Some("Type a name, so that the others know who you are.".into());
        } else {
            self.show(Screen::Players(goal));
        }
    }

    fn go_back(&mut self) -> Option<Order> {
        match self.screen {
            // Escape doesn't quit by accident, but it shows the way out.
            Screen::Start => self.at = self.items().len() - 1,
            Screen::Form(_) | Screen::Replays => self.show(Screen::Start),
            Screen::Keypad => self.show(Screen::Form(Goal::Join)),
            Screen::Players(goal) => self.show(Screen::Form(goal)),
            Screen::Leave => self.show(Screen::Closed),
            Screen::Closed | Screen::Lobby(_) | Screen::Over(_) => return Some(Order::Leave),
        }
        None
    }

    /// The text that's being typed into, and how long it can get.
    fn field(&mut self) -> Option<(&mut String, usize)> {
        if self.screen == Screen::Keypad {
            return Some((&mut self.address, ADDRESS_LENGTH));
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
        let fits = if self.lit() == Some(Item::Name) { fits_in_name(c) } else { can_be_shown(c) };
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
        assert_eq!(menu.press(ENTER), Some(Order::PlayHere));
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
            (Screen::Keypad, None, Screen::Form(Goal::Join)),
            (Screen::Replays, None, Screen::Start),
            (Screen::Players(Goal::Open), None, Screen::Form(Goal::Open)),
            (Screen::Leave, None, Screen::Closed),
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
    fn asking_before_leaving_starts_on_stay() {
        let mut menu = menu();
        menu.show(Screen::Leave);
        assert_eq!(menu.press(ENTER), None);
        assert_eq!(*menu.screen(), Screen::Closed);
        menu.show(Screen::Leave);
        menu.press(Press::Down);
        assert_eq!(menu.press(ENTER), Some(Order::Leave));
        // Without a menu, nothing can be picked.
        menu.show(Screen::Closed);
        assert_eq!(menu.press(ENTER), None);
        assert_eq!(menu.press(Press::Click(0)), None);
    }
}
