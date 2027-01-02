//! What people around one screen do while their match runs, apart from playing:
//! join, pause, lose a gamepad, and play again. Online there's no pause, so
//! that's in `flow.rs`.

use crate::Session;
use crate::controls::{Device, MOST_PLAYERS, Seats};
use crate::hands::Knob;
use crate::menu::{Order, Screen};
use sim::Phase;

/// Nobody can skip the end of a match before that, in seconds. Someone who
/// pressed Start for a pause just then still sees who won.
const RESULT_AT_LEAST: f32 = 1.2;

/// How long a hint stays, in seconds.
const HINT_SHOWN: f32 = 5.0;

/// `interrupted` says that somebody's gamepad is gone, or that another window
/// came to the front.
pub fn follow(
    session: &mut Session,
    seats: &mut Seats,
    knobs: &[(Device, Knob)],
    interrupted: bool,
) -> Option<Order> {
    let is_over = matches!(session.game.phase(), Phase::MatchOver { .. });
    if interrupted && !is_over {
        pause(session);
        return None;
    }
    for (device, knob) in knobs {
        if matches!(knob, Knob::Jump | Knob::Start)
            && sits_down(session, seats, *device, *knob, is_over)
        {
            continue;
        }
        let can_be_skipped = is_over && session.over_for > RESULT_AT_LEAST;
        match knob {
            Knob::Start if can_be_skipped => return Some(Order::Restart),
            // From there, the same button leads on to the menu.
            Knob::Menu | Knob::Back if can_be_skipped => return Some(Order::PickAgain),
            _ if is_over => {}
            Knob::Start | Knob::Menu => {
                pause(session);
                offer_seat(session, seats, *device);
                return None;
            }
            Knob::Jump if can_ask(seats, *device) => {
                let hint = "To play too, press Start or Enter";
                session.hint = Some((hint.into(), HINT_SHOWN));
            }
            Knob::Jump | Knob::Back => {}
        }
    }
    None
}

/// The match stands still until somebody goes on.
pub fn pause(session: &mut Session) {
    session.game.paused = true;
    session.hint = None;
    session.menu.one_more = None;
    session.menu.show(Screen::Paused);
}

pub fn go_on(session: &mut Session) {
    session.game.paused = false;
    session.menu.show(Screen::Closed);
}

/// Takes the place of a gamepad that's gone, a free seat, or that of a bot. After a match
/// there's always room, because the next one can be bigger.
fn sits_down(
    session: &mut Session,
    seats: &mut Seats,
    device: Device,
    knob: Knob,
    is_over: bool,
) -> bool {
    let has_room = seats.devices.len() < session.game.players() || is_over;
    if seats.take_over(device) {
        return true;
    }
    // A bot is in the middle of a fight, and a stray press mustn't end that.
    let player = seats.devices.len();
    if session.game.has_bot(player) && !is_over && knob != Knob::Start {
        return false;
    }
    let is_new = has_room && seats.take(device);
    if is_new {
        if session.game.has_bot(player) {
            seats.paint(player, session.game.looks().color(player));
            session.game.take_seat_of_bot(player, seats.looks().head(player));
        }
        // Another bot fights on until the match is over, and the next one begins without.
        session.menu.bots.sit_down(seats.devices.len());
        let hint = format!("{} is {}", seats.name(player), seats.looks().name(player));
        session.hint = Some((hint, HINT_SHOWN));
    }
    is_new
}

/// A running match can't grow. So whoever comes late may ask for a new one, but
/// a stray press on a gamepad that lies around never ends anything.
fn can_ask(seats: &Seats, device: Device) -> bool {
    !seats.devices.contains(&device) && seats.devices.len() < MOST_PLAYERS
}

fn offer_seat(session: &mut Session, seats: &mut Seats, device: Device) {
    if can_ask(seats, device) {
        seats.newcomer = Some(device);
        session.menu.one_more = Some(seats.devices.len() + 1);
    }
}
