mod common;

use common::{bots, config, data, input, left_to_right, next_inputs, real_match, run, scene};
use sim::{Buttons, EventKind, GameData, Input, MOST_WINS, MatchConfig, Phase, Sim};

const FLOOR: f32 = -5.25;

const DUEL: &str = "name = \"Duel\"\nroom = [30.0, 12.0]\nspawns = [[-4.0, -5.25], [4.0, -5.25]]";

fn duel_data() -> GameData {
    data(DUEL, "")
}

fn duel() -> Sim {
    Sim::new(&config("test", 2, 1), &duel_data()).unwrap()
}

/// The left player runs at the right one, who only holds the blade up.
fn attack(sim: &Sim) -> [Input; 2] {
    let mut inputs = [input([0.0, 0.0], [0.0, 1.0], 0); 2];
    inputs[left_to_right(sim)[0]] = input([1.0, 0.0], [1.0, 0.0], 0);
    inputs
}

#[test]
fn a_match_ends_when_someone_has_enough_wins() {
    let mut sim = duel();
    let mut wins = [0, 0];
    let mut events = Vec::new();
    while !matches!(sim.view().phase, Phase::MatchOver { .. }) {
        let inputs = attack(&sim);
        let now = run(&mut sim, 1, &inputs);
        for event in &now {
            if let EventKind::RoundOver { winner: Some(winner) } = event {
                wins[*winner] += 1;
            }
        }
        events.extend(now);
        assert!(sim.frame() < 3000, "the match never ended");
    }
    let players = sim.view().players;
    assert_eq!([players[0].wins, players[1].wins], wins);
    let winner = if wins[0] == 3 { 0 } else { 1 };
    assert_eq!(wins[winner], 3);
    assert!(events.contains(&EventKind::MatchOver { winner }));
    let rounds = events.iter().filter(|e| matches!(e, EventKind::RoundStarted { .. })).count();
    assert_eq!(rounds as u32 + 1, wins[0] + wins[1], "one new round after each but the last");

    // Nothing more is counted after the end.
    let inputs = attack(&sim);
    run(&mut sim, 600, &inputs);
    assert_eq!(sim.view().phase, Phase::MatchOver { winner });
}

/// The feel file here says 3. A picked number counts instead, and nothing else about the
/// match changes: until somebody has won, both are the same.
#[test]
fn a_match_takes_as_many_wins_as_somebody_picked() {
    let usual = duel();
    assert_eq!((usual.wins_needed(), usual.config().wins_needed), (3, None));
    let lengths = [1, 2, 4].map(|wins| {
        let setup = MatchConfig { wins_needed: Some(wins), ..usual.config().clone() };
        let (mut sim, mut usual) = (Sim::new(&setup, &duel_data()).unwrap(), duel());
        assert_eq!(sim.wins_needed(), wins);
        let is_over = |sim: &Sim| matches!(sim.view().phase, Phase::MatchOver { .. });
        while !is_over(&sim) {
            let inputs = attack(&sim);
            run(&mut sim, 1, &inputs);
            run(&mut usual, 1, &inputs);
            let same = is_over(&sim) || is_over(&usual) || sim.hash() == usual.hash();
            assert!(same, "frame {}", sim.frame());
            assert!(sim.frame() < 5000, "the match never ended");
        }
        let most = sim.view().players.iter().map(|player| player.wins).max();
        assert_eq!(most, Some(wins));
        sim.frame()
    });
    assert!(lengths.is_sorted_by(|a, b| a < b), "{lengths:?}");
    for wins in [0, MOST_WINS + 1, u32::MAX] {
        let setup = MatchConfig { wins_needed: Some(wins), ..usual.config().clone() };
        let error = Sim::new(&setup, &duel_data()).err().unwrap().to_string();
        assert_eq!(error, format!("a match takes 1 to 10 won rounds, not {wins}"));
    }
}

#[test]
fn a_new_round_puts_everyone_back() {
    let mut sim = duel();
    let mut events = Vec::new();
    while !events.contains(&EventKind::RoundStarted { round: 2 }) {
        let inputs = attack(&sim);
        events = run(&mut sim, 1, &inputs);
        assert!(sim.frame() < 600);
    }
    let view = sim.view();
    assert_eq!(view.round, 2);
    assert!(view.spiders.iter().all(|spider| !spider.limp));
    let order = left_to_right(&sim);
    assert!((view.spiders[order[0]].at.x + 4.0).abs() < 0.2);
    assert!((view.spiders[order[1]].at.x - 4.0).abs() < 0.2);
}

#[test]
fn nobody_can_move_or_get_hurt_before_the_start() {
    let map = "name = \"T\"\nroom = [30.0, 12.0]\nspawns = [[-1.0, -5.25], [1.0, -5.25]]";
    let mut data = common::data(map, "");
    data.round.start_delay = 1.0;
    let mut sim = Sim::new(&common::config("test", 2, 1), &data).unwrap();
    let start = sim.view();
    let wild = [input([1.0, 1.0], [1.0, 0.1], Buttons::JUMP), input([-1.0, 1.0], [-1.0, 0.1], 0)];
    let events = run(&mut sim, 59, &wild);
    assert!(matches!(sim.view().phase, Phase::GetReady { .. }));
    assert!(!events.iter().any(|event| matches!(event, EventKind::Jumped { .. })));
    assert!(!events.iter().any(|event| matches!(event, EventKind::Hit { .. })));
    for (now, before) in sim.view().spiders.iter().zip(&start.spiders) {
        assert!((now.at - before.at).length() < 0.6, "{:?} to {:?}", before.at, now.at);
    }
}

#[test]
fn someone_who_leaves_is_out_and_can_come_back_next_round() {
    let spawns = [[-8.0, FLOOR], [0.0, FLOOR], [8.0, FLOOR]];
    let mut sim = scene([30.0, 12.0], &spawns, "", "");
    let stay = Input::default();
    let left = Input { buttons: Buttons::LEFT, ..Input::default() };

    let events = run(&mut sim, 1, &[left, stay, stay]);
    assert!(events.contains(&EventKind::KnockedOut { spider: 0, by: None, burnt: false }));
    assert!(sim.view().players[0].gone);
    assert_eq!(sim.view().phase, Phase::Fight, "two are still playing");

    // The second one leaves too. Nobody wins against people who have left.
    let events = run(&mut sim, 1, &[left, left, stay]);
    assert!(events.contains(&EventKind::RoundOver { winner: None }));
    assert_eq!(sim.view().players[2].wins, 0);

    // The first one is back in the very frame in which the next round begins. The
    // second isn't.
    while !sim.is_before_a_round() {
        run(&mut sim, 1, &[left, left, stay]);
    }
    let events = run(&mut sim, 1, &[stay, left, stay]);
    assert!(events.contains(&EventKind::RoundStarted { round: 2 }), "{events:?}");
    run(&mut sim, 1, &[stay, left, stay]);
    let players = sim.view().players;
    assert!(players[0].spider.is_some() && players[1].spider.is_none());
    assert_eq!(sim.view().spiders.len(), 2);
    assert_eq!(sim.view().phase, Phase::Fight);
}

#[test]
fn practicing_alone_never_ends() {
    let mut sim = scene([30.0, 12.0], &[[0.0, FLOOR]], "", "");
    run(&mut sim, 600, &[input([1.0, 0.0], [1.0, 1.0], 0)]);
    assert_eq!(sim.view().phase, Phase::Fight);
    assert_eq!(sim.view().round, 1);
}

/// Bots press everything at random for a while. Nothing may break: every
/// number stays a number, and everyone stays in the room.
#[test]
fn random_play_never_breaks_anything() {
    for players in [2, 8] {
        let mut sim = real_match(players, 31);
        let mut bots = bots(players, 31);
        for _ in 0..6000 {
            sim.step(&next_inputs(&mut bots));
            for spider in sim.view().spiders {
                let inside = spider.at.x.abs() < 18.0 && spider.at.y.abs() < 10.0;
                assert!(inside, "outside at {:?}, frame {}", spider.at, sim.frame());
                assert!(spider.velocity.is_finite() && spider.blade.tip.is_finite());
            }
        }
        assert!(sim.view().round > 1, "bots should have finished a round");
    }
}

#[test]
fn missing_inputs_count_as_doing_nothing() {
    let mut sim = duel();
    let mut same = duel();
    run(&mut sim, 30, &[]);
    run(&mut same, 30, &[Input::default(); 2]);
    assert_eq!(sim.hash(), same.hash());
}

#[test]
fn without_a_floor_whoever_falls_out_is_knocked_out() {
    let ledge = "floor = \"open\"\n[[solid]]\nat = [-4.0, -4.0]\nsize = [4.0, 1.0]\n";
    let start = |solids| scene([30.0, 12.0], &[[-4.0, -3.0], [4.0, 0.0]], solids, "");
    let mut sim = start(ledge);
    let falls = left_to_right(&sim)[1];
    let events = run(&mut sim, 120, &[Input::default(); 2]);
    assert!(
        events.contains(&EventKind::KnockedOut { spider: falls, by: None, burnt: false }),
        "{events:?}"
    );
    let winner = Some(1 - falls);
    assert!(events.contains(&EventKind::RoundOver { winner }), "{events:?}");
    // With one, nothing happens.
    let mut sim = start(&ledge.replace("open", "solid"));
    let events = run(&mut sim, 120, &[Input::default(); 2]);
    assert!(!events.iter().any(|event| matches!(event, EventKind::KnockedOut { .. })));
}
