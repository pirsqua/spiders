//! The parts that sounds are made of.

use crate::SECOND;
use std::f32::consts::{PI, TAU};

/// Random numbers from -1 to 1. The same seed always gives the same ones.
#[derive(Clone)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Noise(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    pub fn value(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// From 0 to 1.
    pub fn share(&mut self) -> f32 {
        self.value() * 0.5 + 0.5
    }
}

/// Counts the turns of a tone whose pitch may change all the time.
#[derive(Clone, Default)]
pub struct Turn(f32);

impl Turn {
    /// Goes on by one number, and returns how far around it is, in radians.
    pub fn at(&mut self, pitch: f32) -> f32 {
        self.0 = (self.0 + pitch / SECOND).fract();
        self.0 * TAU
    }
}

/// A tone with all of its overtones, like a bow on a string. Its corner is rounded a
/// little, or its highest overtones would fold back down as wrong notes.
#[derive(Clone)]
pub struct Saw(f32);

impl Saw {
    /// Begins this far into a turn, from 0 to 1.
    pub fn new(at: f32) -> Self {
        Saw(at.fract())
    }

    pub fn next(&mut self, pitch: f32) -> f32 {
        let step = pitch / SECOND;
        self.0 = (self.0 + step).fract();
        let at = self.0;
        let corner = if at < step {
            let t = at / step;
            t + t - t * t - 1.0
        } else if at > 1.0 - step {
            let t = (at - 1.0) / step;
            t * t + t + t + 1.0
        } else {
            0.0
        };
        2.0 * at - 1.0 - corner
    }
}

/// Lets some pitches through and holds others back. It stays calm when its pitch
/// changes quickly. The mathematics is known as a "state variable filter".
#[derive(Clone, Default)]
pub struct Filter {
    first: f32,
    second: f32,
}

pub struct Filtered {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

impl Filter {
    /// `sharp` is 0.7 for a plain filter. More makes its own pitch stand out.
    pub fn next(&mut self, input: f32, pitch: f32, sharp: f32) -> Filtered {
        let g = (PI * pitch.clamp(10.0, SECOND * 0.45) / SECOND).tan();
        let k = 1.0 / sharp;
        let high = (input - (g + k) * self.first - self.second) / (1.0 + g * (g + k));
        let band = g * high + self.first;
        let low = g * band + self.second;
        self.first = g * high + band;
        self.second = g * band + low;
        // As loud at its own pitch, however sharp it is.
        Filtered { low, band: band * k, high }
    }
}

/// How loud something is that starts at once and dies away. After `life` seconds
/// a third is left.
pub fn fade(t: f32, life: f32) -> f32 {
    if t < 0.0 { 0.0 } else { (-t / life).exp() }
}

/// Goes from one pitch to another, quickly at first.
pub fn slide(from: f32, to: f32, t: f32, life: f32) -> f32 {
    to * (from / to).powf(fade(t.max(0.0), life))
}

/// Rises from 0 to 1 in this many seconds, softly.
pub fn swell(t: f32, seconds: f32) -> f32 {
    let share = (t / seconds).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// Pushes something against a soft limit. That adds higher tones, so that a deep
/// sound can still be heard from a small loudspeaker.
pub fn drive(input: f32, much: f32) -> f32 {
    (input * much).tanh() / much.tanh()
}

/// Makes this many seconds of a sound. The function gets the time since the start.
pub fn render(seconds: f32, mut at: impl FnMut(f32) -> f32) -> Vec<f32> {
    let count = (seconds * SECOND) as usize;
    let mut sound: Vec<f32> = (0..count).map(|i| at(i as f32 / SECOND)).collect();
    // It never ends with a click.
    let end = (0.012 * SECOND) as usize;
    for (left, value) in sound.iter_mut().rev().take(end).enumerate() {
        *value *= left as f32 / end as f32;
    }
    sound
}
