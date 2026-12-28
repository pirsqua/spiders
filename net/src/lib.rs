//! Online play for 2 or more machines, without a server and without a host.
//!
//! Every machine runs the whole game and sends only its players' inputs to all
//! the others. When an input comes late, the game guesses, and corrects itself
//! once the real one is there. That's called rollback, and the GGRS library
//! does the bookkeeping for it.
//!
//! A match passes through these files:
//!
//! - `session.rs`: the running match, with `peer.rs` for each other machine.
//! - `rollback.rs`: the only file that talks to GGRS.
//! - `timeline.rs`: plays the frames, saves them and goes back. `events.rs`
//!   makes sure that nothing gets reported twice.
//!
//! `net` knows nothing about the rules of the game. It never opens a file, and
//! it doesn't look at the clock: the caller says how much time has passed.

mod events;
mod fake;
mod inputs;
pub mod packet;
mod peer;
mod reason;
mod report;
mod rollback;
mod session;
mod settings;
mod timeline;
mod transport;

pub use fake::{Conditions, FakeNetwork, FakeTransport};
pub use packet::{Drift, LobbyEntry, MatchMessage, Refusal};
pub use reason::EndReason;
pub use report::DriftReport;
pub use rollback::Types;
pub use session::{Connection, Departure, Session, Update};
pub use settings::Settings;
pub use timeline::Timeline;
pub use transport::{Transport, UdpTransport};
