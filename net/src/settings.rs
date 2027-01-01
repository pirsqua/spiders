//! Numbers for online play. None of them change the rules of the game.

use std::time::Duration;

/// More delay than this can't be played with anyway.
pub const MOST_DELAY: u32 = 15;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Inputs take effect this many frames after they're made. That hides small
    /// delays of the connection. Everyone can choose their own.
    pub input_delay: u32,
    /// How many frames to guess before waiting for the others.
    pub prediction_window: u32,
    /// Compare the state of the game every so many frames. Nothing turns it
    /// off, which only the tests do.
    pub compare_every: Option<u32>,
    /// Someone who's silent for longer than this has dropped out.
    pub silence_limit: Duration,
    /// How long to wait for an answer in the lobby.
    pub lobby_limit: Duration,
    /// How long everyone has to find everyone else before a match.
    pub check_limit: Duration,
    /// How long the last one in a match waits for somebody to come back, and how long
    /// somebody tries to get back in when nobody answers.
    pub wait_limit: Duration,
    /// For tests: gets one bit of the inputs wrong in this frame, on this
    /// machine only, so that the games drift apart.
    pub nudge_at: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            input_delay: 2,
            prediction_window: 8,
            compare_every: Some(10),
            silence_limit: Duration::from_secs(2),
            lobby_limit: Duration::from_secs(5),
            check_limit: Duration::from_secs(8),
            wait_limit: Duration::from_secs(120),
            nudge_at: None,
        }
    }
}
