//! How loud a sound seems to people. Deep tones count less, and high ones a bit
//! more. The filter is the one from the broadcasting standard ITU-R BS.1770.

use crate::RATE;

const WINDOW: usize = RATE as usize / 20;

struct Section {
    b: [f64; 3],
    a: [f64; 2],
    state: [f64; 2],
}

impl Section {
    fn next(&mut self, input: f64) -> f64 {
        let output = self.b[0] * input + self.state[0];
        self.state[0] = self.b[1] * input - self.a[0] * output + self.state[1];
        self.state[1] = self.b[2] * input - self.a[1] * output;
        output
    }
}

/// The loudest twentieth of a second, as a share of what's possible.
pub fn loudest(sound: &[f32]) -> f32 {
    let mut head = Section {
        b: [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85],
        a: [-1.690_659_293_182_41, 0.732_480_774_215_85],
        state: [0.0; 2],
    };
    let mut deep = Section {
        b: [1.0, -2.0, 1.0],
        a: [-1.990_047_454_833_98, 0.990_072_250_366_21],
        state: [0.0; 2],
    };
    let heard = sound.iter().map(|value| deep.next(head.next(f64::from(*value))));
    let power: Vec<f64> = heard.map(|value| value * value).collect();
    let mut sum = 0.0;
    let mut most: f64 = 0.0;
    for i in 0..power.len() {
        sum += power[i];
        if i >= WINDOW {
            sum -= power[i - WINDOW];
        }
        most = most.max(sum);
    }
    (most / WINDOW as f64).sqrt() as f32
}

#[cfg(test)]
pub fn in_decibels(share: f32) -> f32 {
    20.0 * share.log10()
}

/// How loud the part below this pitch is, or the part above it, in decibels against
/// all of it.
#[cfg(test)]
pub fn share(sound: &[f32], pitch: f32, above: bool) -> f32 {
    let mut twice = [crate::synth::Filter::default(), crate::synth::Filter::default()];
    let left = |value: &f32| {
        twice.iter_mut().fold(*value, |value, filter| {
            let filtered = filter.next(value, pitch, 0.7);
            if above { filtered.high } else { filtered.low }
        })
    };
    let left: Vec<f32> = sound.iter().map(left).collect();
    in_decibels(loudest(&left) / loudest(sound))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::render;
    use std::f32::consts::TAU;

    #[test]
    fn deep_tones_count_less() {
        let tone = |pitch: f32| loudest(&render(0.3, |t| (t * pitch * TAU).sin()));
        assert!((tone(1000.0) - 0.76).abs() < 0.05, "{}", tone(1000.0));
        assert!(tone(40.0) < 0.6 * tone(1000.0));
        assert!(tone(4000.0) > 1.2 * tone(1000.0));
    }
}
