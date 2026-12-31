//! How light runs through a spider. It's hottest in the middle of the head, has the
//! player's own color at the rim, and gets deeper and darker on the way down the legs.
//! Then it burns once more in the needles at their ends, in the color of the blade.

use crate::paint::Ink;
use crate::spider::Colors;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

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
pub struct Skin {
    heart: Ink,
    rim: Ink,
    knee: Ink,
    ankle: Ink,
    burning: Ink,
    cooler: Ink,
    tip: Ink,
}

impl Skin {
    /// `power` is how bright all of it is, from 0 to 1.
    pub fn new(colors: Colors, power: f32) -> Skin {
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
        }
    }

    /// In the head, from 0 in its middle to 1 at its rim.
    pub fn head(&self, out: f32) -> Ink {
        self.heart.mix(self.rim, cools(out))
    }

    /// Along a leg, from 0 at the hip to 1 at the ankle.
    pub fn leg(&self, share: f32) -> Ink {
        if share < KNEE_AT {
            self.rim.mix(self.knee, share / KNEE_AT)
        } else {
            self.knee.mix(self.ankle, (share - KNEE_AT) / (1.0 - KNEE_AT))
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::PLAYERS;
    use crate::looks::Looks;
    use harness::looks::go_together;

    /// How different two colors are when both are as bright as they can be.
    fn apart(one: Ink, other: Ink) -> f32 {
        let hue = |Ink(red, green, blue, _): Ink| {
            let most = red.max(green).max(blue).max(1.0e-3);
            [red, green, blue].map(|part| (part.max(0.0) / most).sqrt())
        };
        let both = hue(one).into_iter().zip(hue(other));
        both.map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
    }

    fn seen(Ink(red, green, blue, _): Ink) -> f32 {
        0.21 * red + 0.72 * green + 0.07 * blue
    }

    #[test]
    fn a_hot_head_still_has_the_color_of_its_player() {
        for (i, (name, body)) in PLAYERS.iter().enumerate() {
            for out in [0.0, 0.5, 1.0] {
                let ink = head_ink(*body, out);
                for other in (0..PLAYERS.len()).filter(|other| go_together(i, *other)) {
                    let (theirs, other) = PLAYERS[other];
                    let (own, wrong) = (apart(ink, *body), apart(ink, other));
                    assert!(own < wrong, "{name} at {out}: {own}, {theirs}: {wrong}");
                }
            }
        }
    }

    #[test]
    fn light_gets_darker_down_a_leg_and_burns_at_its_end() {
        for player in 0..PLAYERS.len() {
            let skin = Skin::new(Looks::default().colors(player), 1.0);
            let heart = seen(skin.head(0.0));
            let leg = [0.0, KNEE_AT, 1.0].map(|share| seen(skin.leg(share)));
            assert!(heart > leg[0] && leg[0] > leg[1] && leg[1] > leg[2], "{heart} {leg:?}");
            let needle = [0.0, 1.0].map(|share| seen(skin.needle(share)));
            assert!(needle[0] > 2.0 * leg[2] && needle[0] > needle[1], "{leg:?} {needle:?}");
        }
    }
}
