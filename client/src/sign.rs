//! Neon signs: big words made of glass tubes, and the score.

use crate::paint::{Ink, Painter, chance};
use sim::Vec2;

/// Seconds until the light in the tubes is gone.
const SWITCH_OFF: f32 = 0.35;

/// How to bend the tubes for a letter: points on a grid that's 4 wide and 6
/// high, two digits each. A space starts another tube.
fn tubes(letter: char) -> &'static str {
    match letter.to_ascii_uppercase() {
        'A' => "0004264440 0343",
        'B' => "00063645443303 3342413000",
        'C' => "4536160501103041",
        'D' => "00062644422000",
        'E' => "46060040 0333",
        'F' => "460600 0333",
        'G' => "45361605011030414323",
        'H' => "0006 4046 0343",
        'I' => "2026",
        'J' => "4641301001",
        'K' => "0006 460340",
        'L' => "060040",
        'M' => "0006234640",
        'N' => "00064046",
        'O' => "160501103041453616",
        'P' => "00063645443303",
        'Q' => "160501103041453616 2240",
        'R' => "00063645443303 2340",
        'S' => "453616050413334241301001",
        'T' => "0646 2026",
        'U' => "060110304146",
        'V' => "062046",
        'W' => "0610233046",
        'X' => "0046 0640",
        'Y' => "062346 2320",
        'Z' => "06460040",
        '0' => "160501103041453616 1135",
        '1' => "152620",
        '2' => "05163645440040",
        '3' => "05163645443313 334241301001",
        '4' => "360242 3330",
        '5' => "460603334241301001",
        '6' => "4536160501103041423303",
        '7' => "064620",
        '8' => "130405163645443342413010010213 1333",
        '9' => "43130405163645413010",
        '!' => "2622 2020",
        '.' => "2020",
        '-' => "1333",
        _ => "",
    }
}

/// Words that go on and off like a sign on a wall: with a flicker.
#[derive(Default)]
pub struct Sign {
    words: String,
    ink: Ink,
    age: f32,
    /// How long ago it was switched off.
    off: f32,
}

impl Sign {
    pub fn update(&mut self, words: &str, ink: Ink, seconds: f32) {
        self.age += seconds;
        if words.is_empty() {
            self.off += seconds;
        } else if self.words != words || self.off > 0.0 {
            *self = Sign { words: words.into(), ink, ..Sign::default() };
        }
    }

    /// `at` is the middle of the first line, and `high` how high a letter is.
    pub fn paint(&self, painter: &mut Painter, at: Vec2, high: f32) {
        if self.off > SWITCH_OFF {
            return;
        }
        let unit = high / 6.0;
        for (row, line) in self.words.lines().enumerate() {
            let unit = if row == 0 { unit } else { unit * 0.42 };
            let step = 5.7 * unit;
            let count = line.chars().count() as f32;
            let start =
                at + Vec2::new(-(count - 0.3) * step / 2.0, -high * (0.5 + 1.5 * row as f32));
            for (n, letter) in line.chars().enumerate() {
                let corner = start + Vec2::X * step * n as f32;
                let power = self.power(n as u32 + 40 * row as u32);
                if power > 0.0 {
                    letter_tubes(painter, letter, corner, unit, self.ink, power);
                }
            }
        }
    }

    /// A tube needs a moment to start, and stutters while it does.
    fn power(&self, letter: u32) -> f32 {
        if self.off > 0.0 {
            let blink = chance((self.off * 30.0) as u32 * 11 + letter);
            let left = 1.0 - self.off / SWITCH_OFF;
            return if blink < left { 0.25 + 0.75 * left } else { 0.0 };
        }
        let age = self.age - 0.022 * letter as f32 - 0.16 * chance(letter * 7 + 3);
        if age < 0.0 {
            return 0.0;
        }
        if age < 0.30 {
            let blink = chance((age * 26.0) as u32 * 13 + letter);
            return if blink > 0.45 { 1.25 } else { 0.10 };
        }
        1.0 + 0.8 * (-(age - 0.30) * 7.0).exp()
    }
}

fn letter_tubes(painter: &mut Painter, letter: char, at: Vec2, unit: f32, ink: Ink, power: f32) {
    let white = Ink(1.0, 1.0, 1.0, 1.0);
    let core = ink.mix(white, 0.62).bright(3.4 * power);
    for tube in tubes(letter).split(' ') {
        let digits: Vec<f32> =
            tube.chars().filter_map(|c| c.to_digit(10)).map(|digit| digit as f32).collect();
        let corners: Vec<Vec2> =
            digits.as_chunks().0.iter().map(|[x, y]| at + Vec2::new(*x, *y) * unit).collect();
        let path = rounded(&corners);
        if let [dot] = path[..] {
            painter.glow(dot, unit * 1.6, ink.bright(0.8 * power));
            painter.circle(dot, unit * 0.42, core);
        }
        let glow: Vec<_> =
            path.iter().map(|at| (*at, unit * 4.2, ink.bright(0.22 * power))).collect();
        if glow.len() > 1 {
            painter.ribbon(&glow, true);
        }
        for pair in path.windows(2) {
            painter.line(pair[0], pair[1], unit * 0.62, Ink(0.012, 0.012, 0.02, 1.0));
        }
        for pair in path.windows(2) {
            painter.line(pair[0], pair[1], unit * 0.40, core);
        }
    }
}

/// Glass bends, it doesn't have sharp corners. Cuts every corner off twice.
fn rounded(corners: &[Vec2]) -> Vec<Vec2> {
    let mut path = corners.to_vec();
    path.dedup();
    for _ in 0..2 {
        if path.len() < 3 {
            break;
        }
        let mut next = vec![path[0]];
        for (i, pair) in path.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if i > 0 {
                next.push(a.lerp(b, 0.22));
            }
            if i + 2 < path.len() {
                next.push(a.lerp(b, 0.78));
            }
        }
        next.push(path[path.len() - 1]);
        path = next;
    }
    path
}

/// One player's place in the score.
pub struct Score {
    pub ink: Ink,
    pub wins: u32,
    pub standing: bool,
}

/// A row of lamps for each player, one for every round it takes to win. A small
/// face in front shows whose they are, and closes its eyes when it's down.
pub fn paint_score(painter: &mut Painter, at: Vec2, unit: f32, scores: &[Score], needed: u32) {
    let step = 1.15 * unit;
    let wide = step * needed as f32 + 4.2 * unit;
    let start = at - Vec2::X * wide * (scores.len() as f32 - 1.0) / 2.0;
    for (i, score) in scores.iter().enumerate() {
        let left = start + Vec2::X * (wide * i as f32 - (wide - 2.6 * unit) / 2.0);
        let ink = score.ink.bright(if score.standing { 1.0 } else { 0.42 });
        painter.circle(left, unit * 0.86, ink.bright(1.1));
        painter.circle(left, unit * 0.66, ink.bright(0.10));
        for eye in [-1.0, 1.0f32] {
            let spot = left + Vec2::new(eye * 0.27, 0.05) * unit;
            if score.standing {
                painter.circle(spot, unit * 0.19, Ink(1.0, 1.0, 1.0, 1.0).bright(1.6));
            } else {
                let half = Vec2::X * unit * 0.17;
                painter.taper(spot - half, spot + half, unit * 0.1, unit * 0.1, ink.bright(2.0));
            }
        }
        for lamp in 0..needed {
            let spot = left + Vec2::X * (1.75 * unit + step * lamp as f32);
            if lamp < score.wins {
                painter.glow(spot, unit * 1.7, score.ink.bright(0.7));
                painter.circle(
                    spot,
                    unit * 0.44,
                    score.ink.mix(Ink(1.0, 1.0, 1.0, 1.0), 0.5).bright(2.6),
                );
            } else {
                painter.circle(spot, unit * 0.40, score.ink.bright(0.34));
                painter.circle(spot, unit * 0.27, Ink(0.0, 0.0, 0.0, 1.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_that_messages_use_has_tubes() {
        let words = "ROUND 0123456789 WINS THE MATCH NOBODY PAUSED Violet Gold Lime Blue Red Pink \
            Cyan Orange!";
        for letter in words.chars().filter(|letter| *letter != ' ') {
            let digits = tubes(letter).chars().filter(char::is_ascii_digit).count();
            assert!(digits >= 4, "{letter}");
            for tube in tubes(letter).split(' ') {
                assert_eq!(tube.len() % 2, 0, "{letter}: {tube}");
            }
        }
    }

    #[test]
    fn a_sign_goes_on_and_off() {
        let ink = Ink(1.0, 0.5, 0.0, 1.0);
        let mut sign = Sign::default();
        let bright = |sign: &Sign| {
            let mut painter = Painter::default();
            sign.paint(&mut painter, Vec2::ZERO, 1.0);
            painter.colors.iter().any(|color| color[0] > 1.0)
        };
        assert!(!bright(&sign));
        for _ in 0..60 {
            sign.update("Round 1", ink, 1.0 / 60.0);
        }
        assert!(bright(&sign));
        for _ in 0..60 {
            sign.update("", ink, 1.0 / 60.0);
        }
        assert!(!bright(&sign));
        sign.update("Round 1", ink, 1.0);
        sign.update("Round 1", ink, 1.0);
        assert!(bright(&sign));
    }

    #[test]
    fn rounding_keeps_both_ends() {
        let corners = [Vec2::ZERO, Vec2::new(0.0, 6.0), Vec2::new(4.0, 6.0)];
        let path = rounded(&corners);
        assert_eq!((path[0], path[path.len() - 1]), (corners[0], corners[2]));
        assert!(path.len() > 4);
        assert!(path.iter().all(|point| point.distance(corners[1]) > 0.3));
    }
}
