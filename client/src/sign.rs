//! Big words, and the score. The words are wide capitals like the ones on an old
//! screen. They come and go in a short storm of static, and stand still in
//! between, so that anyone can read them.

use crate::paint::{Ink, Painter, chance};
use crate::spider::Colors;
use sim::Vec2;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
const BLACK: Ink = Ink::hex(0x030208);

/// Height of a letter on its grid.
const HIGH: f32 = 20.0;
/// How far the letters lean over, for each step up.
const LEAN: f32 = 0.12;
/// The way a line runs: slightly up.
const TILT: Vec2 = Vec2::new(0.9986, 0.0523);
/// White space between two letters, on average.
const SPACING: f32 = 2.4;
/// Width of a space.
const SPACE: f32 = 8.0;

/// Seconds of static when a word comes, and how much later a second line does.
const COMES: f32 = 0.26;
const SECOND: f32 = 0.12;
/// Seconds until it's gone, once its time is over.
const LEAVES: f32 = 0.20;

/// The outlines of a letter, as points on a grid that's 20 high. A point is two
/// characters, across and up, which count from 0 to 9 and go on with a, b, c.
/// Outlines go around counterclockwise, and holes clockwise. Round letters have
/// their corners cut off at the top left and the bottom right.
fn drawing(letter: char) -> &'static str {
    match letter.to_ascii_uppercase() {
        'A' => "00 60 65 95 90 f0 fk 5k 0f, 69 6f 9f 99",
        'B' => "00 c0 f3 f8 da fc fh ck 0k, 65 68 98 95, 6c 6f 9f 9c",
        'C' => "00 b0 f4 f8 98 95 65 6f 9f 9c fc fk 4k 0g",
        'D' => "00 b0 f4 fg bk 0k, 65 6f 8f 9e 96 85",
        'E' => "00 b0 d2 d5 65 68 b8 bc 6c 6f df dk 0k",
        'F' => "00 60 67 b7 bb 6b 6f df dk 0k",
        'G' => "00 b0 f4 fb 8b 88 98 95 65 6f 9f 9e fe fk 4k 0g",
        'H' => "00 60 68 98 90 f0 fk 9k 9d 6d 6k 0k",
        'I' => "00 60 6k 0k",
        'J' => "00 90 d4 dk 7k 75 05",
        'K' => "00 60 66 77 a0 g0 bb gk 9k 6d 6k 0k",
        'L' => "00 a0 d3 d5 65 6k 0k",
        'M' => "00 60 6a 94 d4 ga g0 m0 mk fk bc 7k 0k",
        'N' => "00 60 6a b0 h0 hk bk ba 6k 0k",
        'O' => "00 b0 f4 fk 4k 0g, 65 6f 9f 95",
        'P' => "00 60 66 c6 f9 fh ck 0k, 6b 6f 9f 9b",
        'Q' => "00 80 a2 b0 h0 f4 fk 4k 0g, 65 6f 9f 95",
        'R' => "00 60 67 87 90 g0 e8 fa fh ck 0k, 6c 6f 9f 9c",
        'S' => "00 b0 f4 fc 6c 6f ff fk 4k 0g 08 98 95 05",
        'T' => "50 b0 bf gf gk 0k 0f 5f",
        'U' => "00 b0 f4 fk 9k 95 65 6k 0k",
        'V' => "50 b0 gk ak 88 6k 0k",
        'W' => "30 90 cb f0 l0 ok ik h8 ef af 78 6k 0k",
        'X' => "00 70 96 b0 i0 da ik bk 9e 7k 0k 5a",
        'Y' => "60 c0 c7 ik bk 9d 7k 0k 67",
        'Z' => "00 f0 f5 75 ff fk 0k 0f 8f 05",
        '0' => "00 b0 f4 fk 4k 0g, 65 6f 9f 95",
        '1' => "30 90 9k 4k 0g 0b 3b",
        '2' => "00 f0 f5 65 68 b8 fc fk 4k 0g 0f 9f 9c 4c 08",
        '3' => "00 b0 f4 f8 da fc fk 0k 0f 9f 9c 4c 48 98 95 05",
        '4' => "90 f0 fk 9k 9c 6c 6k 0k 07 97",
        '5' => "00 b0 f4 fc 6c 6f ff fk 0k 08 98 95 05",
        '6' => "00 b0 f4 fc 6c 6f ff fk 4k 0g, 65 68 98 95",
        '7' => "30 90 ff fk 0k 0f 8f",
        '8' => "00 b0 f4 f8 da fc fk 4k 0g 0c 2a 08, 65 68 98 95, 6c 6f 9f 9c",
        '9' => "00 b0 f4 fk 4k 0g 08 98 95 05, 6c 6f 9f 9c",
        '!' => "17 57 6k 0k, 00 60 65 05",
        '.' => "00 50 55 05",
        '-' => "08 a8 ad 0d",
        _ => "",
    }
}

/// Makes a heavy letter lighter and wider: strokes get thinner, and the room
/// between them grows. That's what turns it from a poster into a machine.
fn widen(at: Vec2, wide: f32) -> Vec2 {
    let stretch = |x: f32, all: f32, stroke: f32, thin: f32, more: f32| {
        if all < stroke * 2.0 {
            return x * thin;
        }
        let inside = (x - stroke).clamp(0.0, all - stroke * 2.0);
        let outside = x.min(stroke) + (x - (all - stroke)).max(0.0);
        outside * thin + inside * (1.0 + more / (all - stroke * 2.0).max(1.0))
    };
    Vec2::new(stretch(at.x, wide, 6.0, 0.72, 5.5), stretch(at.y, HIGH, 5.0, 0.76, 2.4))
}

struct Glyph {
    outlines: Vec<Vec<Vec2>>,
    wide: f32,
}

impl Glyph {
    fn new(letter: char) -> Self {
        let step = |c: Option<char>| c.and_then(|c| c.to_digit(36)).unwrap_or(0) as f32;
        let point = |pair: &str| {
            let mut both = pair.chars();
            Vec2::new(step(both.next()), step(both.next()))
        };
        let mut outlines: Vec<Vec<Vec2>> = drawing(letter)
            .split(',')
            .map(|outline| outline.split_whitespace().map(point).collect())
            .collect();
        let widest =
            |outlines: &[Vec<Vec2>]| outlines.iter().flatten().map(|at| at.x).fold(0.0, f32::max);
        let wide = widest(&outlines);
        outlines.iter_mut().flatten().for_each(|at| *at = widen(*at, wide));
        let wide = widest(&outlines);
        Glyph { outlines, wide }
    }

    /// Where the letter begins and ends at this height.
    fn sides(&self, high: f32) -> Option<(f32, f32)> {
        let found = crossings(&self.outlines, high, high);
        Some((found.first()?.0, found.last()?.0))
    }

    /// How far a spot is from the letter's outline.
    fn distance(&self, spot: Vec2) -> f32 {
        let mut closest = f32::MAX;
        for outline in &self.outlines {
            for (i, a) in outline.iter().enumerate() {
                let along = outline[(i + 1) % outline.len()] - *a;
                let share = (spot - *a).dot(along) / along.length_squared();
                closest = closest.min(spot.distance(*a + along * share.clamp(0.0, 1.0)));
            }
        }
        closest
    }

    /// The letter as four-cornered pieces without dents, which is all that the
    /// painter can fill. It's cut into slices at the height of every corner, and
    /// at a few `more` heights.
    fn pieces(&self, more: &[f32]) -> Vec<[Vec2; 4]> {
        let mut heights: Vec<f32> = self.outlines.iter().flatten().map(|at| at.y).collect();
        heights.extend(more);
        heights.sort_by(f32::total_cmp);
        heights.dedup();
        let mut pieces = Vec::new();
        for slice in heights.windows(2) {
            let (low, high) = (slice[0], slice[1]);
            for [left, right] in crossings(&self.outlines, low, high).as_chunks().0 {
                pieces.push([
                    Vec2::new(left.0, low),
                    Vec2::new(right.0, low),
                    Vec2::new(right.1, high),
                    Vec2::new(left.1, high),
                ]);
            }
        }
        pieces
    }
}

/// Every line that goes all the way through a slice, from left to right: where
/// it is at the bottom and at the top of the slice.
fn crossings(outlines: &[Vec<Vec2>], low: f32, high: f32) -> Vec<(f32, f32)> {
    let mut found = Vec::new();
    for outline in outlines {
        for (i, a) in outline.iter().enumerate() {
            let b = outline[(i + 1) % outline.len()];
            if a.y.min(b.y) <= low && a.y.max(b.y) >= high && a.y != b.y {
                let across = |y: f32| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                found.push((across(low), across(high)));
            }
        }
    }
    found.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
    found
}

/// How far apart two letters have to be to look evenly spaced. What counts is
/// the area between them, and deep gaps like the one next to an L only a bit.
fn spacing(left: &Glyph, right: &Glyph) -> f32 {
    let gap = |n: i32| {
        let high = 1.0 + 2.0 * n as f32;
        let before = left.sides(high).map_or(9.0, |sides| left.wide - sides.1);
        let after = right.sides(high).map_or(9.0, |sides| sides.0);
        before + after
    };
    let area: f32 = (0..10).map(|n| gap(n).min(4.5)).sum::<f32>() / 10.0;
    let closest = (0..10).map(gap).fold(f32::MAX, f32::min);
    (SPACING - area).max(1.6 - closest)
}

/// The letters of a line and where each one starts, and how long the line is.
fn lay_out(line: &str) -> (Vec<(Glyph, f32)>, f32) {
    let mut letters: Vec<(Glyph, f32)> = Vec::new();
    let (mut end, mut space) = (0.0, false);
    for letter in line.chars() {
        if letter == ' ' {
            space = true;
            continue;
        }
        let glyph = Glyph::new(letter);
        let start = match letters.last() {
            Some(_) if space => end + SPACE,
            Some((before, _)) => end + spacing(before, &glyph),
            None => 0.0,
        };
        end = start + glyph.wide;
        space = false;
        letters.push((glyph, start));
    }
    (letters, end)
}

/// Words that come out of static, stand there, and break up again.
#[derive(Default)]
pub struct Sign {
    words: String,
    colors: Option<Colors>,
    /// Seconds since the words came. Below 0 they're still on their way.
    age: f32,
    /// How long ago its time was over.
    off: f32,
}

impl Sign {
    /// New words wait for so many seconds before they come.
    pub fn update(&mut self, words: &str, colors: Colors, wait: f32, seconds: f32) {
        self.age += seconds;
        if words.is_empty() {
            self.off += seconds;
        } else if self.words != words || self.off > 0.0 {
            *self = Sign { words: words.into(), colors: Some(colors), age: -wait, off: 0.0 };
        }
    }

    /// `top` is the middle of the upper edge of the screen, and `size` how big
    /// the screen is.
    pub fn paint(&self, painter: &mut Painter, top: Vec2, size: Vec2) {
        if self.age < 0.0 || self.off > LEAVES {
            return;
        }
        let mut lines = self.words.lines();
        let Some(first) = lines.next() else { return };
        let (letters, long) = lay_out(first);
        let at = top - Vec2::Y * size.y * 0.165;
        let unit = (size.y * 0.115 / HIGH).min(size.x * 0.80 / long);
        self.paint_line(painter, &Line { letters, long, at, unit, wait: 0.0 });
        // A second line stands under the end of the first one.
        if let Some(second) = lines.next() {
            let (letters, short) = lay_out(second);
            let small = unit * 0.42;
            let right = (long * unit - short * small) / 2.0 - 2.0 * unit;
            let at = at + TILT.rotate(Vec2::new(right, -HIGH * 0.98 * unit));
            self.paint_line(painter, &Line { letters, long: short, at, unit: small, wait: SECOND });
        }
    }

    fn paint_line(&self, painter: &mut Painter, line: &Line) {
        let age = self.age - line.wait;
        let Some(colors) = self.colors else { return };
        if age < 0.0 {
            return;
        }
        let (body, other) = (vivid(colors.body), vivid(colors.blade));
        // It breaks when it comes and when it goes. In between there's only a
        // twitch now and then, too small to get in the way of reading.
        let coming = 1.0 - (age / COMES).min(1.0);
        let leaving = (self.off / LEAVES).min(1.0);
        let twitch = if (age - 0.9).rem_euclid(2.1) < 0.10 && age > 0.9 { 0.9 } else { 0.0 };
        let broken = (9.0 * coming * coming).max(16.0 * leaving).max(twitch);
        let there = (age / 0.05).min(1.0) * (1.0 - leaving);
        let beat = (self.age * 24.0) as u32;
        let shift = |high: f32| {
            let band = BANDS.iter().filter(|edge| **edge <= high).count() as u32;
            (chance(beat * 7 + band * 3) * 2.0 - 1.0) * broken
        };
        let whole = |glyph: &Glyph, by: f32| {
            let mut shapes = glyph.pieces(&BANDS);
            for shape in &mut shapes {
                let x = by + shift((shape[0].y + shape[2].y) / 2.0);
                shape.iter_mut().for_each(|at| at.x += x);
            }
            shapes
        };
        let ghost = 0.95 + 0.25 * broken;

        paint_halo(painter, line, body, there);
        line.fill(painter, |glyph| fat(glyph, 1.5), |_| BLACK.faded(0.8 * there));
        line.fill(painter, |glyph| whole(glyph, -ghost), |_| other.bright(1.4).faded(there));
        line.fill(painter, |glyph| whole(glyph, ghost), |_| body.bright(0.8).faded(there));
        line.fill(
            painter,
            |glyph| whole(glyph, 0.0),
            |high| body.mix(WHITE, 0.25 + 0.60 * high).bright(1.7).faded(there),
        );
    }
}

/// Where the static tears a letter apart.
const BANDS: [f32; 5] = [3.1, 5.3, 11.4, 13.2, 17.0];

/// A soft light around the whole line. It gets weaker with the distance to the
/// closest letter, so that it's even where two of them stand side by side.
fn paint_halo(painter: &mut Painter, line: &Line, ink: Ink, power: f32) {
    const STEP: f32 = 1.25;
    const FAR: f32 = 7.0;
    let across = ((line.long + FAR * 2.0) / STEP) as usize + 2;
    let up = ((HIGH + FAR * 2.0) / STEP) as usize + 2;
    let spot = |x: usize, y: usize| Vec2::new(x as f32, y as f32) * STEP - Vec2::splat(FAR);
    let mut away = vec![FAR; across * up];
    for (glyph, start) in &line.letters {
        let first = (start / STEP) as usize;
        let last = (((start + glyph.wide + FAR * 2.0) / STEP) as usize + 2).min(across);
        for x in first..last {
            for y in 0..up {
                let far = glyph.distance(spot(x, y) - Vec2::X * *start);
                let away = &mut away[x * up + y];
                *away = away.min(far);
            }
        }
    }
    let light = |x: usize, y: usize| {
        let near = 1.0 - away[x * up + y] / FAR;
        (line.place(spot(x, y)), ink.bright(1.25).faded(0.55 * near * near * power))
    };
    for x in 1..across {
        for y in 1..up {
            painter.blend([light(x - 1, y - 1), light(x, y - 1), light(x, y), light(x - 1, y)]);
        }
    }
}

/// A letter that got bigger by so much on all sides.
fn fat(glyph: &Glyph, by: f32) -> Vec<[Vec2; 4]> {
    let mut shapes = glyph.pieces(&[]);
    shapes.extend(ring(glyph, 0.0, by));
    shapes
}

/// A band along the outlines of a letter, from so far outside to so far.
/// Numbers below 0 are inside.
fn ring(glyph: &Glyph, from: f32, to: f32) -> Vec<[Vec2; 4]> {
    let mut shapes = Vec::new();
    for outline in &glyph.outlines {
        let (near, far) = (moved_out(outline, from), moved_out(outline, to));
        for i in 0..outline.len() {
            let j = (i + 1) % outline.len();
            shapes.push([near[i], near[j], far[j], far[i]]);
        }
    }
    shapes
}

fn moved_out(outline: &[Vec2], by: f32) -> Vec<Vec2> {
    let count = outline.len();
    let corner = |i: usize| {
        let (before, after) = (outline[(i + count - 1) % count], outline[(i + 1) % count]);
        outline[i] + miter(before, outline[i], after) * by
    };
    (0..count).map(corner).collect()
}

/// A line of letters and its place on the screen.
struct Line {
    letters: Vec<(Glyph, f32)>,
    /// How long it is on the letters' grid.
    long: f32,
    /// Its middle, and how big one step of the grid is.
    at: Vec2,
    unit: f32,
    /// How much later it comes than the first line.
    wait: f32,
}

impl Line {
    /// From the grid to the screen.
    fn place(&self, corner: Vec2) -> Vec2 {
        let apart = corner - Vec2::new(self.long, HIGH) / 2.0;
        let leaning = Vec2::new(apart.x + apart.y * LEAN, apart.y);
        self.at + TILT.rotate(leaning) * self.unit
    }

    /// Paints the same thing for every letter. The ink depends on the height,
    /// from 0 to 1.
    fn fill(
        &self,
        painter: &mut Painter,
        shapes: impl Fn(&Glyph) -> Vec<[Vec2; 4]>,
        ink: impl Fn(f32) -> Ink,
    ) {
        for (glyph, start) in &self.letters {
            for shape in shapes(glyph) {
                painter
                    .blend(shape.map(|at| (self.place(at + Vec2::X * *start), ink(at.y / HIGH))));
            }
        }
    }
}

/// The same color with less of a gray veil.
fn vivid(ink: Ink) -> Ink {
    let pure = |light: f32| light.powf(1.2);
    Ink(pure(ink.0), pure(ink.1), pure(ink.2), 1.0)
}

/// How a corner moves when both of its sides move out by 1.
fn miter(before: Vec2, at: Vec2, after: Vec2) -> Vec2 {
    let out = |from: Vec2, to: Vec2| {
        let along = (to - from).normalize_or_zero();
        Vec2::new(along.y, -along.x)
    };
    let (a, b) = (out(before, at), out(at, after));
    (a + b) / (1.0 + a.dot(b)).max(0.35)
}

/// One player's place in the score.
pub struct Score {
    pub ink: Ink,
    pub wins: u32,
    pub standing: bool,
}

/// How much room each player has in the score, in percent of the window's
/// height. Online, their name stands below it.
pub fn score_width(needed: u32) -> f32 {
    (12.0 * needed as f32 + 52.0) / 7.2
}

/// For each player, one mark for every round it takes to win: a tall one for
/// each win, and a low one for each that's still missing. The difference is in
/// the shape too, so you can read it without looking for long. Someone who's
/// down turns dark.
pub fn paint_score(painter: &mut Painter, top: Vec2, size: Vec2, scores: &[Score], needed: u32) {
    let unit = size.y / 720.0;
    let (step, tall, low) = (12.0, 15.0, 4.0);
    let wide = score_width(needed) * 7.2;
    let left = -wide * scores.len() as f32 / 2.0 + 13.0;
    for (i, score) in scores.iter().enumerate() {
        let mut mark = |n: u32, high: f32, margin: f32, ink: Ink| {
            let foot = Vec2::new(left + wide * i as f32 + step * n as f32, -24.0);
            let corner = |x: f32, y: f32| top + (foot + Vec2::new(x + y * 0.3, y)) * unit;
            let (from, to, end) = (-margin, 8.0 + margin, high + margin);
            painter.shape(
                &[corner(from, -margin), corner(to, -margin), corner(to, end), corner(from, end)],
                ink,
            );
        };
        let power = if score.standing { 1.35 } else { 0.28 };
        for n in 0..needed {
            let high = if n < score.wins { tall } else { low };
            mark(n, high, 2.0, BLACK);
        }
        for n in 0..needed {
            let (high, ink) =
                if n < score.wins { (tall, score.ink) } else { (low, score.ink.bright(0.45)) };
            mark(n, high, 0.0, ink.bright(power));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!.-";

    #[test]
    fn a_sign_comes_and_goes() {
        let ink = Colors { body: Ink(1.0, 0.5, 0.0, 1.0), blade: Ink(0.0, 0.2, 1.0, 1.0) };
        let mut sign = Sign::default();
        let shows = |sign: &Sign| {
            let mut painter = Painter::default();
            sign.paint(&mut painter, Vec2::ZERO, Vec2::new(16.0, 9.0));
            painter.colors.iter().any(|color| color[0] > 0.5)
        };
        assert!(!shows(&sign));
        for _ in 0..60 {
            sign.update("Round 1", ink, 0.2, 1.0 / 60.0);
        }
        assert!(shows(&sign));
        for _ in 0..60 {
            sign.update("", ink, 0.0, 1.0 / 60.0);
        }
        assert!(!shows(&sign));
        sign.update("Round 1", ink, 0.2, 1.0);
        sign.update("Round 1", ink, 0.2, 1.0);
        assert!(shows(&sign));
    }

    #[test]
    fn every_letter_is_drawn_and_the_right_way_around() {
        for letter in LETTERS.chars() {
            let drawing = drawing(letter);
            let points = drawing.split(',').flat_map(str::split_whitespace);
            for point in points {
                assert_eq!(point.chars().filter(|c| c.is_digit(36)).count(), 2, "{letter} {point}");
                assert_eq!(point.len(), 2, "{letter} {point}");
            }
            let glyph = Glyph::new(letter);
            assert!(glyph.wide > 0.0, "{letter}");
            // A step to the left of an outline is inside the letter, and a step
            // to the right isn't.
            let inside = |at: Vec2| {
                let sides = crossings(&glyph.outlines, at.y, at.y);
                sides.iter().filter(|side| side.0 < at.x).count() % 2 == 1
            };
            for outline in &glyph.outlines {
                for (i, from) in outline.iter().enumerate() {
                    let to = outline[(i + 1) % outline.len()];
                    let left = (to - *from).normalize().perp() * 0.05;
                    let middle = from.lerp(to, 0.47);
                    assert!(inside(middle + left), "{letter} {from} {to}");
                    assert!(!inside(middle - left), "{letter} {from} {to}");
                }
            }
        }
    }

    #[test]
    fn letters_never_touch() {
        for line in ["ORANGE WINS", "ROUND 1", "NOBODY WINS", "VIOLET WINS", LETTERS] {
            let (letters, long) = lay_out(line);
            assert!(long > 0.0);
            for pair in letters.windows(2) {
                let [(left, start), (right, next)] = pair else { continue };
                for high in 1..HIGH as i32 {
                    let high = high as f32;
                    let ends = left.sides(high).map(|sides| start + sides.1);
                    let begins = right.sides(high).map(|sides| next + sides.0);
                    if let (Some(ends), Some(begins)) = (ends, begins) {
                        assert!(begins - ends > 0.7, "{line}: {ends} {begins}");
                    }
                }
            }
        }
    }
}
