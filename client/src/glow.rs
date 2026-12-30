//! How light runs through a spider. It's hottest in the middle of the head, has the
//! player's own color at the rim, and gets deeper and darker on the way down the legs.
//! Then it burns once more in the needles at their ends, in the color of the blade.
//!
//! And it moves. While a leap charges, the light of the legs gathers in the head. The
//! leap sends it out through all of them, a landing sends it back up, and a web gets it
//! from the two legs that hold it.

use crate::paint::Ink;
use crate::spider::Colors;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

/// How much hotter than its rim the middle of a head is, and how much a full charge
/// adds to that.
const HEART: f32 = 2.2;
const GATHERED: f32 = 0.8;
/// How bright the color is at the rim, at the knee and right before the ankle.
const RIM: f32 = 0.90;
const KNEE: f32 = 0.82;
const ANKLE: f32 = 0.56;
/// Where the knee is, as a share of the way from the hip to the ankle.
pub const KNEE_AT: f32 = 0.48;
/// From close by a leg looks like a glass tube with a glowing thread in it. How bright
/// the glass and the thread are.
const GLASS: f32 = 0.34;
const THREAD: f32 = 1.7;
/// How hot a needle begins, and where its worst heat is over.
const BURNING: f32 = 2.4;
const COOLER: f32 = 1.25;
const COOLS_AT: f32 = 0.30;
/// How hot the light is that runs through the legs.
const RUNNING: f32 = 2.6;

/// Hotter light of the same lamp: what gets too bright for a screen spills over into
/// the other colors. So orange turns to amber, green gets yellowish and blue goes to
/// cyan, like the middle of a neon tube in a photo.
fn hotter(ink: Ink, times: f32) -> Ink {
    let more = times - 1.0;
    let Ink(red, green, blue, cover) = ink;
    let own = 1.0 + 0.25 * more;
    // Pink stays pink: red light only spills into the green as far as there's more of
    // that than of blue.
    let warm = (green + 0.15) / (green + blue + 0.15);
    let to_red = 0.30 * green + 0.14 * blue;
    let to_green = 0.30 * warm * red + 0.30 * blue;
    let to_blue = (0.27 - 0.16 * warm) * red + 0.11 * green;
    let part = |light: f32, spilled: f32| (light * own + spilled * more).min(1.0);
    Ink(part(red, to_red), part(green, to_green), part(blue, to_blue), cover)
}

/// The color of a head from 0 in its middle to 1 at its rim, as it should look on the
/// screen.
pub fn head_ink(body: Ink, out: f32) -> Ink {
    // Dark orange looks brown, but a deep one looks like embers.
    let rim = body.mix(body.deep(), 1.0 - RIM).bright(RIM);
    hotter(body, HEART).mix(rim, out.clamp(0.0, 1.0))
}

/// The colors of one spider right now, from the middle of its head to the points of
/// its needles.
#[derive(Copy, Clone)]
pub struct Skin {
    heart: Ink,
    rim: Ink,
    knee: Ink,
    ankle: Ink,
    burning: Ink,
    cooler: Ink,
    tip: Ink,
    running: Ink,
    /// How bright the edges of a leg are, and the line in its middle.
    glass: f32,
    thread: f32,
}

impl Skin {
    /// `power` is how bright all of it is, and `gathered` how much of the light of the
    /// legs is in the head. `fine` is 0 where a leg is so small on the screen that its
    /// edges would only flicker, and 1 where you can see them. All go from 0 to 1.
    pub fn new(colors: Colors, power: f32, gathered: f32, fine: f32) -> Skin {
        let Colors { body, blade } = colors;
        let deep = body.deep();
        let left = 1.0 - 0.55 * gathered;
        let ink = |ink: Ink| ink.pure().bright(power);
        Skin {
            heart: ink(hotter(body, HEART + GATHERED * gathered)).bright(1.0 + 0.5 * gathered),
            rim: ink(head_ink(body, 1.0).bright(1.0 + 0.3 * gathered)),
            knee: ink(body.mix(deep, 0.8).bright(KNEE * left)),
            ankle: ink(deep.bright(ANKLE * left)),
            burning: ink(hotter(blade, BURNING).mix(WHITE, 0.10)).bright(1.5),
            cooler: ink(hotter(blade, COOLER)).bright(1.2),
            tip: ink(blade),
            running: ink(hotter(body, RUNNING)).bright(1.4),
            glass: 1.0 + (GLASS - 1.0) * fine,
            thread: 1.0 + (THREAD - 1.0) * fine,
        }
    }

    /// In the head, from 0 in its middle to 1 at its rim. `run` is how much light runs
    /// through here, also for the others.
    pub fn head(&self, out: f32, run: f32) -> Ink {
        self.heart.mix(self.rim, out.clamp(0.0, 1.0)).mix(self.running, run)
    }

    /// Along a leg, from 0 at the hip to 1 at the ankle: at its edge, and in its middle.
    pub fn leg(&self, share: f32, run: f32) -> [Ink; 2] {
        let ink = if share < KNEE_AT {
            self.rim.mix(self.knee, share / KNEE_AT)
        } else {
            self.knee.mix(self.ankle, (share - KNEE_AT) / (1.0 - KNEE_AT))
        };
        let ink = ink.mix(self.running, run);
        [ink.bright(self.glass + (1.0 - self.glass) * run), ink.bright(self.thread)]
    }

    /// Along a needle, from 0 at the ankle to 1 at its point.
    pub fn needle(&self, share: f32, run: f32) -> Ink {
        let ink = if share < COOLS_AT {
            self.burning.mix(self.cooler, (share / COOLS_AT).max(0.0))
        } else {
            self.cooler.mix(self.tip, (share - COOLS_AT) / (1.0 - COOLS_AT))
        };
        ink.bright(1.0 + 0.8 * run)
    }
}

/// A wave of light through the legs, from the head to the points of the needles or the
/// other way round.
#[derive(Copy, Clone, Default)]
pub struct Run {
    /// Where its front is: 0 is where it starts, and 1 the other end.
    front: f32,
    strong: f32,
    /// How many seconds it takes from one end to the other.
    takes: f32,
    inward: bool,
}

/// It starts a bit outside, so that it doesn't jump in.
const BEFORE: f32 = -0.15;
/// How long its tail is. In front it's sharp.
const TAIL: f32 = 0.24;

impl Run {
    pub fn out(strong: f32, takes: f32) -> Run {
        Run { front: BEFORE, strong, takes, inward: false }
    }

    pub fn back(strong: f32, takes: f32) -> Run {
        Run { inward: true, ..Run::out(strong, takes) }
    }

    pub fn update(&mut self, seconds: f32) {
        if self.strong > 0.0 {
            self.front += 1.3 * seconds / self.takes;
            if self.front > 1.0 + 3.0 * TAIL {
                self.strong = 0.0;
            }
        }
    }

    /// How bright it is this far along a leg: 0 is the hip and 1 the point of the
    /// needle. A bit below 0 is the head.
    pub fn at(&self, share: f32) -> f32 {
        if self.strong <= 0.0 {
            return 0.0;
        }
        let behind = self.front - if self.inward { 1.0 - share } else { share };
        let wide = if behind < 0.0 { 0.08 } else { TAIL };
        self.strong * (-(behind / wide).powi(2)).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{PLAYERS, colors};

    fn seen(Ink(red, green, blue, _): Ink) -> f32 {
        0.21 * red + 0.72 * green + 0.07 * blue
    }

    #[test]
    fn a_hot_head_still_has_the_color_of_its_player() {
        // The four seats of a match. What counts is the hue, so both get as bright.
        let hue = |Ink(red, green, blue, _): Ink| {
            let most = red.max(green).max(blue);
            [red, green, blue].map(|part| (part / most).sqrt())
        };
        let apart = |one: Ink, other: Ink| {
            let both = hue(one).into_iter().zip(hue(other));
            both.map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
        };
        for (i, (name, body)) in PLAYERS[..4].iter().enumerate() {
            for out in [0.0, 0.5, 1.0] {
                let ink = head_ink(*body, out);
                for (j, (other, theirs)) in PLAYERS[..4].iter().enumerate().filter(|(j, _)| *j != i)
                {
                    let (own, wrong) = (apart(ink, *body), apart(ink, *theirs));
                    assert!(own < wrong, "{name} at {out}: {own}, {other} ({j}): {wrong}");
                }
            }
        }
    }

    #[test]
    fn light_gets_darker_down_a_leg_and_burns_at_its_end() {
        for player in 0..4 {
            let skin = Skin::new(colors(player), 1.0, 0.0, 0.0);
            let heart = seen(skin.head(0.0, 0.0));
            let leg = [0.0, KNEE_AT, 1.0].map(|share| seen(skin.leg(share, 0.0)[0]));
            assert!(heart > leg[0] && leg[0] > leg[1] && leg[1] > leg[2], "{heart} {leg:?}");
            let needle = [0.0, 1.0].map(|share| seen(skin.needle(share, 0.0)));
            assert!(needle[0] > 2.0 * leg[2] && needle[0] > needle[1], "{leg:?} {needle:?}");
        }
    }

    #[test]
    fn a_run_goes_from_one_end_to_the_other_and_ends() {
        for (mut run, [first, last]) in
            [(Run::out(1.0, 0.16), [0.1, 0.9]), (Run::back(1.0, 0.2), [0.9, 0.1])]
        {
            assert!(run.at(first) < 0.01 && run.at(last) < 0.01);
            let mut brightest = [(0.0, 0); 2];
            for picture in 0..60 {
                run.update(1.0 / 60.0);
                for (best, place) in brightest.iter_mut().zip([first, last]) {
                    if run.at(place) > best.0 {
                        *best = (run.at(place), picture);
                    }
                }
            }
            let [(one, early), (other, late)] = brightest;
            assert!(one > 0.6 && other > 0.6 && early < late && late < 15, "{brightest:?}");
            assert_eq!(run.at(0.5), 0.0);
        }
        // Nothing moves during a pause.
        let mut run = Run::out(1.0, 0.16);
        run.update(0.05);
        let before = run.at(0.3);
        run.update(0.0);
        assert_eq!(run.at(0.3), before);
    }
}
