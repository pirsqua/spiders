//! What a blade sounds like for as long as it's out.
//!
//! At rest it's a low hum. The faster the tip goes, the louder and brighter it
//! gets, and the higher by a little, so a swing goes woom, and there and back goes
//! woom woom. A small loudspeaker leaves out everything below about 150 Hz. That's
//! why a swing wakes up the overtones above it: they carry the woom there.

use crate::bank::{REFERENCE, Sword};
use crate::loudness::loudest;
use crate::mixer::Motion;
use crate::synth::{Filter, Noise, Saw, Turn, drive};
use crate::{SECOND, decibels};
use sim::{HumFeel, SoundFeel};

/// How many seconds it takes to follow the blade: up at once, and down a bit later,
/// so that a swing ends in a tail and not in a hole.
const UP: f32 = 0.022;
const DOWN: f32 = 0.06;
/// And for a blade that goes on, and off.
const ON: f32 = 0.16;
const OFF: f32 = 0.11;
/// How far a blade sinks when its owner is knocked out, in half steps.
const SINKS: f32 = -14.0;
/// How far a charged leap winds it up.
const WINDS_UP: f32 = 7.0;
/// A blade that's switched off this far can't be heard anymore.
const SILENT: f32 = 0.001;

/// Glides towards something, with the time that it takes in seconds.
fn glide(now: &mut f32, wanted: f32, seconds: f32) {
    *now += (wanted - *now) / (seconds * SECOND);
}

fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

fn half_steps(higher: f32) -> f32 {
    2.0_f32.powf(higher / 12.0)
}

/// How far a blade opens up, from 0 to 1. A slow swing is a swing, too.
fn opens(now: &Motion) -> f32 {
    now.swing.powf(0.6).max(0.5 * now.charge)
}

/// How loud each sword comes out of the synthesizer, at rest and in its fastest
/// swing. With that, the numbers in the feel file mean what they say.
#[derive(Copy, Clone, Debug)]
pub struct Levels([[f32; 2]; 3]);

impl Levels {
    pub fn new(feel: &HumFeel) -> Self {
        Levels(Sword::ALL.map(|sword| {
            [0.0, 1.0].map(|swing| {
                let mut hum = Hum::new(0);
                hum.now = Motion { sword, swing, is_on: true, ..Motion::default() };
                // The filters need a moment.
                (0..2400).for_each(|_| _ = hum.tone(feel, 1.0));
                let made: Vec<f32> = (0..9600).map(|_| hum.tone(feel, 1.0)).collect();
                REFERENCE / loudest(&made).max(1.0e-6)
            })
        }))
    }
}

pub struct Hum {
    pub wanted: Motion,
    now: Motion,
    /// From 0 to 1, how far it's switched on.
    power: f32,
    saws: [Saw; 2],
    deep: Turn,
    growl: Turn,
    tremble: Turn,
    low: [Filter; 2],
    thin: Filter,
    chest: Filter,
    mouth: [Filter; 2],
    noise: Noise,
    air: Filter,
}

impl Hum {
    pub fn new(seed: u32) -> Self {
        let mut noise = Noise::new(seed + 77);
        Hum {
            wanted: Motion::default(),
            now: Motion::default(),
            power: 0.0,
            // Every blade begins somewhere else, or four of them would be one loud one.
            saws: [Saw::new(noise.share()), Saw::new(noise.share())],
            deep: Turn::default(),
            growl: Turn::default(),
            tremble: Turn::default(),
            low: Default::default(),
            thin: Filter::default(),
            chest: Filter::default(),
            mouth: Default::default(),
            noise,
            air: Filter::default(),
        }
    }

    /// Whether anybody could hear it.
    pub fn is_on(&self) -> bool {
        self.power > SILENT || self.wanted.is_on
    }

    /// The next number. `crowd` is how many blades hum at once, and `bend` how much
    /// higher all of it is, 1 for not at all.
    pub fn next(&mut self, sound: &SoundFeel, levels: &Levels, crowd: f32, bend: f32) -> f32 {
        let (now, wanted) = (&mut self.now, &self.wanted);
        now.sword = wanted.sword;
        now.is_out = wanted.is_out;
        let time = if wanted.swing > now.swing { UP } else { DOWN };
        glide(&mut now.swing, wanted.swing, time);
        glide(&mut now.spin, wanted.spin, 0.03);
        glide(&mut now.charge, wanted.charge, 0.02);
        glide(&mut now.far, wanted.far, 0.2);
        let (goal, time) = if wanted.is_on { (1.0, ON) } else { (0.0, OFF) };
        glide(&mut self.power, goal, time);
        if !self.is_on() {
            return 0.0;
        }
        let Motion { sword, swing, charge, far, .. } = self.now;
        // Four quiet blades together are as loud as one, and four swings are a bit
        // louder than one.
        let rest = sound.hum.rest - 10.0 * crowd.max(1.0).log10() + far;
        let full = sound.swing - 5.0 * crowd.max(1.0).log10() + 0.5 * far;
        let level = mix(rest, full, swing.sqrt());
        let level = level.max(mix(rest, sound.charge, charge));
        let [still, fast] = levels.0[sword as usize].map(f32::ln);
        let even = mix(still, fast, opens(&self.now)).exp();
        self.tone(&sound.hum, bend) * even * decibels(level) * self.power
    }

    /// The sound itself, as loud as it happens to be.
    fn tone(&mut self, feel: &HumFeel, bend: f32) -> f32 {
        let Motion { sword, swing, spin, charge, is_out, .. } = self.now;
        let of_sword = match sword {
            Sword::Short => feel.short,
            Sword::Regular => 0.0,
            Sword::Long => feel.long,
        };
        let sinks = if is_out { SINKS * (1.0 - self.power) } else { 0.0 };
        let higher = of_sword + feel.rise * swing + feel.lean * spin + WINDS_UP * charge + sinks;
        let pitch = bend * feel.note * half_steps(higher);
        let second = pitch * half_steps(feel.second) + bend * feel.beat;
        let deep = self.deep.at(pitch).sin();
        let buzz = self.saws[0].next(pitch) + 0.8 * self.saws[1].next(second);
        // It opens up like a mouth: oo at rest, and ah in the middle of a swing.
        let open = opens(&self.now);
        let high = bend * feel.closed * (feel.open / feel.closed).powf(open);
        let body = self.low[0].next(buzz, high, 0.8).low;
        let body = self.low[1].next(body, high, 0.9).low;
        // A fast blade leaves the deepest part to the chest above it, which is what a
        // small loudspeaker can play.
        let body = self.thin.next(body, bend * mix(30.0, 150.0, open), 0.7).high;
        let chest = self.chest.next(buzz, bend * mix(210.0, 330.0, open), 1.6).band;
        let first = self.mouth[0].next(buzz, bend * mix(260.0, 620.0, open), 5.0).band;
        let other = self.mouth[1].next(buzz, bend * mix(600.0, 1150.0, open), 6.0).band;
        let mouth = first + 0.6 * other * (0.3 + 0.7 * open);
        let deep = 0.45 * deep * (1.0 - 0.8 * open);
        let voice = deep + body + mix(0.5, 0.9, open) * chest + 1.6 * feel.vowel * mouth;
        // A flutter that gets quicker with the blade.
        let flutter = self.growl.at(bend * feel.flutter * (1.0 + 0.6 * open)).sin();
        let tremble = self.tremble.at(bend * (8.0 + 16.0 * charge)).sin();
        let shaken = 1.0 + feel.growl * flutter + 0.35 * charge * tremble;
        let voice = drive(voice * shaken * 0.6, 1.0 + 1.2 * open);
        // Only a fast blade cuts the air.
        let air = self.air.next(self.noise.value(), 3.0 * high.max(200.0), 1.1).band;
        voice + 1.5 * feel.air * air * swing * swing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::Bank;
    use crate::loudness::{in_decibels, share};
    use crate::mixer::{Mixer, Order};
    use std::sync::Arc;

    /// What these blades sound like once they've moved like this for a second, and
    /// nothing else.
    fn heard(blades: &[Motion]) -> Vec<f32> {
        let mut mixer = Mixer::new(Arc::new(Bank::new()));
        mixer.obey(Order::Tune(SoundFeel { all: 0.0, wind: -60.0, ..SoundFeel::default() }));
        for (i, motion) in blades.iter().enumerate() {
            mixer.obey(Order::Move(i, *motion));
        }
        (0..48_000).for_each(|_| _ = mixer.both());
        (0..48_000).map(|_| mixer.both()[0]).collect()
    }

    fn blade(sword: Sword, swing: f32) -> Motion {
        Motion { sword, swing, is_on: true, ..Motion::default() }
    }

    #[test]
    fn a_swing_is_a_lot_louder_than_a_still_blade_and_as_loud_as_the_file_says() {
        let feel = SoundFeel::default();
        for sword in Sword::ALL {
            for (swing, wanted) in [(0.0, feel.hum.rest), (1.0, feel.swing)] {
                let loud = in_decibels(loudest(&heard(&[blade(sword, swing)])) / REFERENCE);
                assert!((loud - wanted).abs() < 1.5, "{sword:?} at {swing}: {loud}, not {wanted}");
            }
            let slow = in_decibels(loudest(&heard(&[blade(sword, 0.2)])) / REFERENCE);
            assert!(slow > feel.hum.rest + 4.0 && slow < feel.swing - 3.0, "{sword:?}: {slow}");
        }
    }

    /// A loudspeaker in a television leaves out everything below about 180 Hz.
    #[test]
    fn a_small_loudspeaker_still_goes_woom() {
        for sword in Sword::ALL {
            let lost = share(&heard(&[blade(sword, 1.0)]), 180.0, true);
            assert!(lost > -3.0, "{sword:?} loses {lost} decibels");
        }
    }

    /// It's a deep hum, also with the short sword in its fastest swing. A hiss that rises
    /// with every swing is what the owner disliked most.
    #[test]
    fn nothing_whines() {
        for sword in Sword::ALL {
            for swing in [0.0, 0.3, 1.0] {
                let high = share(&heard(&[blade(sword, swing)]), 1500.0, true);
                assert!(high < -20.0, "{sword:?} at {swing} has {high} decibels up there");
            }
        }
    }

    #[test]
    fn the_longer_the_deeper() {
        let deep = |sword| share(&heard(&[blade(sword, 0.0)]), 90.0, false);
        let [short, regular, long] = Sword::ALL.map(deep);
        assert!(short < regular && regular < long, "{short}, {regular}, {long}");
    }

    #[test]
    fn four_still_blades_are_about_as_loud_as_one() {
        let one = loudest(&heard(&[blade(Sword::Regular, 0.0)]));
        let four = loudest(&heard(&[blade(Sword::Regular, 0.0); 4]));
        assert!(in_decibels(four / one).abs() < 3.5, "{one} and {four}");
    }

    #[test]
    fn a_knocked_out_blade_goes_silent() {
        let out = Motion { is_out: true, ..Motion::default() };
        assert_eq!(loudest(&heard(&[out])), 0.0);
        let mut hum = Hum::new(1);
        let (feel, levels) = (SoundFeel::default(), Levels::new(&HumFeel::default()));
        hum.wanted = blade(Sword::Regular, 0.0);
        let second = |hum: &mut Hum| -> Vec<f32> {
            (0..48_000).map(|_| hum.next(&feel, &levels, 1.0, 1.0)).collect()
        };
        assert!(loudest(&second(&mut hum)) > 0.0);
        hum.wanted = out;
        let falls = second(&mut hum);
        assert!(loudest(&falls[..4800]) > 0.0);
        assert_eq!(loudest(&falls[43_200..]), 0.0);
        assert!(!hum.is_on());
    }
}
