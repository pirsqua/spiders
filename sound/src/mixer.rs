//! Plays everything together, for two ears.
//!
//! It fills in numbers for whoever asks: the loudspeaker while the game runs, or
//! a file. The same calls always give the same result.

use crate::bank::{Bank, REFERENCE, Sound, Sword};
use crate::hum::{Hum, Levels};
use crate::synth::{Filter, Noise, Turn};
use crate::{SECOND, decibels};
use sim::SoundFeel;
use std::collections::VecDeque;
use std::sync::Arc;

/// One sound that starts now or in a moment.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Play {
    pub sound: Sound,
    /// From 0 to 1. Harder is brighter and longer.
    pub hard: f32,
    /// In decibels, on top of the level that the sound has among the others.
    pub gain: f32,
    /// From -1, all the way on the left, to 1.
    pub side: f32,
    /// How many half steps higher.
    pub higher: f32,
    /// Which of the twins.
    pub twin: u32,
    /// Seconds until it starts.
    pub wait: f32,
}

impl Play {
    pub fn new(sound: Sound) -> Self {
        Play { sound, hard: 1.0, gain: 0.0, side: 0.0, higher: 0.0, twin: 0, wait: 0.0 }
    }
}

/// What one spider sounds like all the time: its blade, and the air around it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Motion {
    pub sword: Sword,
    /// Whether its blade hums.
    pub is_on: bool,
    /// Whether that's because somebody knocked it out. Then the hum sinks.
    pub is_out: bool,
    /// How fast the blade swings, from 0 to 1.
    pub swing: f32,
    /// Which way around, from -1 to 1.
    pub spin: f32,
    /// How much softer it is because the camera is far away, in decibels, 0 or less.
    pub far: f32,
    /// How hard the air rushes past the spider itself, from 0 to 1.
    pub rush: f32,
    /// How far a leap is charged, from 0 to 1.
    pub charge: f32,
    pub side: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            sword: Sword::Regular,
            is_on: false,
            is_out: false,
            swing: 0.0,
            spin: 0.0,
            far: 0.0,
            rush: 0.0,
            charge: 0.0,
            side: 0.0,
        }
    }
}

/// What the mixer can be told.
// The feel file's loudness is big, but it's told once in a while, and orders are
// copied around, so it stays a plain value.
#[allow(clippy::large_enum_variant)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Order {
    Play(Play),
    /// How the spider with this number moves right now.
    Move(usize, Motion),
    /// Everybody stands still, for example during a pause.
    Calm,
    /// How loud each kind is from now on.
    Tune(SoundFeel),
    /// How loud everything is together, from 0 to 1.
    Volume(f32),
    /// Whether the fight is only there behind the menu.
    Behind(bool),
    /// Whether what comes from now on is in slow motion, and how loud that is, in
    /// decibels.
    Slow(Option<f32>),
}

/// How many half steps lower everything is in slow motion. That also makes it
/// longer, like a tape that runs slowly.
const SLOW: f32 = -7.0;

struct Voice {
    play: Play,
    /// Where it is, in samples. Below 0 it hasn't started.
    at: f64,
    step: f64,
    ears: [f32; 2],
    /// Fades out quickly once it has to make room.
    leaving: Option<f32>,
}

/// More of the same at once only gets louder, not clearer.
const MOST_ALIKE: usize = 3;
const MOST_VOICES: usize = 28;

/// Equal power, so nothing gets louder or softer on its way across.
fn ears(side: f32, gain: f32) -> [f32; 2] {
    let angle = (side.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    [gain * angle.cos() * std::f32::consts::SQRT_2, gain * angle.sin() * std::f32::consts::SQRT_2]
}

/// The sounds that don't start and end, one set for every spider.
struct Mover {
    hum: Hum,
    side: f32,
    rush: f32,
    noise: Noise,
    wind: Filter,
}

impl Mover {
    fn new(seed: u32) -> Self {
        Mover {
            hum: Hum::new(seed),
            side: 0.0,
            rush: 0.0,
            noise: Noise::new(seed + 7),
            wind: Filter::default(),
        }
    }

    fn next(&mut self, slow: f32, feel: &SoundFeel, all: &Together) -> [f32; 2] {
        let wanted = self.hum.wanted;
        self.side += (wanted.side - self.side) * slow;
        self.rush += (wanted.rush - self.rush) * slow;
        let mut sum = self.hum.next(feel, &all.levels, all.crowd, all.bend) * all.aside;
        if self.rush > 0.001 {
            // Air that rushes past the spider itself.
            let pitch = all.bend * (260.0 + 700.0 * self.rush);
            let wind = self.wind.next(self.noise.value(), pitch, 1.0).band * 3.2;
            sum += wind * self.rush.powf(1.5) * REFERENCE * decibels(feel.rush);
        }
        let [left, right] = ears(self.side, 1.0);
        [sum * left, sum * right]
    }
}

/// What all blades have in common.
struct Together {
    levels: Levels,
    /// How many of them hum.
    crowd: f32,
    /// How much higher they are, 1 for not at all.
    bend: f32,
    /// How far they step back for a blow, 1 for not at all.
    aside: f32,
}

/// The wind in the valley. It comes and goes slowly, a bit different for each ear,
/// and it's there so that a quiet moment isn't an empty one.
struct Wind {
    noise: Noise,
    low: [Filter; 2],
    thin: [Filter; 2],
    /// Where its gusts are: four slow waves that never line up again.
    gusts: [Turn; 4],
}

impl Wind {
    fn new() -> Self {
        Wind {
            noise: Noise::new(41),
            low: Default::default(),
            thin: Default::default(),
            gusts: Default::default(),
        }
    }

    fn next(&mut self, gain: f32) -> [f32; 2] {
        if gain == 0.0 {
            return [0.0; 2];
        }
        let slow = [0.043, 0.071, 0.113, 0.029];
        let mut gusts = [0.0; 4];
        for ((turn, pitch), gust) in self.gusts.iter_mut().zip(slow).zip(&mut gusts) {
            *gust = 0.5 + 0.5 * turn.at(pitch).sin();
        }
        let [one, two, three, four] = gusts;
        let mut ears = [0.0; 2];
        for (ear, value) in ears.iter_mut().enumerate() {
            let air = self.noise.value();
            // It turns around the head a little.
            let much = if ear == 0 { one } else { 0.6 * one + 0.4 * three };
            let low = self.low[ear].next(air, 190.0 + 170.0 * much, 0.9).band;
            // A thin whistle through the old masts, only in the strong gusts.
            let whistle = self.thin[ear].next(air, 520.0 + 260.0 * two, 9.0).band;
            *value = 3.4 * low * (0.35 + 0.65 * much) + 2.2 * whistle * (two * four).powi(2);
        }
        ears.map(|value| value * gain)
    }
}

/// The valley answers, quietly: four echoes that feed each other.
struct Valley {
    lines: [VecDeque<f32>; 4],
    dull: [f32; 4],
}

impl Valley {
    fn new() -> Self {
        // Lengths without a common factor, so that no pitch of its own builds up.
        Valley {
            lines: [1559, 2039, 2539, 3119].map(|long| VecDeque::from(vec![0.0; long])),
            dull: [0.0; 4],
        }
    }

    fn next(&mut self, input: f32) -> [f32; 2] {
        let mut out = [0.0; 4];
        for ((line, dull), out) in self.lines.iter_mut().zip(&mut self.dull).zip(&mut out) {
            let value = line.pop_front().unwrap_or_default();
            // High tones die first.
            *dull += (value - *dull) * 0.35;
            *out = *dull;
        }
        let [a, b, c, d] = out;
        let mixed = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
        for (line, value) in self.lines.iter_mut().zip(mixed) {
            line.push_back(input + value * 0.5 * 0.80);
        }
        [a + c, b + d]
    }
}

/// Keeps everything under the limit without a crackle: it looks a moment ahead
/// and turns down before the peak comes.
struct Limiter {
    waiting: VecDeque<[f32; 2]>,
    /// The gains that the last moment needs, smallest first, with their time.
    needed: VecDeque<(u64, f32)>,
    held: VecDeque<f32>,
    sum: f64,
    gain: f32,
    time: u64,
}

const AHEAD: usize = 120;
/// A bit less than 1, because a loudspeaker's curve goes above the numbers.
const LIMIT: f32 = 0.84;

impl Limiter {
    fn new() -> Self {
        Limiter {
            waiting: VecDeque::from(vec![[0.0; 2]; AHEAD]),
            needed: VecDeque::new(),
            held: VecDeque::from(vec![1.0; AHEAD]),
            sum: AHEAD as f64,
            gain: 1.0,
            time: 0,
        }
    }

    fn next(&mut self, input: [f32; 2]) -> [f32; 2] {
        let peak = input[0].abs().max(input[1].abs());
        let need = if peak > LIMIT { LIMIT / peak } else { 1.0 };
        while self.needed.back().is_some_and(|(_, gain)| *gain >= need) {
            self.needed.pop_back();
        }
        self.needed.push_back((self.time, need));
        while self.needed.front().is_some_and(|(at, _)| at + (AHEAD as u64) < self.time) {
            self.needed.pop_front();
        }
        self.time += 1;
        let least = self.needed.front().map_or(1.0, |(_, gain)| *gain);
        // Down at once, and back up slowly.
        let up = 1.0 - (-1.0 / (0.09 * SECOND)).exp();
        self.gain = least.min(self.gain + (1.0 - self.gain) * up);
        self.held.push_back(self.gain);
        self.sum += f64::from(self.gain) - f64::from(self.held.pop_front().unwrap_or(1.0));
        let gain = (self.sum / AHEAD as f64) as f32;
        self.waiting.push_back(input);
        self.waiting.pop_front().unwrap_or_default().map(|value| value * gain)
    }
}

pub struct Mixer {
    bank: Arc<Bank>,
    voices: Vec<Voice>,
    /// Which twin of each sound came last.
    last: Vec<(Sound, u32)>,
    movers: Vec<Mover>,
    together: Together,
    valley: Valley,
    wind: Wind,
    limiter: Limiter,
    feel: SoundFeel,
    /// How far everything else steps back for a knockout: 1 is not at all.
    room: f32,
    /// How loud everything is, and how loud it's going to be in a moment. A jump
    /// would click.
    volume: [f32; 2],
    /// The same for the fight, which is softer behind the menu.
    fight: [f32; 2],
    is_behind: bool,
    slow: Option<f32>,
}

/// How long until the other sounds are back after a knockout.
const COME_BACK: f32 = 0.35;

/// And how long until the blades hum on after a blow.
const BACK_IN: f32 = 0.12;

/// How much of a sound goes out into the valley.
fn echo(sound: Sound) -> f32 {
    match sound {
        Sound::Knockout | Sound::FallsOut | Sound::Burnt | Sound::Boom => 0.16,
        Sound::Shot | Sound::Blast => 0.08,
        Sound::Firework => 0.30,
        Sound::Clash | Sound::Ring(_) | Sound::Hit => 0.10,
        Sound::Go | Sound::RoundWon | Sound::NobodyWins | Sound::MatchWon => 0.14,
        _ => 0.0,
    }
}

/// These stand in front when somebody goes down. The rest steps back.
fn stays_in_front(sound: Sound) -> bool {
    matches!(
        sound,
        Sound::Knockout
            | Sound::FallsOut
            | Sound::Burnt
            | Sound::Boom
            | Sound::Hit
            | Sound::RoundWon
            | Sound::NobodyWins
            | Sound::MatchWon
    )
}

impl Mixer {
    pub fn new(bank: Arc<Bank>) -> Self {
        let levels = Levels::new(&SoundFeel::default().hum);
        Mixer {
            bank,
            voices: Vec::new(),
            last: Vec::new(),
            movers: Vec::new(),
            together: Together { levels, crowd: 1.0, bend: 1.0, aside: 1.0 },
            valley: Valley::new(),
            wind: Wind::new(),
            limiter: Limiter::new(),
            feel: SoundFeel::default(),
            room: 1.0,
            volume: [1.0; 2],
            fight: [1.0; 2],
            is_behind: false,
            slow: None,
        }
    }

    pub fn obey(&mut self, order: Order) {
        match order {
            Order::Play(play) => self.play(play),
            Order::Move(i, motion) => self.motion(i, motion),
            Order::Calm => self.calm(),
            Order::Tune(feel) => {
                if feel.hum != self.feel.hum {
                    self.together.levels = Levels::new(&feel.hum);
                }
                self.feel = feel;
            }
            Order::Volume(volume) => self.volume[1] = volume.clamp(0.0, 1.0),
            Order::Behind(is_behind) => self.is_behind = is_behind,
            Order::Slow(slow) => self.slow = slow,
        }
    }

    fn play(&mut self, mut play: Play) {
        if let Some(gain) = self.slow.filter(|_| !play.sound.is_menu()) {
            play.higher += SLOW;
            play.gain += gain;
        }
        // Never the same one twice in a row.
        let twins = self.bank.twins(play.sound);
        play.twin %= twins;
        match self.last.iter_mut().find(|(sound, _)| *sound == play.sound) {
            Some((_, last)) => {
                if *last == play.twin {
                    play.twin = (play.twin + 1) % twins;
                }
                *last = play.twin;
            }
            None => self.last.push((play.sound, play.twin)),
        }
        let alike = |voice: &&mut Voice| voice.play.sound == play.sound && voice.leaving.is_none();
        let mut same: Vec<&mut Voice> = self.voices.iter_mut().filter(alike).collect();
        if same.len() >= MOST_ALIKE {
            // The oldest one is the softest by now.
            same[0].leaving = Some(1.0);
        }
        if self.voices.len() >= MOST_VOICES {
            self.voices.remove(0);
        }
        let step = 2.0_f64.powf(f64::from(play.higher) / 12.0);
        let at = -f64::from(play.wait.max(0.0) * SECOND) * step;
        let ears = ears(play.side, decibels(play.sound.level(&self.feel)) * decibels(play.gain));
        self.voices.push(Voice { play, at, step, ears, leaving: None });
    }

    fn motion(&mut self, i: usize, motion: Motion) {
        while self.movers.len() <= i {
            self.movers.push(Mover::new(self.movers.len() as u32));
        }
        self.movers[i].hum.wanted = motion;
    }

    fn calm(&mut self) {
        for mover in &mut self.movers {
            mover.hum.wanted = Motion { sword: mover.hum.wanted.sword, ..Motion::default() };
        }
    }

    /// The next moment, for the left and the right ear.
    pub fn both(&mut self) -> [f32; 2] {
        // Nobody hears it, so nobody has to work for it. What was going on is
        // over by the time that somebody turns it up again.
        if self.volume == [0.0; 2] {
            self.voices.clear();
            return [0.0; 2];
        }
        let slow = 1.0 - (-1.0 / (0.035 * SECOND)).exp();
        self.room += (1.0 - self.room) / (COME_BACK * SECOND);
        self.fight[1] = if self.is_behind { decibels(self.feel.behind_menu) } else { 1.0 };
        for [now, wanted] in [&mut self.fight, &mut self.volume] {
            *now += (*wanted - *now) * slow * 0.5;
            // Without this it would never quite get there.
            if (*now - *wanted).abs() < 1.0e-3 {
                *now = *wanted;
            }
        }
        let fight = self.fight[0];
        let room = self.room * fight;
        let (bend, softer) = match self.slow {
            Some(gain) => (2.0_f32.powf(SLOW / 12.0), decibels(gain)),
            None => (1.0, 1.0),
        };
        let all = &mut self.together;
        all.bend = bend;
        all.aside += (1.0 - all.aside) / (BACK_IN * SECOND);
        // Somebody more or less changes how loud each of them is, but not at once.
        let crowd = self.movers.iter().filter(|mover| mover.hum.wanted.is_on).count() as f32;
        all.crowd += (crowd.max(1.0) - all.crowd) * slow * 0.2;
        let mut sum = [0.0; 2];
        for mover in &mut self.movers {
            let [left, right] = mover.next(slow, &self.feel, all);
            sum[0] += left * room * softer;
            sum[1] += right * room * softer;
        }
        let mut far = 0.0;
        for voice in &mut self.voices {
            voice.at += voice.step;
            if voice.at < 0.0 {
                continue;
            }
            let Play { sound, hard, twin, .. } = voice.play;
            if voice.at < voice.step
                && matches!(sound, Sound::Knockout | Sound::FallsOut | Sound::Burnt | Sound::Boom)
            {
                self.room = decibels(self.feel.step_back.min(0.0));
            }
            if voice.at < voice.step
                && matches!(sound, Sound::Clash | Sound::Hit | Sound::Shot | Sound::Blast)
            {
                let less = decibels(self.feel.step_aside.min(0.0));
                self.together.aside = self.together.aside.min(1.0 - (1.0 - less) * hard.sqrt());
            }
            let samples = self.bank.get(sound, hard, twin);
            let (i, share) = (voice.at as usize, voice.at.fract() as f32);
            let Some([one, two]) = samples.get(i..i + 2) else {
                voice.leaving = Some(0.0);
                continue;
            };
            let mut value = one + (two - one) * share;
            if let Some(left) = &mut voice.leaving {
                value *= *left;
                *left = (*left - 1.0 / (0.008 * SECOND)).max(0.0);
            }
            value *= match () {
                () if sound.is_menu() => 1.0,
                () if stays_in_front(sound) => fight,
                () => room,
            };
            sum[0] += value * voice.ears[0];
            sum[1] += value * voice.ears[1];
            far += value * voice.ears[0].max(voice.ears[1]) * echo(sound);
        }
        self.voices.retain(|voice| voice.leaving.is_none_or(|left| left > 0.0));
        let answer = self.valley.next(far);
        let wind = self.wind.next(REFERENCE * decibels(self.feel.wind));
        // Behind the menu it's the wind that's closer. After a knockout it holds its
        // breath.
        let calm = 0.4 + 0.6 * self.room;
        let volume = self.volume[0];
        // The volume comes last, so what's too loud together doesn't depend on it.
        let all = decibels(self.feel.all);
        let whole = [0, 1].map(|ear| (sum[ear] + answer[ear] + wind[ear] * calm) * all);
        self.limiter.next(whole).map(|value| value * volume)
    }
}
