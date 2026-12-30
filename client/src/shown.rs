//! The match on the screen, wherever it's played. The drawing code only sees
//! this, so it doesn't need to know which kind is running.

use crate::again::Again;
use crate::draw::PLAYERS;
use crate::game::Game;
use crate::hints::{self, Hint, Tool};
use crate::online::Online;
use crate::watch::Watching;
use bevy::color::Color;
use sim::{Sim, View};

#[derive(Copy, Clone)]
pub enum Shown<'a> {
    Here(&'a Game),
    Online(&'a Online, &'a net::Session),
    Replay(&'a Watching),
    /// The last knockout once more, and the match that it's from.
    Again(&'a Again, &'a Sim),
}

impl<'a> Shown<'a> {
    /// What to draw: a picture between the last two frames.
    pub fn view(self) -> View {
        match self {
            Shown::Here(game) => game.view(),
            Shown::Online(online, session) => online.view(session),
            Shown::Replay(watching) => watching.view(),
            Shown::Again(again, _) => again.view(),
        }
    }

    /// The last frame that was played. A picture is somewhere between two.
    pub fn frame(self) -> View {
        match self {
            Shown::Again(again, _) => again.frame().clone(),
            _ => self.sim().view(),
        }
    }

    pub fn sim(self) -> &'a Sim {
        match self {
            Shown::Here(game) => game.sim(),
            Shown::Online(_, session) => session.sim(),
            Shown::Replay(watching) => watching.sim(),
            Shown::Again(_, sim) => sim,
        }
    }

    /// The first player who sits at this computer. The others here come right
    /// after that one.
    pub fn first_here(self) -> usize {
        match self {
            Shown::Here(_) | Shown::Replay(_) | Shown::Again(..) => 0,
            Shown::Online(_, session) => session.my_players().start,
        }
    }

    /// A player's name. On one computer that's the color.
    pub fn name(self, player: usize) -> String {
        let person = match self {
            Shown::Here(_) | Shown::Again(..) => None,
            Shown::Online(online, session) => online.name(session, player),
            Shown::Replay(watching) => watching.names.get(player).cloned(),
        };
        person.unwrap_or(name_and_color(player).0.into())
    }

    /// Whether people have names here, and not only colors.
    pub fn has_names(self) -> bool {
        !matches!(self, Shown::Here(_) | Shown::Again(..))
    }

    /// How fast time passes: 1 is normal, and 0 means it stands still.
    pub fn speed(self) -> f32 {
        match self {
            Shown::Here(game) => game.speed(),
            Shown::Online(..) => 1.0,
            Shown::Replay(watching) => watching.speed(),
            Shown::Again(again, _) => again.speed(),
        }
    }

    /// What comes after a match.
    pub fn what_next(self, tool: Tool) -> Vec<Hint> {
        match self {
            Shown::Here(_) => hints::after_match(tool),
            Shown::Online(online, _) => hints::to_the_lobby(tool, online.seconds_to_lobby()),
            Shown::Replay(_) => Vec::new(),
            Shown::Again(..) => hints::last_knockout(tool),
        }
    }
}

/// The color of a player's spider: its name, and itself for text.
pub fn name_and_color(player: usize) -> (&'static str, Color) {
    let (name, ink) = PLAYERS[player % PLAYERS.len()];
    (name, Color::linear_rgb(ink.0, ink.1, ink.2))
}
