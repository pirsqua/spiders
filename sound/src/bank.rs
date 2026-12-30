//! What every sound is made of.
//!
//! Everything that has a note is in one key, A minor, and the four seats have
//! four notes that make a chord. So when all of it happens at once, it's
//! still in tune. Every family has its own place between deep and high: a
//! knockout below, webs and jumps in the middle, steel on top.

use crate::SECOND;
use crate::loudness::loudest;
use crate::synth::{Filter, Noise, Turn, drive, fade, render, slide, string, swell};
use sim::SoundFeel;

/// A3. All other notes are counted from here, in half steps.
const A: f32 = 220.0;

/// The notes of the seats, in half steps: A, C, E and G. More players start again
/// from the first one.
pub const SEATS: [f32; 4] = [0.0, 3.0, 7.0, 10.0];

pub fn note(half_steps: f32) -> f32 {
    A * 2.0_f32.powf(half_steps / 12.0)
}

/// The three swords, in the order of their length.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Sword {
    Short,
    Regular,
    Long,
}

impl Sword {
    pub const ALL: [Sword; 3] = [Sword::Short, Sword::Regular, Sword::Long];

    /// By its name in the feel file. One that nobody knows sounds like the regular.
    pub fn named(name: &str) -> Self {
        match name {
            "short" => Sword::Short,
            "long" => Sword::Long,
            _ => Sword::Regular,
        }
    }

    /// The note its steel rings with. The longer, the deeper.
    fn ring(self) -> f32 {
        match self {
            Sword::Short => note(31.0),
            Sword::Regular => note(24.0),
            Sword::Long => note(15.0),
        }
    }
}

/// Everything that can be played.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    WebSticks,
    WebMisses,
    WebLetsGo,
    Jump,
    Land,
    /// A leap is charged all the way.
    Charged,
    Leap,
    /// Two blades meet. Both ring, each in its own way.
    Clash,
    Ring(Sword),
    /// Blades that are locked and scrape along each other.
    Scrape,
    Hit,
    Knockout,
    /// Out of the map, with nobody to blame.
    FallsOut,
    Ready,
    Go,
    RoundWon,
    NobodyWins,
    MatchWon,
    Firework,
    MenuMove,
    MenuChoose,
    MenuBack,
    Join,
    /// Somebody touches lava.
    Hiss,
    /// Somebody stayed in it.
    Burnt,
    /// Lava that's left alone.
    Bubble,
}

impl Sound {
    pub const ALL: [Sound; 28] = [
        Sound::WebSticks,
        Sound::WebMisses,
        Sound::WebLetsGo,
        Sound::Jump,
        Sound::Land,
        Sound::Charged,
        Sound::Leap,
        Sound::Clash,
        Sound::Ring(Sword::Short),
        Sound::Ring(Sword::Regular),
        Sound::Ring(Sword::Long),
        Sound::Scrape,
        Sound::Hit,
        Sound::Knockout,
        Sound::FallsOut,
        Sound::Ready,
        Sound::Go,
        Sound::RoundWon,
        Sound::NobodyWins,
        Sound::MatchWon,
        Sound::Firework,
        Sound::MenuMove,
        Sound::MenuChoose,
        Sound::MenuBack,
        Sound::Join,
        // New ones go to the end, because the place decides about the noise.
        Sound::Hiss,
        Sound::Burnt,
        Sound::Bubble,
    ];

    /// How loud it is next to the others at its hardest, in decibels, from the
    /// feel file.
    pub fn level(self, feel: &SoundFeel) -> f32 {
        match self {
            Sound::WebSticks => feel.web,
            Sound::WebMisses => feel.web_miss,
            Sound::WebLetsGo => feel.web_release,
            Sound::Jump => feel.jump,
            Sound::Land => feel.land,
            Sound::Charged => feel.charged,
            Sound::Leap => feel.leap,
            Sound::Clash => feel.clash,
            Sound::Ring(_) => feel.ring,
            Sound::Scrape => feel.scrape,
            Sound::Hit => feel.hit,
            Sound::Knockout => feel.knockout,
            Sound::FallsOut => feel.fall,
            Sound::Ready => feel.ready,
            Sound::Go => feel.go,
            Sound::RoundWon => feel.round_won,
            Sound::NobodyWins => feel.nobody_wins,
            Sound::MatchWon => feel.match_won,
            Sound::Firework => feel.firework,
            // Moving happens all the time, so it's softer than picking.
            Sound::MenuMove => feel.menu - 4.0,
            Sound::MenuChoose | Sound::MenuBack => feel.menu,
            Sound::Join => feel.join,
            Sound::Hiss => feel.hiss,
            Sound::Burnt => feel.burnt,
            Sound::Bubble => feel.bubbles,
        }
    }

    /// Whether it belongs to the menu, and not to the fight behind it.
    pub fn is_menu(self) -> bool {
        matches!(self, Sound::MenuMove | Sound::MenuChoose | Sound::MenuBack | Sound::Join)
    }

    /// Whether it sounds different when it happens hard than when it's soft.
    /// Otherwise it's made only once.
    fn has_strengths(self) -> bool {
        matches!(self, Sound::WebSticks | Sound::Land | Sound::Leap | Sound::Clash | Sound::Ring(_))
    }

    /// Whether it has a note. Those are never bent, or they'd be out of tune.
    pub fn has_note(self) -> bool {
        !matches!(
            self,
            Sound::WebMisses
                | Sound::Jump
                | Sound::Land
                | Sound::Clash
                | Sound::Scrape
                | Sound::Hit
                | Sound::Firework
                | Sound::Hiss
                | Sound::Burnt
                | Sound::Bubble
        )
    }

    fn make(self, hard: f32, seed: u32) -> Vec<f32> {
        let noise = Noise::new(seed);
        match self {
            Sound::WebSticks => web_sticks(noise, hard),
            Sound::WebMisses => web_misses(noise),
            Sound::WebLetsGo => web_lets_go(),
            Sound::Jump => jump(noise),
            Sound::Land => land(noise, hard),
            Sound::Charged => charged(),
            Sound::Leap => leap(noise, hard),
            Sound::Clash => clash(noise, hard),
            Sound::Ring(sword) => ring(noise, sword, hard),
            Sound::Scrape => scrape(noise),
            Sound::Hit => hit(noise),
            Sound::Knockout => knockout(noise),
            Sound::FallsOut => falls_out(noise),
            Sound::Ready => stab(&[(0.0, 0.0)], 0.22, 0.9),
            Sound::Go => stab(&[(0.0, 12.0), (0.0, 19.0), (0.0, 0.0)], 0.32, 0.8),
            Sound::RoundWon => {
                stab(&[(0.0, 12.0), (0.09, 15.0), (0.18, 19.0), (0.27, 24.0)], 0.75, 0.7)
            }
            Sound::NobodyWins => stab(&[(0.0, 7.0), (0.22, 5.0), (0.44, 0.0)], 0.95, 0.25),
            Sound::MatchWon => match_won(),
            Sound::Firework => firework(noise),
            Sound::MenuMove => stab(&[(0.0, 24.0)], 0.05, 0.1),
            Sound::MenuChoose => stab(&[(0.0, 19.0), (0.05, 24.0)], 0.16, 0.4),
            Sound::MenuBack => stab(&[(0.0, 19.0), (0.05, 12.0)], 0.16, 0.2),
            Sound::Join => stab(&[(0.0, 0.0), (0.06, 12.0), (0.12, 24.0)], 0.40, 0.6),
            Sound::Hiss => hiss(noise),
            Sound::Burnt => burnt(noise),
            Sound::Bubble => bubble(noise),
        }
    }
}

/// Hits a wall and pulls tight: a tick, and a string that's plucked. Its note
/// comes from the seat, and a short web is higher and brighter.
fn web_sticks(mut noise: Noise, hard: f32) -> Vec<f32> {
    let (mut air, mut tick, mut turn) = (Filter::default(), Filter::default(), Turn::default());
    render(0.30, |t| {
        let zip =
            air.next(noise.value(), slide(5200.0, 1300.0, t, 0.018), 2.0).band * fade(t, 0.016);
        let tick = tick.next(noise.value(), 2600.0, 0.7).high * fade(t, 0.003);
        // A rope that gets tight is too high for a moment.
        let pitch = note(12.0) * (1.0 + 0.10 * fade(t, 0.016));
        let pluck = string(turn.at(pitch), t, 0.07 + 0.03 * hard, 0.35 + 0.35 * hard);
        0.8 * zip + 0.5 * tick + 0.55 * pluck * swell(t, 0.002)
    })
}

/// Only air, and it goes down, because nothing was there.
fn web_misses(mut noise: Noise) -> Vec<f32> {
    let mut air = Filter::default();
    render(0.20, |t| {
        let wind = air.next(noise.value(), slide(3600.0, 600.0, t, 0.07), 2.5).band;
        wind * swell(t, 0.008) * fade(t, 0.055)
    })
}

/// A small loose string. It happens after every web, so it's hardly there.
fn web_lets_go() -> Vec<f32> {
    let mut turn = Turn::default();
    render(0.11, |t| {
        let pitch = note(24.0) * (1.0 - 0.18 * swell(t, 0.09));
        string(turn.at(pitch), t, 0.026, 0.12) * swell(t, 0.003)
    })
}

/// A quick step up, with a puff of air.
fn jump(mut noise: Noise) -> Vec<f32> {
    let (mut air, mut turn) = (Filter::default(), Turn::default());
    render(0.14, |t| {
        let phase = turn.at(slide(190.0, 560.0, t, 0.05));
        let tone = (phase.sin() + 0.25 * (2.0 * phase).sin()) * fade(t, 0.038);
        let puff = air.next(noise.value(), 1100.0, 0.8).band * fade(t, 0.025);
        (0.8 * tone + 0.5 * puff) * swell(t, 0.003)
    })
}

/// Eight feet on rock. From a soft tap to a thud with some grit. Most of it lies
/// in the middle, or a small loudspeaker would swallow it.
fn land(mut noise: Noise, hard: f32) -> Vec<f32> {
    let (mut dust, mut grit, mut turn) = (Filter::default(), Filter::default(), Turn::default());
    render(0.11 + 0.14 * hard, |t| {
        let phase = turn.at(slide(520.0 - 60.0 * hard, 150.0 - 40.0 * hard, t, 0.016));
        let thud = drive(phase.sin() * fade(t, 0.020 + 0.022 * hard), 2.0 + 2.5 * hard);
        let dust = dust.next(noise.value(), 620.0 + 380.0 * hard, 1.0).band;
        let grit = grit.next(noise.value(), 2600.0, 1.0).band * hard * fade(t, 0.016);
        0.45 * thud + 1.5 * dust * fade(t, 0.016 + 0.030 * hard) + 0.9 * grit
    })
}

fn charged() -> Vec<f32> {
    let mut turn = Turn::default();
    render(0.12, |t| string(turn.at(note(31.0)), t, 0.035, 0.05) * swell(t, 0.002))
}

/// The blade snaps out and throws its owner forward: a crack, a gust that opens
/// up, and a note that drops by a fifth.
fn leap(mut noise: Noise, hard: f32) -> Vec<f32> {
    let (mut gust, mut tone, mut turn) = (Filter::default(), Filter::default(), Turn::default());
    let long = 0.05 + 0.06 * hard;
    render(0.20 + 0.18 * hard, |t| {
        let open = 700.0 + 2600.0 * hard * swell(t, 0.03) * fade(t - 0.03, 0.10).max(0.15);
        let gust = gust.next(noise.value(), open, 1.1).band * fade(t, long);
        let phase = turn.at(slide(note(7.0), note(0.0), t, 0.05));
        let buzz = (1..=8).map(|n| (phase * n as f32).sin() / n as f32).sum::<f32>();
        let buzz = tone.next(buzz, 500.0 + 2000.0 * hard * fade(t, 0.05), 1.2).low;
        (gust + 0.55 * buzz * fade(t, long)) * swell(t, 0.002)
    })
}

/// The blow itself, without the ringing: hard, dry and over at once. The harder,
/// the brighter.
fn clash(mut noise: Noise, hard: f32) -> Vec<f32> {
    let (mut spark, mut knock, mut turn) = (Filter::default(), Filter::default(), Turn::default());
    render(0.08 + 0.12 * hard, |t| {
        let spark = spark.next(noise.value(), 3000.0, 0.7).high * fade(t, 0.004 + 0.018 * hard);
        let knock = knock.next(noise.value(), 1300.0, 1.2).band * fade(t, 0.010 + 0.012 * hard);
        let deep = turn.at(slide(600.0, 210.0, t, 0.014)).sin() * fade(t, 0.022);
        let sum = (0.5 + 0.7 * hard) * spark + 1.2 * knock + (0.25 + 0.25 * hard) * deep;
        drive(sum, 1.0 + hard)
    })
}

/// How the tones of a metal bar lie above its lowest one. It isn't a scale, and
/// that's why it sounds like metal.
const STEEL: [(f32, f32, f32); 6] = [
    // How high, how loud, and how long it lasts.
    (1.0, 1.0, 1.0),
    (1.504, 0.35, 0.8),
    (2.756, 0.75, 0.55),
    (4.07, 0.30, 0.40),
    (5.404, 0.45, 0.30),
    (8.933, 0.25, 0.18),
];

/// A blade that rings after a blow. Two of the same tone, a little apart, beat
/// against each other, and that makes it shimmer.
fn ring(mut noise: Noise, sword: Sword, hard: f32) -> Vec<f32> {
    let life = match sword {
        Sword::Short => 0.09,
        Sword::Regular => 0.13,
        Sword::Long => 0.20,
    } * (0.45 + 0.55 * hard);
    let tones: Vec<_> = STEEL
        .iter()
        .map(|(high, loud, long)| {
            // A harder blow wakes up the high tones.
            let loud = loud * (0.25 + 0.75 * hard).powf((high - 1.0) * 0.45);
            (sword.ring() * high, loud, life * long, noise.share())
        })
        .filter(|(pitch, ..)| *pitch < SECOND * 0.4)
        .collect();
    render(life * 5.0, |t| {
        let tone = |(pitch, loud, life, start): &(f32, f32, f32, f32)| {
            let turn = std::f32::consts::TAU * (pitch * t + start);
            let other = std::f32::consts::TAU * (pitch * 1.004 * t + start * 0.7);
            loud * (turn.sin() + 0.6 * other.sin()) * fade(t, *life)
        };
        tones.iter().map(tone).sum::<f32>() * swell(t, 0.0015)
    })
}

/// Quick little teeth, because it comes 7 times a second.
fn scrape(mut noise: Noise) -> Vec<f32> {
    let mut steel = Filter::default();
    render(0.09, |t| {
        let teeth = 0.6 + 0.4 * (t * 190.0 * std::f32::consts::TAU).sin();
        steel.next(noise.value(), 4300.0, 3.0).band * teeth * swell(t, 0.004) * fade(t, 0.024)
    })
}

/// A blade that gets through: a zap that falls through the middle, on top of
/// something that tears.
fn hit(mut noise: Noise) -> Vec<f32> {
    let (mut tear, mut turn, mut other) = (Filter::default(), Turn::default(), Turn::default());
    render(0.22, |t| {
        let pitch = slide(2100.0, 160.0, t, 0.030);
        let wobble = other.at(pitch * 1.41).sin() * 2.6 * fade(t, 0.05);
        let zap = (turn.at(pitch) + wobble).sin() * fade(t, 0.050);
        let tear = tear.next(noise.value(), slide(3800.0, 900.0, t, 0.04), 1.2).band;
        drive(0.9 * zap + 1.1 * tear * fade(t, 0.035), 2.2)
    })
}

/// Small sparks that jump at random, fewer and fewer of them.
struct Crackle {
    noise: Noise,
    filter: Filter,
    pulse: f32,
    pitch: f32,
}

impl Crackle {
    fn new(noise: Noise) -> Self {
        Crackle { noise, filter: Filter::default(), pulse: 0.0, pitch: 3000.0 }
    }

    /// `often` is how many sparks there are in a second.
    fn next(&mut self, often: f32) -> f32 {
        if self.noise.share() < often / SECOND {
            self.pulse = 0.4 + 0.6 * self.noise.share();
            self.pitch = 1800.0 + 4200.0 * self.noise.share();
        }
        self.pulse *= 1.0 - 1.0 / (0.0025 * SECOND);
        self.filter.next(self.noise.value() * self.pulse, self.pitch, 2.0).band
    }
}

/// The one big moment. A crack, a boom that drops, a cloud that closes, a chord
/// whose power goes out, and sparks at the end.
fn knockout(noise: Noise) -> Vec<f32> {
    let mut cloud_noise = noise.clone();
    let mut crackle = Crackle::new(noise);
    let (mut crack, mut cloud, mut dark) =
        (Filter::default(), Filter::default(), Filter::default());
    let (mut deep, mut low, mut fifth) = (Turn::default(), Turn::default(), Turn::default());
    render(1.35, |t| {
        let air = cloud_noise.value();
        let crack = crack.next(air, 1800.0, 0.7).high * fade(t, 0.007);
        // Pushed hard, so that a small loudspeaker has something to play too.
        let boom = deep.at(slide(210.0, 44.0, t, 0.075)).sin() * fade(t, 0.26);
        let boom = drive(boom, 3.2);
        let cloud = cloud.next(air, slide(5200.0, 260.0, t, 0.12), 0.8).low * fade(t, 0.17);
        // Both notes sink by an octave, like a machine that's switched off.
        let sink = 0.5 + 0.5 * fade(t, 0.35);
        let saw = |turn: f32| (1..=10).map(|n| (turn * n as f32).sin() / n as f32).sum::<f32>();
        let power = saw(low.at(note(0.0) * sink)) + 0.8 * saw(fifth.at(note(7.0) * 1.003 * sink));
        let power = dark.next(power, slide(3000.0, 220.0, t, 0.22), 1.3).low * fade(t, 0.30);
        let sparks = crackle.next(150.0 * fade(t, 0.35)) * swell(t, 0.08);
        0.9 * crack + 0.70 * boom + 1.7 * cloud + 0.45 * power + 1.6 * sparks
    })
}

/// A long way down, and a small thud far below.
fn falls_out(mut noise: Noise) -> Vec<f32> {
    let (mut turn, mut dark, mut deep) = (Turn::default(), Filter::default(), Turn::default());
    render(1.0, |t| {
        let phase = turn.at(slide(note(19.0), note(-12.0), t, 0.24));
        let tone = (phase.sin() + 0.4 * (2.0 * phase).sin() + 0.2 * (3.0 * phase).sin())
            * swell(t, 0.01)
            * (1.0 - swell(t - 0.15, 0.45));
        let after = t - 0.62;
        let thud = drive(deep.at(slide(150.0, 55.0, after, 0.04)).sin() * fade(after, 0.10), 2.5);
        let dust = dark.next(noise.value(), 500.0, 0.7).low * fade(after, 0.07);
        0.8 * tone + 0.35 * thud + 0.5 * dust
    })
}

/// Something cold in something very hot: a short dull splash, and steam that gets
/// thinner, with fat that spits in it.
fn hiss(noise: Noise) -> Vec<f32> {
    let mut steam_noise = noise.clone();
    let mut spit = Crackle::new(noise);
    let (mut steam, mut soft, mut deep) = (Filter::default(), Filter::default(), Turn::default());
    render(0.62, |t| {
        let air = steam_noise.value();
        let steam = steam.next(air, slide(2600.0, 6800.0, t, 0.20), 0.7).high;
        let steam = steam * swell(t, 0.012) * (0.75 * fade(t, 0.13) + 0.25 * fade(t, 0.30));
        let splash = soft.next(air, slide(900.0, 240.0, t, 0.05), 1.2).low * fade(t, 0.05);
        let gulp = deep.at(slide(230.0, 90.0, t, 0.05)).sin() * fade(t, 0.06);
        let spits = spit.next(120.0 * fade(t, 0.25)) * swell(t, 0.03);
        0.55 * steam + 1.1 * splash + 0.45 * gulp + 0.9 * spits
    })
}

/// A knockout in lava: the same boom as every knockout, but nothing cracks. It goes up
/// in one big breath of fire, and then it only hisses and spits.
fn burnt(noise: Noise) -> Vec<f32> {
    let mut fire_noise = noise.clone();
    let mut spit = Crackle::new(noise);
    let (mut fire, mut steam) = (Filter::default(), Filter::default());
    let (mut deep, mut low) = (Turn::default(), Turn::default());
    render(1.45, |t| {
        let air = fire_noise.value();
        let boom = drive(deep.at(slide(165.0, 40.0, t, 0.10)).sin() * fade(t, 0.32), 3.0);
        let breath = swell(t, 0.05) * fade(t, 0.24);
        let fire = fire.next(air, slide(700.0, 3600.0, t, 0.09).min(3400.0), 0.9).low * breath;
        let turn = low.at(note(-5.0) * (0.6 + 0.4 * fade(t, 0.5)));
        let growl = (1..=8).map(|n| (turn * n as f32).sin() / n as f32).sum::<f32>();
        let growl = growl * swell(t, 0.02) * fade(t, 0.28);
        let steam = steam.next(air, 5200.0, 0.7).high * swell(t, 0.12) * fade(t, 0.42);
        let spits = spit.next(170.0 * fade(t, 0.5)) * swell(t, 0.10);
        0.34 * boom + 2.6 * fire + 0.55 * growl + 0.60 * steam + 2.2 * spits
    })
}

/// One thick bubble: it swells, bursts, and the hole closes with a low note that
/// jumps up. Each twin is another size.
fn bubble(mut noise: Noise) -> Vec<f32> {
    let size = noise.share();
    let (mut turn, mut dark) = (Turn::default(), Filter::default());
    let low = 170.0 + 150.0 * (1.0 - size);
    render(0.24, |t| {
        let pitch = low * (1.0 + 1.5 * (t / 0.10).min(1.0).powi(2));
        let tone = drive(turn.at(pitch).sin(), 2.0) * swell(t, 0.02) * fade(t, 0.045 + 0.02 * size);
        let skin = dark.next(noise.value(), 700.0, 0.8).low * swell(t, 0.004) * fade(t, 0.02);
        tone + 0.25 * skin
    })
}

/// Short notes from an old machine: a square and a saw through a filter that
/// closes. Each one has a time and a note. The last one rings the longest.
fn stab(notes: &[(f32, f32)], seconds: f32, bright: f32) -> Vec<f32> {
    let mut voices: Vec<_> =
        notes.iter().map(|_| (Turn::default(), Turn::default(), Filter::default())).collect();
    render(seconds, |t| {
        let mut sum = 0.0;
        for ((start, half_steps), (one, two, filter)) in notes.iter().zip(&mut voices) {
            let t = t - start;
            if t < 0.0 {
                continue;
            }
            let pitch = note(*half_steps);
            let (a, b) = (one.at(pitch), two.at(pitch * 1.006));
            // Only as many overtones as fit, so nothing folds back down.
            let most = ((SECOND * 0.4 / pitch) as u32).min(14);
            let square = |turn: f32| {
                (1..=most).step_by(2).map(|n| (turn * n as f32).sin() / n as f32).sum::<f32>()
            };
            let saw =
                |turn: f32| (1..=most).map(|n| (turn * n as f32).sin() / n as f32).sum::<f32>();
            let left = (seconds - start) / 4.5;
            let open = pitch * (1.2 + 9.0 * bright * fade(t, left * 0.45));
            let tone = filter.next(square(a) + 0.7 * saw(b), open.min(14000.0), 1.1).low;
            sum += tone * swell(t, 0.004) * fade(t, left);
        }
        sum
    })
}

/// The longest one: a small tune of its own that climbs, and a chord to end on.
fn match_won() -> Vec<f32> {
    let tune = [(0.0, 12.0), (0.14, 19.0), (0.28, 17.0), (0.42, 22.0), (0.62, 24.0)];
    let chord = [(0.62, 0.0), (0.62, 7.0), (0.62, 15.0), (0.62, 19.0)];
    let mut sound = stab(&tune, 1.9, 0.7);
    for (value, more) in sound.iter_mut().zip(stab(&chord, 1.9, 0.35)) {
        *value += 0.45 * more;
    }
    sound
}

/// Far away: a dull pop, then a crackle that rains down.
fn firework(noise: Noise) -> Vec<f32> {
    let mut air = noise.clone();
    let mut crackle = Crackle::new(noise);
    let (mut pop, mut turn) = (Filter::default(), Turn::default());
    render(0.85, |t| {
        let boom = turn.at(slide(240.0, 80.0, t, 0.03)).sin() * fade(t, 0.06);
        let pop = pop.next(air.value(), slide(2600.0, 400.0, t, 0.03), 0.8).low * fade(t, 0.06);
        let rain = crackle.next(260.0 * fade(t - 0.10, 0.20)) * swell(t - 0.06, 0.08);
        0.35 * boom + 1.1 * pop + 1.7 * rain
    })
}

/// How hard, for the versions that a sound is made in.
const STRENGTHS: [f32; 4] = [0.1, 0.4, 0.7, 1.0];
/// Each of those comes in a few that aren't quite the same, because the very same
/// sound twice in a row is what gives a machine away.
const TWINS: u32 = 3;

struct Family {
    /// By strength, and then the twins.
    versions: Vec<Vec<Vec<f32>>>,
}

/// All sounds, ready to be played.
pub struct Bank {
    families: Vec<Family>,
}

/// How loud everything in the bank is. The mixer makes it louder or softer.
pub const REFERENCE: f32 = 0.30;

impl Bank {
    pub fn new() -> Self {
        Bank { families: Sound::ALL.iter().enumerate().map(|(i, it)| family(i, *it)).collect() }
    }

    /// The version that fits, from 0 (as soft as it gets) to 1. `twin` is any
    /// number.
    pub fn get(&self, sound: Sound, hard: f32, twin: u32) -> &[f32] {
        let place = Sound::ALL.iter().position(|it| *it == sound).unwrap_or(0);
        let versions = &self.families[place].versions;
        let last = (versions.len() - 1) as f32;
        let twins = &versions[(hard.clamp(0.0, 1.0) * last).round() as usize];
        &twins[twin as usize % twins.len()]
    }
}

impl Default for Bank {
    fn default() -> Self {
        Self::new()
    }
}

fn family(place: usize, sound: Sound) -> Family {
    let strengths = if sound.has_strengths() { &STRENGTHS[..] } else { &STRENGTHS[3..] };
    let twins = if sound.has_note() && !matches!(sound, Sound::Knockout) { 1 } else { TWINS };
    let versions = strengths.iter().map(|hard| {
        let make = |twin| {
            let mut made = sound.make(*hard, 1 + place as u32 * 100 + twin * 7);
            // All as loud as each other. The feel file and the strength decide the
            // rest, when it's played.
            let by = REFERENCE / loudest(&made).max(1.0e-6);
            made.iter_mut().for_each(|value| *value *= by);
            made
        };
        (0..twins).map(make).collect()
    });
    Family { versions: versions.collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::{Mixer, Order, Play};
    use std::sync::Arc;

    #[test]
    fn every_sound_is_heard_and_ends_softly() {
        let bank = Bank::new();
        for sound in Sound::ALL {
            for hard in STRENGTHS {
                let made = bank.get(sound, hard, 0);
                assert!(made.iter().all(|value| value.is_finite()), "{sound:?}");
                let loud = loudest(made) / REFERENCE;
                assert!((loud - 1.0).abs() < 0.01, "{sound:?} at {hard} is {loud}");
                assert!(made.last().unwrap().abs() < 0.001, "{sound:?} ends with a click");
            }
        }
    }

    #[test]
    fn everything_at_once_stays_under_the_limit() {
        let mut mixer = Mixer::new(Arc::new(Bank::new()));
        for sound in Sound::ALL.into_iter().chain(Sound::ALL) {
            mixer.obey(Order::Play(Play::new(sound)));
        }
        let most =
            (0..48_000).flat_map(|_| mixer.both()).fold(0.0, |most: f32, it| most.max(it.abs()));
        assert!((0.5..0.85).contains(&most), "{most}");
    }

    /// The loudest tenth of a second of this, with one value changed.
    fn loudness(sound: Sound, change: impl Fn(&mut SoundFeel), volume: f32) -> f32 {
        let mut feel = SoundFeel { wind: -60.0, ..SoundFeel::default() };
        change(&mut feel);
        let mut mixer = Mixer::new(Arc::new(Bank::new()));
        mixer.obey(Order::Tune(feel));
        mixer.obey(Order::Volume(volume));
        // The volume glides to where it should be.
        (0..24_000).for_each(|_| _ = mixer.both());
        mixer.obey(Order::Play(Play::new(sound)));
        loudest(&(0..9600).map(|_| mixer.both()[0]).collect::<Vec<_>>())
    }

    #[test]
    fn the_feel_file_and_the_volume_count() {
        let normal = loudness(Sound::Jump, |_| {}, 1.0);
        let louder = loudness(Sound::Jump, |feel| feel.jump += 6.0, 1.0);
        assert!((louder / normal - 1.995).abs() < 0.05, "{}", louder / normal);
        let softer = loudness(Sound::Jump, |_| {}, 0.25);
        assert!((softer / normal - 0.25).abs() < 0.01, "{}", softer / normal);
        assert_eq!(loudness(Sound::Jump, |feel| feel.jump = -60.0, 1.0), 0.0);
        assert_eq!(loudness(Sound::Knockout, |_| {}, 0.0), 0.0);
    }

    #[test]
    fn slow_motion_is_softer_and_lower_and_the_menu_stays() {
        // How often the wave crosses the middle in the first tenth of a second, and
        // how loud it is.
        let play = |sound: Sound, slow: Option<f32>| {
            let mut mixer = Mixer::new(Arc::new(Bank::new()));
            mixer.obey(Order::Tune(SoundFeel { wind: -60.0, ..SoundFeel::default() }));
            mixer.obey(Order::Slow(slow));
            mixer.obey(Order::Play(Play::new(sound)));
            let made: Vec<f32> = (0..9600).map(|_| mixer.both()[0]).collect();
            let crossings = made.windows(2).filter(|two| two[0] * two[1] < 0.0).count();
            (loudest(&made), crossings)
        };
        for sound in [Sound::Ring(Sword::Regular), Sound::WebSticks] {
            let ((loud, high), (soft, low)) = (play(sound, None), play(sound, Some(-8.0)));
            assert!(
                soft < loud * 0.6 && low * 4 < high * 3,
                "{sound:?}: {loud} {soft} {high} {low}"
            );
        }
        assert_eq!(play(Sound::Knockout, Some(-60.0)).0, 0.0);
        assert_eq!(play(Sound::MenuMove, Some(-8.0)), play(Sound::MenuMove, None));
    }

    #[test]
    fn the_wind_is_there_but_far_below_everything() {
        let mut mixer = Mixer::new(Arc::new(Bank::new()));
        let wind: Vec<f32> = (0..48_000 * 20).map(|_| mixer.both()[0]).collect();
        let wind = loudest(&wind);
        let softest = loudness(Sound::WebLetsGo, |_| {}, 1.0);
        assert!(wind > 0.001 && wind < softest, "{wind} and {softest}");
    }

    #[test]
    fn silence_stays_silent() {
        let mut mixer = Mixer::new(Arc::new(Bank::new()));
        mixer.obey(Order::Tune(SoundFeel { wind: -60.0, ..SoundFeel::default() }));
        assert!((0..4800).all(|_| mixer.both() == [0.0, 0.0]));
    }
}
