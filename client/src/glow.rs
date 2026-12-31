//! How light runs through a spider. It's hottest in the middle of the head, has the
//! player's own color at the rim, and gets deeper and darker on the way down the legs.
//! Then it burns once more in the needles at their ends, in the color of the blade.
//!
//! Light from outside colors it a little, too: swords, blows, explosions and lava.
//! Whole pieces shift softly towards that color, most on the side that faces it. There
//! are no bright edges, because the shape of a spider is meant to stay plain.

use crate::draw::PLAYERS;
use crate::paint::Ink;
use crate::spider::Colors;
use harness::looks::go_together;
use sim::Vec2;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

/// How much light from outside colors a spider. This is the one number to turn: 0 is
/// not at all, and much above 1 people start to look like each other.
const OUTSIDE: f32 = 1.0;
/// A head takes on less of it than the legs, because it says who somebody is.
const ON_HEAD: f32 = 0.4;
/// How far a spider reaches to each side of its middle, in meters. Light fades over it
/// from the side that faces the lamp to the other one.
const WIDE: f32 = 1.2;

/// How much hotter than its rim the middle of a head is. Red would be gold by then, so
/// it stays cooler.
const HEART: f32 = 2.0;
const RED_HEART: f32 = 1.5;
/// How bright the color is at the knee and right before the ankle. At the rim of the
/// head it's 1.
const KNEE: f32 = 0.86;
const ANKLE: f32 = 0.52;
/// Where the knee is, as a share of the way from the hip to the ankle.
pub const KNEE_AT: f32 = 0.48;
/// How hot a needle begins, and where its worst heat is over.
const BURNING: f32 = 2.4;
const COOLER: f32 = 1.25;
const COOLS_AT: f32 = 0.30;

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

/// The color in the middle of a head.
fn heart(body: Ink) -> Ink {
    let Ink(red, green, blue, _) = body;
    // Orange and pink are at 0.7, and red is at 0.96.
    let is_red = ((red - green.max(blue) - 0.75) / 0.2).clamp(0.0, 1.0);
    hotter(body, HEART + (RED_HEART - HEART) * is_red)
}

/// How far a color in the head is on its way from the hot middle to the rim, both from
/// 0 to 1.
fn cools(out: f32) -> f32 {
    out.clamp(0.0, 1.0).powf(1.3)
}

/// The color of a head from 0 in its middle to 1 at its rim, as it should look on the
/// screen.
pub fn head_ink(body: Ink, out: f32) -> Ink {
    heart(body).mix(body, cools(out))
}

/// The colors of one spider right now, from the middle of its head to the points of
/// its needles.
#[derive(Clone)]
pub struct Skin {
    heart: Ink,
    rim: Ink,
    knee: Ink,
    ankle: Ink,
    burning: Ink,
    cooler: Ink,
    tip: Ink,
    outside: Outside,
}

impl Skin {
    /// `power` is how bright all of it is, from 0 to 1.
    pub fn new(colors: Colors, power: f32, outside: Outside) -> Skin {
        let Colors { body, blade } = colors;
        let deep = body.deep();
        let ink = |ink: Ink| ink.pure().bright(power);
        Skin {
            heart: ink(heart(body)),
            rim: ink(body),
            knee: ink(body.mix(deep, 0.8).bright(KNEE)),
            ankle: ink(deep.bright(ANKLE)),
            burning: ink(hotter(blade, BURNING).mix(WHITE, 0.10)).bright(1.5),
            cooler: ink(hotter(blade, COOLER)).bright(1.2),
            tip: ink(blade),
            outside,
        }
    }

    /// In the head, from 0 in its middle to 1 at its rim. `at` is the place in the
    /// world.
    pub fn head(&self, out: f32, at: Vec2) -> Ink {
        self.outside.on(self.heart.mix(self.rim, cools(out)), at, ON_HEAD)
    }

    /// Along a leg, from 0 at the hip to 1 at the ankle.
    pub fn leg(&self, share: f32, at: Vec2) -> Ink {
        let ink = if share < KNEE_AT {
            self.rim.mix(self.knee, share / KNEE_AT)
        } else {
            self.knee.mix(self.ankle, (share - KNEE_AT) / (1.0 - KNEE_AT))
        };
        self.outside.on(ink, at, 1.0)
    }

    /// Along a needle, from 0 at the ankle to 1 at its point.
    pub fn needle(&self, share: f32) -> Ink {
        if share < COOLS_AT {
            self.burning.mix(self.cooler, (share / COOLS_AT).max(0.0))
        } else {
            self.cooler.mix(self.tip, (share - COOLS_AT) / (1.0 - COOLS_AT))
        }
    }
}

/// How different two colors are when both are as bright as they can be.
fn apart(one: Ink, other: Ink) -> f32 {
    let hue = |Ink(red, green, blue, _): Ink| {
        let most = red.max(green).max(blue).max(1.0e-3);
        [red, green, blue].map(|part| (part.max(0.0) / most).sqrt())
    };
    let both = hue(one).into_iter().zip(hue(other));
    both.map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
}

/// Everybody that somebody with this color mustn't be mistaken for: the others in the
/// match, and always the first four colors, so that the same spider looks the same with
/// two players and with four. Both are places in `PLAYERS`.
pub fn neighbors(color: usize, in_match: &[usize]) -> Vec<Ink> {
    let is_other =
        |other: &usize| go_together(color, *other) && (*other < 4 || in_match.contains(other));
    (0..PLAYERS.len()).filter(is_other).map(|other| PLAYERS[other].1).collect()
}

/// Whether a color still says clearly that it's the player with this body, and none of
/// the others.
fn keeps(body: Ink, ink: Ink, others: &[Ink]) -> bool {
    others.iter().all(|theirs| 1.5 * apart(ink, body) < apart(ink, *theirs))
}

/// The light that falls on a spider from outside.
#[derive(Clone, Default)]
pub struct Outside {
    /// The middle of the spider, and its color.
    middle: Vec2,
    body: Ink,
    /// Who it mustn't be mistaken for.
    others: Vec<Ink>,
    lamps: Vec<Lamp>,
}

#[derive(Copy, Clone)]
struct Lamp {
    way: Vec2,
    strong: f32,
    /// What it turns a spider of this color into.
    ink: Ink,
}

impl Outside {
    pub fn new(middle: Vec2, body: Ink, others: Vec<Ink>) -> Outside {
        Outside { middle, body, others, lamps: Vec::new() }
    }

    /// `strong` goes from 0 to 1: how much of the light gets here.
    pub fn add(&mut self, lamp: Vec2, ink: Ink, strong: f32) {
        // Its color comes on top of what's there, so all of it gets brighter, too.
        let Ink(red, green, blue, _) = ink;
        let most = red.max(green).max(blue).max(1.0e-3);
        let full = Ink(red / most, green / most, blue / most, 1.0);
        let own = hotter(self.body, 1.4);
        let mixed = |much: f32| {
            let Ink(red, green, blue, _) = own.plus(full.bright(much));
            let most = red.max(green).max(blue).max(1.0);
            Ink(red / most, green / most, blue / most, 1.0)
        };
        // As much as this player can take without looking like somebody else: orange in
        // blue light could soon be pink.
        let much = [0.7, 0.5, 0.35, 0.2]
            .into_iter()
            .find(|much| keeps(self.body, mixed(*much), &self.others));
        let ink = mixed(much.unwrap_or(0.0)).pure();
        // Right on top of the spider it comes from everywhere.
        let way = (lamp - self.middle) / lamp.distance(self.middle).max(0.4);
        self.lamps.push(Lamp { way, strong: strong * OUTSIDE, ink });
    }

    /// What a color turns into at a place.
    fn on(&self, ink: Ink, at: Vec2, much: f32) -> Ink {
        self.lamps.iter().fold(ink, |ink, lamp| {
            let side = 0.5 + 0.5 * (at - self.middle).dot(lamp.way) / WIDE;
            let side = side.clamp(0.0, 1.0);
            let soft = side * side * (3.0 - 2.0 * side);
            ink.mix(lamp.ink, (lamp.strong * soft * much).min(0.8))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::SWORDS;
    use crate::looks::Looks;
    use crate::paint::tame;

    /// Every color there is.
    const ALL: [usize; PLAYERS.len()] = [0, 1, 2, 3, 4, 5, 6, 7, 8];

    fn seen(Ink(red, green, blue, _): Ink) -> f32 {
        0.21 * red + 0.72 * green + 0.07 * blue
    }

    #[test]
    fn a_hot_head_still_has_the_color_of_its_player() {
        for (i, (name, body)) in PLAYERS.iter().enumerate() {
            for out in [0.0, 0.5, 1.0] {
                let ink = head_ink(*body, out);
                for theirs in neighbors(i, &ALL) {
                    let (own, wrong) = (apart(ink, *body), apart(ink, theirs));
                    assert!(own < wrong, "{name} at {out}: {own}, {theirs:?}: {wrong}");
                }
            }
        }
    }

    #[test]
    fn light_gets_darker_down_a_leg_and_burns_at_its_end() {
        for player in 0..PLAYERS.len() {
            let skin = Skin::new(Looks::default().colors(player), 1.0, Outside::default());
            let heart = seen(skin.head(0.0, Vec2::ZERO));
            let leg = [0.0, KNEE_AT, 1.0].map(|share| seen(skin.leg(share, Vec2::ZERO)));
            assert!(heart > leg[0] && leg[0] > leg[1] && leg[1] > leg[2], "{heart} {leg:?}");
            let needle = [0.0, 1.0].map(|share| seen(skin.needle(share)));
            assert!(needle[0] > 2.0 * leg[2] && needle[0] > needle[1], "{leg:?} {needle:?}");
        }
    }

    /// Every player, next to every sword, right beside lava, and next to everybody who
    /// blows up.
    #[test]
    fn nobody_looks_like_somebody_else_in_any_light() {
        let lamps = SWORDS.iter().map(|(_, ink)| *ink).chain(PLAYERS.iter().map(|(_, ink)| *ink));
        for lamp in lamps.chain([crate::lava::GLOW]) {
            for (i, (name, body)) in PLAYERS.iter().enumerate() {
                let mut outside = Outside::new(Vec2::ZERO, *body, neighbors(i, &ALL));
                outside.add(Vec2::X, lamp, 1.0);
                let deep = body.deep().bright(ANKLE).pure();
                for ink in [body.pure(), deep] {
                    let lit = outside.on(ink, Vec2::X * WIDE, 1.0);
                    // What counts is what's on the screen in the end.
                    let seen = |ink: Ink| {
                        let [red, green, blue] = tame(ink);
                        Ink(red, green, blue, 1.0)
                    };
                    let to = |other: Ink| apart(seen(lit), seen(other.pure()));
                    let nearest = neighbors(i, &ALL).into_iter().map(to).fold(f32::MAX, f32::min);
                    assert!(to(*body) < nearest, "{name} in {lamp:?}: {} {nearest}", to(*body));
                }
            }
        }
    }

    #[test]
    fn light_from_outside_fades_softly_across_a_spider() {
        let pink = Looks::default().colors(2).body;
        let mut outside = Outside::new(Vec2::ZERO, pink, neighbors(2, &[]));
        let ink = pink.pure();
        assert_eq!(outside.on(ink, Vec2::X, 1.0), ink);
        // A green blade on its right.
        outside.add(Vec2::X * 1.5, Ink(0.0, 1.0, 0.1, 1.0), 0.5);
        let green = |x: f32| outside.on(ink, Vec2::X * x, 1.0).1;
        let steps: Vec<f32> = (-12..=12).map(|i| green(i as f32 / 10.0)).collect();
        assert!(steps.is_sorted() && steps[24] > steps[0] + 0.1, "{steps:?}");
        // One smooth change: no step is much bigger than the others.
        let most = steps.windows(2).map(|two| two[1] - two[0]).fold(0.0, f32::max);
        assert!(most < (steps[24] - steps[0]) / 12.0, "{steps:?}");
        // And the head takes on less of it.
        assert!(outside.on(ink, Vec2::X, ON_HEAD).1 < green(1.0));
    }
}
