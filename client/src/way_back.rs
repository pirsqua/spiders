//! The way back into an online match, written down while the match runs. So it still
//! works after the game was closed, or after a power cut.

use crate::controls::MOST_PLAYERS;
use crate::recording::now;
use net::Ticket;
use std::fmt;
use std::str::FromStr;

/// After this long without us, in seconds, nobody is still playing that match.
const WORTH_A_TRY: u64 = 30 * 60;
/// How often the file says that the match still runs, in seconds.
const WRITTEN_AGAIN: u64 = 60;

#[derive(Clone, Debug, PartialEq)]
pub struct WayBack {
    /// When we were still in the match, in seconds since 1970.
    pub seen: u64,
    /// The port that the match was opened on, or 0 if somebody else opened it.
    pub port: u16,
    /// How many play on this computer.
    pub players: usize,
    pub ticket: Ticket,
}

impl WayBack {
    /// Whether the start menu offers it.
    pub fn is_fresh(&self) -> bool {
        // A clock that somebody has set back is no reason to keep it forever.
        now().abs_diff(self.seen) < WORTH_A_TRY
    }

    /// Whether the file has to be written again, because that one is in it now.
    pub fn is_news_after(&self, old: &WayBack) -> bool {
        let is_same = (self.port, self.players) == (old.port, old.players);
        !is_same || self.ticket != old.ticket || self.seen >= old.seen + WRITTEN_AGAIN
    }
}

impl fmt::Display for WayBack {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let WayBack { seen, port, players, ticket } = self;
        write!(f, "{seen} {port} {players} {ticket}")
    }
}

impl FromStr for WayBack {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut words = text.splitn(4, ' ');
        let mut word = || words.next().ok_or("there's something missing");
        let (seen, port, players) = (word()?, word()?, word()?);
        let wrong = |error: std::num::ParseIntError| error.to_string();
        let players = players.parse().map_err(wrong)?;
        if !(1..=MOST_PLAYERS).contains(&players) {
            return Err("nobody can play like that".into());
        }
        Ok(WayBack {
            seen: seen.parse().map_err(wrong)?,
            port: port.parse().map_err(wrong)?,
            players,
            ticket: word()?.parse()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_survives_as_text_and_gets_old() {
        let text = "1700000000 7777 2 00000000000000ff 0 - 10.0.0.1:7777";
        let way: WayBack = text.parse().unwrap();
        assert_eq!((way.port, way.players, way.ticket.you), (7777, 2, 0));
        assert_eq!(way.to_string(), text);
        assert!(!way.is_fresh());
        assert!(WayBack { seen: now(), ..way.clone() }.is_fresh());
        for wrong in ["", "1", "1 2 3", "x 7 2 ff 0 - 10.0.0.1:7", "1 7 9 ff 0 - 10.0.0.1:7"] {
            assert!(wrong.parse::<WayBack>().is_err(), "{wrong}");
        }
        // The file isn't written sixty times per second.
        let later = WayBack { seen: way.seen + 30, ..way.clone() };
        assert!(!later.is_news_after(&way));
        assert!(WayBack { seen: way.seen + 60, ..way.clone() }.is_news_after(&way));
        assert!(WayBack { players: 1, ..later }.is_news_after(&way));
    }
}
