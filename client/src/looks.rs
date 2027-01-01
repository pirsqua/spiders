//! What everybody in a match looks like: their color and their head. Everybody online
//! and everybody who watches the replay sees the same, because it comes from the match
//! setup. Who gets a color that two want is decided in `harness/src/looks.rs`.

use crate::draw::{BLADES, PLAYERS};
use crate::paint::Ink;
use crate::spider::Colors;
use bevy::color::Color;
use harness::looks;
use sim::{Look, PlayerSetup};

/// One entry per player: their color as a place in `PLAYERS`, and their head as one in
/// `HEADS`. Players that aren't in the list look like their seat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks(Vec<(usize, usize)>);

impl Looks {
    /// From what everybody wishes for, in seat order.
    pub fn new<'a>(wishes: impl IntoIterator<Item = &'a Look>) -> Self {
        let wishes: Vec<&Look> = wishes.into_iter().collect();
        let colors = looks::colors(&wishes.iter().map(|it| it.color.as_str()).collect::<Vec<_>>());
        let head = |(seat, look): (usize, &&Look)| looks::head(seat, &look.head);
        Looks(colors.into_iter().zip(wishes.iter().enumerate().map(head)).collect())
    }

    pub fn of(players: &[PlayerSetup]) -> Self {
        Looks::new(players.iter().map(|player| &player.look))
    }

    pub fn color(&self, player: usize) -> usize {
        self.0.get(player).map_or(player % PLAYERS.len(), |(color, _)| *color)
    }

    pub fn head(&self, player: usize) -> usize {
        self.0.get(player).map_or(looks::head(player, ""), |(_, head)| *head)
    }

    /// From now on, this player has another head.
    pub fn change_head(&mut self, player: usize, head: usize) {
        if let Some((_, old)) = self.0.get_mut(player) {
            *old = head;
        }
    }

    /// The colors that everybody but this player has.
    pub fn others(&self, player: usize) -> Vec<usize> {
        let others = self.0.iter().enumerate().filter(|(other, _)| *other != player);
        others.map(|(_, (color, _))| *color).collect()
    }

    /// The body, and what goes with it.
    pub fn colors(&self, player: usize) -> Colors {
        let color = self.color(player);
        Colors { body: PLAYERS[color].1, blade: BLADES[color] }
    }

    /// What people call this player if they have no name.
    pub fn name(&self, player: usize) -> &'static str {
        PLAYERS[self.color(player)].0
    }

    /// A player's color, for words.
    pub fn ink(&self, player: usize) -> Color {
        let Ink(red, green, blue, _) = PLAYERS[self.color(player)].1;
        Color::linear_rgb(red, green, blue)
    }
}

/// The looks that people picked, as they're written after `--colors` and `--heads` and
/// in the file that remembers: "violet,,mint" leaves out the second one.
pub fn read_names(text: &str) -> Vec<String> {
    match text.trim() {
        "" => Vec::new(),
        text => text.split(',').map(|name| name.trim().to_lowercase()).collect(),
    }
}

/// Puts the two lists together again. Names that don't exist are no wish at all.
pub fn from_names(colors: &[String], heads: &[String]) -> Vec<Look> {
    let color = |seat: usize| colors.get(seat).filter(|name| looks::color_called(name).is_some());
    let head = |seat: usize| heads.get(seat).filter(|name| looks::HEADS.contains(&name.as_str()));
    let look = |seat| Look {
        color: color(seat).cloned().unwrap_or_default(),
        head: head(seat).cloned().unwrap_or_default(),
    };
    (0..colors.len().max(heads.len())).map(look).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heads::HEADS;

    #[test]
    fn everybody_has_a_look() {
        let looks = Looks::new(&from_names(&read_names("Violet,spoon"), &read_names(",skull")));
        assert_eq!((looks.name(0), looks.name(1), looks.name(2)), ("Violet", "Cyan", "Pink"));
        assert_eq!([0, 1, 2, 3].map(|player| looks.head(player)), [0, 2, 2, 0]);
        assert_eq!(looks.others(0), [1]);
        assert_eq!(from_names(&[], &[]), []);
        assert_eq!(HEADS.len(), looks::HEADS.len() + 1, "the last one is the bots'");
    }
}
