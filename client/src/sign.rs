//! Our alphabet, the big words in a fight, and the score. The words are wide
//! capitals like the ones on an old screen. They come and go in a short storm of
//! static, or slam in letter by letter when somebody wins. In between they stand
//! still, so that anyone can read them. The menus have the same letters, and
//! `lettering.rs` paints those.

use crate::paint::{Ink, Painter, chance};
use crate::spider::Colors;
use sim::Vec2;

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
const BLACK: Ink = Ink::hex(0x030208);

/// Height of a letter on its grid.
pub const HIGH: f32 = 20.0;
/// Upright strokes look thinner than flat ones of the same width, so everything
/// is a bit wider than it's drawn.
const WIDER: f32 = 1.07;
/// How far the letters lean over, for each step up.
pub const LEAN: f32 = 0.12;
/// White space between two letters, on average.
const SPACING: f32 = 3.0;
/// Width of a space.
const SPACE: f32 = 9.0;

/// Seconds of static when a word comes, and how much later a second line does.
const COMES: f32 = 0.26;
const SECOND: f32 = 0.12;
/// When somebody wins, every letter falls for so many seconds from this close to
/// the eye, compared to its size.
const FALLS: f32 = 0.15;
const CLOSE: f32 = 2.1;
/// Seconds from one letter to the next, but never longer than this for all.
const NEXT: f32 = 0.055;
const ALL_DOWN: f32 = 0.50;
/// After the last one, a gleam runs along the line for so many seconds.
const GLEAM: f32 = 0.45;
/// Nothing moves for so many seconds, while people read. After that, the words can
/// glide to another place, and that takes this long.
const READS: f32 = 2.0;
const GLIDES: f32 = 0.8;
/// Seconds until it's gone, once its time is over.
const LEAVES: f32 = 0.20;

/// The outlines of a letter, as points on a grid that's 20 high. A point is two
/// characters, across and up, which count from 0 to 9 and go on with a, b, c.
/// Outlines go around counterclockwise, and holes clockwise. Round letters have
/// their corners cut off at the top left and the bottom right.
fn drawing(letter: char) -> &'static str {
    match letter.to_ascii_uppercase() {
        'A' => "00 40 46 c6 c0 g0 gg ck 4k 0g, 4a 4f 5g bg cf ca",
        'B' => "00 d0 g3 g8 ea fc fh ck 0k, 44 48 c8 c4, 4c 4g bg bc",
        'C' => "00 c0 f3 f7 b7 b4 44 4g bg bd fd fk 3k 0h",
        'D' => "00 c0 g4 gg ck 0k, 44 4g ag ce c6 a4",
        'E' => "00 e0 e4 44 48 c8 cc 4c 4g eg ek 0k",
        'F' => "00 40 47 c7 cb 4b 4g eg ek 0k",
        'G' => "00 d0 g3 gb 8b 87 c7 c4 44 4g gg gk 3k 0h",
        'H' => "00 40 48 c8 c0 g0 gk ck cc 4c 4k 0k",
        'I' => "00 40 4k 0k",
        'J' => "00 b0 e3 ek ak a4 44 47 07",
        'K' => "00 40 48 68 b0 g0 9a gk bk 6c 4c 4k 0k",
        'L' => "00 d0 d4 44 4k 0k",
        'M' => "00 40 4d a6 gd g0 k0 kk fk ad 5k 0k",
        'N' => "00 40 4d c0 g0 gk ck c8 5k 0k",
        'O' => "00 d0 g3 gk 3k 0h, 44 4g cg c4",
        'P' => "00 40 46 d6 g9 gh dk 0k, 4a 4g cg ca",
        'Q' => "00 k0 k4 g4 gk 3k 0h, 44 4g cg c4",
        'R' => "00 40 47 77 b0 g0 c7 d7 ga gh dk 0k, 4b 4g cg cb",
        // Its middle is slanted, or it would be a 5.
        'S' => "00 c0 f3 f9 4d 4g fg fk 3k 0h 0b b7 b4 04",
        'T' => "60 a0 ag gg gk 0k 0g 6g",
        'U' => "00 d0 g3 gk ck c4 44 4k 0k",
        'V' => "70 b0 ik dk 97 5k 0k",
        'W' => "30 80 ca g0 l0 ok kk i6 eg ag 66 4k 0k",
        'X' => "00 50 85 b0 g0 ba gk bk 8f 5k 0k 5a",
        'Y' => "60 a0 a8 gk bk 8d 5k 0k 68",
        'Z' => "00 f0 f4 54 fg fk 0k 0g ag 04",
        '0' => "00 c0 f3 fk 3k 0h, 44 4g bg b4",
        '1' => "40 80 8k 4k 0g 0b 4f",
        '2' => "00 f0 f4 44 48 c8 fb fk 0k 0g bg bc 3c 09",
        '3' => "00 c0 f3 f8 da fc fk 0k 0g bg bc 3c 38 b8 b4 04",
        '4' => "b0 f0 fk bk bb 4b 4k 0k 07 b7",
        '5' => "00 c0 f3 fc 4c 4g fg fk 0k 08 b8 b4 04",
        '6' => "00 c0 f3 fc 4c 4g fg fk 3k 0h, 44 48 b8 b4",
        '7' => "40 80 fg fk 0k 0g ag",
        '8' => "00 c0 f3 f8 da fc fk 3k 0h 0c 2a 08, 44 48 b8 b4, 4c 4g bg bc",
        '9' => "00 c0 f3 fk 3k 0h 08 b8 b4 04, 4c 4g bg bc",
        '!' => "17 37 4k 0k, 00 40 44 04",
        '.' => "00 40 44 04",
        '-' => "08 a8 ac 0c",
        '?' => "57 97 98 c8 fb fk 0k 0g bg bc 5c, 50 90 94 54",
        ':' => "03 43 47 07, 0c 4c 4g 0g",
        ',' => "00 20 42 46 06",
        '\'' => "0c 2c 4e 4k 0k",
        '/' => "00 50 ck 7k",
        '+' => "08 58 53 93 98 e8 ec 9c 9h 5h 5c 0c",
        '<' => "0a 93 f3 6a fh 9h",
        '>' => "03 63 fa 6h 0h 9a",
        '_' => "00 c0 c4 04",
        _ => "",
    }
}

/// Whether our alphabet has all of these signs.
pub fn can_write(words: &str) -> bool {
    words.chars().all(|letter| letter == ' ' || !drawing(letter).is_empty())
}

pub struct Glyph {
    pub outlines: Vec<Vec<Vec2>>,
    wide: f32,
}

impl Glyph {
    fn new(letter: char) -> Self {
        let step = |c: Option<char>| c.and_then(|c| c.to_digit(36)).unwrap_or(0) as f32;
        let point = |pair: &str| {
            let mut both = pair.chars();
            Vec2::new(step(both.next()) * WIDER, step(both.next()))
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

    /// How far a spot is from the letter's outline.
    pub fn distance(&self, spot: Vec2) -> f32 {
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
    (SPACING - area).max(2.0 - closest)
}

/// The letters of a line and where each one starts, and how long the line is.
pub fn lay_out(line: &str) -> (Vec<(Glyph, f32)>, f32) {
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

/// How high the letters are, as a share of the screen's height, and how much of
/// its width a line may have.
const SHARE: f32 = 0.115;
const WIDEST: f32 = 0.80;
/// How big the second line is, compared to the first one.
const SMALLER: f32 = 0.42;

/// From a place on the screen, as shares of its width and height from the upper left
/// corner, to meters from the middle of its upper edge.
pub fn from_top(place: Vec2, size: Vec2) -> Vec2 {
    Vec2::new(place.x - 0.5, -place.y) * size
}

/// The room that words take, as one box for each line. `place` is the middle of the
/// first one, like in `Entrance`, and the boxes are measured from the middle of the
/// upper edge of the screen.
pub fn boxes(words: &str, size: Vec2, place: Vec2) -> Vec<[Vec2; 2]> {
    let mut lines = words.lines().map(|line| lay_out(line).1);
    let Some(long) = lines.next() else { return Vec::new() };
    let unit = unit(size, long);
    let around = |at: Vec2, long: f32, unit: f32| {
        let half = Vec2::new(long + HIGH * LEAN, HIGH) * unit / 2.0;
        [at - half, at + half]
    };
    let at = from_top(place, size);
    let second = lines.next().map(|short| {
        let (below, small) = second_line(unit, long, short);
        around(at + below, short, small)
    });
    [around(at, long, unit)].into_iter().chain(second).collect()
}

/// How big one step of the letters' grid is.
fn unit(size: Vec2, long: f32) -> f32 {
    (size.y * SHARE / HIGH).min(size.x * WIDEST / long)
}

/// Where a second line stands, compared to the first one, and how big it is: under
/// the end of it.
fn second_line(unit: f32, long: f32, short: f32) -> (Vec2, f32) {
    let small = unit * SMALLER;
    (Vec2::new((long * unit - short * small) / 2.0 - 2.0 * unit, -HIGH * 0.98 * unit), small)
}

/// How words come, and where they stand.
#[derive(Copy, Clone, Default)]
pub struct Entrance {
    /// Seconds before they come.
    pub wait: f32,
    /// Somebody won, so the letters slam in.
    pub slams: bool,
    /// Where on the screen their middle is, as shares of its width and height from the
    /// upper left corner.
    pub place: Vec2,
}

/// Words that come out of static or slam in, stand there, and break up again.
#[derive(Clone, Default)]
pub struct Sign {
    words: String,
    colors: Option<Colors>,
    /// Seconds since the words came. Below 0 they're still on their way.
    age: f32,
    /// How long ago its time was over.
    off: f32,
    entrance: Entrance,
    /// Where it stood before it began to move, and how long ago that was.
    moves: Option<(Vec2, f32)>,
}

impl Sign {
    /// Whether these words aren't there yet, so somebody has to say where they go.
    pub fn is_new(&self, words: &str) -> bool {
        !words.is_empty() && (self.words != words || self.off > 0.0)
    }

    pub fn update(&mut self, words: &str, colors: Colors, entrance: Entrance, seconds: f32) {
        self.age += seconds;
        if let Some((_, since)) = &mut self.moves {
            *since += seconds;
        }
        if words.is_empty() {
            self.off += seconds;
        } else if self.is_new(words) {
            let (words, colors) = (words.into(), Some(colors));
            *self = Sign { words, colors, age: -entrance.wait, off: 0.0, entrance, moves: None };
        }
    }

    /// Where the words are, if there are any right now.
    pub fn stands_at(&self) -> Option<Vec2> {
        let place = match self.moves {
            None => self.entrance.place,
            Some((from, since)) => {
                let way = (since / GLIDES).min(1.0);
                from + (self.entrance.place - from) * way * way * (3.0 - 2.0 * way)
            }
        };
        (self.age >= 0.0 && self.off <= LEAVES).then_some(place)
    }

    /// Before anybody has seen the words.
    pub fn stand_at(&mut self, place: Vec2) {
        self.entrance.place = place;
    }

    /// Goes softly to another place, once everybody has had the time to read.
    pub fn glide_to(&mut self, place: Vec2) {
        let rests = self.moves.is_none_or(|(_, since)| since > GLIDES + READS);
        if let Some(now) = self.stands_at().filter(|_| rests && self.age > READS)
            && self.entrance.place != place
        {
            self.moves = Some((now, 0.0));
            self.entrance.place = place;
        }
    }

    /// `top` is the middle of the upper edge of the screen, and `size` how big
    /// the screen is.
    pub fn paint(&self, painter: &mut Painter, top: Vec2, size: Vec2) {
        let Some(place) = self.stands_at() else { return };
        let mut lines = self.words.lines();
        let Some(first) = lines.next() else { return };
        let (letters, long) = lay_out(first);
        let slams = self.entrance.slams;
        let at = top + from_top(place, size);
        let unit = unit(size, long);
        let line = Line { letters, long, at, unit, wait: 0.0, slams };
        self.paint_line(painter, &line);
        // A second line stands under the end of the first one, and comes once
        // that's there.
        let wait = if slams { line.falls_at(line.letters.len()) } else { SECOND };
        if let Some(second) = lines.next() {
            let (letters, short) = lay_out(second);
            let (below, small) = second_line(unit, long, short);
            let at = at + below;
            let line = Line { letters, long: short, at, unit: small, wait, slams: false };
            self.paint_line(painter, &line);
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
        let static_in = if line.slams { 0.0 } else { (9.0 * coming * coming).max(twitch) };
        let broken = static_in.max(16.0 * leaving);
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

        let falls: Vec<Fall> = (0..line.letters.len())
            .map(|i| {
                let fall = line.fall(i, age);
                Fall { there: fall.there * (1.0 - leaving), ..fall }
            })
            .collect();
        // The gleam: a slanted stripe that's gone before anybody reads for long.
        let gone = (age - line.falls_at(line.letters.len())) / GLEAM;
        let gleam = |at: Vec2| {
            let middle = -10.0 + (line.long + 20.0) * gone;
            let near = 1.0 - (at.x + at.y * 0.5 - 5.0 - middle).abs() / 9.0;
            if line.slams && (0.0..1.0).contains(&gone) { near.max(0.0) } else { 0.0 }
        };

        paint_halo(painter, line, &falls, body);
        line.fill(
            painter,
            &falls,
            |glyph| fat(glyph, 1.5),
            |_, fall| BLACK.faded(0.8 * fall.there),
        );
        line.fill(
            painter,
            &falls,
            |glyph| whole(glyph, -ghost),
            |_, fall| other.bright(1.4).faded(fall.there),
        );
        line.fill(
            painter,
            &falls,
            |glyph| whole(glyph, ghost),
            |_, fall| body.bright(0.8).faded(fall.there),
        );
        line.fill(
            painter,
            &falls,
            |glyph| whole(glyph, 0.0),
            |at, fall| {
                // On its way down it still has all of its color.
                let hot = fall.hot.max(gleam(at));
                let ink =
                    body.mix(WHITE, (0.25 + 0.60 * at.y / HIGH) * fall.there).mix(WHITE, 0.8 * hot);
                ink.bright(1.7 + 2.2 * hot).faded(fall.there)
            },
        );
    }
}

/// Where a letter is on its way down.
#[derive(Copy, Clone)]
struct Fall {
    /// How much bigger it looks while it's still close to the eye.
    closer: f32,
    /// How wide and high it is while it gives way under the blow.
    squashed: Vec2,
    /// How much of it can be seen, from 0 to 1.
    there: f32,
    /// It lights up when it hits, from 1 down to 0.
    hot: f32,
}

/// Where the static tears a letter apart.
const BANDS: [f32; 5] = [3.1, 5.3, 11.4, 13.2, 17.0];

/// A soft light around the whole line. It gets weaker with the distance to the
/// closest letter, so that it's even where two of them stand side by side.
fn paint_halo(painter: &mut Painter, line: &Line, falls: &[Fall], ink: Ink) {
    const STEP: f32 = 1.25;
    const FAR: f32 = 7.0;
    let across = ((line.long + FAR * 2.0) / STEP) as usize + 2;
    let up = ((HIGH + FAR * 2.0) / STEP) as usize + 2;
    let spot = |x: usize, y: usize| Vec2::new(x as f32, y as f32) * STEP - Vec2::splat(FAR);
    // How much light arrives at every spot. The brightest letter counts.
    let mut lit = vec![0.0f32; across * up];
    for ((glyph, start), fall) in line.letters.iter().zip(falls) {
        // It only lights up what's around it once it's there.
        let power = fall.there.powi(4) * (0.55 + 0.45 * fall.hot);
        let first = (start / STEP) as usize;
        let last = (((start + glyph.wide + FAR * 2.0) / STEP) as usize + 2).min(across);
        for x in first..last {
            for y in 0..up {
                let far = glyph.distance(spot(x, y) - Vec2::X * *start);
                let near = (1.0 - far / FAR).max(0.0);
                let lit = &mut lit[x * up + y];
                *lit = lit.max(near * near * power);
            }
        }
    }
    let light =
        |x: usize, y: usize| (line.place(spot(x, y)), ink.bright(1.25).faded(lit[x * up + y]));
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

pub fn moved_out(outline: &[Vec2], by: f32) -> Vec<Vec2> {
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
    slams: bool,
}

impl Line {
    /// From the grid to the screen.
    fn place(&self, corner: Vec2) -> Vec2 {
        let apart = corner - Vec2::new(self.long, HIGH) / 2.0;
        let leaning = Vec2::new(apart.x + apart.y * LEAN, apart.y);
        self.at + leaning * self.unit
    }

    /// When a letter hits the line, in seconds. The one after the last tells when
    /// all of them are there.
    fn falls_at(&self, letter: usize) -> f32 {
        let next = NEXT.min(ALL_DOWN / self.letters.len().max(1) as f32);
        FALLS + next * letter as f32
    }

    fn fall(&self, letter: usize, age: f32) -> Fall {
        let still = Fall { closer: 1.0, squashed: Vec2::ONE, there: 1.0, hot: 0.0 };
        if !self.slams {
            return Fall { there: (age / 0.05).min(1.0), ..still };
        }
        let since = age - self.falls_at(letter);
        if since < 0.0 {
            // It gets faster and faster, and it's faint while it's big.
            let way = (1.0 + since / FALLS).max(0.0).powi(2);
            return Fall { closer: CLOSE + (1.0 - CLOSE) * way, there: 0.85 * way * way, ..still };
        }
        let give = (-since * 13.0).exp() * (since * 32.0).cos();
        let squashed = Vec2::new(1.0 + 0.14 * give, 1.0 - 0.26 * give);
        Fall { squashed, hot: (-since * 9.0).exp(), ..still }
    }

    /// Paints the same thing for every letter. The ink depends on the place on the
    /// line, and on how far the letter has come.
    fn fill(
        &self,
        painter: &mut Painter,
        falls: &[Fall],
        shapes: impl Fn(&Glyph) -> Vec<[Vec2; 4]>,
        ink: impl Fn(Vec2, &Fall) -> Ink,
    ) {
        for ((glyph, start), fall) in self.letters.iter().zip(falls) {
            if fall.there <= 0.0 {
                continue;
            }
            let (middle, foot) = (Vec2::new(glyph.wide, HIGH) / 2.0, Vec2::X * glyph.wide / 2.0);
            let moved = |at: Vec2| {
                let at = middle + (at - middle) * fall.closer;
                foot + (at - foot) * fall.squashed + Vec2::X * *start
            };
            for shape in shapes(glyph) {
                painter.blend(
                    shape.map(|at| (self.place(moved(at)), ink(at + Vec2::X * *start, fall))),
                );
            }
        }
    }
}

/// The same color with less of a gray veil.
pub fn vivid(ink: Ink) -> Ink {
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

/// So far from its middle, a spider needs the marks out of its way.
const SPIDER: f32 = 0.8;

/// How much room each player has in the score, in percent of the window's
/// height. If their name stands below it, that needs more.
pub fn score_width(needed: u32, has_names: bool) -> f32 {
    let marks = 12.0 * needed as f32 + 52.0;
    marks.max(if has_names { 180.0 } else { 0.0 }) / 7.2
}

/// For each player, one mark for every round it takes to win: a tall one for
/// each win, and a low one for each that's still missing. The difference is in
/// the shape too, so you can read it without looking for long. Someone who's
/// down turns dark. The marks give way to a spider right behind them.
pub fn paint_score(
    painter: &mut Painter,
    top: Vec2,
    size: Vec2,
    scores: &[Score],
    needed: u32,
    has_names: bool,
    spiders: &[Vec2],
) {
    let unit = size.y / 720.0;
    let (step, tall, low) = (12.0, 15.0, 4.0);
    let wide = score_width(needed, has_names) * 7.2;
    // Everyone's marks are in the middle of their part.
    let left = -wide * scores.len() as f32 / 2.0 + (wide - step * needed as f32) / 2.0;
    for (i, score) in scores.iter().enumerate() {
        let half = Vec2::new(step * needed as f32 / 2.0, tall / 2.0);
        let middle = Vec2::new(left + wide * i as f32 + half.x, half.y - 24.0);
        let gap = |at: &Vec2| (((*at - top) / unit - middle).abs() - half).max(Vec2::ZERO).length();
        let free = spiders.iter().map(gap).fold(f32::INFINITY, f32::min);
        let there = ((free - SPIDER / unit) / 16.0).clamp(0.12, 1.0);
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
            mark(n, high, 2.0, BLACK.faded(there));
        }
        for n in 0..needed {
            let (high, ink) =
                if n < score.wins { (tall, score.ink) } else { (low, score.ink.bright(0.45)) };
            mark(n, high, 0.0, ink.bright(power).faded(there));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!.-?:,'/+_<>";

    #[test]
    fn the_score_gives_way_to_a_spider() {
        let ink = Ink(1.0, 0.5, 0.0, 1.0);
        let scores = [0, 1].map(|wins| Score { ink, wins, standing: true });
        // How much each player's marks still hide, with a spider there.
        let covers = |spider: Vec2| {
            let mut painter = Painter::default();
            let size = Vec2::new(80.0, 45.0);
            paint_score(&mut painter, Vec2::Y * 22.5, size, &scores, 5, false, &[spider]);
            let half = painter.colors.len() / 2;
            [painter.colors[0][3], painter.colors[half][3]]
        };
        let middle = score_width(5, false) * 0.45 / 2.0;
        assert_eq!(covers(Vec2::new(-middle, 15.0)), [1.0, 1.0], "far below it");
        assert!(covers(Vec2::new(-middle, 21.5))[0] < 0.2, "right behind it");
        assert_eq!(covers(Vec2::new(-middle, 21.5))[1], 1.0, "the other one's stay");
    }

    #[test]
    fn a_sign_comes_and_goes() {
        let ink = Colors { body: Ink(1.0, 0.5, 0.0, 1.0), blade: Ink(0.0, 0.2, 1.0, 1.0) };
        let mut sign = Sign::default();
        let entrance = Entrance { wait: 0.2, slams: false, place: Vec2::splat(0.5) };
        let shows = |sign: &Sign| {
            let mut painter = Painter::default();
            sign.paint(&mut painter, Vec2::ZERO, Vec2::new(16.0, 9.0));
            painter.colors.iter().any(|color| color[0] > 0.5)
        };
        assert!(!shows(&sign));
        for _ in 0..60 {
            sign.update("Round 1", ink, entrance, 1.0 / 60.0);
        }
        assert!(shows(&sign));
        for _ in 0..60 {
            sign.update("", ink, Entrance::default(), 1.0 / 60.0);
        }
        assert!(!shows(&sign));
        sign.update("Round 1", ink, entrance, 1.0);
        sign.update("Round 1", ink, entrance, 1.0);
        assert!(shows(&sign));
    }

    #[test]
    fn after_a_win_the_letters_fall_one_by_one_and_then_stand_still() {
        for words in ["PINK WINS", "TWELVE LETTERS WINS"] {
            let (letters, long) = lay_out(words);
            let count = letters.len();
            let line = Line { letters, long, at: Vec2::ZERO, unit: 1.0, wait: 0.0, slams: true };
            // All of them are down in time to read them.
            assert!(line.falls_at(count) <= FALLS + ALL_DOWN + 1.0e-3);
            let falling = line.falls_at(1) - 0.02;
            assert!(line.fall(0, falling).closer == 1.0 && line.fall(1, falling).closer > 1.0);
            for i in 0..count {
                assert_eq!(line.fall(i, 0.0).there, 0.0, "{words} {i}");
                let still = line.fall(i, line.falls_at(count) + GLEAM);
                assert!(still.squashed.distance(Vec2::ONE) < 0.01 && still.hot < 0.02);
            }
        }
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
