//! Somebody who wasn't there for a while goes on with a match from almost nothing: the
//! frame, the score and the random numbers. From the first frame of the round on, both
//! have to have the same game.

mod common;

use common::{bots, config, data, next_inputs, real_data, scene};
use sim::{Buttons, EventKind, Input, Sim, Standing};

/// Plays up to the frame before a round begins.
fn up_to_a_round(sim: &mut Sim, mut inputs: impl FnMut() -> Vec<Input>) {
    for _ in 0..60 * 300 {
        if sim.is_before_a_round() {
            return;
        }
        sim.step(&inputs());
    }
    panic!("no round has ended in five minutes");
}

/// In each break between two rounds somebody new comes in, and then plays along to the
/// next one, frame by frame.
#[test]
fn whoever_comes_back_has_the_same_game() {
    let data = real_data();
    let both = ["bridge", "switchback"];
    for (maps, players, seed) in
        [(&both[..1], 4, 2), (&both[1..], 3, 3), (&both[..1], 2, 5), (&both, 3, 4), (&both, 2, 6)]
    {
        let config = sim::MatchConfig {
            wins_needed: Some(10),
            maps: maps.iter().map(|map| map.to_string()).collect(),
            ..config("", players, seed)
        };
        let mut real = Sim::new(&config, &data).unwrap();
        let mut bots = bots(players, seed);
        for _ in 0..3 {
            up_to_a_round(&mut real, || next_inputs(&mut bots));
            let standing = real.standing().unwrap();
            let mut back = Sim::resume(&config, &data, &standing).unwrap();
            assert_eq!((back.frame(), back.standing()), (real.frame(), Some(standing)));
            assert!(back.events().is_empty() && back.view().spiders.is_empty());
            let mut frames = 0;
            while !(frames > 0 && real.is_before_a_round()) && frames < 60 * 40 {
                let inputs = next_inputs(&mut bots);
                real.step(&inputs);
                back.step(&inputs);
                assert_eq!(real.hash(), back.hash(), "{maps:?}, frame {}", real.frame());
                assert_eq!(real.events(), back.events());
                frames += 1;
            }
        }
        assert!(real.view().round > 2, "only {} rounds", real.view().round);
    }
}

/// In the middle of a round there's far more to hand over than this.
#[test]
fn there_is_only_a_standing_before_a_round() {
    let mut sim = scene([30.0, 12.0], &[[-8.0, -5.25], [8.0, -5.25]], "", "");
    let stay = Input::default();
    let left = Input { buttons: Buttons::LEFT, ..stay };
    assert_eq!(sim.standing(), None);
    sim.step(&[stay, left]);
    // The break of 30 frames begins.
    for _ in 0..30 {
        assert_eq!(sim.standing(), None);
        sim.step(&[stay, left]);
    }
    let standing = sim.standing().unwrap();
    assert_eq!((standing.frame(), standing.wins()), (31, &[0, 0][..]));
    sim.step(&[stay, stay]);
    assert_eq!(sim.standing(), None);
    assert!(sim.events().iter().any(|it| it.kind == EventKind::RoundStarted { round: 2 }));
}

/// It comes over the network, so it may be anything. Whoever made one here can't make
/// it wrong, so this changes the bytes.
#[test]
fn a_standing_that_makes_no_sense_is_refused() {
    let (setup, data) = (
        config("first", 2, 1),
        data("name = \"E\"\nroom = [20.0, 20.0]\nspawns = [[0.0, 0.0]]", ""),
    );
    // Frame, round, number of players, their wins, the map, the maps that are left, random
    // numbers.
    let on_map = |frame: u32, round: u32, wins: &[u32], map: usize, left: &[usize]| -> Standing {
        let bytes = postcard::to_allocvec(&(frame, round, wins, (map, left), 77u64)).unwrap();
        postcard::from_bytes(&bytes).unwrap()
    };
    let standing = |frame, round, wins: &[u32]| on_map(frame, round, wins, 0, &[]);
    let resume = |standing| Sim::resume(&setup, &data, &standing).err().map(|it| it.to_string());
    assert_eq!(resume(standing(900, 2, &[1, 1])), None);
    for (standing, problem) in [
        (standing(900, 2, &[1, 1, 0]), "3 players instead of 2"),
        (standing(900, 3, &[3, 0]), "won it already"),
        (standing(u32::MAX, 2, &[1, 1]), "2 rounds in 4294967295 frames"),
        (standing(900, 901, &[1, 1]), "901 rounds in 900 frames"),
        (on_map(900, 2, &[1, 1], 1, &[]), "a map that isn't one of the 1"),
        (on_map(900, 2, &[1, 1], 0, &[7]), "a map that isn't one of the 1"),
    ] {
        let error = resume(standing).expect(problem);
        assert!(error.contains(problem), "{error}");
    }
}
