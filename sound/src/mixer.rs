//! Plays everything together, for two ears.
//!
//! It fills in numbers for whoever asks: the loudspeaker while the game runs, or
//! a file. The same calls always give the same result.

use crate::bank::{Bank, REFERENCE, Sound, Sword};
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

/// What one spider sounds like all the time, for as long as it moves.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Motion {
    pub sword: Sword,
    /// How hard the blade cuts through the air, from 0 to 1.
    pub swing: f32,
    /// How hard the air rushes past the spider itself, from 0 to 1.
    pub rush: f32,
    /// How far a leap is charged, from 0 to 1.
    pub charge: f32,
    pub side: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Motion { sword: Sword::Regular, swing: 0.0, rush: 0.0, charge: 0.0, side: 0.0 }
    }
}

/// What the mixer can be told.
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
    wanted: Motion,
    now: Motion,
    noise: Noise,
    swing: [Filter; 2],
    rush: Filter,
    tone: Filter,
    turn: [Turn; 2],
    beat: Turn,
}

impl Mover {
    fn new(seed: u32) -> Self {
        Mover {
            wanted: Motion::default(),
            now: Motion::default(),
            noise: Noise::new(seed + 77),
            swing: Default::default(),
            rush: Filter::default(),
            tone: Filter::default(),
            turn: Default::default(),
            beat: Turn::default(),
        }
    }

    /// `gains` are for the swing, the rush of air and the charging, and `bend` is how
    /// much higher all of it is, 1 for not at all.
    fn next(&mut self, [quick, slow]: [f32; 2], gains: [f32; 3], bend: f32) -> [f32; 2] {
        let (now, wanted) = (&mut self.now, &self.wanted);
        now.sword = wanted.sword;
        now.side += (wanted.side - now.side) * slow;
        // A swing comes at once and trails off a bit behind the blade.
        let speed = if wanted.swing > now.swing { quick } else { slow };
        now.swing += (wanted.swing - now.swing) * speed;
        now.rush += (wanted.rush - now.rush) * slow;
        now.charge += (wanted.charge - now.charge) * quick;
        if now.swing + now.rush + now.charge < 0.002 {
            return [0.0; 2];
        }
        let air = self.noise.value();
        let mut sum = 0.0;
        if now.swing > 0.001 {
            // The shorter the blade, the higher. And the faster, the higher.
            let low = match now.sword {
                Sword::Short => 1150.0,
                Sword::Regular => 640.0,
                Sword::Long => 330.0,
            };
            let pitch = bend * low * (0.8 + 1.5 * now.swing);
            let body = self.swing[0].next(air, pitch, 2.4).band * 3.0;
            let edge = self.swing[1].next(air, pitch * 3.1, 1.6).band * 1.1 * now.swing;
            sum += (body + edge) * now.swing.powf(1.2) * gains[0];
        }
        if now.rush > 0.001 {
            let wind = self.rush.next(air, bend * (260.0 + 700.0 * now.rush), 1.0).band * 3.2;
            sum += wind * now.rush.powf(1.5) * gains[1];
        }
        if now.charge > 0.001 {
            // It climbs by an octave, and trembles quicker and quicker.
            let pitch = bend * 110.0 * 2.0_f32.powf(now.charge);
            let (one, two) = (self.turn[0].at(pitch), self.turn[1].at(pitch * 1.498));
            let saw = |turn: f32| (1..=6).map(|n| (turn * n as f32).sin() / n as f32).sum::<f32>();
            let beat = 0.75 + 0.25 * self.beat.at(9.0 + 17.0 * now.charge).sin();
            let open = 300.0 + 2200.0 * now.charge;
            let tone = self.tone.next(saw(one) + 0.6 * saw(two), open, 1.4).low;
            sum += tone * beat * now.charge.sqrt() * gains[2];
        }
        let [left, right] = ears(now.side, 1.0);
        [sum * left, sum * right]
    }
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
    movers: Vec<Mover>,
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

/// How much of a sound goes out into the valley.
fn echo(sound: Sound) -> f32 {
    match sound {
        Sound::Knockout | Sound::FallsOut | Sound::Burnt => 0.16,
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
            | Sound::Hit
            | Sound::RoundWon
            | Sound::NobodyWins
            | Sound::MatchWon
    )
}

impl Mixer {
    pub fn new(bank: Arc<Bank>) -> Self {
        Mixer {
            bank,
            voices: Vec::new(),
            movers: Vec::new(),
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
            Order::Tune(feel) => self.feel = feel,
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
        self.movers[i].wanted = motion;
    }

    fn calm(&mut self) {
        for mover in &mut self.movers {
            mover.wanted = Motion { sword: mover.wanted.sword, ..Motion::default() };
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
        let quick = 1.0 - (-1.0 / (0.007 * SECOND)).exp();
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
        let gains = [self.feel.swing, self.feel.rush, self.feel.charge];
        let (bend, softer) = match self.slow {
            Some(gain) => (2.0_f32.powf(SLOW / 12.0), decibels(gain)),
            None => (1.0, 1.0),
        };
        let gains = gains.map(|level| REFERENCE * decibels(level) * softer);
        let mut sum = [0.0; 2];
        for mover in &mut self.movers {
            let [left, right] = mover.next([quick, slow], gains, bend);
            sum[0] += left * room;
            sum[1] += right * room;
        }
        let mut far = 0.0;
        for voice in &mut self.voices {
            voice.at += voice.step;
            if voice.at < 0.0 {
                continue;
            }
            let Play { sound, hard, twin, .. } = voice.play;
            if voice.at < voice.step
                && matches!(sound, Sound::Knockout | Sound::FallsOut | Sound::Burnt)
            {
                self.room = decibels(self.feel.step_back.min(0.0));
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
        let whole = [0, 1].map(|ear| sum[ear] + answer[ear] + wind[ear] * calm);
        self.limiter.next(whole).map(|value| value * volume)
    }
}
