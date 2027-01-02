//! Online play for 2 or more machines, without a server and without a host.
//!
//! Every machine runs the whole game and sends only its players' inputs to all
//! the others. When an input comes late, the game guesses, and corrects itself
//! once the real one is there. That's called rollback, and the GGRS library
//! does the bookkeeping for it.
//!
//! From the outside there's one thing to use, [`OnlineGame`]. Inside, a match
//! passes through these files:
//!
//! - `lobby.rs`: one player opens the match, the others join.
//! - `check.rs`: everyone makes sure to reach everyone and to have the same game.
//! - `session.rs`: the running match, with `peer.rs` for each other machine.
//!   `session/comeback.rs` lets somebody in again who has dropped out.
//! - `door.rs`: who wants back into our match, and `returning.rs`: we want back into one.
//! - `rollback.rs`: the only file that talks to GGRS.
//! - `timeline.rs`: plays the frames, saves them and goes back. `events.rs`
//!   makes sure that nothing gets reported twice.
//!
//! `net` knows nothing about the rules of the game. It never opens a file, and
//! it doesn't look at the clock: the caller says how much time has passed.

mod address;
mod check;
mod code;
mod door;
mod events;
mod fake;
mod game;
mod inputs;
mod iroh;
mod lobby;
pub mod packet;
mod peer;
mod reason;
mod report;
mod returning;
mod rollback;
mod session;
mod settings;
mod timeline;
mod transport;

pub use address::{Address, Key};
pub use code::{CODE_LENGTH, CODE_LETTERS, Code};
pub use fake::{Conditions, FakeNetwork, FakeTransport};
pub use game::{OnlineGame, Stage};
pub use iroh::{Helpers, IrohTransport};
pub use lobby::{Me, Table};
pub use packet::{BackMessage, Begin, Drift, Lobby, LobbyEntry, MatchMessage, Refusal};
pub use reason::EndReason;
pub use report::DriftReport;
pub use returning::{Returning, Ticket};
pub use rollback::Types;
pub use session::{Arrival, Connection, Departure, Session, Update};
pub use settings::Settings;
pub use timeline::Timeline;
pub use transport::{Route, Signal, Transport, Trouble, UdpTransport, Ways};
