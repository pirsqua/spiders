//! Where sound leaves the game. It's told what happens, passes it to the
//! `sound` crate, and lets the loudspeaker of this computer play the result.
//!
//! Nothing here can stop a match. Without a loudspeaker the game is just silent,
//! and when one is plugged in later, it's found within a few seconds.

use crate::{Clock, FILM_SOUND, Options, Session, again};
use bevy::prelude::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};
use sim::{Event, SoundFeel, View};
use sound::bank::{Bank, Sound};
use sound::director::{Director, Ears};
use sound::mixer::{Mixer, Order, Play};
use sound::speed::Player;
use sound::{RATE, wav};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The loudest step in the menu. The softest one is 0, and that's off.
pub const LOUDEST: u8 = 10;
/// How loud a new game is.
pub const TO_START_WITH: u8 = 8;

/// Each step sounds about as far from the next one as any other.
fn volume(step: u8) -> f32 {
    (f32::from(step.min(LOUDEST)) / f32::from(LOUDEST)).powf(1.7)
}

/// Where it goes.
enum Way {
    Nowhere,
    Loudspeaker(Sender<Order>),
    /// Into a film. It gets exactly as much sound as it has pictures.
    Film(Box<Mixer>, Vec<[f32; 2]>),
    #[cfg(test)]
    Test(Vec<Order>),
}

pub struct Speaker {
    way: Way,
    director: Director,
    /// What it was told last, to say only what's new.
    feel: Option<SoundFeel>,
    step: Option<u8>,
    is_behind: bool,
    slow: Option<f32>,
    is_calm: bool,
}

impl Speaker {
    fn new(way: Way) -> Self {
        let (feel, step) = (None, None);
        let director = Director::default();
        Speaker { way, director, feel, step, is_behind: false, slow: None, is_calm: true }
    }

    pub fn silent() -> Self {
        Self::new(Way::Nowhere)
    }

    pub fn for_film() -> Self {
        Self::new(Way::Film(Box::new(Mixer::new(Arc::new(Bank::new()))), Vec::new()))
    }

    /// Plays on whatever this computer uses. Finding that can take a while, so the
    /// game doesn't wait for it.
    pub fn loud() -> Self {
        let (orders, inbox) = channel();
        let thread = std::thread::Builder::new().name("sound".into());
        match thread.spawn(move || keep_playing(&inbox, open_default)) {
            Ok(_) => Self::new(Way::Loudspeaker(orders)),
            Err(error) => {
                eprintln!("There won't be any sound: {error}");
                Self::silent()
            }
        }
    }

    fn say(&mut self, order: Order) {
        match &mut self.way {
            Way::Nowhere => {}
            // If nobody's there anymore, it's silent.
            Way::Loudspeaker(orders) => _ = orders.send(order),
            // A film is always as loud as it can be.
            Way::Film(_, _) if matches!(order, Order::Volume(_)) => {}
            Way::Film(mixer, _) => mixer.obey(order),
            #[cfg(test)]
            Way::Test(orders) => orders.push(order),
        }
    }

    pub fn play(&mut self, play: Play) {
        self.say(Order::Play(play));
    }

    /// What just happened in the match. `view` is the last frame that was played,
    /// not a picture between two.
    pub fn hear(&mut self, events: &[Event], view: &View, swords: &[String], ears: Ears) {
        for order in self.director.hear(events, view, swords, ears) {
            self.is_calm &= !matches!(order, Order::Move(..));
            self.say(order);
        }
    }

    /// Another match or another moment comes onto the screen.
    pub fn forget(&mut self) {
        self.director = Director::default();
        self.calm();
    }

    fn calm(&mut self) {
        if !std::mem::replace(&mut self.is_calm, true) {
            self.say(Order::Calm);
        }
    }

    fn set(&mut self, feel: SoundFeel, step: u8, is_behind: bool, slow: Option<f32>) {
        if self.feel.replace(feel) != Some(feel) {
            self.say(Order::Tune(feel));
        }
        if self.step.replace(step) != Some(step) {
            self.say(Order::Volume(volume(step)));
        }
        if std::mem::replace(&mut self.is_behind, is_behind) != is_behind {
            self.say(Order::Behind(is_behind));
        }
        if std::mem::replace(&mut self.slow, slow) != slow {
            self.say(Order::Slow(slow));
        }
    }

    /// A film goes on by one picture, and `keep` says whether that one is in it.
    fn film(&mut self, keep: bool) {
        if let Way::Film(mixer, sound) = &mut self.way {
            for _ in 0..RATE / sim::FRAMES_PER_SECOND {
                let next = mixer.both();
                sound.extend(keep.then_some(next));
            }
        }
    }

    pub fn save_film(&self, folder: &Path) {
        if let Way::Film(_, sound) = &self.way
            && let Err(problem) = wav::write(&folder.join(FILM_SOUND), sound)
        {
            eprintln!("I can't write the sound: {problem}");
        }
    }

    #[cfg(test)]
    pub fn for_test() -> Self {
        Self::new(Way::Test(Vec::new()))
    }

    /// Everything that it was told since the last time.
    #[cfg(test)]
    pub fn told(&mut self) -> Vec<Order> {
        let Way::Test(orders) = &mut self.way else { panic!("this one isn't for a test") };
        std::mem::take(orders)
    }
}

/// Once per picture, after everything else has happened.
pub fn listen(mut session: ResMut<Session>, options: Res<Options>, clock: Res<Clock>) {
    let session = &mut *session;
    let (feel, step) = (session.game.data().sound, session.menu.volume);
    let (is_show, stands_still) = (session.is_show(), session.shown().speed() == 0.0);
    let slow = again::showing(session).map(|_| session.game.data().last_knockout.sound);
    let speaker = &mut session.speaker;
    speaker.set(feel, step, is_show, slow);
    if stands_still {
        speaker.calm();
    }
    for (twin, side) in session.stage.take_pops().into_iter().enumerate() {
        let twin = twin as u32 + clock.pictures;
        speaker.play(Play { side, twin, ..Play::new(Sound::Firework) });
    }
    speaker.film(options.film.as_ref().is_some_and(|film| film.has(clock.pictures)));
    if let Some(remembered) = &mut session.remembered {
        remembered.keep_volume(step);
        remembered.keep_comfort(session.menu.comfort);
    }
}

/// How long to wait before looking for a loudspeaker again.
const NEXT_LOOK: Duration = Duration::from_secs(3);

/// Something that plays as long as it's kept.
type Playing = Box<dyn std::any::Any>;

/// Runs until the game is over. `open` starts the loudspeaker, which then takes
/// what it plays out of the player, and lowers the flag when it's gone.
fn keep_playing(
    inbox: &Receiver<Order>,
    open: impl Fn(&Arc<Mutex<Player>>, &Arc<AtomicBool>) -> Result<Playing, String>,
) {
    let player = Arc::new(Mutex::new(Player::new(Mixer::new(Arc::new(Bank::new())))));
    let mut last_problem = String::new();
    loop {
        let works = Arc::new(AtomicBool::new(true));
        let playing = open(&player, &works);
        let since = Instant::now();
        if let Err(problem) = &playing
            && *problem != last_problem
        {
            eprintln!("No sound for now: {problem}");
            last_problem.clone_from(problem);
        }
        loop {
            let is_done = match playing {
                Ok(_) => !works.load(Ordering::Relaxed),
                Err(_) => since.elapsed() > NEXT_LOOK,
            };
            if is_done {
                break;
            }
            match inbox.recv_timeout(Duration::from_millis(200)) {
                // Nobody hears it, and it shouldn't all come at once later.
                Ok(Order::Play(_)) if playing.is_err() => {}
                Ok(order) => player.lock().unwrap_or_else(PoisonError::into_inner).obey(order),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn open_default(player: &Arc<Mutex<Player>>, works: &Arc<AtomicBool>) -> Result<Playing, String> {
    let device = cpal::default_host().default_output_device();
    let device = device.ok_or("this computer has no loudspeaker")?;
    let supported = device.default_output_config().map_err(|error| error.to_string())?;
    let mut config = supported.config();
    if cfg!(target_os = "linux") {
        // Whatever comes by default there can be a tenth of a second late.
        config.buffer_size = BufferSize::Fixed(1024);
    }
    let start = |config| start(&device, config, supported.sample_format(), player, works);
    start(config).or_else(|_| start(supported.config())).map_err(|error| error.to_string())
}

fn start(
    device: &cpal::Device,
    config: StreamConfig,
    format: SampleFormat,
    player: &Arc<Mutex<Player>>,
    works: &Arc<AtomicBool>,
) -> Result<Playing, cpal::Error> {
    let stream = match format {
        SampleFormat::F32 => stream::<f32>(device, config, player, works),
        SampleFormat::F64 => stream::<f64>(device, config, player, works),
        SampleFormat::I32 => stream::<i32>(device, config, player, works),
        SampleFormat::I24 => stream::<cpal::I24>(device, config, player, works),
        SampleFormat::I16 => stream::<i16>(device, config, player, works),
        SampleFormat::U16 => stream::<u16>(device, config, player, works),
        SampleFormat::U8 => stream::<u8>(device, config, player, works),
        _ => Err(ErrorKind::UnsupportedConfig.into()),
    }?;
    stream.play()?;
    Ok(Box::new(stream))
}

fn stream<T: SizedSample + FromSample<f32> + Send + 'static>(
    device: &cpal::Device,
    config: StreamConfig,
    player: &Arc<Mutex<Player>>,
    works: &Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error> {
    let (player, works) = (player.clone(), works.clone());
    let channels = usize::from(config.channels.max(1));
    player.lock().unwrap_or_else(PoisonError::into_inner).set_rate(config.sample_rate);
    let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        let mut player = player.lock().unwrap_or_else(PoisonError::into_inner);
        for places in data.chunks_mut(channels) {
            let both = player.both();
            spread(both, places);
        }
    };
    let went_wrong = move |error: cpal::Error| match error.kind() {
        // It plays on, maybe somewhere else.
        ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
        _ => works.store(false, Ordering::Relaxed),
    };
    device.build_output_stream(config, fill, went_wrong, None)
}

/// Two ears for any number of loudspeakers. The first two are always the ones in
/// front.
fn spread<T: FromSample<f32> + Copy>([left, right]: [f32; 2], places: &mut [T]) {
    match places {
        [only] => *only = T::from_sample_((left + right) * 0.5),
        [one, two, others @ ..] => {
            (*one, *two) = (T::from_sample_(left), T::from_sample_(right));
            others.fill(T::from_sample_(0.0));
        }
        [] => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_is_louder_and_the_lowest_is_off() {
        assert_eq!(volume(0), 0.0);
        assert_eq!(volume(LOUDEST), 1.0);
        assert!((0..LOUDEST).all(|step| volume(step) < volume(step + 1)));
    }

    #[test]
    fn fits_any_number_of_loudspeakers() {
        let mut one = [9.0_f32];
        spread([1.0, 0.0], &mut one);
        assert_eq!(one, [0.5]);
        let mut six = [9.0_f32; 6];
        spread([0.25, -0.5], &mut six);
        assert_eq!(six, [0.25, -0.5, 0.0, 0.0, 0.0, 0.0]);
        let mut whole = [0_i16; 2];
        spread([0.5, -1.0], &mut whole);
        assert_eq!(whole, [16384, -32768]);
    }

    /// A computer without a loudspeaker, then one that breaks, and then one that
    /// works.
    #[test]
    fn goes_on_without_a_loudspeaker_and_finds_one_later() {
        let (orders, inbox) = channel();
        let tries = Arc::new(Mutex::new(0));
        let (report, heard) = channel();
        let open = {
            let tries = tries.clone();
            move |player: &Arc<Mutex<Player>>, works: &Arc<AtomicBool>| -> Result<Playing, String> {
                let mut tries = tries.lock().unwrap();
                *tries += 1;
                match *tries {
                    1 => return Err("there is none".into()),
                    2 => works.store(false, Ordering::Relaxed),
                    _ => report.send(player.clone()).unwrap(),
                }
                Ok(Box::new(()))
            }
        };
        let thread = std::thread::spawn(move || keep_playing(&inbox, open));
        // This one is lost, because there's nothing to play it on.
        orders.send(Order::Play(Play::new(Sound::Knockout))).unwrap();
        orders.send(Order::Tune(SoundFeel { wind: -60.0, ..SoundFeel::default() })).unwrap();
        let player = heard.recv_timeout(NEXT_LOOK * 3).unwrap();
        let loudest = || {
            let mut player = player.lock().unwrap();
            (0..RATE / 4).map(|_| player.both()[0].abs()).fold(0.0, f32::max)
        };
        assert_eq!(loudest(), 0.0);
        orders.send(Order::Play(Play::new(Sound::Knockout))).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(loudest() > 0.3);
        drop(orders);
        thread.join().unwrap();
    }
}
