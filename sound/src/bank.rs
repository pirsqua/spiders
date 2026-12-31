//! What every sound is made of.
//!
//! Everything that has a note is in one key, A minor, and the four seats have
//! four notes that make a chord. So when all of it happens at once, it's
//! still in tune. Every family has its own place between deep and high: a
//! knockout below, jumps in the middle, steel on top.

use crate::SECOND;
use crate::loudness::loudest;
use crate::synth::{Filter, Noise, Saw, Turn, drive, fade, render, slide, swell};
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
            Sword::Short => note(9.0),
            Sword::Regular => note(4.0),
            Sword::Long => note(-3.0),
        }
    }
}

/// Everything that can be played.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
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
    pub const ALL: [Sound; 25] = [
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
        matches!(self, Sound::Land | Sound::Leap | Sound::Clash | Sound::Ring(_))
    }

    /// Whether it has a note. Those are never bent, or they'd be out of tune.
    pub fn has_note(self) -> bool {
        !matches!(
            self,
            Sound::Jump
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
            Sound::Ready => stab(&[(0.0, -12.0), (0.0, -5.0)], 0.34, 0.5),
            Sound::Go => stab(&[(0.0, -12.0), (0.0, 0.0), (0.0, 7.0), (0.0, 12.0)], 0.60, 0.7),
            Sound::RoundWon => {
                stab(&[(0.0, 0.0), (0.09, 3.0), (0.18, 7.0), (0.27, 12.0), (0.27, 0.0)], 0.95, 0.6)
            }
            Sound::NobodyWins => stab(&[(0.0, -5.0), (0.22, -7.0), (0.44, -12.0)], 1.05, 0.3),
            Sound::MatchWon => match_won(),
            Sound::Firework => firework(noise),
            Sound::MenuMove => stab(&[(0.0, 7.0)], 0.08, 0.25),
            Sound::MenuChoose => stab(&[(0.0, 0.0), (0.06, 7.0), (0.06, 12.0)], 0.26, 0.4),
            Sound::MenuBack => stab(&[(0.0, 7.0), (0.06, 0.0)], 0.22, 0.25),
            Sound::Join => stab(&[(0.0, -12.0), (0.07, 0.0), (0.14, 7.0)], 0.55, 0.5),
            Sound::Hiss => hiss(noise),
            Sound::Burnt => burnt(noise),
            Sound::Bubble => bubble(noise),
        }
    }
}

/// Eight feet push off: a dull bump, and a puff of air that goes up.
fn jump(mut noise: Noise) -> Vec<f32> {
    let (mut air, mut dust, mut turn) = (Filter::default(), Filter::default(), Turn::default());
    render(0.17, |t| {
        let bump = turn.at(slide(130.0, 230.0, t, 0.05)).sin() * fade(t, 0.030);
        let hiss = noise.value();
        let puff = air.next(hiss, slide(380.0, 950.0, t, 0.05), 1.4).band * fade(t, 0.040);
        let dust = dust.next(hiss, 260.0, 0.8).low * fade(t, 0.022);
        (0.28 * drive(bump, 2.5) + 2.2 * puff + 1.2 * dust) * swell(t, 0.004)
    })
}

/// Eight feet on rock. From a soft tap to a heavy thud with some grit.
fn land(mut noise: Noise, hard: f32) -> Vec<f32> {
    let (mut dust, mut grit, mut turn) = (Filter::default(), Filter::default(), Turn::default());
    render(0.14 + 0.18 * hard, |t| {
        let phase = turn.at(slide(300.0, 135.0 - 35.0 * hard, t, 0.020));
        let thud = drive(phase.sin() * fade(t, 0.028 + 0.040 * hard), 2.0 + 3.0 * hard);
        let air = noise.value();
        let dust = dust.next(air, slide(900.0, 260.0, t, 0.03), 0.8).low;
        let grit = grit.next(air, 1900.0, 0.9).band * hard * fade(t, 0.020);
        let all = 0.14 * thud + 4.5 * dust * fade(t, 0.022 + 0.030 * hard) + 1.4 * grit;
        all * swell(t, 0.0015)
    })
}

/// A leap that's full: the hum locks in, with two soft low beats.
fn charged() -> Vec<f32> {
    let (mut one, mut two, mut dark) = (Saw::new(0.0), Saw::new(0.4), Filter::default());
    render(0.24, |t| {
        let beat = |at: f32| swell(t - at, 0.012) * fade(t - at - 0.012, 0.035);
        let beats = beat(0.0) + 0.8 * beat(0.085);
        let buzz = one.next(note(-5.0)) + 0.8 * two.next(note(2.0) + 1.5);
        dark.next(buzz, 260.0 + 900.0 * beats, 1.6).low * beats
    })
}

/// The blade snaps out and throws its owner forward: a punch, the hum torn open and
/// falling by an octave, and a gust behind it.
fn leap(mut noise: Noise, hard: f32) -> Vec<f32> {
    let (mut gust, mut mouth, mut dark) = (Filter::default(), Filter::default(), Filter::default());
    let (mut one, mut two, mut deep) = (Saw::new(0.0), Saw::new(0.3), Turn::default());
    let long = 0.07 + 0.09 * hard;
    render(0.28 + 0.27 * hard, |t| {
        let open = swell(t, 0.025) * fade(t - 0.025, long);
        let pitch = slide(note(3.0), note(-9.0), t, 0.09);
        let buzz = one.next(pitch) + 0.8 * two.next(pitch * 1.498 + 1.0);
        let body = dark.next(buzz, 220.0 + (700.0 + 1500.0 * hard) * open, 1.3).low;
        let vowel = mouth.next(buzz, 280.0 + 520.0 * open, 4.0).band;
        let punch = drive(deep.at(slide(240.0, 62.0, t, 0.030)).sin() * fade(t, 0.06), 2.5);
        let air = noise.value();
        let gust = gust.next(air, 450.0 + 1700.0 * hard * open, 1.0).band * open;
        let all = 0.8 * (body + 0.9 * vowel) * fade(t, 1.3 * long) + 0.6 * punch + 1.0 * gust;
        drive(all * swell(t, 0.002), 1.3)
    })
}

/// Two blades meet. A thump gives it weight, both hums tear and flutter, and sparks
/// sizzle on top. Between those two there's little on purpose: loud tones around a
/// thousand turns per second are what makes a blow sound like a tin can.
fn clash(noise: Noise, hard: f32) -> Vec<f32> {
    let mut air = noise.clone();
    let mut spit = Crackle::new(noise);
    let (mut spark, mut crack, mut dark, mut chest) =
        (Filter::default(), Filter::default(), Filter::default(), Filter::default());
    let (mut deep, mut flutter) = (Turn::default(), Turn::default());
    let (mut one, mut two) = (Saw::new(0.0), Saw::new(0.35));
    let long = 0.055 + 0.085 * hard;
    render(0.20 + 0.32 * hard, |t| {
        let hiss = air.value();
        let crack = crack.next(hiss, 1500.0, 0.6).low * fade(t, 0.005 + 0.004 * hard);
        let deep = deep.at(slide(420.0, 96.0, t, 0.026)).sin() * fade(t, 0.035 + 0.025 * hard);
        let thump = drive(deep, 2.0 + 2.0 * hard);
        // The two hums, a half step off, tear at each other.
        let shake = 0.62 + 0.38 * flutter.at(slide(58.0, 24.0, t, 0.12)).sin();
        let buzz = one.next(note(-12.0)) + one_off(&mut two);
        let torn = dark.next(buzz, slide(700.0 + 1500.0 * hard, 260.0, t, 0.07), 1.0).low;
        let torn = torn + 1.3 * chest.next(buzz, 330.0, 2.0).band;
        let torn = torn * shake * fade(t, long);
        let sizzle = spark.next(hiss, slide(5200.0, 3300.0, t, 0.10), 1.1).band;
        let sizzle = sizzle * (0.45 + 0.55 * shake) * fade(t, 0.35 * long + 0.05 * hard);
        let spits = spit.next(420.0 * hard * fade(t, 0.09));
        let all = 1.3 * crack + 0.42 * thump + 1.0 * torn;
        drive(all, 1.4 + 0.8 * hard) + (0.9 + 1.3 * hard) * sizzle + 2.4 * hard * spits
    })
}

/// The second hum in a clash: a fifth and a bit above the first.
fn one_off(saw: &mut Saw) -> f32 {
    0.9 * saw.next(note(-12.0) * 1.543)
}

/// How the tones of a heavy metal bar lie above its lowest one. It isn't a scale, and
/// that's why it sounds like metal. The high ones are weak and short, or it tinkles.
const STEEL: [(f32, f32, f32); 5] = [
    // How high, how loud, and how long it lasts.
    (0.5, 0.55, 1.1),
    (1.0, 1.0, 1.0),
    (1.504, 0.60, 0.8),
    (2.756, 0.22, 0.40),
    (4.07, 0.08, 0.25),
];

/// What stays in a blade after a blow. It's low, it flutters, and it's soon gone.
fn ring(mut noise: Noise, sword: Sword, hard: f32) -> Vec<f32> {
    let life = match sword {
        Sword::Short => 0.09,
        Sword::Regular => 0.13,
        Sword::Long => 0.18,
    } * (0.45 + 0.55 * hard);
    let tones: Vec<_> = STEEL
        .iter()
        .map(|(high, loud, long)| {
            // A harder blow wakes up the high tones.
            let loud = loud * (0.25 + 0.75 * hard).powf((high - 1.0) * 0.45);
            (sword.ring() * high, loud, life * long, noise.share())
        })
        .collect();
    let mut flutter = Turn::default();
    render(life * 5.0, |t| {
        let tone = |(pitch, loud, life, start): &(f32, f32, f32, f32)| {
            let turn = std::f32::consts::TAU * (pitch * t + start);
            let other = std::f32::consts::TAU * ((pitch * 1.006 + 1.5) * t + start * 0.7);
            loud * (turn.sin() + 0.8 * other.sin()) * fade(t, *life)
        };
        let shake = 0.7 + 0.3 * flutter.at(slide(34.0, 14.0, t, life)).sin();
        drive(tones.iter().map(tone).sum::<f32>() * shake * swell(t, 0.004), 1.5)
    })
}

/// Locked blades grind: a short angry buzz with a few sparks. It comes 7 times a
/// second, so it's short.
fn scrape(mut noise: Noise) -> Vec<f32> {
    let (mut steel, mut dark, mut teeth) = (Filter::default(), Filter::default(), Turn::default());
    let (mut one, mut two) = (Saw::new(noise.share()), Saw::new(noise.share()));
    render(0.15, |t| {
        let teeth = 0.55 + 0.45 * teeth.at(62.0).sin();
        let buzz = one.next(note(-12.0)) + one_off(&mut two);
        let grind = dark.next(buzz, 520.0, 1.8).band * fade(t, 0.05);
        let sparks = steel.next(noise.value(), 3600.0, 1.2).band * fade(t, 0.024);
        (1.5 * grind + 0.45 * sparks) * teeth * swell(t, 0.006)
    })
}

/// A blade that gets through: a punch in the chest, a zap that falls, and something
/// that tears.
fn hit(mut noise: Noise) -> Vec<f32> {
    let (mut tear, mut dark, mut deep) = (Filter::default(), Filter::default(), Turn::default());
    let (mut one, mut two, mut flutter) = (Saw::new(0.0), Saw::new(0.5), Turn::default());
    render(0.36, |t| {
        let punch = drive(deep.at(slide(340.0, 78.0, t, 0.030)).sin() * fade(t, 0.060), 3.0);
        let pitch = slide(520.0, 82.0, t, 0.045);
        let buzz = one.next(pitch) + 0.8 * two.next(pitch * 1.41);
        let shake = 0.65 + 0.35 * flutter.at(slide(70.0, 30.0, t, 0.08)).sin();
        let zap = dark.next(buzz, slide(3200.0, 320.0, t, 0.05), 1.3).low * shake;
        let tear = tear.next(noise.value(), slide(4200.0, 700.0, t, 0.05), 0.9).band;
        let all = 0.24 * punch + 1.0 * zap * fade(t, 0.085) + 1.6 * tear * fade(t, 0.055);
        drive(all, 1.8)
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
    let (mut crack, mut cloud, mut dark, mut chest) =
        (Filter::default(), Filter::default(), Filter::default(), Filter::default());
    let (mut deep, mut low, mut fifth) = (Turn::default(), Turn::default(), Turn::default());
    render(1.35, |t| {
        let air = cloud_noise.value();
        let crack = crack.next(air, 1200.0, 0.7).high * fade(t, 0.009);
        // Pushed hard, so that a small loudspeaker has something to play too.
        let boom = deep.at(slide(210.0, 44.0, t, 0.075)).sin() * fade(t, 0.26);
        let boom = drive(boom, 3.2);
        let cloud = cloud.next(air, slide(5200.0, 260.0, t, 0.12), 0.8).low * fade(t, 0.17);
        // Both notes sink by an octave, like a machine that's switched off.
        let sink = 0.25 + 0.25 * fade(t, 0.35);
        let saw = |turn: f32| (1..=10).map(|n| (turn * n as f32).sin() / n as f32).sum::<f32>();
        let power = saw(low.at(note(0.0) * sink)) + 0.8 * saw(fifth.at(note(7.0) * 1.003 * sink));
        let power = dark.next(power, slide(3000.0, 220.0, t, 0.22), 1.3).low * fade(t, 0.30);
        let sparks = crackle.next(150.0 * fade(t, 0.35)) * swell(t, 0.08);
        let chest = chest.next(boom + power, 240.0, 1.2).band;
        0.9 * crack + 0.55 * boom + 2.1 * cloud + 0.65 * power + 0.75 * chest + 1.4 * sparks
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
        let steam = steam.next(air, slide(1500.0, 3400.0, t, 0.20), 0.7).band;
        let steam = steam * swell(t, 0.012) * (0.75 * fade(t, 0.13) + 0.25 * fade(t, 0.30));
        let splash = soft.next(air, slide(900.0, 240.0, t, 0.05), 1.2).low * fade(t, 0.05);
        let gulp = deep.at(slide(210.0, 70.0, t, 0.05)).sin() * fade(t, 0.09);
        let spits = spit.next(120.0 * fade(t, 0.25)) * swell(t, 0.03);
        2.0 * steam + 2.2 * splash + 0.25 * drive(gulp, 2.0) + 0.7 * spits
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
        let steam = steam.next(air, 3400.0, 0.7).band * swell(t, 0.12) * fade(t, 0.42);
        let spits = spit.next(170.0 * fade(t, 0.5)) * swell(t, 0.10);
        0.34 * boom + 2.6 * fire + 0.55 * growl + 0.60 * steam + 2.2 * spits
    })
}

/// One thick bubble: it swells, bursts, and the hole closes with a low note that
/// jumps up. Each twin is another size.
fn bubble(mut noise: Noise) -> Vec<f32> {
    let size = noise.share();
    let (mut turn, mut dark) = (Turn::default(), Filter::default());
    let low = 95.0 + 90.0 * (1.0 - size);
    render(0.24, |t| {
        let pitch = low * (1.0 + 1.5 * (t / 0.10).min(1.0).powi(2));
        let tone = drive(turn.at(pitch).sin(), 2.0) * swell(t, 0.02) * fade(t, 0.045 + 0.02 * size);
        let skin = dark.next(noise.value(), 700.0, 0.8).low * swell(t, 0.004) * fade(t, 0.02);
        tone + 0.6 * skin
    })
}

/// Short notes from a big old machine: three tones that are a little apart, one an
/// octave below, and a filter that opens and closes. Each one has a time and a note.
/// The last one rings the longest.
fn stab(notes: &[(f32, f32)], seconds: f32, bright: f32) -> Vec<f32> {
    let voice = |_| ([0.0, 0.37, 0.71].map(Saw::new), Turn::default(), Filter::default());
    let mut voices: Vec<_> = notes.iter().map(voice).collect();
    render(seconds, |t| {
        let mut sum = 0.0;
        for ((start, half_steps), (saws, deep, filter)) in notes.iter().zip(&mut voices) {
            let t = t - start;
            if t < 0.0 {
                continue;
            }
            let pitch = note(*half_steps);
            let [one, two, three] = saws;
            let buzz = one.next(pitch) + two.next(pitch * 1.007) + three.next(pitch * 0.994);
            let left = (seconds - start) / 4.5;
            let open = pitch * (1.5 + 8.0 * bright * swell(t, 0.02) * fade(t, left * 0.5));
            let tone = filter.next(buzz, open.min(9000.0), 1.2).low;
            let tone = 0.7 * tone + 0.45 * deep.at(pitch / 2.0).sin();
            sum += tone * swell(t, 0.007) * fade(t, left);
        }
        drive(0.5 * sum, 1.3)
    })
}

/// The longest one: a small tune of its own that climbs, and a chord to end on.
fn match_won() -> Vec<f32> {
    let tune = [(0.0, 0.0), (0.14, 7.0), (0.28, 5.0), (0.42, 10.0), (0.62, 12.0)];
    let chord = [(0.62, -12.0), (0.62, -5.0), (0.62, 3.0), (0.62, 7.0)];
    let mut sound = stab(&tune, 1.9, 0.7);
    for (value, more) in sound.iter_mut().zip(stab(&chord, 1.9, 0.35)) {
        *value += 0.6 * more;
    }
    sound
}

/// Far away: a dull pop, then a crackle that rains down.
fn firework(noise: Noise) -> Vec<f32> {
    let mut air = noise.clone();
    let mut crackle = Crackle::new(noise);
    let (mut pop, mut turn) = (Filter::default(), Turn::default());
    render(0.85, |t| {
        let boom = drive(turn.at(slide(190.0, 52.0, t, 0.04)).sin() * fade(t, 0.13), 2.5);
        let pop = pop.next(air.value(), slide(2600.0, 400.0, t, 0.03), 0.8).low * fade(t, 0.06);
        let rain = crackle.next(260.0 * fade(t - 0.10, 0.20)) * swell(t - 0.06, 0.08);
        0.20 * boom + 1.6 * pop + 1.3 * rain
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
    use crate::loudness::share;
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

    /// Thin and high is what a tin can sounds like. Steam, fire and fireworks may.
    #[test]
    fn nothing_is_tinny_and_nothing_gets_lost_in_a_small_loudspeaker() {
        let bank = Bank::new();
        for sound in Sound::ALL {
            let made = bank.get(sound, 1.0, 0);
            let (body, small) = (share(made, 500.0, false), share(made, 180.0, true));
            let may_be_thin = matches!(sound, Sound::Hiss | Sound::Burnt | Sound::Firework);
            assert!(may_be_thin || body > -6.0, "{sound:?} has only {body} decibels of body");
            assert!(small > -5.0, "{sound:?} loses {small} decibels");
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
        let mut feel = SoundFeel { all: 0.0, wind: -60.0, ..SoundFeel::default() };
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
        for sound in [Sound::Ring(Sword::Regular), Sound::Ring(Sword::Long)] {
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
        mixer.obey(Order::Tune(SoundFeel { all: 0.0, ..SoundFeel::default() }));
        let wind: Vec<f32> = (0..48_000 * 20).map(|_| mixer.both()[0]).collect();
        let wind = loudest(&wind);
        let softest = loudness(Sound::Bubble, |_| {}, 1.0);
        assert!(wind > 0.001 && wind < softest, "{wind} and {softest}");
    }

    #[test]
    fn silence_stays_silent() {
        let mut mixer = Mixer::new(Arc::new(Bank::new()));
        mixer.obey(Order::Tune(SoundFeel { wind: -60.0, ..SoundFeel::default() }));
        assert!((0..4800).all(|_| mixer.both() == [0.0, 0.0]));
    }
}
