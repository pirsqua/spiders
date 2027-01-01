//! Who plays with what, and what they're pressing.

use crate::looks::Looks;
use crate::picks::{Choices, sword_at};
use bevy::prelude::*;
use harness::looks::{self, COLORS, HEADS};
use sim::{Buttons, Input, Look};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Device {
    KeyboardAndMouse,
    Gamepad(Entity),
}

/// The devices that joined, in player order.
#[derive(Resource, Default)]
pub struct Seats {
    pub devices: Vec<Device>,
    /// What else there's to know about each of them.
    seats: Vec<Seat>,
    /// Every gamepad that was there in the last picture, whether it plays or not.
    plugged_in: Vec<Entity>,
    /// Seconds since somebody sat down.
    pub quiet_for: f32,
    /// Someone who came too late, and asks for a new match.
    pub newcomer: Option<Device>,
    /// The sword of every seat in the last match. Whoever sits down there gets it
    /// at first.
    pub last_swords: Vec<String>,
    /// The same for what they looked like.
    pub last_looks: Vec<Look>,
}

/// What a player can change about themselves. Up and down go from one to the next, as
/// they stand below each other on the screen.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    Head,
    Color,
    #[default]
    Sword,
}

const PICKS: [Pick; 3] = [Pick::Head, Pick::Color, Pick::Sword];

impl Pick {
    /// The one so many places further down. It goes around at both ends.
    fn next(self, by: isize) -> Pick {
        PICKS[(self as isize + by).rem_euclid(PICKS.len() as isize) as usize]
    }
}

struct Seat {
    /// The color and the head that this player picked. Whoever didn't gets what's the
    /// seat's own.
    look: Look,
    /// The name of their sword in the feel file.
    sword: String,
    /// What left and right change for them right now.
    pick: Pick,
    /// Where the weapon pointed last, for when the stick is let go.
    aim: u16,
    /// The buttons that the match got last.
    given: u16,
    webs: WebButtons,
    /// Buttons that are still down from before. They don't count until they've
    /// been let go once, or the press that starts a match would be a jump too.
    stale: u16,
    /// This player looked at a menu, and the match has to find out what's stale.
    looked_away: bool,
    /// The gamepad was pulled out, or its battery is empty.
    is_lost: bool,
    make: Make,
}

/// A push on the stick, or an arrow key.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Push {
    Up,
    Down,
    /// By so many places, to the right.
    Sideways(isize),
}

/// Who built a gamepad and which one it is, as far as the system tells.
type Make = (Option<u16>, Option<u16>);

/// The sim can take more. The game is meant for up to four.
pub const MOST_PLAYERS: usize = 4;

impl Seats {
    /// Gives a seat to this device, and says whether it's a new one.
    pub fn take(&mut self, device: Device) -> bool {
        let is_new = !self.devices.contains(&device) && self.devices.len() < MOST_PLAYERS;
        if is_new {
            let look = self.wishes().swap_remove(self.devices.len());
            let sword = sword_at(&self.last_swords, self.devices.len()).into();
            self.devices.push(device);
            self.seats.push(Seat {
                look,
                sword,
                pick: Pick::default(),
                // Straight up, until the stick says something else.
                aim: sim::AIM_STEPS / 4,
                given: 0,
                webs: WebButtons::default(),
                stale: 0,
                looked_away: true,
                is_lost: false,
                make: (None, None),
            });
            self.quiet_for = 0.0;
        }
        is_new
    }

    /// So many play here, but the others haven't said yet with what. They're like players
    /// whose gamepad is gone, so the next press takes one of these seats.
    pub fn keep_free(&mut self, players: usize) {
        for _ in self.devices.len()..players.min(MOST_PLAYERS) {
            // No gamepad ever has such a number.
            let nobody = Entity::from_raw_u32(u32::MAX - 9 + self.devices.len() as u32);
            self.take(Device::Gamepad(nobody.expect("it's a valid one")));
            self.seats.iter_mut().skip(1).for_each(|seat| seat.is_lost = true);
        }
    }

    /// Someone gets up again, and everyone after them moves up.
    pub fn leave(&mut self, device: Device) -> bool {
        let Some(player) = self.devices.iter().position(|other| *other == device) else {
            return false;
        };
        self.devices.remove(player);
        self.seats.remove(player);
        true
    }

    /// The seat of whoever plays with this device.
    pub fn seat_of(&self, device: Device) -> Option<usize> {
        self.devices.iter().position(|other| *other == device)
    }

    /// Changes whatever this player has picked to change, by so many places. `looks` is
    /// everybody in the match, and `place` is this player's place among them.
    pub fn turn(
        &mut self,
        player: usize,
        by: isize,
        choices: &Choices,
        looks: &Looks,
        place: usize,
    ) {
        let Seat { look, sword, pick, .. } = &mut self.seats[player];
        match pick {
            Pick::Head => {
                let next = looks.head(place) as isize + by;
                look.head = HEADS[next.rem_euclid(HEADS.len() as isize) as usize].into();
            }
            Pick::Color => {
                let next = looks::next_color(looks.color(place), by, &looks.others(place));
                look.color = COLORS[next].0.into();
            }
            Pick::Sword => {
                if let Some(next) = choices.next_sword(sword, by) {
                    *sword = next.id.clone();
                }
            }
        }
    }

    /// Somebody sat down in the middle of a match, where there was one with this color.
    pub fn paint(&mut self, player: usize, color: usize) {
        self.seats[player].look.color = COLORS[color].0.into();
    }

    /// From now on, left and right change something else for this player.
    pub fn next_pick(&mut self, player: usize) {
        let pick = &mut self.seats[player].pick;
        *pick = pick.next(1);
    }

    /// Someone who sits here pushes the stick or presses an arrow. Says whether
    /// that device has a seat.
    pub fn push(&mut self, device: Device, to: Push, choices: &Choices) -> bool {
        let Some(player) = self.seat_of(device) else { return false };
        let pick = &mut self.seats[player].pick;
        match to {
            Push::Up => *pick = pick.next(-1),
            Push::Down => *pick = pick.next(1),
            Push::Sideways(by) => self.turn(player, by, choices, &self.looks(), player),
        }
        true
    }

    /// What every player changes right now.
    pub fn picking(&self) -> Vec<Pick> {
        self.seats.iter().map(|seat| seat.pick).collect()
    }

    /// The sword of every seat, by its name in the feel file. Seats that nobody
    /// has keep the one from the last match.
    pub fn swords(&self) -> Vec<String> {
        let sword = |seat: usize| match self.seats.get(seat) {
            Some(seat) => seat.sword.clone(),
            None => sword_at(&self.last_swords, seat).into(),
        };
        (0..MOST_PLAYERS).map(sword).collect()
    }

    /// What everybody who sits here looks like.
    pub fn looks(&self) -> Looks {
        Looks::new(self.seats.iter().map(|seat| &seat.look))
    }

    /// The color and head that every seat wishes for. Seats that nobody has keep what
    /// they had in the last match, but their color only if nobody here has to make room
    /// for it.
    pub fn wishes(&self) -> Vec<Look> {
        let looks = self.looks();
        let mut taken: Vec<usize> = (0..self.seats.len()).map(|seat| looks.color(seat)).collect();
        let mut wishes: Vec<Look> = self.seats.iter().map(|seat| seat.look.clone()).collect();
        for seat in wishes.len()..MOST_PLAYERS {
            let mut look = self.last_looks.get(seat).cloned().unwrap_or_default();
            match looks::color_called(&look.color).filter(|color| looks::is_free(*color, &taken)) {
                Some(color) => taken.push(color),
                None => look.color.clear(),
            }
            wishes.push(look);
        }
        wishes
    }

    /// Everyone gets up.
    pub fn clear(&mut self) {
        self.devices.clear();
        self.seats.clear();
    }

    /// Looks which gamepads are there. Call it for every picture. It says whether
    /// one that somebody plays with has just gone.
    pub fn notice(&mut self, pads: &[(Entity, &Gamepad)]) -> bool {
        let mut one_is_gone = false;
        for (device, seat) in self.devices.iter().zip(&mut self.seats) {
            let Device::Gamepad(entity) = device else { continue };
            let pad = pads.iter().find(|(other, _)| other == entity);
            one_is_gone |= pad.is_none() && !seat.is_lost;
            seat.is_lost = pad.is_none();
            if let Some((_, pad)) = pad {
                seat.make = make(pad);
            }
        }
        // Usually a gamepad that comes back is the same one for the system. With
        // another cable or without one it can look like a new one. If it's of the
        // same make as the lost one, that's good enough.
        for (entity, pad) in pads {
            let is_new = !self.plugged_in.contains(entity);
            let lost = self.seats.iter().position(|seat| seat.is_lost && seat.make == make(pad));
            if let Some(player) = lost.filter(|_| is_new && !self.plays(*entity)) {
                self.sit_down(player, Device::Gamepad(*entity));
            }
        }
        self.plugged_in = pads.iter().map(|(entity, _)| *entity).collect();
        one_is_gone
    }

    fn plays(&self, pad: Entity) -> bool {
        self.devices.contains(&Device::Gamepad(pad))
    }

    /// The players whose gamepad is gone.
    pub fn lost(&self) -> Vec<usize> {
        let seats = self.seats.iter().enumerate();
        seats.filter(|(_, seat)| seat.is_lost).map(|(player, _)| player).collect()
    }

    /// Someone who doesn't play yet goes on for a player whose gamepad is gone.
    pub fn take_over(&mut self, device: Device) -> bool {
        let lost = self.seats.iter().position(|seat| seat.is_lost);
        let Some(player) = lost.filter(|_| !self.devices.contains(&device)) else { return false };
        self.sit_down(player, device);
        true
    }

    fn sit_down(&mut self, player: usize, device: Device) {
        self.devices[player] = device;
        let seat = &mut self.seats[player];
        (seat.is_lost, seat.looked_away, seat.given) = (false, true, 0);
    }

    /// Before a match, there's no reason to wait for a gamepad that's gone.
    pub fn forget_lost(&mut self) {
        for player in self.lost().into_iter().rev() {
            self.devices.remove(player);
            self.seats.remove(player);
        }
    }

    /// There's a menu, so what gets pressed now isn't meant for the match.
    /// Whoever kept a button down that the match knows about can go on with it.
    pub fn look_away(&mut self) {
        self.seats.iter_mut().for_each(|seat| seat.looked_away = true);
    }

    /// The match knows about no buttons at all, because it's a new one or
    /// because nobody plays in it right now.
    pub fn let_go(&mut self) {
        self.look_away();
        self.seats.iter_mut().for_each(|seat| seat.given = 0);
    }

    /// What this player plays with, in words.
    pub fn name(&self, player: usize) -> String {
        let is_pad = |device: &&Device| matches!(device, Device::Gamepad(_));
        match self.devices.get(player) {
            Some(Device::Gamepad(_)) => {
                format!("Gamepad {}", self.devices[..=player].iter().filter(is_pad).count())
            }
            Some(Device::KeyboardAndMouse) => "Keyboard".into(),
            None => String::new(),
        }
    }

    /// One input per player. Seats that nobody took do nothing. `seconds` is the
    /// time since the last call.
    pub fn read(
        &mut self,
        players: usize,
        seconds: f32,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        pads: &[(Entity, &Gamepad)],
        from_spider_to_mouse: impl Fn(usize) -> Option<sim::Vec2>,
    ) -> Vec<Input> {
        // Someone who isn't there holds the blade up, so that you can see it.
        let mut inputs = vec![Input { aim: sim::AIM_STEPS / 4, ..Input::default() }; players];
        let everyone = self.devices.iter().zip(&mut self.seats).zip(&mut inputs);
        for (player, ((device, seat), input)) in everyone.enumerate() {
            *input = match device {
                Device::KeyboardAndMouse => {
                    let aim = from_spider_to_mouse(player).unwrap_or_default();
                    let web = seat.webs.read(keys, mouse, seconds);
                    read_keyboard(keys, mouse, aim, seat.aim, web)
                }
                Device::Gamepad(entity) => match pads.iter().find(|(other, _)| other == entity) {
                    Some((_, pad)) => read_gamepad(pad, seat.aim),
                    // The spider stands still, with its weapon where it was.
                    None => Input { aim: seat.aim, ..Input::default() },
                },
            };
            if std::mem::take(&mut seat.looked_away) {
                seat.stale = input.buttons & !seat.given;
            }
            seat.stale &= input.buttons;
            input.buttons &= !seat.stale;
            (seat.aim, seat.given) = (input.aim, input.buttons);
        }
        inputs
    }
}

fn make(pad: &Gamepad) -> Make {
    (pad.vendor_id(), pad.product_id())
}

/// Where a web goes when the stick or the keys point nowhere: straight up.
const WEB_AT_REST: u16 = sim::AIM_STEPS / 4;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum WebTo {
    #[default]
    Keys,
    Mouse,
}

/// Next to a keyboard there's more than one button for webs. Each press has to
/// give a new web, also while a finger is still on another one.
#[derive(Default)]
struct WebButtons {
    last: WebTo,
    /// For so many seconds, the match hears that nothing is pressed. To it, all
    /// of them are the same button, which has to go up before it goes down.
    up_for: f32,
}

impl WebButtons {
    /// Longer than one frame of the match, so that it can't miss it.
    const UP_FOR: f32 = 0.03;

    fn read(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        seconds: f32,
    ) -> Option<WebTo> {
        let click = |button| (mouse.pressed(button), mouse.just_pressed(button));
        let shift = (keys.pressed(KeyCode::ShiftLeft), keys.just_pressed(KeyCode::ShiftLeft));
        let buttons = [
            (WebTo::Keys, click(MouseButton::Left)),
            (WebTo::Keys, shift),
            (WebTo::Mouse, click(MouseButton::Right)),
        ];
        self.up_for = (self.up_for - seconds).max(0.0);
        let is_old = |(_, (down, new)): &(WebTo, (bool, bool))| *down && !*new;
        if let Some((to, _)) = buttons.iter().find(|(_, (_, new))| *new) {
            self.last = *to;
            self.up_for = if buttons.iter().any(is_old) { Self::UP_FOR } else { 0.0 };
        }
        let down = || buttons.iter().filter(|(_, (down, _))| *down).map(|(to, _)| *to);
        let to = down().find(|to| *to == self.last).or(down().next());
        to.filter(|_| self.up_for == 0.0)
    }
}

/// The mouse aims the weapon, and never anything else unless you ask for it:
/// the left button shoots a web where the keys point, so the weapon can stay on
/// an enemy. The right button shoots it at the mouse, for a precise shot.
fn read_keyboard(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    aim: sim::Vec2,
    previous_aim: u16,
    web: Option<WebTo>,
) -> Input {
    let axis = |less: [KeyCode; 2], more: [KeyCode; 2]| {
        f32::from(keys.any_pressed(more)) - f32::from(keys.any_pressed(less))
    };
    let movement = sim::Vec2::new(
        axis([KeyCode::KeyA, KeyCode::ArrowLeft], [KeyCode::KeyD, KeyCode::ArrowRight]),
        axis([KeyCode::KeyS, KeyCode::ArrowDown], [KeyCode::KeyW, KeyCode::ArrowUp]),
    );
    let aim = Input::steps(aim, previous_aim);
    let shoots = web.is_some();
    let web = if web == Some(WebTo::Mouse) { aim } else { Input::steps(movement, WEB_AT_REST) };
    let attack = keys.pressed(KeyCode::KeyE) || mouse.pressed(MouseButton::Middle);
    let buttons = pressed(Buttons::JUMP, keys.pressed(KeyCode::Space))
        | pressed(Buttons::WEB, shoots)
        | pressed(Buttons::USE, attack)
        | pressed(Buttons::THROW, keys.pressed(KeyCode::KeyQ))
        | pressed(Buttons::GRAB, keys.pressed(KeyCode::KeyF));
    Input::new(movement, aim, web, buttons)
}

/// The left stick moves and aims the web, the right stick aims the weapon.
fn read_gamepad(pad: &Gamepad, previous_aim: u16) -> Input {
    let stick = |x, y| {
        let read = |axis| pad.get(axis).unwrap_or(0.0);
        sim::Vec2::new(read(x), read(y))
    };
    let mut movement = stick(GamepadAxis::LeftStickX, GamepadAxis::LeftStickY);
    let dpad = |less, more| f32::from(pad.pressed(more)) - f32::from(pad.pressed(less));
    movement.x += dpad(GamepadButton::DPadLeft, GamepadButton::DPadRight);
    movement.y += dpad(GamepadButton::DPadDown, GamepadButton::DPadUp);
    let aim = stick(GamepadAxis::RightStickX, GamepadAxis::RightStickY);
    let (aim, web) = (Input::steps(aim, previous_aim), Input::steps(movement, WEB_AT_REST));

    let jump = [GamepadButton::LeftTrigger, GamepadButton::South];
    // Bevy calls the bumper a trigger, and the trigger a second one. Throwing is on a
    // trigger, so the right thumb can stay on the stick that aims it.
    let buttons = pressed(Buttons::JUMP, pad.any_pressed(jump))
        | pressed(Buttons::WEB, pad.pressed(GamepadButton::RightTrigger))
        | pressed(Buttons::USE, pad.pressed(GamepadButton::RightTrigger2))
        | pressed(Buttons::THROW, pad.pressed(GamepadButton::LeftTrigger2))
        | pressed(Buttons::GRAB, pad.pressed(GamepadButton::West));
    Input::new(movement, aim, web, buttons)
}

fn pressed(button: u16, is_pressed: bool) -> u16 {
    if is_pressed { button } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(buttons: &[GamepadButton], axes: &[(GamepadAxis, f32)]) -> Gamepad {
        let mut pad = Gamepad::default();
        for button in buttons {
            pad.digital_mut().press(*button);
        }
        for (axis, value) in axes {
            pad.analog_mut().set(*axis, *value);
        }
        pad
    }

    #[test]
    fn a_gamepad_moves_aims_jumps_and_shoots() {
        let pad = pad(
            &[GamepadButton::RightTrigger, GamepadButton::LeftTrigger],
            &[(GamepadAxis::LeftStickX, -1.0), (GamepadAxis::RightStickY, 1.0)],
        );
        let input = read_gamepad(&pad, 0);
        assert_eq!((input.move_x, input.move_y), (-127, 0));
        assert_eq!(input.aim, sim::AIM_STEPS / 4);
        assert!(input.holds(Buttons::WEB) && input.holds(Buttons::JUMP));
    }

    #[test]
    fn a_gamepad_webs_one_way_and_keeps_the_weapon_on_the_other() {
        let enemy = (GamepadAxis::RightStickX, 1.0);
        let away = [(GamepadAxis::LeftStickX, -0.7), (GamepadAxis::LeftStickY, 0.7), enemy];
        let input = read_gamepad(&pad(&[GamepadButton::RightTrigger], &away), 0);
        assert_eq!((input.aim, input.web), (0, sim::AIM_STEPS / 8 * 3));
        let input = read_gamepad(&pad(&[GamepadButton::RightTrigger], &[enemy]), 0);
        assert_eq!((input.aim, input.web), (0, WEB_AT_REST));
    }

    #[test]
    fn the_left_button_webs_along_the_keys_and_the_right_one_to_the_mouse() {
        let enemy = sim::Vec2::new(5.0, 0.0);
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyA);
        for (button, web) in [(MouseButton::Left, sim::AIM_STEPS / 2), (MouseButton::Right, 0)] {
            let mut mouse = ButtonInput::default();
            mouse.press(button);
            let to = WebButtons::default().read(&keys, &mouse, 0.0);
            let input = read_keyboard(&keys, &mouse, enemy, 0, to);
            assert!(input.holds(Buttons::WEB));
            assert_eq!((input.aim, input.web), (0, web), "{button:?}");
        }
    }

    #[test]
    fn the_right_trigger_and_e_charge_the_blade_and_nothing_else() {
        let input = read_gamepad(&pad(&[GamepadButton::RightTrigger2], &[]), 0);
        assert_eq!(input.buttons, Buttons::USE);
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyE);
        let input = read_keyboard(&keys, &ButtonInput::default(), sim::Vec2::X, 0, None);
        assert_eq!(input.buttons, Buttons::USE);
    }

    const RT: GamepadButton = GamepadButton::RightTrigger2;
    const A: GamepadButton = GamepadButton::South;

    /// Two gamepads, and what the match gets from them.
    fn read(seats: &mut Seats, pads: &[(Entity, &Gamepad)]) -> Vec<u16> {
        let (keys, mouse) = (ButtonInput::default(), ButtonInput::default());
        let inputs = seats.read(seats.devices.len(), 0.0, &keys, &mouse, pads, |_| None);
        inputs.iter().map(|input| input.buttons).collect()
    }

    fn entity(number: u32) -> Entity {
        Entity::from_raw_u32(number).unwrap()
    }

    #[test]
    fn a_button_that_was_down_before_the_match_counts_after_letting_go() {
        let (mut seats, one) = (Seats::default(), entity(1));
        seats.take(Device::Gamepad(one));
        assert_eq!(read(&mut seats, &[(one, &pad(&[A, RT], &[]))]), [0]);
        assert_eq!(read(&mut seats, &[(one, &pad(&[RT], &[]))]), [0], "still the old press");
        assert_eq!(read(&mut seats, &[(one, &pad(&[A], &[]))]), [Buttons::JUMP]);
        assert_eq!(read(&mut seats, &[(one, &pad(&[RT], &[]))]), [Buttons::USE]);
        // During a pause, the leap stays charged. The press that ends the pause
        // is no jump.
        seats.look_away();
        assert_eq!(read(&mut seats, &[(one, &pad(&[A, RT], &[]))]), [Buttons::USE]);
        // In a new match, nothing goes on from the last one.
        seats.let_go();
        assert_eq!(read(&mut seats, &[(one, &pad(&[RT], &[]))]), [0]);
    }

    #[test]
    fn a_lost_gamepad_keeps_its_seat_and_gets_it_back() {
        let (mut seats, one, two) = (Seats::default(), entity(1), entity(2));
        let held = pad(&[A], &[(GamepadAxis::RightStickX, -1.0)]);
        let both = [(one, &held), (two, &held)];
        assert!(!seats.notice(&both));
        for (entity, _) in both {
            seats.take(Device::Gamepad(entity));
        }
        assert!(!seats.notice(&both));
        read(&mut seats, &both);
        assert!(seats.notice(&both[..1]), "it says so once");
        assert!(!seats.notice(&both[..1]));
        assert_eq!((seats.lost(), seats.name(1)), (vec![1], "Gamepad 2".into()));
        let (keys, mouse) = (ButtonInput::default(), ButtonInput::default());
        let inputs = seats.read(2, 0.0, &keys, &mouse, &both[..1], |_| None);
        assert_eq!(inputs[1], Input { aim: sim::AIM_STEPS / 2, ..Input::default() });
        assert!(!seats.notice(&both));
        assert!(seats.lost().is_empty());
    }

    #[test]
    fn someone_else_can_go_on_for_a_lost_gamepad() {
        let (mut seats, one, two) = (Seats::default(), entity(1), entity(2));
        let at_rest = pad(&[], &[]);
        assert!(seats.take(Device::Gamepad(one)) && seats.take(Device::Gamepad(two)));
        assert!(!seats.take_over(Device::KeyboardAndMouse), "everyone is here");
        seats.notice(&[(two, &at_rest)]);
        assert!(!seats.take_over(Device::Gamepad(two)), "this one plays already");
        assert!(seats.take_over(Device::KeyboardAndMouse));
        assert_eq!(seats.devices, [Device::KeyboardAndMouse, Device::Gamepad(two)]);
        // The first one doesn't get its seat back from the one who has it now.
        seats.notice(&[(one, &at_rest), (two, &at_rest)]);
        assert_eq!(seats.devices[0], Device::KeyboardAndMouse);
        assert!(seats.take(Device::Gamepad(one)), "but there's room for one more");
    }

    /// Without its cable, a gamepad can be a new one for the system.
    #[test]
    fn a_seat_that_is_kept_free_is_for_the_next_one() {
        let mut seats = Seats::default();
        seats.take(Device::KeyboardAndMouse);
        seats.keep_free(3);
        seats.notice(&[]);
        assert_eq!((seats.devices.len(), seats.lost()), (3, vec![1, 2]));
        assert!(!seats.take_over(Device::KeyboardAndMouse));
        assert!(seats.take_over(Device::Gamepad(entity(1))));
        assert_eq!(seats.lost(), [2]);
    }

    #[test]
    fn a_gamepad_that_comes_back_as_a_new_one_is_recognized() {
        let (mut seats, one, two, three) = (Seats::default(), entity(1), entity(2), entity(3));
        let at_rest = pad(&[], &[]);
        seats.take(Device::Gamepad(one));
        seats.notice(&[(one, &at_rest), (two, &at_rest)]);
        seats.notice(&[(two, &at_rest)]);
        assert_eq!(seats.lost(), [0], "the second one was there before, so it's another one");
        seats.notice(&[(two, &at_rest), (three, &at_rest)]);
        assert_eq!((seats.lost(), &seats.devices[..]), (vec![], &[Device::Gamepad(three)][..]));
    }

    #[test]
    fn getting_up_before_the_match() {
        let (mut seats, one) = (Seats::default(), entity(1));
        seats.take(Device::Gamepad(one));
        seats.take(Device::KeyboardAndMouse);
        assert!(!seats.take(Device::KeyboardAndMouse), "nobody sits on two chairs");
        seats.notice(&[]);
        seats.forget_lost();
        assert_eq!(seats.name(0), "Keyboard");
        assert!(seats.leave(Device::KeyboardAndMouse) && !seats.leave(Device::KeyboardAndMouse));
        assert!(seats.devices.is_empty());
    }

    /// Everybody's color and head, as names.
    fn seen(seats: &Seats) -> Vec<(&'static str, &'static str)> {
        let looks = seats.looks();
        let seen = |player| (looks.name(player), HEADS[looks.head(player)]);
        (0..seats.devices.len()).map(seen).collect()
    }

    #[test]
    fn everyone_can_change_how_they_look() {
        let mut seats = Seats::default();
        let choices = Choices::default();
        let keyboard = Device::KeyboardAndMouse;
        let pads = [1, 2, 3].map(|n| Device::Gamepad(Entity::from_raw_u32(n).unwrap()));
        seats.take(keyboard);
        pads.iter().for_each(|pad| assert!(seats.take(*pad)));
        let first = [("Orange", "alien"), ("Cyan", "angry"), ("Pink", "skull"), ("Lime", "alien")];
        assert_eq!(seen(&seats), first);
        // From the sword up to the color, and past the ones that others have.
        seats.push(keyboard, Push::Up, &choices);
        seats.push(keyboard, Push::Sideways(1), &choices);
        assert_eq!(seen(&seats)[0], ("Blue", "alien"));
        // Now orange is free, and up again is the head. It goes around at both ends, and
        // two can have the same one.
        seats.push(pads[1], Push::Up, &choices);
        seats.push(pads[1], Push::Sideways(-1), &choices);
        seats.push(pads[1], Push::Up, &choices);
        seats.push(pads[1], Push::Sideways(1), &choices);
        let now = [("Blue", "alien"), ("Cyan", "angry"), ("Orange", "alien"), ("Lime", "alien")];
        assert_eq!(seen(&seats), now);
        // Whoever moves up takes along what they picked. The others get what's their new
        // seat's own.
        seats.leave(pads[0]);
        assert_eq!(seen(&seats), [now[0], now[2], ("Pink", "skull")]);
        assert!(!seats.push(pads[0], Push::Down, &choices));
    }

    /// Alone, there's a second spider to practice on. Whoever sits down there later
    /// has to be what everybody has seen all the time.
    #[test]
    fn a_free_seat_looks_like_whoever_will_sit_there() {
        let wish = |color: &str| Look { color: color.into(), head: "skull".into() };
        for last in [["violet", "mint"], ["", "orange"], ["orange", "red"], ["gold", ""]] {
            let mut seats = Seats { last_looks: last.map(wish).into(), ..Seats::default() };
            seats.take(Device::KeyboardAndMouse);
            let match_looks = Looks::new(&seats.wishes()[..2]);
            assert_eq!(match_looks.color(0), seats.looks().color(0), "{last:?}");
            seats.take(Device::Gamepad(Entity::from_raw_u32(1).unwrap()));
            assert_eq!(seats.looks(), match_looks, "{last:?}");
        }
    }

    #[test]
    fn a_right_stick_at_rest_keeps_the_aim() {
        assert_eq!(read_gamepad(&pad(&[], &[]), 300).aim, 300);
    }

    #[test]
    fn the_keyboard_and_mouse_work_too() {
        let mut keys = ButtonInput::default();
        let mut mouse = ButtonInput::default();
        keys.press(KeyCode::KeyD);
        keys.press(KeyCode::KeyW);
        keys.press(KeyCode::Space);
        mouse.press(MouseButton::Left);
        let to = WebButtons::default().read(&keys, &mouse, 0.0);
        let input = read_keyboard(&keys, &mouse, sim::Vec2::new(-5.0, 0.0), 0, to);
        assert_eq!(input.move_x, input.move_y);
        assert!(input.move_x > 80, "diagonal, but not faster than straight");
        assert_eq!(input.aim, sim::AIM_STEPS / 2);
        assert!(input.holds(Buttons::WEB) && input.holds(Buttons::JUMP));
    }
}
