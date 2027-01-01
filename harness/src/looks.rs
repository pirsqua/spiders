//! Which color and head everybody has. Players wish for both by name, and here it's
//! decided who gets what, so that nobody can be mistaken for somebody else. It never
//! changes a match. Every computer works it out from the same match setup, so all of
//! them show the same.

use crate::png::Color;
use sim::{MatchConfig, PlayerSetup};

/// Name and color of everything a spider can be. The first ones are the seats' own,
/// for whoever has no wish. A new color only needs a line here, and one for the needles
/// of its spider in `client/src/draw.rs`.
pub const COLORS: [(&str, Color); 9] = [
    ("orange", [0xff, 0x8a, 0x14]),
    ("cyan", [0x14, 0xe0, 0xff]),
    ("pink", [0xff, 0x2e, 0x93]),
    ("lime", [0x9d, 0xff, 0x2e]),
    ("blue", [0x3d, 0x6b, 0xff]),
    ("red", [0xff, 0x30, 0x30]),
    ("violet", [0xb0, 0x4d, 0xff]),
    ("gold", [0xff, 0xd8, 0x4d]),
    ("mint", [0x14, 0xff, 0xb4]),
];

/// The heads by their names, in the order of the client's `HEADS`.
pub const HEADS: [&str; 3] = ["alien", "angry", "skull"];

/// Only bots have this one, so that nobody takes them for a person. It comes after the
/// others in the client's `HEADS`.
pub const BOT_HEAD: &str = "bot";

/// How different two colors have to be to fight each other, in steps of the OKLab color
/// space, where black and white are 1 apart. Pink and orange, the closest two of the
/// first four, have 0.23. Red and orange have 0.16, and in a fight that's a coin toss.
const CLEAR: f32 = 0.19;

/// A color as people see it: how bright it is, from green to red, and from blue to
/// yellow.
fn seen(color: Color) -> [f32; 3] {
    let [red, green, blue] = color.map(|part| {
        let part = f32::from(part) / 255.0;
        if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
    });
    let cone = |r: f32, g: f32, b: f32| (r * red + g * green + b * blue).cbrt();
    let long = cone(0.412_221, 0.536_333, 0.051_446);
    let middle = cone(0.211_903, 0.680_7, 0.107_397);
    let short = cone(0.088_302, 0.281_719, 0.629_979);
    [
        0.210_454 * long + 0.793_618 * middle - 0.004_072 * short,
        1.977_998 * long - 2.428_592 * middle + 0.450_594 * short,
        0.025_904 * long + 0.782_772 * middle - 0.808_676 * short,
    ]
}

/// How far apart two colors are, as places in `COLORS`.
fn apart(one: usize, other: usize) -> f32 {
    let (one, other) = (seen(COLORS[one].1), seen(COLORS[other].1));
    one.iter().zip(other).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
}

/// Whether two players can have these colors in the same match.
pub fn go_together(one: usize, other: usize) -> bool {
    apart(one, other) >= CLEAR
}

/// Whether somebody can have this color next to all of those.
pub fn is_free(color: usize, taken: &[usize]) -> bool {
    taken.iter().all(|other| go_together(color, *other))
}

/// The color with this name, as a place in `COLORS`.
pub fn color_called(name: &str) -> Option<usize> {
    COLORS.iter().position(|(color, _)| *color == name)
}

/// Gives everybody a color, as places in `COLORS`. Whoever sits further in front goes
/// first. So a wish comes true if nobody in front has the same or one that's too
/// close, and as soon as they take another one. The others get the color of their seat,
/// or the first one that's still free.
pub fn colors(wishes: &[&str]) -> Vec<usize> {
    let mut colors: Vec<Option<usize>> = vec![None; wishes.len()];
    let taken = |colors: &[Option<usize>]| colors.iter().flatten().copied().collect::<Vec<_>>();
    for (player, wish) in wishes.iter().enumerate() {
        colors[player] = color_called(wish).filter(|color| is_free(*color, &taken(&colors)));
    }
    for player in 0..wishes.len() {
        if colors[player].is_some() {
            continue;
        }
        let taken = taken(&colors);
        let seat = player % COLORS.len();
        let all = || std::iter::once(seat).chain(0..COLORS.len());
        // With more than five or so, some have to be close to each other.
        let free = all().find(|color| is_free(*color, &taken));
        let other = || all().find(|color| !taken.contains(color));
        colors[player] = free.or_else(other).or(Some(seat));
    }
    colors.into_iter().flatten().collect()
}

/// The colors of these players.
pub fn colors_of(players: &[PlayerSetup]) -> Vec<usize> {
    colors(&players.iter().map(|player| player.look.color.as_str()).collect::<Vec<_>>())
}

/// The color of everybody in a match.
pub fn colors_in(config: &MatchConfig) -> Vec<usize> {
    colors_of(&config.players)
}

/// The next color to the left or right that this player can have, next to these others.
/// It goes around at both ends. If there's no other one, it stays.
pub fn next_color(now: usize, by: isize, others: &[usize]) -> usize {
    let count = COLORS.len() as isize;
    let step = if by < 0 { -1 } else { 1 };
    let steps = (1..count).map(|i| (now as isize + step * i).rem_euclid(count) as usize);
    let mut steps = steps.filter(|color| is_free(*color, others));
    steps.next().unwrap_or(now)
}

/// The head of a player, as a place in `HEADS`. Two can have the same one, because the
/// color says who somebody is. A bot's is the one after the last.
pub fn head(seat: usize, wish: &str) -> usize {
    if wish == BOT_HEAD {
        return HEADS.len();
    }
    HEADS.iter().position(|head| *head == wish).unwrap_or(seat % HEADS.len())
}

/// What a head from `head` is called.
pub fn head_name(head: usize) -> &'static str {
    HEADS.get(head).copied().unwrap_or(BOT_HEAD)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(wishes: &[&str]) -> Vec<&'static str> {
        colors(wishes).into_iter().map(|color| COLORS[color].0).collect()
    }

    /// Old replays have no wishes in them, and look like they always did.
    #[test]
    fn without_a_wish_everybody_gets_the_color_of_their_seat() {
        for players in 0..=COLORS.len() {
            assert_eq!(colors(&vec![""; players]), (0..players).collect::<Vec<_>>());
        }
        assert_eq!(colors(&[""; 100]).len(), 100);
    }

    #[test]
    fn a_wish_comes_true_unless_somebody_in_front_has_it() {
        assert_eq!(names(&["violet", "gold"]), ["violet", "gold"]);
        // The same one, one that's too close, and one that doesn't exist.
        assert_eq!(names(&["red", "red", "orange", "spoon"]), ["red", "cyan", "lime", "blue"]);
        // As soon as nobody in front is too close, it's theirs.
        assert_eq!(names(&["gold", "orange"]), ["gold", "cyan"]);
        assert_eq!(names(&["blue", "orange"]), ["blue", "orange"]);
        // Whoever has no wish makes room.
        assert_eq!(names(&["", "orange"]), ["cyan", "orange"]);
    }

    #[test]
    fn the_first_four_go_together_and_near_twins_do_not() {
        let at = |name| color_called(name).unwrap();
        for (one, (name, _)) in COLORS.iter().enumerate() {
            for (other, (other_name, _)) in COLORS.iter().enumerate().take(one) {
                let far = apart(one, other);
                let names = (name, other_name, far);
                // No pair is so close to the limit that it's a matter of rounding.
                assert!((far - CLEAR).abs() > 0.004, "{names:?}");
                assert!(one > 3 || go_together(one, other), "{names:?}");
            }
        }
        for (one, other) in [("red", "orange"), ("red", "pink"), ("gold", "lime")] {
            assert!(!go_together(at(one), at(other)), "{one} {other}");
        }
    }

    /// However three people pick, there's a color for the fourth, and mostly more than
    /// one.
    #[test]
    fn four_people_can_always_be_told_apart() {
        let all = || 0..COLORS.len();
        let (mut cases, mut stuck) = (0, 0);
        for a in all() {
            for b in all().filter(|b| is_free(*b, &[a])) {
                for c in all().filter(|c| is_free(*c, &[a, b])) {
                    let left = all().filter(|color| is_free(*color, &[a, b, c])).count();
                    let names = [a, b, c].map(|color| COLORS[color].0);
                    assert!(left >= 1, "{names:?} leave nothing");
                    (cases, stuck) = (cases + 1, stuck + u32::from(left == 1));
                }
            }
        }
        assert!(stuck * 4 < cases, "{stuck} of {cases} times there's nothing to pick");
        // And every wish of four ends with four that go together.
        let names: Vec<&str> = COLORS.iter().map(|(name, _)| *name).chain([""]).collect();
        let count = names.len();
        for number in 0..count.pow(4) {
            let wishes = [1, 10, 100, 1000].map(|place| names[number / place % count]);
            let colors = colors(&wishes);
            for (i, color) in colors.iter().enumerate() {
                assert!(is_free(*color, &colors[..i]), "{wishes:?} {colors:?}");
            }
        }
    }

    #[test]
    fn stepping_skips_what_others_have() {
        let at = |name: &str| color_called(name).unwrap();
        let next = |now, by, others: &[&str]| {
            let others: Vec<usize> = others.iter().map(|name| at(name)).collect();
            COLORS[next_color(at(now), by, &others)].0
        };
        assert_eq!(next("orange", 1, &[]), "cyan");
        assert_eq!(next("orange", -1, &[]), "mint");
        assert_eq!(next("orange", 1, &["cyan", "pink", "lime"]), "blue");
        assert_eq!(next("orange", -1, &["cyan", "pink", "lime"]), "violet");
    }

    #[test]
    fn heads_go_by_name_or_by_seat() {
        assert_eq!([0, 1, 2, 3].map(|seat| head(seat, "")), [0, 1, 2, 0]);
        assert_eq!((head(0, "skull"), head(1, "helmet")), (2, 1));
        assert_eq!([head(0, "skull"), head(0, "bot")].map(head_name), ["skull", "bot"]);
    }
}
