//! What a blade sounds like for as long as it's out.
//!
//! It's made of real recordings. Under everything a refrigerator and a microwave oven
//! hum, and the electricity in a room buzzes above them. When the blade swings, all of
//! that gets louder and a bit higher, and something that was really swung goes by, a lot
//! slower than it was: woom, and there and back goes woom woom.
//!
//! Nothing in it plays the same way twice. The hums wander from place to place in their
//! recordings, every woosh is another take at another pitch, and how fast the blade
//! really is bends all of it while it plays.

use crate::bank::{REFERENCE, Sword};
use crate::loudness::loudest;
use crate::mixer::Motion;
use crate::recordings::{self, Deck, Endless, Reader};
use crate::synth::{Filter, Noise, Turn, drive};
use crate::{SECOND, decibels};
use sim::{HumFeel, SoundFeel};

/// How many seconds it takes to follow the blade: up at once, and down a bit later,
/// so that a swing ends in a tail and not in a hole.
const UP: f32 = 0.022;
const DOWN: f32 = 0.09;
/// And for a blade that goes on, and off.
const ON: f32 = 0.16;
const OFF: f32 = 0.11;
/// How far a blade sinks when its owner is knocked out, in half steps.
const SINKS: f32 = -14.0;
/// How far a charged leap winds it up.
const WINDS_UP: f32 = 7.0;
/// A blade that's switched off this far can't be heard anymore.
const SILENT: f32 = 0.001;
/// The electricity in the recordings goes back and forth this often per second, so this
/// is the note that they hum.
const MAINS: f32 = 60.0;
/// How fast the wooshes are played, in a slow swing and in the fastest one. They were
/// small and light things, and a blade is a big one.
const SLOWED: (f32, f32) = (0.36, 0.60);
/// How fast a blade has to be for a new woosh, from 0 to 1, and how much faster than it
/// just was. That's when a swing begins, and also when it turns back.
const BEGINS: f32 = 0.12;
const FASTER: f32 = 1.8;
/// The least time between two of them, in seconds.
const APART: f32 = 0.13;
/// How soon the loudest moment of a woosh comes, for a new swing and for one that just
/// goes on around.
const SOON: f32 = 0.055;
const LATER: f32 = 0.12;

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

/// How loud each sword comes out of the recordings, at rest, in a slow swing and in its
/// fastest one. With that, the numbers in the feel file mean what they say.
#[derive(Copy, Clone, Debug)]
pub struct Levels([[f32; 3]; 3]);

/// How fast that slow swing is.
const SLOW: f32 = 0.2;

impl Levels {
    pub fn new(feel: &HumFeel) -> Self {
        Levels(Sword::ALL.map(|sword| {
            [0.0, SLOW, 1.0].map(|swing| {
                let mut hum = Hum::new(0);
                hum.now = Motion { sword, swing, is_on: true, ..Motion::default() };
                // The filters need a moment, and a few wooshes have to go by.
                (0..2400).for_each(|_| _ = hum.tone(feel, 1.0));
                // No two of them are equally loud, so it's the usual one that counts.
                let mut each = [0.0; 5].map(|_: f32| {
                    let made: Vec<f32> = (0..16_800).map(|_| hum.tone(feel, 1.0)).collect();
                    loudest(&made)
                });
                each.sort_by(f32::total_cmp);
                REFERENCE / each[2].max(1.0e-6)
            })
        }))
    }

    /// What makes this motion as loud as any other.
    fn even(&self, now: &Motion) -> f32 {
        let [still, slow, fast] = self.0[now.sword as usize].map(f32::ln);
        let even = if now.swing < SLOW {
            mix(still, slow, now.swing / SLOW)
        } else {
            mix(slow, fast, (now.swing - SLOW) / (1.0 - SLOW))
        };
        even.exp()
    }
}

/// One time that the blade goes by.
struct Woosh {
    reader: Reader,
    /// How many half steps higher or lower it is than the last ones.
    higher: f32,
    /// It never starts with a click.
    fade: f32,
}

/// When the next woosh is due.
struct Swings {
    /// How slow the blade has been since the last one.
    slowest: f32,
    /// Seconds since then, and until the next one if the blade just goes on around.
    since: f32,
    around: f32,
}

pub struct Hum {
    pub wanted: Motion,
    now: Motion,
    /// From 0 to 1, how far it's switched on.
    power: f32,
    dice: Noise,
    motors: [Endless; 2],
    /// How much of the second motor there is. Every blade is another mixture.
    blend: f32,
    buzz: Endless,
    /// No machine runs quite evenly: how far it's off right now, in half steps, where
    /// that's going, and for how many seconds.
    drift: f32,
    drifts_to: f32,
    drifts_for: f32,
    swings: Swings,
    deck: Deck,
    wooshes: Vec<Woosh>,
    /// How loud the woosh is that goes by, from 0 to 1, and whether it comes or goes,
    /// from 1 to -1.
    pulse: f32,
    comes: f32,
    tremble: Turn,
    low: [Filter; 2],
    thin: Filter,
    air: [Filter; 2],
}

impl Hum {
    pub fn new(seed: u32) -> Self {
        let mut dice = Noise::new(seed + 77);
        let all = recordings::all();
        // Every blade begins somewhere else, or four of them would be one loud one.
        let motors = [0, 1].map(|i| Endless::new(&all.motors[i], &mut dice));
        let buzz = Endless::new(&all.buzz[0], &mut dice);
        Hum {
            wanted: Motion::default(),
            now: Motion::default(),
            power: 0.0,
            motors,
            blend: 0.3 + 0.4 * dice.share(),
            buzz,
            drift: 0.0,
            drifts_to: 0.0,
            drifts_for: 0.0,
            swings: Swings { slowest: 0.0, since: 1.0, around: 1.0 },
            deck: Deck::default(),
            wooshes: Vec::new(),
            pulse: 0.0,
            comes: 0.0,
            tremble: Turn::default(),
            low: Default::default(),
            thin: Filter::default(),
            air: Default::default(),
            dice,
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
        let Motion { swing, charge, far, .. } = self.now;
        // Four quiet blades together are as loud as one, and four swings are a bit
        // louder than one.
        let rest = sound.hum.rest - 10.0 * crowd.max(1.0).log10() + far;
        let full = sound.swing - 5.0 * crowd.max(1.0).log10() + 0.5 * far;
        let level = mix(rest, full, swing.sqrt());
        let level = level.max(mix(rest, sound.charge, charge));
        let even = levels.even(&self.now);
        self.tone(&sound.hum, bend) * even * decibels(level) * self.power
    }

    /// Starts a woosh when a swing begins, and one after the other while it goes on.
    fn swing(&mut self, feel: &HumFeel) {
        let swing = self.now.swing;
        let Swings { slowest, since, around } = &mut self.swings;
        *since += 1.0 / SECOND;
        *slowest = slowest.min(swing);
        let begins = swing > BEGINS && swing > FASTER * slowest.max(0.03);
        let goes_on = swing > BEGINS && *since > *around;
        if *since < APART || !(begins || goes_on) {
            return;
        }
        // The faster it goes around, the sooner it's back.
        let uneven = 1.0 + 0.18 * self.dice.value();
        self.swings =
            Swings { slowest: swing, since: 0.0, around: feel.turn * uneven / swing.sqrt() };
        let take = self.deck.draw(&recordings::all().wooshes, &mut self.dice);
        let higher = feel.vary * self.dice.value();
        let speed = mix(SLOWED.0, SLOWED.1, swing) * half_steps(higher);
        let early = if begins { SOON } else { LATER };
        let reader = Reader::before_its_peak(take, early, speed);
        self.wooshes.push(Woosh { reader, higher, fade: 0.0 });
    }

    /// The sound itself, as loud as it happens to be.
    fn tone(&mut self, feel: &HumFeel, bend: f32) -> f32 {
        self.swing(feel);
        let Motion { sword, swing, spin, charge, is_out, .. } = self.now;
        let of_sword = match sword {
            Sword::Short => feel.short,
            Sword::Regular => 0.0,
            Sword::Long => feel.long,
        };
        // Whatever goes by, as slowly as a blade of this size does.
        let slowed = bend * mix(SLOWED.0, SLOWED.1, swing) * half_steps(0.5 * of_sword);
        let (mut air, mut pulse, mut comes) = (0.0, 0.0, 0.0);
        for Woosh { reader, higher, fade } in &mut self.wooshes {
            *fade = (*fade + 1.0 / (0.015 * SECOND)).min(1.0);
            let shape = reader.shape() * *fade;
            if shape > pulse {
                pulse = shape;
                comes = (reader.until_its_peak() / 0.03).clamp(-1.0, 1.0) * shape;
            }
            air += reader.next(slowed * half_steps(*higher)) * *fade;
        }
        self.wooshes.retain(|woosh| !woosh.reader.is_over());
        glide(&mut self.pulse, pulse, 0.010);
        glide(&mut self.comes, comes, 0.030);
        self.drifts_for -= 1.0 / SECOND;
        if self.drifts_for <= 0.0 {
            self.drifts_to = feel.beat * self.dice.value();
            self.drifts_for = 0.4 + 1.2 * self.dice.share();
        }
        glide(&mut self.drift, self.drifts_to, 0.5);
        // It's higher while it comes and lower while it goes, like everything that
        // passes by.
        let passes = feel.lean * swing.sqrt() * (self.comes + 0.3 * spin);
        let sinks = if is_out { SINKS * (1.0 - self.power) } else { 0.0 };
        let higher = of_sword + self.drift + feel.rise * swing + passes + WINDS_UP * charge + sinks;
        let speed = bend * feel.note / MAINS * half_steps(higher);
        let dice = &mut self.dice;
        let [one, two] = &mut self.motors;
        let motors =
            (1.0 - self.blend) * one.next(speed, dice) + self.blend * two.next(speed, dice);
        let hum = 1.5 * motors + feel.buzz * self.buzz.next(speed, dice);
        // At rest it's dull, and in a swing its overtones come through. They carry it in
        // a small loudspeaker, which leaves out everything deep.
        let open = opens(&self.now);
        let high =
            feel.closed * (feel.open / feel.closed).powf(open) * bend * half_steps(0.5 * of_sword);
        let hum = self.low[0].next(hum, high, 0.7).low;
        let hum = self.low[1].next(hum, high, 0.7).low;
        let hum = self.thin.next(hum, bend * mix(30.0, 170.0, open), 0.7).high;
        // Between two wooshes it steps back, but only while it swings.
        let much = feel.pulse * (swing / 0.25).min(1.0);
        let hum = hum * (1.0 - much * (1.0 - self.pulse));
        let tremble = self.tremble.at(bend * (8.0 + 16.0 * charge)).sin();
        let hum = hum * (1.0 + 0.35 * charge * tremble);
        let air = self.air[0].next(air, bend * 520.0, 0.7).low;
        let air = self.air[1].next(air, bend * 700.0, 0.7).low;
        drive(hum + feel.air * air * swing.sqrt(), 1.0 + 0.5 * open)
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
            // Every woosh is a bit louder or softer than the last, so it's about the usual one.
            let usual = |swing| {
                let made = heard(&[blade(sword, swing)]);
                let mut each: Vec<f32> = made.chunks(16_000).map(loudest).collect();
                each.sort_by(f32::total_cmp);
                in_decibels(each[1] / REFERENCE)
            };
            for (swing, wanted) in [(0.0, feel.hum.rest), (1.0, feel.swing)] {
                let loud = usual(swing);
                assert!((loud - wanted).abs() < 2.0, "{sword:?} at {swing}: {loud}, not {wanted}");
            }
            let slow = usual(0.2);
            assert!(slow > feel.hum.rest + 4.0 && slow < feel.swing - 3.0, "{sword:?}: {slow}");
        }
    }

    /// A loudspeaker in a television leaves out everything below about 180 Hz.
    #[test]
    fn a_small_loudspeaker_still_goes_woom() {
        for sword in Sword::ALL {
            let lost = share(&heard(&[blade(sword, 1.0)]), 180.0, true);
            assert!(lost > -4.0, "{sword:?} loses {lost} decibels");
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

    /// The owner wants recordings, but never the same clip. So the same swing again and
    /// again has to come out differently every time, in its loudness and in its tone.
    #[test]
    fn the_same_swing_never_sounds_the_same_twice() {
        let feel = SoundFeel { all: 0.0, wind: -60.0, ..SoundFeel::default() };
        let mut mixer = Mixer::new(Arc::new(Bank::new()));
        mixer.obey(Order::Tune(feel));
        let swings: Vec<Vec<f32>> = (0..30)
            .map(|_| {
                (0..30)
                    .flat_map(|frame| {
                        let swing = (1.0 - (frame as f32 - 6.0).abs() / 6.0).max(0.0);
                        mixer.obey(Order::Move(0, blade(Sword::Regular, swing)));
                        (0..800).map(|_| mixer.both()[0]).collect::<Vec<f32>>()
                    })
                    .collect()
            })
            .collect();
        let power = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        // How much two of them are alike, however far one is behind the other.
        let alike = |a: &[f32], b: &[f32]| {
            let whole = (power(a, a) * power(b, b)).sqrt();
            let most = (0..960).step_by(12).map(|by| power(&a[by..], b).max(power(a, &b[by..])));
            most.fold(0.0, f32::max) / whole
        };
        for (i, one) in swings.iter().enumerate() {
            for other in &swings[..i] {
                let same = alike(one, other);
                assert!(same < 0.9, "swing {i} is {same} like an earlier one");
            }
        }
        let mut loud: Vec<f32> = swings.iter().map(|it| in_decibels(loudest(it))).collect();
        loud.sort_by(f32::total_cmp);
        let (softest, usual, loudest) = (loud[0], loud[15], loud[29]);
        assert!(softest > usual - 5.0 && loudest < usual + 4.0, "{softest}, {usual}, {loudest}");
        assert!(loudest > softest + 1.0, "all are equally loud");
    }

    #[test]
    fn the_longer_the_deeper() {
        let high = |sword| share(&heard(&[blade(sword, 0.0)]), 220.0, true);
        let [short, regular, long] = Sword::ALL.map(high);
        assert!(short > regular + 1.0 && regular > long + 1.0, "{short}, {regular}, {long}");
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
