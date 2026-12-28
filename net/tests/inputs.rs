//! What you press has to show up quickly, and nothing may get lost, whatever
//! the connection does.

mod common;

use common::{BAD, Conditions, FAIR, GOOD, Party, ms};
use net::Settings;
use sim::{Buttons, Event, EventKind, Input};
use std::time::Duration;

const NOTHING: Input = Input { move_x: 0, move_y: 0, aim: 0, web: 256, buttons: 0 };
const WEB: Input = Input { buttons: Buttons::WEB, ..NOTHING };

/// Two machines, of which the first one waits for its player to press something.
fn waiting(conditions: Conditions) -> Party {
    let mut party = Party::playing(&[1, 1], conditions);
    for machine in &mut party.machines {
        machine.hands = Some(NOTHING);
    }
    party.run(Duration::from_secs(1));
    // Forget what the bots did in the first frames.
    party.machines.iter_mut().for_each(|machine| machine.events.clear());
    party
}

/// The frames in which the first player's web went out, as this machine heard it.
fn shots(party: &Party, machine: usize) -> Vec<u32> {
    let is_shot = |event: &&Event| {
        matches!(
            event.kind,
            EventKind::WebStuck { spider: 0, .. } | EventKind::WebMissed { spider: 0, .. }
        )
    };
    party.machines[machine].events.iter().filter(is_shot).map(|event| event.frame).collect()
}

/// Presses for a single picture.
fn tap(party: &mut Party) {
    party.machines[0].hands = Some(WEB);
    party.run(ms(17));
    party.machines[0].hands = Some(NOTHING);
}

#[test]
fn a_press_takes_effect_after_the_input_delay_and_not_later() {
    // Even when the others are far away.
    for conditions in [Conditions::default(), FAIR] {
        let mut party = waiting(conditions);
        let before = party.machines[0].session().sim().frame();
        tap(&mut party);
        party.run(Duration::from_secs(1));
        let shots = shots(&party, 0);
        assert_eq!(shots.len(), 1, "{shots:?}");
        // The state after `before` more steps is what the next input changes.
        let delay = shots[0] - before - 1;
        assert!((2..=3).contains(&delay), "it took {delay} frames");
    }
}

#[test]
fn a_tap_while_waiting_for_the_others_is_not_lost() {
    let mut party = waiting(GOOD);
    // Nothing gets through for a moment, so the game has to wait.
    party.network.set_conditions(Conditions { loss: 1.0, ..GOOD });
    party.run(ms(400));
    let stuck_at = party.machines[0].session().sim().frame();
    tap(&mut party);
    party.run(ms(300));
    assert_eq!(party.machines[0].session().sim().frame(), stuck_at, "it should be waiting");
    party.network.set_conditions(GOOD);
    party.run(Duration::from_secs(1));
    assert_eq!(shots(&party, 0).len(), 1);
    assert_eq!(shots(&party, 0), shots(&party, 1));
    party.assert_in_sync(&[0, 1]);
}

#[test]
fn a_tap_while_the_delay_gets_shorter_is_not_lost() {
    let mut party = waiting(GOOD);
    party.machines[0].game.set_input_delay(9);
    party.run(Duration::from_secs(1));
    party.machines[0].game.set_input_delay(1);
    tap(&mut party);
    party.run(Duration::from_secs(1));
    assert_eq!(shots(&party, 0).len(), 1);
    party.assert_in_sync(&[0, 1]);
}

#[test]
fn the_input_delay_can_change_during_a_match() {
    let mut party = Party::playing(&[2, 1, 1], FAIR);
    for (step, delay) in [5, 0, 8, 3, 15, 1, 2].into_iter().enumerate() {
        party.machines[step % 3].game.set_input_delay(delay);
        party.run(ms(900));
    }
    assert!(party.assert_in_sync(&[0, 1, 2]) > 300);
}

/// Nobody but the others can say that you've left.
#[test]
fn a_player_cannot_press_the_button_for_having_left() {
    let mut party = waiting(GOOD);
    party.machines[0].hands = Some(Input { buttons: Buttons::LEFT, ..NOTHING });
    party.run(Duration::from_secs(1));
    let players = party.machines[1].session().sim().view().players;
    assert!(players.iter().all(|player| !player.gone));
}

/// Someone who sees that the connection is bad can give the others more time.
#[test]
fn more_delay_helps_on_a_bad_connection() {
    let frames = |delay: u32| {
        let settings = |_| Settings { input_delay: delay, ..Settings::default() };
        let mut party = Party::playing_with(&[1; 4], 1, BAD, settings);
        party.run(Duration::from_secs(1));
        let before = party.machines[0].session().final_frame();
        party.run(Duration::from_secs(15));
        let session = party.machines[0].session();
        let speed = f64::from(session.final_frame() - before) / 9.0;
        println!("270 ms, 10% lost, input delay {delay}: {speed:.0}% of full speed");
        speed
    };
    let (normal, more) = (frames(2), frames(4));
    assert!(more > 96.0 && more > normal, "{more}% instead of {normal}%");
}
