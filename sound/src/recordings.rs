//! Real recordings, which the swords are made of.
//!
//! They're in `sound/recordings`, with a list of where each one is from. They go into
//! the program itself, so there's nothing to look for when the game starts.

use crate::SECOND;
use crate::loudness::loudest;
use crate::synth::Noise;
use std::sync::LazyLock;

/// One recording, as loud as all the others.
pub struct Take {
    values: Vec<f32>,
    /// How many of its values go by in one number of ours.
    step: f64,
    /// How loud it is at each moment, from 0 to 1.
    shape: Vec<f32>,
    /// Where it's the loudest.
    peak: f64,
}

/// How loud every take is made, by the same measure as the finished sounds.
const LEVEL: f32 = 0.25;

impl Take {
    /// Reads a sound file with one channel and 16 bits. Ours all are like that, and the
    /// test below reads every one of them.
    fn read(file: &[u8]) -> Option<Take> {
        let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
        let mut at = 12;
        let mut rate = None;
        loop {
            let size = number(at + 4)? as usize;
            match file.get(at..at + 4)? {
                b"fmt " => rate = number(at + 12),
                b"data" => {
                    let bytes = file.get(at + 8..at + 8 + size)?;
                    let value = |two: &[u8; 2]| f32::from(i16::from_le_bytes(*two)) / 32768.0;
                    let values = bytes.as_chunks().0.iter().map(value).collect();
                    return Some(Take::new(values, rate?));
                }
                _ => {}
            }
            at += 8 + size + size % 2;
        }
    }

    fn new(mut values: Vec<f32>, rate: u32) -> Take {
        let step = f64::from(rate) / f64::from(SECOND);
        let mut take = Take { values: Vec::new(), step, shape: Vec::new(), peak: 0.0 };
        // Its loudness is measured the way it's going to be heard: without its hiss.
        let mut now = 0.0;
        let slow = 1.0 - (-std::f32::consts::TAU * 900.0 / rate as f32).exp();
        let dull: Vec<f32> = values
            .iter()
            .map(|value| {
                now += (value - now) * slow;
                now
            })
            .collect();
        let count = (dull.len() as f64 / step) as usize;
        let played: Vec<f32> = (0..count).map(|i| dull[(i as f64 * step) as usize]).collect();
        let by = LEVEL / loudest(&played).max(1.0e-6);
        values.iter_mut().for_each(|value| *value *= by);
        // A soft curve over its loudness, forward and back, so that it isn't late.
        let slow = 1.0 / (0.012 * rate as f32);
        let mut shape: Vec<f32> = dull.iter().map(|value| value.abs()).collect();
        for _ in 0..2 {
            for direction in 0..2 {
                let mut now = 0.0;
                let glide = |value: &mut f32| {
                    now += (*value - now) * slow;
                    *value = now;
                };
                if direction == 0 {
                    shape.iter_mut().for_each(glide);
                } else {
                    shape.iter_mut().rev().for_each(glide);
                }
            }
        }
        let most = shape.iter().copied().fold(1.0e-6, f32::max);
        shape.iter_mut().for_each(|value| *value /= most);
        take.peak = shape.iter().position(|value| *value >= 1.0).unwrap_or(0) as f64;
        take.values = values;
        take.shape = shape;
        take
    }

    fn at(values: &[f32], at: f64) -> f32 {
        if at < 0.0 {
            return 0.0;
        }
        let (i, share) = (at as usize, at.fract() as f32);
        match values.get(i..i + 2) {
            Some([one, two]) => one + (two - one) * share,
            _ => 0.0,
        }
    }

    fn seconds(&self) -> f64 {
        self.values.len() as f64 / self.step / f64::from(SECOND)
    }
}

macro_rules! takes {
    ($($name:literal),+ $(,)?) => {
        [$(include_bytes!(concat!("../recordings/", $name, ".wav")).as_slice()),+]
            .into_iter()
            .filter_map(Take::read)
            .collect()
    };
}

pub struct Recordings {
    /// A refrigerator and a microwave oven, humming.
    pub motors: Vec<Take>,
    /// The electricity in a room, as an electromagnetic pickup hears it.
    pub buzz: Vec<Take>,
    /// Kitchen things and the end of a cable, swung around.
    pub wooshes: Vec<Take>,
    /// Something heavy falls or gets hit.
    pub thumps: Vec<Take>,
    /// Heavy metal that rings.
    pub steel: Vec<Take>,
    /// Telephones and screens, as the same pickup hears them.
    pub zaps: Vec<Take>,
    /// Shots of a large ray gun, for the pistol.
    pub shots: Vec<Take>,
    /// Short crunchy blasts, for the shotgun.
    pub blasts: Vec<Take>,
    /// Deep explosions, for the grenade.
    pub booms: Vec<Take>,
    /// A force field that switches on, for a weapon that appears.
    pub fields: Vec<Take>,
    /// A small spring-loaded blade that snaps out, for arming a grenade.
    pub springs: Vec<Take>,
    /// Short low blips, for a grenade's fuse.
    pub blips: Vec<Take>,
    /// Something light that's knocked on, for grabbing.
    pub taps: Vec<Take>,
    /// Light metal that's knocked on, for a shot that bounces.
    pub clinks: Vec<Take>,
}

static ALL: LazyLock<Recordings> = LazyLock::new(|| Recordings {
    motors: takes!["hum_fridge", "hum_microwave"],
    buzz: takes!["hum_room"],
    wooshes: takes![
        "woosh_01", "woosh_02", "woosh_03", "woosh_04", "woosh_05", "woosh_06", "woosh_07",
        "woosh_08", "woosh_09", "woosh_10", "woosh_11", "woosh_12", "woosh_13", "woosh_14",
        "woosh_15", "woosh_16", "woosh_17", "woosh_18", "woosh_19", "woosh_20", "woosh_21",
        "woosh_22", "woosh_23", "woosh_24",
    ],
    thumps: takes![
        "thump_1", "thump_2", "thump_3", "thump_4", "thump_5", "thump_6", "thump_7", "thump_8",
    ],
    steel: takes!["steel_1", "steel_2", "steel_3", "steel_4", "steel_5"],
    zaps: takes!["zap_1", "zap_2", "zap_3", "zap_4", "zap_5", "zap_6", "zap_7", "zap_8"],
    shots: takes!["shot_1", "shot_2", "shot_3", "shot_4", "shot_5"],
    blasts: takes!["blast_1", "blast_2", "blast_3", "blast_4"],
    booms: takes!["boom_1", "boom_2", "boom_3"],
    fields: takes!["field_1", "field_2", "field_3", "field_4", "field_5"],
    springs: takes!["spring_1", "spring_2", "spring_3"],
    blips: takes!["blip_1", "blip_2"],
    taps: takes!["tap_1", "tap_2", "tap_3", "tap_4", "tap_5"],
    clinks: takes!["clink_1", "clink_2", "clink_3", "clink_4", "clink_5"],
});

pub fn all() -> &'static Recordings {
    &ALL
}

/// Any of them.
pub fn one_of(takes: &'static [Take], dice: &mut Noise) -> &'static Take {
    &takes[pick(takes.len(), dice)]
}

fn pick(count: usize, dice: &mut Noise) -> usize {
    ((dice.share() * count as f32) as usize).min(count - 1)
}

/// Plays a take once. How fast may change all the time.
#[derive(Clone)]
pub struct Reader {
    take: &'static Take,
    at: f64,
}

impl Reader {
    pub fn new(take: &'static Take) -> Self {
        Reader { take, at: 0.0 }
    }

    /// Begins somewhere in it, but not in its last two seconds.
    pub fn anywhere(take: &'static Take, dice: &mut Noise) -> Self {
        let room = (take.seconds() - 2.0).max(0.0) * f64::from(SECOND) * take.step;
        Reader { take, at: room * f64::from(dice.share()) }
    }

    /// Begins so that its loudest moment comes in this many seconds.
    pub fn before_its_peak(take: &'static Take, seconds: f32, speed: f32) -> Self {
        Reader { take, at: take.peak - f64::from(seconds * SECOND * speed) * take.step }
    }

    /// The next number. A speed of 2 is an octave higher, and half as long.
    pub fn next(&mut self, speed: f32) -> f32 {
        let value = Take::at(&self.take.values, self.at);
        self.at += f64::from(speed) * self.take.step;
        value
    }

    /// How loud the take is around here, from 0 to 1.
    pub fn shape(&self) -> f32 {
        Take::at(&self.take.shape, self.at)
    }

    /// How many of its own seconds it is until its loudest moment. Below 0 that's over.
    pub fn until_its_peak(&self) -> f32 {
        ((self.take.peak - self.at) / self.take.step) as f32 / SECOND
    }

    pub fn is_over(&self) -> bool {
        self.at >= self.take.values.len() as f64
    }
}

/// How long a recording goes on in one place, in seconds, and how long it takes to get
/// to another one.
const STAYS: (f32, f32) = (1.2, 3.5);
const MOVES: f32 = 0.30;

/// Plays a recording without an end. Every few seconds it goes to another place in it, so
/// it never comes around like a loop does.
pub struct Endless {
    now: Reader,
    next: Reader,
    /// Seconds until it's at the other place.
    left: f32,
}

impl Endless {
    pub fn new(take: &'static Take, dice: &mut Noise) -> Self {
        let left = MOVES + STAYS.1 * dice.share();
        Endless { now: Reader::anywhere(take, dice), next: Reader::anywhere(take, dice), left }
    }

    pub fn next(&mut self, speed: f32, dice: &mut Noise) -> f32 {
        self.left -= 1.0 / SECOND;
        if self.left <= 0.0 || self.now.is_over() {
            self.now = std::mem::replace(&mut self.next, Reader::anywhere(self.now.take, dice));
            self.left = MOVES + STAYS.0 + (STAYS.1 - STAYS.0) * dice.share();
        }
        let now = self.now.next(speed);
        if self.left >= MOVES {
            return now;
        }
        // Equal power, because the two places have nothing to do with each other.
        let angle = self.left / MOVES * std::f32::consts::FRAC_PI_2;
        now * angle.sin() + self.next.next(speed) * angle.cos()
    }
}

/// Draws one after the other at random, but none that was there just before.
#[derive(Default)]
pub struct Deck {
    last: Vec<usize>,
}

impl Deck {
    pub fn draw(&mut self, takes: &'static [Take], dice: &mut Noise) -> &'static Take {
        let mut card = pick(takes.len(), dice);
        while self.last.contains(&card) {
            card = (card + 1) % takes.len();
        }
        self.last.push(card);
        // A third of them has to wait.
        if self.last.len() > takes.len() / 3 {
            self.last.remove(0);
        }
        &takes[card]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recording_can_be_read_and_the_list_names_them_all() {
        let all = all();
        let kinds = [
            &all.motors,
            &all.buzz,
            &all.wooshes,
            &all.thumps,
            &all.steel,
            &all.zaps,
            &all.shots,
            &all.blasts,
            &all.booms,
            &all.fields,
            &all.springs,
            &all.blips,
            &all.taps,
            &all.clinks,
        ];
        let count: usize = kinds.iter().map(|kind| kind.len()).sum();
        let list = include_str!("../recordings/SOURCES.md");
        let files = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/recordings")).unwrap();
        let names: Vec<String> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".wav"))
            .collect();
        assert_eq!(names.len(), count);
        for name in names {
            assert!(list.contains(name.trim_end_matches(".wav")), "{name} has no source");
        }
        for take in kinds.into_iter().flatten() {
            assert!(take.seconds() > 0.1 && take.values.iter().all(|value| value.is_finite()));
        }
    }

    #[test]
    fn the_same_take_never_comes_twice_in_a_row() {
        let (mut deck, mut dice) = (Deck::default(), Noise::new(5));
        let wooshes = &all().wooshes;
        let mut last: Vec<*const Take> = Vec::new();
        for _ in 0..500 {
            let take = std::ptr::from_ref(deck.draw(wooshes, &mut dice));
            assert!(!last.iter().rev().take(7).any(|it| *it == take));
            last.push(take);
        }
        last.sort();
        last.dedup();
        assert_eq!(last.len(), wooshes.len(), "some are never played");
    }

    #[test]
    fn it_goes_on_for_as_long_as_it_has_to() {
        let mut dice = Noise::new(2);
        let mut hum = Endless::new(&all().motors[0], &mut dice);
        for second in 0..60 {
            let made: Vec<f32> = (0..48_000).map(|_| hum.next(1.4, &mut dice)).collect();
            let loud = loudest(&made) / LEVEL;
            assert!((0.5..2.0).contains(&loud), "{loud} in second {second}");
        }
    }
}
