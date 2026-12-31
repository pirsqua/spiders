//! Makes a replay of a match between bots.

use crate::{HELP, time};
use harness::bots::Bot;
use harness::data;
use sim::{About, EventKind, FRAMES_PER_SECOND, MatchConfig, Mode, Origin, PlayerSetup};
use sim::{Recorder, Sim};
use std::path::Path;
use std::time::SystemTime;

struct Options {
    players: usize,
    seconds: u32,
    seed: u64,
    data: String,
}

pub fn run(words: &[String]) -> Result<(), String> {
    let Some((file, options)) = words.split_first() else { return Err(HELP.into()) };
    let options = read_options(options)?;
    let (bytes, frames) = record(&options)?;
    std::fs::write(file, &bytes).map_err(|error| format!("I can't write {file}: {error}"))?;
    println!("{file}: {} with {} players, {} bytes", time(frames), options.players, bytes.len());
    Ok(())
}

fn read_options(words: &[String]) -> Result<Options, String> {
    let mut options = Options { players: 4, seconds: 60, seed: 1, data: "data".into() };
    for word in words {
        let (name, value) = word.split_once('=').ok_or(HELP)?;
        let number = || value.parse().map_err(|_| format!("\"{value}\" isn't a number"));
        match name {
            "players" => options.players = number()? as usize,
            "seconds" => options.seconds = number()?,
            "seed" => options.seed = number()?.into(),
            "data" => options.data = value.into(),
            _ => return Err(HELP.into()),
        }
    }
    Ok(options)
}

/// Plays the match, and returns the replay and its length.
fn record(options: &Options) -> Result<(Vec<u8>, u32), String> {
    let Options { players, seconds, seed, .. } = *options;
    let data = data::read(Path::new(&options.data))?;
    let setup = PlayerSetup::new("basic");
    let players_setup = vec![setup; players];
    let config = MatchConfig {
        seed,
        mode: Mode::Versus,
        map: harness::data::MAP.into(),
        players: players_setup,
        modifiers: Vec::new(),
        wins_needed: None,
    };
    let mut sim = Sim::new(&config, &data).map_err(|error| error.to_string())?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let about = About {
        origin: Origin::here(),
        began: now.map_or(0, |time| time.as_secs()),
        names: (1..=players).map(|number| format!("Bot {number}")).collect(),
    };
    let mut recorder = Recorder::new(about, &config, &data).map_err(|error| error.to_string())?;
    let mut bots: Vec<Bot> = (1..=players as u64).map(|i| Bot::new(seed * 1000 + i)).collect();
    let solids = sim.solids();
    while sim.frame() < seconds.saturating_mul(FRAMES_PER_SECOND) && !recorder.is_finished() {
        let view = sim.view();
        let inputs =
            bots.iter_mut().enumerate().map(|(player, bot)| bot.next(&view, &solids, player));
        let inputs: Vec<_> = inputs.collect();
        sim.step(&inputs);
        recorder.add(&inputs, sim.hash());
        for event in sim.events() {
            if let EventKind::MatchOver { winner } = event.kind {
                recorder.decided(winner, event.frame);
            }
        }
    }
    recorder.finish();
    Ok((recorder.take(), recorder.frame()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{Playback, Replay};

    #[test]
    fn bots_fight_and_the_replay_is_right() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../data").into();
        let options = Options { players: 4, seconds: 60, seed: 1, data };
        let (bytes, _) = record(&options).unwrap();
        let mut playback = Playback::new(Replay::from_bytes(&bytes).unwrap()).unwrap();
        assert_eq!(playback.verify(), Ok(()));
        let knockouts = playback.knockouts().len();
        assert!(knockouts > 3, "only {knockouts} in a minute");
        let (again, _) = record(&options).unwrap();
        let hashes =
            |bytes: &[u8]| -> Vec<_> { Replay::from_bytes(bytes).unwrap().hashes().collect() };
        assert_eq!(hashes(&bytes), hashes(&again));
    }
}
