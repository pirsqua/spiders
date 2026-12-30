//! What people hear on a bad connection. Most frames are played several times
//! there, and every sound still comes once.

mod common;

use common::{BAD, Machine, Party};
use sim::{EventKind, Playback, Replay};
use sound::bank::Sound;
use sound::director::{Director, Ears};
use sound::mixer::Order;
use std::time::Duration;

/// How often each machine plays this, or how often it had to.
fn count(sounds: impl IntoIterator<Item = Sound>, wanted: Sound) -> usize {
    sounds.into_iter().filter(|sound| *sound == wanted).count()
}

fn heard(machine: &Machine, end: u32) -> Vec<Sound> {
    let sounds = machine.sounds.iter().filter(|(frame, _)| *frame <= end);
    sounds.map(|(_, play)| play.sound).collect()
}

/// What the same match sounds like when nobody has to guess, up to a frame.
fn without_guessing(replay: Replay, end: u32) -> Vec<Sound> {
    let mut playback = Playback::new(replay).unwrap();
    let mut director = Director::default();
    let mut sounds = Vec::new();
    loop {
        let sim = playback.sim();
        let ears = Ears { middle: 0.0, half: 20.0 };
        for order in director.hear(sim.events(), &sim.view(), sim.swords(), ears) {
            if let Order::Play(play) = order {
                sounds.push(play.sound);
            }
        }
        if playback.frame() >= end || !playback.step() {
            return sounds;
        }
    }
}

#[test]
fn going_back_does_not_play_a_sound_again() {
    let mut party = Party::playing(&[1; 4], BAD);
    party.run(Duration::from_secs(25));
    let end = party.assert_in_sync(&[0, 1, 2, 3]);
    assert!(party.machines[0].session().longest_rollback() > 6, "nothing was played again");
    let expected = without_guessing(party.machines[0].take_replay(), end);
    for (number, machine) in party.machines.iter().enumerate() {
        // Results wait until they're certain, so there's exactly one of each.
        let of = |wanted: fn(&EventKind) -> bool| {
            machine.events.iter().filter(|event| wanted(&event.kind)).count()
        };
        let all = heard(machine, u32::MAX);
        let knockouts = of(|kind| matches!(kind, EventKind::KnockedOut { by: Some(_), .. }));
        assert_eq!(count(all.clone(), Sound::Knockout), knockouts, "machine {number}");
        let results = of(|kind| matches!(kind, EventKind::RoundOver { winner: Some(_) }));
        let ends = of(|kind| matches!(kind, EventKind::MatchOver { .. }));
        assert_eq!(count(all, Sound::RoundWon), results - ends, "machine {number}");
        let heard = heard(machine, end);
        assert_eq!(count(heard.clone(), Sound::Go), count(expected.clone(), Sound::Go));
        // The others come at once. A wrong guess can cost one or add one, but
        // playing 6 frames again and again would make many of each.
        for sound in [Sound::Jump, Sound::WebSticks, Sound::Leap, Sound::Charged, Sound::Land] {
            let (heard, right) = (count(heard.clone(), sound), count(expected.clone(), sound));
            println!("machine {number}: {heard} times {sound:?}, and {right} would be right");
            assert!(heard as f32 <= right as f32 * 1.25 + 3.0, "{heard} times {sound:?}");
            assert!(heard as f32 >= right as f32 * 0.75 - 3.0, "{heard} times {sound:?}");
        }
    }
    assert!(count(expected, Sound::Jump) > 10);
}
