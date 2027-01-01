//! Plays a match between bots over a real network, without graphics. Everyone
//! has to end up with the same number.
//!
//! On one computer, or on several that can reach each other:
//!
//! ```text
//! cargo run -p net --release --bin bot_match -- open 0.0.0.0:7777 machines=2
//! cargo run -p net --release --bin bot_match -- join 192.168.1.20:7777
//! ```
//!
//! It plays by the frozen data of the tests, not by the files in `data`.

#[path = "../../../sim/tests/common/mod.rs"]
mod sim_tests;

use net::{EndReason, Me, OnlineGame, Session, Settings, Stage, Table, UdpTransport};
use sim::{Input, Mode, PlayerSetup, WeaponPicks};
use sim_tests::Bot;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const HELP: &str = "bot_match open ADDRESS [machines=2] or bot_match join ADDRESS
Both: [frames=1800] [players=1] [speed=1] [give_up_after=600] (seconds)";

struct Options {
    machines: usize,
    /// The result is compared after this many frames.
    frames: u32,
    /// How many bots play here.
    players: usize,
    /// Faster than real time, for tests.
    speed: u32,
    give_up_after: u64,
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> Result<(), String> {
    let [what, address, options @ ..] = arguments else { return Err(HELP.into()) };
    let address: SocketAddr =
        address.parse().map_err(|_| format!("\"{address}\" isn't an address like 1.2.3.4:7777"))?;
    let options = read_options(options)?;
    let empty_map = "name = \"Empty\"\nroom = [20.0, 20.0]\nspawns = [[0.0, 0.0]]";
    let data = sim_tests::data(empty_map, "");
    let player = PlayerSetup::new("basic");
    let me = Me {
        name: format!("Bot {}", std::process::id()),
        build: env!("CARGO_PKG_VERSION").into(),
        players: vec![player; options.players],
    };
    // Generous limits: a busy test machine may pause a program for a while.
    let settings = Settings {
        silence_limit: Duration::from_secs(10) * options.speed,
        lobby_limit: Duration::from_secs(20) * options.speed,
        check_limit: Duration::from_secs(30) * options.speed,
        ..Settings::default()
    };
    let bind = |address| UdpTransport::bind(address).map_err(|error| error.to_string());
    let game = match what.as_str() {
        "open" => {
            let transport = bind(address)?;
            let address = transport.local_address().map_err(|error| error.to_string())?;
            println!("open at {address}");
            let (mode, maps, modifiers) = (Mode::Versus, vec!["first".into()], Vec::new());
            let (wins_needed, weapons) = (None, WeaponPicks::default());
            let table = Table { seed: 1, mode, maps, modifiers, wins_needed, weapons, seats: 8 };
            OnlineGame::open(Box::new(transport), data, me, table, settings)
        }
        "join" => {
            let any = if address.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
            let transport = bind(any.parse().map_err(|_| HELP)?)?;
            OnlineGame::join(Box::new(transport), data, me, address, settings)
        }
        _ => return Err(HELP.into()),
    };
    play(game, &options)
}

fn read_options(arguments: &[String]) -> Result<Options, String> {
    let mut options =
        Options { machines: 2, frames: 1800, players: 1, speed: 1, give_up_after: 600 };
    for argument in arguments {
        let (name, value) = argument.split_once('=').ok_or(HELP)?;
        let value: u32 = value.parse().map_err(|_| format!("\"{value}\" isn't a number"))?;
        match name {
            "machines" => options.machines = value as usize,
            "frames" => options.frames = value,
            "players" => options.players = value as usize,
            "speed" => options.speed = value,
            "give_up_after" => options.give_up_after = value.into(),
            _ => return Err(HELP.into()),
        }
    }
    Ok(options)
}

fn play(mut game: OnlineGame, options: &Options) -> Result<(), String> {
    let mut bots: Vec<Bot> = Vec::new();
    let mut result = None;
    let started = Instant::now();
    let (mut last, mut last_said) = (started, started);
    while started.elapsed().as_secs() < options.give_up_after {
        let now = Instant::now();
        let inputs: Vec<Input> = bots.iter_mut().map(Bot::next).collect();
        let update = game.update((now - last) * options.speed, &inputs);
        last = now;
        for gone in update.departures {
            println!("{} is gone since frame {}", gone.name, gone.frame);
        }
        let everyone_is_here = match game.stage() {
            Stage::Lobby(lobby) => lobby.machines.len() == options.machines,
            Stage::Checking | Stage::Returning(_) => false,
            Stage::Playing(session) => {
                if bots.is_empty() {
                    let seats = session.my_players();
                    bots = seats.map(|seat| Bot::new(seat as u64 + 1)).collect();
                }
                if now - last_said > Duration::from_secs(1) {
                    last_said = now;
                    describe(session);
                }
                result = result.or(session.final_hash(options.frames));
                // The others can only be a few frames behind. Playing on for a
                // moment makes sure that they get everything they need.
                if session.final_frame() > options.frames + 30 {
                    break;
                }
                false
            }
            // The others have seen enough, and so have we.
            Stage::Ended(EndReason::Alone) if result.is_some() => break,
            Stage::Ended(reason) => return Err(reason.to_string()),
        };
        // Only does something for the one who opened the match.
        if everyone_is_here {
            game.start();
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    game.leave(true);
    let hash = result.ok_or("gave up: it took too long")?;
    println!("after {} frames: {hash:016x}", options.frames);
    Ok(())
}

fn describe(session: &Session) {
    let connections = session.connections();
    let pings = connections.iter().map(|it| match it.ping {
        Some(ping) => format!("{} {} ms", it.name, ping.as_millis()),
        None => format!("{} no answer yet", it.name),
    });
    println!(
        "frame {}, longest rollback {}, {}",
        session.final_frame(),
        session.longest_rollback(),
        pings.collect::<Vec<_>>().join(", ")
    );
}
