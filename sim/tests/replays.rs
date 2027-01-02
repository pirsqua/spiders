//! A replay has to give the same match again, from any frame on, and has to
//! notice when it doesn't. And nothing that somebody sends may crash the game.

mod common;

use common::{Bot, bots, config, data, next_inputs};
use sim::{About, Difference, EventKind, GameData, MOST_REPLAY_BYTES, Origin, Playback, Recorder};
use sim::{Level, Look, MatchConfig, ModifierPick, PlayerSetup, Replay, Sim, Vec2};

const EMPTY_MAP: &str = "name = \"Empty\"\nroom = [20.0, 20.0]\nspawns = [[0.0, 0.0]]";

/// Where the data files change in the recorded matches: in the middle of a
/// second, twice before the same frame, and at the end of a second.
const RELOADS: [(u32, &str); 4] = [
    (333, "[feel.web]\npull = 20.0"),
    (700, "[feel.jump]\nspeed = 25.0"),
    (700, "[feel.body]\ngravity = -10.0\nradius = 0.6"),
    (900, ""),
];

fn about(players: usize) -> About {
    About { origin: Origin::here(), began: 1_800_000_000, names: vec!["Ann".into(); players] }
}

fn recorder(players: usize, data: &GameData) -> Recorder {
    Recorder::new(about(players), &config("first", players, 7), data).unwrap()
}

struct Recorded {
    bytes: Vec<u8>,
    /// After every frame, beginning with the one before the first.
    hashes: Vec<u64>,
    /// Frame and player.
    knockouts: Vec<(u32, usize, Vec2)>,
}

/// Bots play, and everything they do is recorded.
fn record(players: usize, frames: u32) -> Recorded {
    let start = data(EMPTY_MAP, "");
    let mut sim = Sim::new(&config("first", players, 7), &start).unwrap();
    let mut recorder = recorder(players, &start);
    let mut bots = bots(players, 7);
    let (mut bytes, mut hashes, mut knockouts) = (Vec::new(), vec![sim.hash()], Vec::new());
    for frame in 0..frames {
        for (_, changes) in RELOADS.iter().filter(|(after, _)| *after == frame) {
            let new = data(EMPTY_MAP, changes);
            sim.reload(&new).unwrap();
            recorder.reload(&new);
        }
        let inputs = next_inputs(&mut bots);
        sim.step(&inputs);
        recorder.add(&inputs, sim.hash());
        hashes.push(sim.hash());
        let view = sim.view();
        for event in sim.events() {
            if let EventKind::KnockedOut { spider, .. } = event.kind {
                let player = view.players.iter().position(|it| it.spider == Some(spider));
                knockouts.push((frame + 1, player.unwrap(), view.spiders[spider].at));
            }
        }
        // The way a file gets written, a few seconds at a time.
        if frame % 100 == 0 {
            bytes.extend(recorder.take());
        }
    }
    recorder.finish();
    bytes.extend(recorder.take());
    Recorded { bytes, hashes, knockouts }
}

fn open(bytes: &[u8]) -> Playback {
    Playback::new(Replay::from_bytes(bytes).unwrap()).unwrap()
}

#[test]
fn a_replay_gives_the_same_match_again() {
    let mut knockouts_seen = 0;
    for players in [1, 2, 4, 8] {
        let Recorded { bytes, hashes, knockouts } = record(players, 1234);
        let mut playback = open(&bytes);
        assert_eq!(playback.verify(), Ok(()));
        assert!(!playback.has_other_rules());
        let seen: Vec<_> =
            playback.knockouts().iter().map(|it| (it.frame, it.player, it.at)).collect();
        assert_eq!(seen, knockouts);
        knockouts_seen += seen.len();

        let mut frames = 0;
        assert_eq!(playback.sim().hash(), hashes[0]);
        while playback.step() {
            frames += 1;
            assert_eq!(playback.sim().hash(), hashes[frames], "frame {frames}");
        }
        assert_eq!(frames, 1234);
        let replay = playback.replay();
        assert_eq!((replay.frames(), replay.is_finished(), replay.winner()), (1234, true, None));
        assert_eq!((replay.about(), replay.players()), (&about(players), players));
        // Every second, before every change of the data files, and at the end.
        let every: Vec<_> = replay.hashes().map(|(frame, _)| frame).collect();
        assert!((60..=1234).step_by(60).chain([333, 700, 1234]).all(|it| every.contains(&it)));
    }
    assert!(knockouts_seen > 3, "only {knockouts_seen}");
}

#[test]
fn a_jump_gives_the_same_as_playing_there() {
    let Recorded { bytes, hashes, .. } = record(4, 1500);
    let mut playback = open(&bytes);
    let mut random = Bot::new(5);
    let places = [0, 1, 299, 300, 301, 333, 334, 700, 701, 900, 901, 1499, 1500, 0];
    // The first ones run ahead of the scout, the others jump back and forth.
    let far_away = (0..60).map(|_| random.number() % 1501);
    for frame in places.into_iter().rev().chain(far_away).chain(places) {
        playback.seek(frame);
        assert_eq!(playback.frame(), frame);
        assert_eq!(playback.sim().hash(), hashes[frame as usize], "frame {frame}");
        if playback.step() {
            let next = frame as usize + 1;
            assert_eq!(playback.sim().hash(), hashes[next], "one frame after {frame}");
        }
    }
    playback.seek(u32::MAX);
    assert_eq!(playback.frame(), 1500);
    assert_eq!(playback.verify(), Ok(()));
}

/// Whatever is written into the file instead, somebody notices.
#[test]
fn a_changed_byte_is_caught() {
    let bytes = record(2, 200).bytes;
    for at in 0..bytes.len() {
        for change in [1, 0x80, 0xff] {
            let mut bytes = bytes.clone();
            bytes[at] ^= change;
            assert!(Replay::from_bytes(&bytes).is_err(), "byte {at} with {change}");
        }
    }
    // One that's gone, and one too many.
    for at in 0..bytes.len() {
        let mut less = bytes.clone();
        less.remove(at);
        let mut more = bytes.clone();
        more.insert(at, 0);
        let whole = Replay::from_bytes(&bytes).unwrap();
        for broken in [less, more] {
            assert_ne!(Replay::from_bytes(&broken).ok(), Some(whole.clone()), "byte {at}");
        }
    }
    let more = [bytes.as_slice(), &[0]].concat();
    assert!(Replay::from_bytes(&more).is_err());
}

/// An input that's different is a match that's different, even in a file that's
/// fine otherwise.
#[test]
fn a_changed_input_is_caught_and_the_frame_named() {
    let data = data(EMPTY_MAP, "");
    let mut sim = Sim::new(&config("first", 2, 7), &data).unwrap();
    let mut recorder = recorder(2, &data);
    let mut bots = bots(2, 7);
    for frame in 1..=600 {
        let mut inputs = next_inputs(&mut bots);
        sim.step(&inputs);
        if frame == 130 {
            inputs[1].aim ^= 512;
        }
        recorder.add(&inputs, sim.hash());
    }
    recorder.finish();
    let mut playback = open(&recorder.take());
    assert_eq!(playback.verify(), Err(Difference { same: 120, differs: 180 }));
}

#[test]
fn without_its_end_a_replay_plays_as_far_as_it_goes() {
    let Recorded { bytes, hashes, .. } = record(2, 400);
    let mut lengths = Vec::new();
    for length in 0..bytes.len() {
        let Ok(replay) = Replay::from_bytes(&bytes[..length]) else {
            assert!(lengths.is_empty(), "{length} bytes gave an error, but fewer didn't");
            continue;
        };
        assert!(!replay.is_finished());
        if lengths.last() != Some(&replay.frames()) {
            lengths.push(replay.frames());
            let mut playback = Playback::new(replay).unwrap();
            assert_eq!(playback.verify(), Ok(()));
            playback.seek(u32::MAX);
            assert_eq!(playback.sim().hash(), hashes[playback.frame() as usize]);
        }
    }
    assert_eq!(lengths, [0, 60, 120, 180, 240, 300, 333, 360, 400]);
}

#[test]
fn other_files_get_a_clear_answer() {
    let error = |bytes: &[u8]| Replay::from_bytes(bytes).unwrap_err().to_string();
    assert_eq!(error(b""), "This isn't a replay.");
    assert_eq!(error(b"something else entirely"), "This isn't a replay.");
    let mut bytes = record(1, 60).bytes;
    assert_eq!(error(&bytes[..30]), "The replay ends before the match begins.");
    bytes[8] = 9;
    assert!(error(&bytes).contains("format 9"), "{}", error(&bytes));
    bytes.resize(MOST_REPLAY_BYTES + 1, 0);
    assert!(error(&bytes).contains("bigger than 64 MB"), "{}", error(&bytes));
}

/// This one was recorded before webs had a `whip`. The player can't do anything
/// about a missing number, so the first line has to say what's really going on.
#[test]
fn a_replay_from_an_older_version_says_so() {
    let replay = Replay::from_bytes(include_bytes!("fixtures/before_whip.replay")).unwrap();
    let error = Playback::new(replay).err().unwrap().to_string();
    let (first, second) = error.split_once('\n').unwrap();
    assert_eq!(
        first,
        "This replay is from another version of the game, so this one can't play it."
    );
    assert!(second.contains("missing field"), "{second}");
}

/// Replays in formats 1 to 3 are from before weapons could be dropped, grabbed and
/// thrown. Their setup is still read, so a list of replays can show what they were,
/// but the rules have changed, so they can't be played anymore and say why.
fn from_before_weapons(bytes: &[u8]) -> Replay {
    let replay = Replay::from_bytes(bytes).unwrap();
    let error = Playback::new(replay.clone()).err().unwrap().to_string();
    let first = error.lines().next().unwrap();
    assert_eq!(
        first,
        "This replay is from another version of the game, so this one can't play it."
    );
    replay
}

/// Two places to start on the small map moved before this match was recorded.
#[test]
fn a_replay_from_before_the_small_map_changed_is_still_read() {
    let replay = from_before_weapons(include_bytes!("fixtures/before_places_moved.replay"));
    assert_eq!(replay.config().maps, ["first"]);
    assert_eq!(replay.frames(), 2315);
}

/// Format 2 had modifiers, but nobody could pick a color or a head yet.
#[test]
fn a_replay_from_before_anybody_picked_a_look_is_still_read() {
    let replay = from_before_weapons(include_bytes!("fixtures/before_looks.replay"));
    let config = replay.config();
    let live_wire = ModifierPick { modifier: "live_wire".into(), level: Level::Strong };
    assert_eq!(config.modifiers, [live_wire]);
    assert_eq!(config.players, ["long", "short"].map(PlayerSetup::new));
    assert_eq!(replay.frames(), 400);
}

/// Format 3 is from before anybody could pick how many rounds win.
#[test]
fn a_replay_from_before_anybody_picked_the_rounds_is_still_read() {
    let replay = from_before_weapons(include_bytes!("fixtures/before_wins.replay"));
    let config = replay.config();
    let overgrown = ModifierPick { modifier: "overgrown".into(), level: Level::Normal };
    assert_eq!((&config.modifiers[..], config.wins_needed), (&[overgrown][..], None));
    let looks = [("violet", ""), ("", "skull")];
    let looks = looks.map(|(color, head)| Look { color: color.into(), head: head.into() });
    assert_eq!([0, 1].map(|player| config.players[player].look.clone()), looks);
    assert_eq!(replay.frames(), 400);
}

/// Format 4 is from before anybody could pick which weapons appear, and every round was on
/// the same map. Its rules are still today's, so all of its hashes have to be right.
#[test]
fn a_replay_from_before_maps_took_turns_still_plays() {
    let replay = Replay::from_bytes(include_bytes!("fixtures/before_maps.replay")).unwrap();
    let config = replay.config();
    assert_eq!((&config.maps[..], &config.weapons), (&["bridge".into()][..], &Default::default()));
    assert_eq!(replay.frames(), 45 * 60);
    let mut playback = Playback::new(replay).unwrap();
    playback.verify().unwrap();
}

/// What people look like is in the replay, and changes nothing else.
#[test]
fn a_look_is_kept_and_changes_nothing() {
    let data = data(EMPTY_MAP, "");
    let plain = config("first", 2, 7);
    let mut picked = plain.clone();
    picked.players[1].look = Look { color: "violet".into(), head: "skull".into() };
    let mut sims = [&plain, &picked].map(|config| Sim::new(config, &data).unwrap());
    let mut recorder = Recorder::new(about(2), &picked, &data).unwrap();
    for _ in 0..120 {
        sims.iter_mut().for_each(|sim| sim.step(&[]));
        assert_eq!(sims[0].hash(), sims[1].hash());
        recorder.add(&[], sims[1].hash());
    }
    recorder.finish();
    let replay = Replay::from_bytes(&recorder.take()).unwrap();
    assert_eq!(*replay.config(), picked);
}

/// How many rounds win is in the replay as well, and also counts after a reload.
#[test]
fn a_picked_number_of_rounds_is_kept() {
    let data = data(EMPTY_MAP, "");
    let picked = MatchConfig { wins_needed: Some(2), ..config("first", 2, 7) };
    let mut sim = Sim::new(&picked, &data).unwrap();
    let mut recorder = Recorder::new(about(2), &picked, &data).unwrap();
    for frame in 0..120 {
        sim.step(&[]);
        recorder.add(&[], sim.hash());
        if frame == 60 {
            sim.reload(&data).unwrap();
            recorder.reload(&data);
        }
    }
    assert_eq!(sim.wins_needed(), 2);
    recorder.finish();
    let replay = Replay::from_bytes(&recorder.take()).unwrap();
    assert_eq!(*replay.config(), picked);
    let mut playback = Playback::new(replay).unwrap();
    playback.verify().unwrap();
    assert_eq!(playback.sim().wins_needed(), 2);
}

/// All computers in an online match stop recording in the same frame, although
/// some of them play on for longer.
#[test]
fn a_recording_ends_a_second_after_the_match() {
    let data = data(EMPTY_MAP, "");
    let mut sim = Sim::new(&config("first", 2, 7), &data).unwrap();
    let mut recorder = recorder(2, &data);
    for frame in 1..=400 {
        sim.step(&[]);
        recorder.add(&[], sim.hash());
        if frame == 100 {
            recorder.decided(1, 97);
        }
    }
    assert!(recorder.is_finished());
    recorder.finish();
    let replay = Replay::from_bytes(&recorder.take()).unwrap();
    assert_eq!((replay.frames(), replay.winner()), (157, Some(1)));
}
