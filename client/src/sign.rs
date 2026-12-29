//! Big words, and the score. The words look like the sign of an old arcade: heavy
//! leaning capitals with light that sets behind blinds, a neon rim and some depth.
//! And a blade goes through every one of them.

use crate::paint::{Ink, Painter};
use crate::spider::Colors;
use sim::Vec2;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
const BLACK: Ink = Ink::hex(0x030208);

/// Height of a letter on its grid.
const HIGH: f32 = 20.0;
/// How far the letters lean over, for each step up.
const LEAN: f32 = 0.20;
/// The way a line runs: slightly up.
const TILT: Vec2 = Vec2::new(0.9986, 0.0523);
/// White space between two letters, on average.
const SPACING: f32 = 2.4;
/// Width of a space.
const SPACE: f32 = 8.0;

/// Seconds until the word lands, and until the blade has gone through it.
const LANDS: f32 = 0.07;
const CUT: f32 = 0.13;
/// Seconds until it's gone, once its time is over.
const LEAVES: f32 = 0.20;

/// How far out the rim around the letters goes.
const RIM: f32 = 1.75;
/// The dark stripes across the lower half, from where to where. They get wider
/// further down, like a sun that sets behind blinds.
const BLINDS: [[f32; 2]; 5] = [[0.5, 1.75], [3.0, 4.05], [5.4, 6.25], [7.7, 8.35], [9.9, 10.35]];

/// The outlines of a letter, as points on a grid that's 20 high. A point is two
/// characters, across and up, which count from 0 to 9 and go on with a, b, c.
/// Outlines go around counterclockwise, and holes clockwise. Round letters have
/// their corners cut off at the top left and the bottom right, all by the same
/// blade.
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
        let outlines: Vec<Vec<Vec2>> = drawing(letter)
            .split(',')
            .map(|outline| outline.split_whitespace().map(point).collect())
            .collect();
        let wide = outlines.iter().flatten().map(|at| at.x).fold(0.0, f32::max);
        Glyph { outlines, wide }
    }

    /// Where the letter begins and ends at this height.
    fn sides(&self, high: f32) -> Option<(f32, f32)> {
        let found = crossings(&self.outlines, high, high);
        Some((found.first()?.0, found.last()?.0))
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

/// The part of a shape on one side of a line. `out` points to the side to keep.
fn keep(corners: &[Vec2], line: Vec2, out: Vec2) -> Vec<Vec2> {
    let mut kept = Vec::with_capacity(corners.len() + 1);
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        let (above, next) = ((*a - line).dot(out), (b - line).dot(out));
        if above >= 0.0 {
            kept.push(*a);
        }
        if (above >= 0.0) != (next >= 0.0) {
            kept.push(a.lerp(b, above / (above - next)));
        }
    }
    kept
}

/// Words that slam in, get cut in two, and fall apart along the cut.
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
        self.paint_line(painter, &Line { letters, long, at, unit, wait: 0.0, cut: true });
        // A second line stands under the end of the first one. It's so small that
        // you couldn't read it well with a cut through it.
        if let Some(second) = lines.next() {
            let (letters, short) = lay_out(second);
            let small = unit * 0.42;
            let right = (long * unit - short * small) / 2.0 - 2.0 * unit;
            let at = at + TILT.rotate(Vec2::new(right, -HIGH * 0.92 * unit));
            let line = Line { letters, long: short, at, unit: small, wait: CUT, cut: false };
            self.paint_line(painter, &line);
        }
    }

    fn paint_line(&self, painter: &mut Painter, line: &Line) {
        if self.age < line.wait {
            return;
        }
        for side in [-1.0, 1.0] {
            self.paint_half(painter, line, side);
        }
        if !line.cut {
            return;
        }
        // The blade that does it, and now and then a glint along the cut.
        let blade = (self.age - LANDS) / (CUT - LANDS + 0.05);
        if (0.0..1.0).contains(&blade) {
            painter.shape(&line.blade(blade, 0.8), WHITE.bright(2.5));
        }
        let glint = (self.age - CUT - 0.55).rem_euclid(1.3) / 0.22;
        if self.age > CUT + 0.5 && glint < 1.0 && self.off == 0.0 {
            painter.shape(&line.blade(glint, 0.32), WHITE.bright(1.6));
        }
    }

    /// What's above the cut, for a `side` of 1, or below it, for -1.
    fn paint_half(&self, painter: &mut Painter, line: &Line, side: f32) {
        let ahead = line.ahead();
        let up = Vec2::new(-ahead.y, ahead.x);
        let since = if line.cut { self.age - CUT } else { -CUT };
        // The halves snap apart, a bit too far at first, and then creep on.
        let snap =
            if since > 0.0 { 1.0 - (-since * 32.0).exp() * (since * 30.0).cos() } else { 0.0 };
        let leaving = self.off / LEAVES;
        let slid = 1.7 * snap + 0.30 * since.clamp(0.0, 2.0) + 26.0 * leaving * leaving;
        let apart = 0.30 * snap + 0.6 * leaving;
        let moved = (ahead * slid + up * apart) * side * line.unit;
        // While it leaves, the cut eats its way through both halves.
        let edge = line.at + up * side * leaving * HIGH * 0.8 * line.unit;

        // It comes at you from the front.
        let coming = 1.0 - ((self.age - line.wait) / LANDS).min(1.0);
        let closer = 1.0 + 0.8 * coming * coming;
        let half = |corners: [Vec2; 4], start: f32| {
            let corners = corners.map(|corner| line.place(corner + Vec2::X * start, closer));
            let mut half = keep(&corners, edge, up * side);
            half.iter_mut().for_each(|corner| *corner += moved);
            half
        };
        let Some(colors) = self.colors else { return };
        // Cut off from the rest, the lower half loses some of its light.
        let power = if side > 0.0 { 1.0 } else { 1.0 - 0.45 * snap.min(1.0) };
        let (body, other) = (vivid(colors.body), vivid(colors.blade));
        // How high a place is in its letter, from 0 to 1.
        let high = |at: Vec2| {
            let apart = (at - moved - line.at) / (line.unit * closer);
            apart.dot(TILT.perp()) / HIGH + 0.5
        };
        let mut fill = |start: f32, shapes: Vec<[Vec2; 4]>, ink: &dyn Fn(f32) -> Ink| {
            for shape in shapes {
                painter.blend(half(shape, start).into_iter().map(|at| (at, ink(high(at)))));
            }
        };
        // First the rims of all letters, then the black of all of them, and then
        // the light. So where two letters are close, one rim goes around both.
        let rim = other.bright(1.5 * power);
        for (glyph, start) in &line.letters {
            let mut shapes = ring(glyph, 1.0, RIM);
            shapes.extend(depth(glyph, RIM));
            fill(*start, shapes, &|_| rim);
        }
        for (glyph, start) in &line.letters {
            let mut shapes = glyph.pieces(&[]);
            shapes.extend(ring(glyph, 0.0, 1.15));
            fill(*start, shapes, &|_| BLACK);
        }
        // Pale at the top, and at the bottom the color of the blade, like an
        // evening sky.
        let ink = |high: f32| {
            let above = (high * 2.0 - 1.0).clamp(0.0, 1.0);
            let below = (1.0 - high * 2.0).clamp(0.0, 1.0);
            let ink = body.mix(WHITE, 0.75 * above.powf(1.4)).mix(other, 0.92 * below.powf(0.8));
            ink.bright(1.6 * power)
        };
        let edges: Vec<f32> = BLINDS.iter().flatten().copied().collect();
        for (glyph, start) in &line.letters {
            let mut shapes = glyph.pieces(&edges);
            shapes.retain(|piece| {
                let middle = (piece[0].y + piece[2].y) / 2.0;
                !BLINDS.iter().any(|[low, high]| (*low..*high).contains(&middle))
            });
            fill(*start, shapes, &ink);
        }
    }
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

/// The thickness of a letter that begins so far outside of it. It goes down and
/// to the left.
fn depth(glyph: &Glyph, out: f32) -> Vec<[Vec2; 4]> {
    let thick = Vec2::new(-1.3, -1.9);
    let mut shapes = Vec::new();
    for outline in &glyph.outlines {
        let edge = moved_out(outline, out);
        for i in 0..edge.len() {
            let j = (i + 1) % edge.len();
            shapes.push([edge[i], edge[j], edge[j] + thick, edge[i] + thick]);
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
    /// Whether the blade goes through it.
    cut: bool,
}

impl Line {
    /// From the grid to the screen.
    fn place(&self, corner: Vec2, closer: f32) -> Vec2 {
        let apart = corner - Vec2::new(self.long, HIGH) / 2.0;
        let leaning = Vec2::new(apart.x + apart.y * LEAN, apart.y);
        self.at + TILT.rotate(leaning) * self.unit * closer
    }

    /// The way the cut goes: up through the whole line, so that it meets the
    /// first letter as well as the last one.
    fn ahead(&self) -> Vec2 {
        TILT.rotate(Vec2::new(self.long, HIGH * 0.5).normalize())
    }

    /// A long thin flash on its way along the cut, from 0 to 1. Halfway there it
    /// reaches from one end to the other.
    fn blade(&self, share: f32, thick: f32) -> [Vec2; 4] {
        let ahead = self.ahead();
        let reach = ahead * self.long * self.unit * 0.72;
        let along = |share: f32| self.at + reach * (share * 2.0 - 1.0).clamp(-1.0, 1.0);
        let (tail, tip) = (along(share * 2.2 - 1.2), along(share * 2.2));
        let (belly, wide) = (tail.lerp(tip, 0.7), ahead.perp() * thick * self.unit);
        [tail, belly - wide, tip, belly + wide]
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
