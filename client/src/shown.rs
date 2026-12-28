//! The match on the screen, wherever it's played. The drawing code only sees
//! this, so it doesn't need to know which kind is running.

use crate::draw::PLAYERS;
use crate::game::Game;
use crate::online::Online;
use bevy::color::Color;
use sim::{Sim, View};

#[derive(Copy, Clone)]
pub enum Shown<'a> {
    Here(&'a Game),
    Online(&'a Online, &'a net::Session),
}

impl Shown<'_> {
    /// What to draw: a picture between the last two frames.
    pub fn view(self) -> View {
        match self {
            Shown::Here(game) => game.view(),
            Shown::Online(online, session) => online.view(session),
        }
    }

    pub fn sim(&self) -> &Sim {
        match self {
            Shown::Here(game) => game.sim(),
            Shown::Online(_, session) => session.sim(),
        }
    }

    /// The first player who sits at this computer. The others here come right
    /// after that one.
    pub fn first_here(self) -> usize {
        match self {
            Shown::Here(_) => 0,
            Shown::Online(_, session) => session.my_players().start,
        }
    }

    /// A player's name. On one computer that's the color.
    pub fn name(self, player: usize) -> String {
        let person = match self {
            Shown::Here(_) => None,
            Shown::Online(online, session) => online.name(session, player),
        };
        person.unwrap_or(name_and_color(player).0.into())
    }

    /// How fast time passes: 1 is normal, and 0 means it stands still.
    pub fn speed(self) -> f32 {
        match self {
            Shown::Here(game) => game.speed(),
            Shown::Online(..) => 1.0,
        }
    }

    /// What comes after a match.
    pub fn what_next(self) -> String {
        match self {
            Shown::Here(_) => "Enter or Start to play again".into(),
            Shown::Online(online, _) => {
                format!("Back to the lobby in {}", online.seconds_to_lobby())
            }
        }
    }
}

/// The color of a player's spider: its name, and itself for text.
pub fn name_and_color(player: usize) -> (&'static str, Color) {
    let (name, ink) = PLAYERS[player % PLAYERS.len()];
    (name, Color::linear_rgb(ink.0, ink.1, ink.2))
}
