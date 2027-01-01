//! Somebody who wasn't there for a while goes on with a match from almost nothing: the
//! frame, the score and the random numbers. From the first frame of the round on, both
//! have to have the same game.

mod common;

use common::{bots, config, data, next_inputs, scene};
use sim::{Buttons, EventKind, GameData, Input, Sim, Standing};
use std::path::Path;

/// The real files, as the game reads them, with shorter breaks.
fn real_data() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let mut files = Vec::new();
    for folder in ["", "maps/", "modifiers/", "spiders/", "weapons/"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let name = path.file_name().unwrap().to_str().unwrap().to_string();
                files.push((format!("{folder}{name}"), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    GameData::from_files(&files).unwrap()
}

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
    for (map, players, seed) in [("bridge", 4, 2), ("switchback", 3, 3), ("bridge", 2, 5)] {
        let config = sim::MatchConfig { wins_needed: Some(10), ..config(map, players, seed) };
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
                assert_eq!(real.hash(), back.hash(), "{map}, frame {}", real.frame());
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
    // Frame, round, number of players, their wins, random numbers.
    let standing = |frame: u32, round: u32, wins: &[u32]| -> Standing {
        let bytes = postcard::to_allocvec(&(frame, round, wins, 77u64)).unwrap();
        postcard::from_bytes(&bytes).unwrap()
    };
    let resume = |standing| Sim::resume(&setup, &data, &standing).err().map(|it| it.to_string());
    assert_eq!(resume(standing(900, 2, &[1, 1])), None);
    for (standing, problem) in [
        (standing(900, 2, &[1, 1, 0]), "3 players instead of 2"),
        (standing(900, 3, &[3, 0]), "won it already"),
        (standing(u32::MAX, 2, &[1, 1]), "2 rounds in 4294967295 frames"),
        (standing(900, 901, &[1, 1]), "901 rounds in 900 frames"),
    ] {
        let error = resume(standing).expect(problem);
        assert!(error.contains(problem), "{error}");
    }
}
