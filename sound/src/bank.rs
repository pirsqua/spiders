//! What every sound is made of. Blows of swords are put together from recordings, and
//! everything else is made from tones and noise.
//!
//! Everything that has a note is in one key, A minor, and the four seats have
//! four notes that make a chord. So when all of it happens at once, it's
//! still in tune. Every family has its own place between deep and high: a
//! knockout below, jumps in the middle, steel on top.

use crate::SECOND;
use crate::loudness::loudest;
use crate::recordings::{self, Reader, one_of};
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
    /// A pistol goes off.
    Shot,
    /// A shotgun goes off.
    Blast,
    /// A grenade blows up.
    Boom,
    /// A grenade's fuse, once a second and faster at the end.
    Fuse,
    /// A grenade is armed.
    Armed,
    /// A weapon is thrown.
    Throw,
    /// A weapon is grabbed.
    Grab,
    /// A weapon is called back.
    Recall,
    /// A new weapon appears.
    Appear,
    /// A shot bounces off a wall or a sword.
    Ricochet,
}

impl Sound {
    pub const ALL: [Sound; 35] = [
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
        Sound::Shot,
        Sound::Blast,
        Sound::Boom,
        Sound::Fuse,
        Sound::Armed,
        Sound::Throw,
        Sound::Grab,
        Sound::Recall,
        Sound::Appear,
        Sound::Ricochet,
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
            Sound::Shot => feel.shot,
            Sound::Blast => feel.blast,
            Sound::Boom => feel.boom,
            Sound::Fuse => feel.fuse,
            Sound::Armed => feel.armed,
            Sound::Throw => feel.throw,
            Sound::Grab => feel.grab,
            Sound::Recall => feel.recall,
            Sound::Appear => feel.appear,
            Sound::Ricochet => feel.ricochet,
        }
    }

    /// Whether it's made of recordings that are mixed anew for every twin.
    fn is_mixed(self) -> bool {
        matches!(
            self,
            Sound::Clash
                | Sound::Ring(_)
                | Sound::Scrape
                | Sound::Hit
                | Sound::Leap
                | Sound::Shot
                | Sound::Blast
                | Sound::Boom
                | Sound::Fuse
                | Sound::Armed
                | Sound::Throw
                | Sound::Grab
                | Sound::Recall
                | Sound::Appear
                | Sound::Ricochet
        )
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
                | Sound::Ring(_)
                | Sound::Scrape
                | Sound::Hit
                | Sound::Leap
                | Sound::Firework
                | Sound::Hiss
                | Sound::Burnt
                | Sound::Bubble
                | Sound::Shot
                | Sound::Blast
                | Sound::Boom
                | Sound::Fuse
                | Sound::Armed
                | Sound::Throw
                | Sound::Grab
                | Sound::Recall
                | Sound::Appear
                | Sound::Ricochet
        )
    }

    fn make(self, hard: f32, seed: u32) -> Vec<f32> {
        let noise = Noise::new(seed);
        match self {
            Sound::Jump => jump(noise),
            Sound::Land => land(noise, hard),
            Sound::Charged => charged(noise),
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
            Sound::Shot => shot(noise),
            Sound::Blast => blast(noise),
            Sound::Boom => boom(noise),
            Sound::Fuse => fuse(noise),
            Sound::Armed => armed(noise),
            Sound::Throw => throw(noise),
            Sound::Grab => grab(noise),
            Sound::Recall => recall(noise),
            Sound::Appear => appear(noise),
            Sound::Ricochet => ricochet(noise),
        }
    }
}

/// A pistol: a ray gun's shot, cut short, on a small punch.
fn shot(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut ray = Reader::new(one_of(&all.shots, &mut dice));
    let mut punch = Reader::new(one_of(&all.thumps, &mut dice));
    let (speed, heavy) = (0.8 + 0.4 * dice.share(), 1.1 + 0.6 * dice.share());
    let (mut dark, mut thin, mut soft) = (Filter::default(), Filter::default(), Filter::default());
    render(0.42, |t| {
        // Its deepest part is more than a small loudspeaker can play.
        let ray = thin.next(ray.next(speed), 170.0, 0.7).high;
        let ray = dark.next(ray, 2200.0, 0.7).low * fade(t, 0.20);
        let punch = punch.next(heavy) * fade(t, 0.05);
        let all = drive((1.0 * ray + 0.7 * punch) * swell(t, 0.002), 1.3);
        // Pushing it adds bright tones, and a shot comes often, so they go again.
        soft.next(all, 2600.0, 0.7).low
    })
}

/// A shotgun: a crunchy blast and a heavy punch, and the ray under it, deep.
fn blast(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut crunch = Reader::new(one_of(&all.blasts, &mut dice));
    let mut punch = Reader::new(one_of(&all.thumps, &mut dice));
    let mut ray = Reader::new(one_of(&all.shots, &mut dice));
    let (speed, heavy, low) =
        (0.9 + 0.25 * dice.share(), 0.75 + 0.25 * dice.share(), 0.55 + 0.15 * dice.share());
    let mut dark = Filter::default();
    render(0.65, |t| {
        let crunch = crunch.next(speed) * fade(t, 0.28);
        let punch = punch.next(heavy) * fade(t, 0.09);
        let ray = dark.next(ray.next(low), 2000.0, 0.7).low * fade(t, 0.12);
        drive((1.0 * crunch + 0.8 * punch + 0.5 * ray) * swell(t, 0.002), 1.5)
    })
}

/// A grenade: an explosion with a crunch in it, a deep rumble under it, and something
/// heavy.
fn boom(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    // The last of the booms has the crunch, the others are only the rumble.
    let mut body = Reader::new(&all.booms[2]);
    let mut deep = Reader::new(one_of(&all.booms[..2], &mut dice));
    let mut crunch = Reader::new(one_of(&all.blasts, &mut dice));
    let mut punch = Reader::new(one_of(&all.thumps, &mut dice));
    let (low, speed, rough, heavy) = (
        0.9 + 0.3 * dice.share(),
        0.85 + 0.3 * dice.share(),
        0.75 + 0.3 * dice.share(),
        0.7 + 0.25 * dice.share(),
    );
    let (mut thin, mut thinner) = (Filter::default(), Filter::default());
    render(1.5, |t| {
        let body = body.next(speed) * fade(t, 0.5);
        // Pushed hard, like a knockout's boom, so a small loudspeaker plays some of it.
        let deep = drive(deep.next(low) * 2.0, 3.0) * fade(t, 0.6);
        let crunch = crunch.next(rough) * fade(t, 0.3);
        let punch = punch.next(heavy) * fade(t, 0.14);
        let all = 1.0 * body + 0.35 * deep + 0.8 * crunch + 0.7 * punch;
        // Below about 100 it's felt more than heard, and a small loudspeaker can't
        // play it at all, so most of that goes, and the pushing fills it in.
        let all = thinner.next(thin.next(all, 100.0, 0.7).high, 100.0, 0.7).high;
        drive(all * swell(t, 0.003), 2.0)
    })
}

/// A grenade's fuse: a short low blip.
fn fuse(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut blip = Reader::new(one_of(&all.blips, &mut dice));
    let mut knock = Reader::new(one_of(&all.taps, &mut dice));
    let (speed, heavy) = (0.5 + 0.2 * dice.share(), 0.75 + 0.35 * dice.share());
    let mut dark = Filter::default();
    render(0.2, |t| {
        let blip = dark.next(blip.next(speed), 1500.0, 0.7).low * fade(t, 0.07);
        (0.5 * blip + 1.3 * knock.next(heavy)) * swell(t, 0.003)
    })
}

/// A grenade is armed: a little spring snaps, and the first blip.
fn armed(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut spring = Reader::new(one_of(&all.springs, &mut dice));
    let mut blip = Reader::new(one_of(&all.blips, &mut dice));
    let mut knock = Reader::new(one_of(&all.taps, &mut dice));
    let (speed, high) = (0.85 + 0.25 * dice.share(), 0.8 + 0.15 * dice.share());
    let (mut dull, mut dark) = (Filter::default(), Filter::default());
    render(0.42, |t| {
        // The spring is small and bright, so a knock under it gives it some weight.
        let spring = dull.next(spring.next(speed), 1500.0, 0.7).low * fade(t, 0.14);
        let spring = spring + 1.4 * knock.next(0.7);
        // The blip comes a moment after the spring.
        let blip = if t < 0.08 { 0.0 } else { blip.next(high) };
        let blip = dark.next(blip, 2400.0, 0.7).low * fade(t - 0.08, 0.07);
        (1.0 * spring + 0.6 * blip * swell(t - 0.08, 0.003)) * swell(t, 0.002)
    })
}

/// A weapon flies off: a swing of air that's over quickly.
fn throw(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let speed = 0.9 + 0.3 * dice.share();
    let mut gust = Reader::before_its_peak(one_of(&all.wooshes, &mut dice), 0.05, speed);
    let mut knock = Reader::new(one_of(&all.taps, &mut dice));
    let mut dull = Filter::default();
    render(0.32, |t| {
        let gust = dull.next(gust.next(speed), 1100.0, 0.7).low * fade((t - 0.05).max(0.0), 0.10);
        (1.1 * gust + 0.8 * knock.next(0.75)) * swell(t, 0.004)
    })
}

/// A weapon goes into a hand: a knock and a little metal.
fn grab(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut knock = Reader::new(one_of(&all.taps, &mut dice));
    let mut metal = Reader::new(one_of(&all.clinks, &mut dice));
    let (heavy, high) = (0.65 + 0.2 * dice.share(), 0.6 + 0.2 * dice.share());
    let mut dull = Filter::default();
    render(0.28, |t| {
        let metal = dull.next(metal.next(high), 1300.0, 0.7).low * fade(t, 0.06);
        (1.0 * knock.next(heavy) + 0.3 * metal) * swell(t, 0.002)
    })
}

/// A weapon is called back: a slow swing of air and a field that comes on.
fn recall(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let speed = 0.6 + 0.25 * dice.share();
    let mut gust = Reader::before_its_peak(one_of(&all.wooshes, &mut dice), 0.12, speed);
    let mut field = Reader::anywhere(one_of(&all.fields, &mut dice), &mut dice);
    let (mut dull, mut dark) = (Filter::default(), Filter::default());
    render(0.4, |t| {
        let gust = dull.next(gust.next(speed), 1400.0, 0.7).low * fade((t - 0.12).max(0.0), 0.10);
        let field = dark.next(field.next(1.2), slide(300.0, 900.0, t, 0.2), 0.7).low;
        let field = field * swell(t, 0.15) * fade((t - 0.15).max(0.0), 0.10);
        (1.1 * gust + 0.5 * field) * swell(t, 0.03)
    })
}

/// A new weapon appears: a force field that comes on and fades.
fn appear(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut field = Reader::new(one_of(&all.fields, &mut dice));
    // An octave up: it hums lower than a small loudspeaker goes.
    let speed = 1.5 + 0.4 * dice.share();
    let (mut dark, mut thin) = (Filter::default(), Filter::default());
    render(0.5, |t| {
        let field = thin.next(field.next(speed), 120.0, 0.7).high;
        let field = dark.next(field, 2200.0, 0.7).low;
        field * swell(t, 0.06) * fade((t - 0.12).max(0.0), 0.14)
    })
}

/// A shot bounces off: metal that's knocked, and a little of the ray.
fn ricochet(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut metal = Reader::new(one_of(&all.clinks, &mut dice));
    let mut knock = Reader::new(one_of(&all.taps, &mut dice));
    let (high, heavy) = (0.7 + 0.5 * dice.share(), 0.6 + 0.25 * dice.share());
    let mut dull = Filter::default();
    render(0.3, |t| {
        let metal = dull.next(metal.next(high), 1100.0, 0.7).low * fade(t, 0.08);
        (0.45 * metal + 1.3 * knock.next(heavy)) * swell(t, 0.002)
    })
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

/// How much faster than it was recorded the electricity has to play for this note. It
/// hums 60 times per second.
fn humming(pitch: f32) -> f32 {
    pitch / 60.0
}

/// A leap that's full: the hum locks in, with two soft low beats.
fn charged(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut buzz = Reader::anywhere(&all.buzz[0], &mut dice);
    let mut motor = Reader::anywhere(&all.motors[1], &mut dice);
    let mut dark = Filter::default();
    render(0.24, |t| {
        let beat = |at: f32| swell(t - at, 0.012) * fade(t - at - 0.012, 0.035);
        let beats = beat(0.0) + 0.8 * beat(0.085);
        let hum = buzz.next(humming(note(-5.0))) + motor.next(humming(note(-5.0)));
        dark.next(hum, 260.0 + 700.0 * beats, 0.8).low * beats
    })
}

/// The blade snaps out and throws its owner forward: a thump, the hum torn open and
/// falling by an octave, and something heavy that swings past.
fn leap(mut dice: Noise, hard: f32) -> Vec<f32> {
    let all = recordings::all();
    let mut thump = Reader::new(one_of(&all.thumps, &mut dice));
    let mut gust = Reader::before_its_peak(one_of(&all.wooshes, &mut dice), 0.07, 0.6);
    let mut buzz = Reader::anywhere(&all.buzz[0], &mut dice);
    let mut motor = Reader::anywhere(&all.motors[0], &mut dice);
    let (mut dark, mut dull) = (Filter::default(), Filter::default());
    let heavy = 0.9 + 0.2 * dice.share();
    let long = 0.07 + 0.09 * hard;
    render(0.28 + 0.27 * hard, |t| {
        let open = swell(t, 0.025) * fade(t - 0.025, long);
        let speed = humming(slide(note(-5.0), note(-17.0), t, 0.09));
        let hum = buzz.next(speed) + motor.next(speed);
        let body = dark.next(hum, 220.0 + (500.0 + 700.0 * hard) * open, 0.8).low;
        let gust = dull.next(gust.next(0.6), 900.0, 0.7).low;
        let all = 1.2 * body * fade(t, 1.3 * long) + 0.7 * thump.next(heavy) + 1.1 * gust;
        drive(all * swell(t, 0.002), 1.3)
    })
}

/// Two blades meet. Something heavy lands, metal rings under it, and the electricity of
/// both blades tears. Which recordings those are, and how fast they play, is another
/// matter each time.
fn clash(mut dice: Noise, hard: f32) -> Vec<f32> {
    let all = recordings::all();
    let mut thump = Reader::new(one_of(&all.thumps, &mut dice));
    let mut steel = Reader::new(one_of(&all.steel, &mut dice));
    let mut zap = Reader::new(one_of(&all.zaps, &mut dice));
    let mut torn = Reader::anywhere(&all.buzz[0], &mut dice);
    let (heavy, high, quick) =
        (0.75 + 0.3 * dice.share(), 0.55 + 0.25 * dice.share(), 0.6 + 0.35 * dice.share());
    let (mut soft, mut spark, mut dark) = (Filter::default(), Filter::default(), Filter::default());
    let long = 0.06 + 0.10 * hard;
    render(0.24 + 0.40 * hard, |t| {
        let body = thump.next(heavy) * fade(t, 0.10 + 0.10 * hard);
        let ring = soft.next(steel.next(high), 900.0, 0.7).low * fade(t, 0.8 * long);
        let zap = zap.next(quick) * swell(t, 0.002) * fade(t, 0.5 * long);
        let zap = spark.next(zap, slide(1100.0 + 1500.0 * hard, 700.0, t, 0.06), 0.7).low;
        // The hum jumps up and falls back.
        let hum = torn.next(humming(slide(230.0, 120.0, t, 0.05)));
        let hum = dark.next(hum, slide(1300.0, 380.0, t, 0.08), 0.8).low * fade(t, long);
        drive(1.0 * body + 0.45 * ring + 0.9 * zap + 1.3 * hum, 1.2 + 0.6 * hard)
    })
}

/// What stays in a blade after a blow: its hum, shaken up, and a bit of the metal. The
/// longer the sword, the lower.
fn ring(mut dice: Noise, sword: Sword, hard: f32) -> Vec<f32> {
    let life = match sword {
        Sword::Short => 0.09,
        Sword::Regular => 0.13,
        Sword::Long => 0.18,
    } * (0.45 + 0.55 * hard);
    let all = recordings::all();
    let mut steel = Reader::new(one_of(&all.steel, &mut dice));
    let mut hum = Reader::anywhere(one_of(&all.motors, &mut dice), &mut dice);
    let (mut soft, mut dark, mut flutter) = (Filter::default(), Filter::default(), Turn::default());
    // The recorded metal rings at about 400.
    let high = sword.ring() / 400.0 * (0.95 + 0.1 * dice.share());
    render(life * 5.0, |t| {
        let shake = 0.7 + 0.3 * flutter.at(slide(34.0, 14.0, t, life)).sin();
        let steel = soft.next(steel.next(high), 800.0, 0.7).low;
        let hum = dark.next(hum.next(humming(sword.ring() / 2.0)), 700.0, 0.7).low;
        drive((0.6 * steel + hum) * shake * fade(t, life) * swell(t, 0.004), 1.3)
    })
}

/// Locked blades grind: a short angry buzz. It comes 7 times a second, so it's short.
fn scrape(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut zap = Reader::new(one_of(&all.zaps, &mut dice));
    let mut buzz = Reader::anywhere(&all.buzz[0], &mut dice);
    let (mut dark, mut dull) = (Filter::default(), Filter::default());
    let speed = 0.55 + 0.25 * dice.share();
    render(0.15, |t| {
        let zap = dark.next(zap.next(speed), 900.0, 0.7).low * fade(t, 0.035);
        let buzz = dull.next(buzz.next(humming(150.0)), 700.0, 0.8).low * fade(t, 0.05);
        (0.8 * zap + 1.2 * buzz) * swell(t, 0.006)
    })
}

/// A blade that gets through: a punch in the chest, and electricity that falls.
fn hit(mut dice: Noise) -> Vec<f32> {
    let all = recordings::all();
    let mut thump = Reader::new(one_of(&all.thumps, &mut dice));
    let mut other = Reader::new(one_of(&all.thumps, &mut dice));
    let mut zap = Reader::new(one_of(&all.zaps, &mut dice));
    let mut torn = Reader::anywhere(&all.buzz[0], &mut dice);
    let (heavy, quick) = (0.62 + 0.2 * dice.share(), 0.55 + 0.25 * dice.share());
    let (mut spark, mut dark) = (Filter::default(), Filter::default());
    render(0.48, |t| {
        let body = (thump.next(heavy) + 0.7 * other.next(1.3 * heavy)) * fade(t, 0.16);
        let zap = zap.next(quick * (0.6 + 0.4 * fade(t, 0.10))) * swell(t, 0.002);
        let zap = spark.next(zap, slide(2000.0, 500.0, t, 0.05), 0.7).low * fade(t, 0.07);
        let hum = torn.next(humming(slide(300.0, 70.0, t, 0.06)));
        let hum = dark.next(hum, slide(1500.0, 300.0, t, 0.07), 0.8).low * fade(t, 0.12);
        drive(1.1 * body + 0.9 * zap + 1.2 * hum, 1.6)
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
/// And in more of them if it's made of recordings, where every one is another mixture.
const MIXTURES: u32 = 7;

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
        let versions = self.versions(sound);
        let last = (versions.len() - 1) as f32;
        let twins = &versions[(hard.clamp(0.0, 1.0) * last).round() as usize];
        &twins[twin as usize % twins.len()]
    }

    /// How many twins it comes in.
    pub fn twins(&self, sound: Sound) -> u32 {
        self.versions(sound)[0].len() as u32
    }

    fn versions(&self, sound: Sound) -> &[Vec<Vec<f32>>] {
        let place = Sound::ALL.iter().position(|it| *it == sound).unwrap_or(0);
        &self.families[place].versions
    }
}

impl Default for Bank {
    fn default() -> Self {
        Self::new()
    }
}

fn family(place: usize, sound: Sound) -> Family {
    let strengths = if sound.has_strengths() { &STRENGTHS[..] } else { &STRENGTHS[3..] };
    let twins = match sound {
        _ if sound.is_mixed() => MIXTURES,
        Sound::Knockout => TWINS,
        _ if sound.has_note() => 1,
        _ => TWINS,
    };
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
        // Every mixture of the weapons' sounds, and the first of the others.
        let every = |sound: Sound| (0..bank.twins(sound)).map(move |twin| (sound, twin));
        let weapons = Sound::ALL[25..].iter().flat_map(|&sound| every(sound));
        for (sound, twin) in Sound::ALL[..25].iter().map(|&sound| (sound, 0)).chain(weapons) {
            let made = bank.get(sound, 1.0, twin);
            let (body, small) = (share(made, 500.0, false), share(made, 180.0, true));
            let may_be_thin = matches!(sound, Sound::Hiss | Sound::Burnt | Sound::Firework);
            assert!(
                may_be_thin || body > -6.0,
                "{sound:?} {twin} has only {body} decibels of body"
            );
            assert!(small > -5.0, "{sound:?} {twin} loses {small} decibels");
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
