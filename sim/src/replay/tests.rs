//! What can only be tried from the inside: replays that are put together
//! wrongly, on purpose, with hashes that say they're fine.

use super::parts::{self, Part};
use super::{About, FORMAT, MARK, Origin, Playback, Recorder, Replay, inputs};
use crate::{GameData, Input, MatchConfig, Mode, PlayerSetup, Sim};
use alloc::vec;
use alloc::vec::Vec;

const FEEL: &str = include_str!("../../tests/fixtures/feel.toml");
const MAP: &str = include_str!("../../tests/fixtures/map.toml");
const SPIDER: &str = include_str!("../../../data/spiders/basic.toml");
const BLADE: &str = include_str!("../../../data/weapons/blade.toml");

fn data() -> GameData {
    GameData::from_files(&[
        ("feel.toml", FEEL),
        ("maps/first.toml", MAP),
        ("spiders/basic.toml", SPIDER),
        ("weapons/blade.toml", BLADE),
    ])
    .unwrap()
}

/// The parts of a short match, with one reload.
fn parts() -> Vec<Part> {
    let players = vec![PlayerSetup { spider: "basic".into() }; 2];
    let (mode, map, modifiers) = (Mode::Versus, "first".into(), Vec::new());
    let config = MatchConfig { seed: 3, mode, map, players, modifiers };
    let names = vec!["Ann".into(), "Bo".into()];
    let about = About { origin: Origin::here(), began: 0, names };
    let mut sim = Sim::new(&config, &data()).unwrap();
    let mut recorder = Recorder::new(about, &config, &data()).unwrap();
    for frame in 0..150u32 {
        let input = Input { aim: frame as u16, buttons: 2, ..Input::default() };
        sim.step(&[input]);
        recorder.add(&[input], sim.hash());
        if frame == 80 {
            recorder.reload(&data());
        }
    }
    recorder.finish();
    let bytes = recorder.take();
    let mut rest = &bytes[12..];
    core::iter::from_fn(|| parts::read(&mut rest).unwrap()).collect()
}

fn bytes(parts: &[Part]) -> Vec<u8> {
    let mut bytes = [MARK.as_slice(), &FORMAT.to_le_bytes()].concat();
    parts.iter().for_each(|part| parts::write(part, &mut bytes));
    bytes
}

#[test]
fn parts_that_do_not_fit_together_are_an_error() {
    let good = parts();
    assert!(Replay::from_bytes(&bytes(&good)).is_ok());
    for i in 0..good.len() {
        let mut twice = good.clone();
        twice.insert(i, good[i].clone());
        assert!(matches!(good[i], Part::Reload(_)) || Replay::from_bytes(&bytes(&twice)).is_err());
        let mut swapped = good.clone();
        swapped.swap(i, (i + 1) % good.len());
        assert!(Replay::from_bytes(&bytes(&swapped)).is_err(), "part {i} at another place");
    }
}

/// Someone could make a file whose hashes are right and that claims to be
/// huge.
#[test]
fn big_claims_are_an_error() {
    let good = parts();
    let changed = |change: &dyn Fn(&mut Part)| {
        let mut parts = good.clone();
        parts.iter_mut().for_each(change);
        Replay::from_bytes(&bytes(&parts))
    };
    let claims: [&dyn Fn(&mut Part); 5] = [
        &|part| {
            if let Part::Play(play) = part {
                (play.frames, play.inputs) = (u32::MAX, vec![255]);
            }
        },
        &|part| {
            if let Part::Play(play) = part {
                play.after = u32::MAX;
            }
        },
        &|part| {
            if let Part::End(end) = part {
                end.winner = Some(2);
            }
        },
        &|part| {
            if let Part::Start(start) = part {
                let nobody = PlayerSetup { spider: "".into() };
                start.config.players = vec![nobody; 100_000];
                start.about.names = vec!["".into(); 100_000];
            }
        },
        &|part| {
            if let Part::Start(start) = part {
                start.config.players.clear();
                start.about.names.clear();
            }
        },
    ];
    for (i, claim) in claims.iter().enumerate() {
        assert!(changed(claim).is_err(), "claim {i}");
    }
    // Lengths inside of a part.
    let start = postcard::to_allocvec(&good[0]).unwrap();
    for at in 0..start.len() {
        let mut start = start.clone();
        start.splice(at..at + 1, [255, 255, 255, 255, 15]);
        let _ = postcard::from_bytes::<Part>(&start);
    }
}

/// Bytes that are wrong, with hashes that say they're right. Reading and
/// playing that may give an error or another match, but no panic.
#[test]
fn nonsense_with_the_right_hashes_does_no_harm() {
    let good = parts();
    let mut played = 0;
    for (i, part) in good.iter().enumerate() {
        let body = postcard::to_allocvec(part).unwrap();
        for at in 0..body.len() {
            let mut body = body.clone();
            body[at] ^= 1 << (at % 8);
            let Ok(part) = postcard::from_bytes(&body) else { continue };
            let mut parts = good.clone();
            parts[i] = part;
            let Ok(replay) = Replay::from_bytes(&bytes(&parts)) else { continue };
            // Most of the bytes are comments in the data files.
            if at % 11 == 0
                && let Ok(mut playback) = Playback::new(replay)
            {
                let _ = playback.verify();
                played += 1;
            }
        }
    }
    assert!(played > 100, "only {played} could be played");
}

#[test]
fn other_rules_are_noticed() {
    let mut parts = parts();
    let open = |parts: &[Part]| Playback::new(Replay::from_bytes(&bytes(parts)).unwrap()).unwrap();
    assert!(!open(&parts).has_other_rules());
    assert_eq!(open(&parts).warning(), None);
    if let Part::Start(start) = &mut parts[0] {
        start.trial ^= 1;
    }
    assert!(open(&parts).has_other_rules());
    assert!(open(&parts).warning().unwrap().contains("other rules"));
    if let Part::Start(start) = &mut parts[0] {
        start.trial ^= 1;
        start.about.origin.target = "somewhere-else".into();
    }
    assert_eq!(open(&parts).warning(), None);
    if let Part::Start(start) = &mut parts[0] {
        start.about.origin.build = "7.0".into();
    }
    let warning = open(&parts).warning().unwrap();
    assert!(warning.contains("another build: build 7.0"), "{warning}");
}

#[test]
fn inputs_with_too_many_frames_are_an_error() {
    assert_eq!(inputs::unpack(&[60, 1], 2, 60), None);
    assert_eq!(inputs::unpack(&[61], 2, 60), None);
    assert_eq!(inputs::unpack(&[], 2, 60), None);
}
