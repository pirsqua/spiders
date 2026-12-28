//! GGRS's own test for games: go back in every single frame, play the last few
//! again and compare. It runs on the real game, through the same code that
//! online matches use.

mod common;

use common::{data, sim_tests};
use ggrs::SessionBuilder;
use net::{Timeline, Types};

#[test]
fn going_back_in_every_frame_changes_nothing() {
    for players in [1, 2, 4, 8] {
        let config = sim_tests::config("first", players, 3);
        let mut timeline = Timeline::new(&config, &data(), 10, None).unwrap();
        let mut session = SessionBuilder::<Types>::new()
            .with_num_players(players)
            .unwrap()
            .with_max_prediction_window(8)
            .with_input_delay(2)
            .with_check_distance(7)
            .start_synctest_session()
            .unwrap();
        let mut bots = sim_tests::bots(players, 3);
        for _ in 0..600 {
            for (player, input) in sim_tests::next_inputs(&mut bots).into_iter().enumerate() {
                session.add_local_input(player, input).unwrap();
            }
            // This is an error if a frame came out differently the second time.
            timeline.carry_out(session.advance_frame().unwrap());
        }
        assert_eq!(timeline.sim().frame(), 600);
        assert_eq!(timeline.longest_rollback(), 7);
    }
}
