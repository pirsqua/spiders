//! Everything on the menus that we draw ourselves: words in the alphabet of
//! `sign.rs`, the slabs behind them, heads and gamepads. Each of them gets
//! painted into a picture once, with exactly as many dots as it has on the
//! screen, so it's sharp on a television too. As long as nothing changes, that
//! costs nothing.

use crate::heads::{HEADS, rounded};
use crate::paint::{Ink, towards};
use crate::screen::SIGN;
use crate::sign::{self, HIGH, LEAN, lay_out, moved_out, vivid};
use bevy::asset::RenderAssetUsages;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// What to paint. All of it is white, so `ImageNode` can give it any color. Only
/// a title has colors of its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Motif {
    /// Small words, without anything that makes them harder to read.
    Words(String),
    /// The same with a dark rim, for words in front of a fight.
    Rimmed(String),
    /// Like the big words in a fight: a rim, colors that are a bit off, a glow.
    Title(String),
    /// It leans like the letters, and has their cut corners.
    Slab,
    /// The edge of one.
    Edge,
    /// A place in `HEADS`.
    Head(usize),
    Gamepad,
    Keyboard,
}

/// A node that shows one of our own drawings. The sizes are for a window of 1280
/// to 720.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Node, ImageNode)]
pub struct Painted {
    pub what: Motif,
    /// For words, that's how high their letters are. The width comes by itself.
    pub high: f32,
    pub wide: f32,
}

impl Painted {
    pub fn words(words: &str, high: f32) -> Self {
        Painted { what: Motif::Words(words.into()), high, wide: 0.0 }
    }

    pub fn new(what: Motif, wide: f32, high: f32) -> Self {
        Painted { what, high, wide }
    }
}

/// Keeps every picture for the next time, because the light in a menu goes back
/// and forth between the same few words.
#[derive(Resource, Default)]
pub struct Album {
    /// How many dots of the screen one step of a node's size has.
    scale: f32,
    pictures: HashMap<(Motif, UVec2), (Handle<Image>, Vec2)>,
}

/// After so many it starts over. What's on the screen keeps its own.
const MOST_PICTURES: usize = 400;

/// Gives every new node its picture, and all of them another one when the window
/// gets another size.
pub fn paint(
    window: Single<&Window>,
    ui_scale: Res<UiScale>,
    mut album: ResMut<Album>,
    mut images: ResMut<Assets<Image>>,
    mut nodes: Query<(Ref<Painted>, &mut Node, &mut ImageNode)>,
) {
    let scale = (window.scale_factor() * ui_scale.0).max(0.01);
    let all_new = album.scale != scale;
    if all_new {
        album.pictures.clear();
        album.scale = scale;
    }
    for (painted, mut node, mut shown) in &mut nodes {
        if !all_new && !painted.is_changed() {
            continue;
        }
        if album.pictures.len() > MOST_PICTURES {
            album.pictures.clear();
        }
        let dots = painted.dots(scale);
        let picture = album.pictures.entry((painted.what.clone(), dots));
        let (picture, size) = picture.or_insert_with(|| {
            let picture = picture_of(&painted.what, dots);
            let size = picture.size_f32();
            (images.add(picture), size)
        });
        (node.width, node.height) = (px(size.x / scale), px(size.y / scale));
        // The light around a title and the rim around a name take no room.
        let around = around(&painted.what, dots.y);
        if around > 0 {
            node.margin = px(-(around as f32) / scale).all();
        }
        shown.image = picture.clone();
        shown.image_mode = NodeImageMode::Stretch;
    }
}

impl Painted {
    /// Its size on the screen. Flat strokes are 4 of 20 steps high, so in small
    /// letters that are a multiple of 5 dots high, each of them fills whole dots.
    /// That's what makes them crisp.
    fn dots(&self, scale: f32) -> UVec2 {
        let high = self.high * scale;
        let high = match self.what {
            Motif::Words(_) | Motif::Rimmed(_) if high < 60.0 => (high / 5.0).round() * 5.0,
            _ => high.round(),
        };
        Vec2::new((self.wide * scale).round(), high).max(Vec2::ONE).as_uvec2()
    }
}

/// How far the glow of a title goes, in steps of the letters' grid, and how wide
/// a dark rim is.
const GLOW: f32 = 7.0;
const RIM: f32 = 1.5;

/// How many dots around something belong to its picture but not to its size.
fn around(what: &Motif, high: u32) -> u32 {
    let step = high as f32 / HIGH;
    match what {
        Motif::Title(_) => (GLOW * step).ceil() as u32,
        Motif::Rimmed(_) => (RIM * step).ceil() as u32,
        _ => 0,
    }
}

/// How wide a line of letters is that are so high.
pub fn width(words: &str, high: f32) -> f32 {
    (lay_out(words).1 + HIGH * LEAN) * high / HIGH
}

/// The outlines of one thing. Whatever is inside an odd number of them belongs
/// to it.
type Shape = Vec<Vec<Vec2>>;

fn picture_of(what: &Motif, size: UVec2) -> Image {
    let high = size.y as f32;
    let whole = Rect::from_corners(Vec2::ZERO, size.as_vec2());
    match what {
        Motif::Words(words) => {
            let (letters, size) = line(words, size.y, 0);
            white(size, &covered(size, &letters))
        }
        Motif::Rimmed(words) => {
            let around = around(what, size.y);
            let (letters, size) = line(words, size.y, around);
            let mut sheet = Sheet::new(size);
            let dark = covered(size, &grown(&letters, RIM * high / HIGH));
            sheet.lay(&dark, |_| Ink(0.0, 0.0, 0.0, 0.85));
            sheet.lay(&covered(size, &letters), |_| Ink(1.0, 1.0, 1.0, 1.0));
            sheet.image()
        }
        Motif::Title(words) => title(words, size.y),
        Motif::Slab => white(size, &covered(size, &[vec![slab(whole)]])),
        Motif::Edge => {
            // The outline and the same one a bit further in, so only the edge is
            // between them.
            let outline = slab(whole);
            let thick = (high / 30.0).clamp(1.5, 3.0);
            let inside = moved_out(&outline, thick);
            white(size, &covered(size, &[vec![outline, inside]]))
        }
        Motif::Head(head) => {
            let head = &HEADS[head % HEADS.len()];
            let place = |shapes: &[&[Vec2]]| -> Vec<Shape> {
                // The widest one is a bit more than 1.5 to each side.
                let spot = |at: Vec2| (Vec2::new(at.x, -at.y) / 1.6 + 1.0) * high / 2.0;
                let shape = |shape: &&[Vec2]| vec![rounded(shape).into_iter().map(spot).collect()];
                shapes.iter().map(shape).collect()
            };
            let mut sheet = Sheet::new(size);
            sheet.lay(&covered(size, &place(head.shell)), |_| Ink(1.0, 1.0, 1.0, 1.0));
            sheet.lay(&covered(size, &place(head.eyes)), |_| Ink(0.004, 0.003, 0.010, 1.0));
            sheet.image()
        }
        Motif::Gamepad => white(size, &covered(size, &[gamepad(size.as_vec2())])),
        Motif::Keyboard => white(size, &covered(size, &[keyboard(size.as_vec2())])),
    }
}

/// Letters at their place in a picture with some room around them, and how big
/// that is. In pictures, y goes down.
fn line(words: &str, high: u32, around: u32) -> (Vec<Shape>, UVec2) {
    let (step, room) = (high as f32 / HIGH, around as f32);
    let (letters, long) = lay_out(words);
    let place = |at: &Vec2, start: f32| {
        Vec2::new(at.x + start + at.y * LEAN, HIGH - at.y) * step + Vec2::splat(room)
    };
    let shape = |(glyph, start): &(sign::Glyph, f32)| -> Shape {
        let outline = |outline: &Vec<Vec2>| outline.iter().map(|at| place(at, *start)).collect();
        glyph.outlines.iter().map(outline).collect()
    };
    let wide = ((long + HIGH * LEAN) * step).ceil().max(1.0) as u32;
    (letters.iter().map(shape).collect(), UVec2::new(wide, high) + 2 * around)
}

/// The same shapes, but bigger by so much on every side.
fn grown(shapes: &[Shape], by: f32) -> Vec<Shape> {
    // With y going down, outlines go around the other way.
    let grow = |outline: &Vec<Vec2>| moved_out(outline, -by);
    shapes.iter().map(|shape| shape.iter().map(grow).collect()).collect()
}

/// A box that leans like the letters, with their two cut corners.
fn slab(all: Rect) -> Vec<Vec2> {
    let (wide, high) = (all.width() - all.height() * LEAN, all.height());
    let cut = (high * 0.26).min(16.0 * high / 100.0 + 8.0);
    let corners =
        [(0.0, 0.0), (wide - cut, 0.0), (wide, cut), (wide, high), (cut, high), (0.0, high - cut)];
    corners.map(|(x, y)| all.min + Vec2::new(x + y * LEAN, high - y)).into()
}

/// One with two grips, two sticks and a cross.
fn gamepad(size: Vec2) -> Shape {
    let place = |(x, y): (f32, f32)| Vec2::new(x, y) * size;
    let left = [
        (0.50, 0.12),
        (0.36, 0.12),
        (0.32, 0.02),
        (0.14, 0.06),
        (0.02, 0.62),
        (0.04, 0.98),
        (0.16, 0.98),
        (0.32, 0.70),
        (0.50, 0.70),
    ];
    let right = left[1..8].iter().rev().map(|(x, y)| (1.0 - x, *y));
    let body: Vec<Vec2> = left.into_iter().chain(right).map(place).collect();
    let round = |x: f32, y: f32, radius: f32| -> Vec<Vec2> {
        let corner = |i: i32| towards(i as f32 * std::f32::consts::TAU / 8.0);
        rounded(&(0..8).map(|i| place((x, y)) + corner(i) * radius * size.x).collect::<Vec<_>>())
    };
    vec![
        rounded(&body),
        round(0.24, 0.34, 0.070),
        round(0.62, 0.52, 0.060),
        round(0.78, 0.32, 0.035),
    ]
}

/// One with three rows of keys.
fn keyboard(size: Vec2) -> Shape {
    let block = |x: f32, y: f32, wide: f32, high: f32| -> Vec<Vec2> {
        [(x, y), (x, y + high), (x + wide, y + high), (x + wide, y)]
            .map(|(x, y)| Vec2::new(x, y) * size)
            .into()
    };
    let mut shape = vec![block(0.0, 0.14, 1.0, 0.72)];
    for i in 0..7 {
        shape.push(block(0.065 + 0.128 * i as f32, 0.25, 0.085, 0.13));
        shape.push(block(0.065 + 0.128 * i as f32, 0.45, 0.085, 0.13));
    }
    shape.push(block(0.25, 0.65, 0.50, 0.11));
    shape
}

/// How much of every dot these things cover, from 0 to 1, row by row.
fn covered(size: UVec2, shapes: &[Shape]) -> Vec<f32> {
    // Across it's exact. Up and down, so many looks at each row do.
    const LOOKS: usize = 8;
    let (wide, high) = (size.x as usize, size.y as usize);
    let mut dots = vec![0.0f32; wide * high];
    for (y, row) in dots.chunks_exact_mut(wide.max(1)).enumerate() {
        for look in 0..LOOKS {
            let height = y as f32 + (look as f32 + 0.5) / LOOKS as f32;
            for (from, to) in spans(shapes, height) {
                let (from, to) = (from.max(0.0), to.min(wide as f32));
                let end = to.max(0.0).ceil() as usize;
                for (x, dot) in row.iter_mut().enumerate().take(end).skip(from as usize) {
                    let part = to.min(x as f32 + 1.0) - from.max(x as f32);
                    *dot += part.max(0.0) / LOOKS as f32;
                }
            }
        }
    }
    dots.iter_mut().for_each(|dot| *dot = dot.min(1.0));
    dots
}

/// Where an outline crosses this height. A corner that's exactly there counts for
/// one of its two sides, so there's always an even number of them.
fn crossings(outline: &[Vec2], height: f32) -> impl Iterator<Item = f32> {
    let next = outline.iter().cycle().skip(1);
    let sides = outline.iter().zip(next);
    sides
        .filter(move |(a, b)| (a.y <= height) != (b.y <= height))
        .map(move |(a, b)| a.x + (b.x - a.x) * (height - a.y) / (b.y - a.y))
}

/// From where to where there's something at this height. What two things share
/// counts once.
fn spans(shapes: &[Shape], height: f32) -> Vec<(f32, f32)> {
    let mut found: Vec<(f32, f32)> = Vec::new();
    for shape in shapes {
        let mut crossings: Vec<f32> = shape.iter().flat_map(|it| crossings(it, height)).collect();
        crossings.sort_by(f32::total_cmp);
        found.extend(crossings.as_chunks().0.iter().map(|[from, to]| (*from, *to)));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut joined: Vec<(f32, f32)> = Vec::with_capacity(found.len());
    for (from, to) in found {
        match joined.last_mut().filter(|last| from <= last.1) {
            Some(last) => last.1 = last.1.max(to),
            None => joined.push((from, to)),
        }
    }
    joined
}

/// A picture that gets painted layer by layer.
struct Sheet {
    size: UVec2,
    dots: Vec<Ink>,
}

impl Sheet {
    fn new(size: UVec2) -> Self {
        Sheet { size, dots: vec![Ink::default(); (size.x * size.y) as usize] }
    }

    /// Paints over what's there. The ink depends on how far up the dot is, from 0
    /// to 1.
    fn lay(&mut self, covered: &[f32], ink: impl Fn(f32) -> Ink) {
        let (wide, high) = (self.size.x as usize, self.size.y as f32);
        for (i, (dot, covered)) in self.dots.iter_mut().zip(covered).enumerate() {
            let new = ink(1.0 - ((i / wide) as f32 + 0.5) / high);
            let share = covered * new.3;
            let mix = |old: f32, new: f32| old * (1.0 - share) + new.min(1.0) * share;
            *dot = Ink(
                mix(dot.0, new.0),
                mix(dot.1, new.1),
                mix(dot.2, new.2),
                dot.3 + share * (1.0 - dot.3),
            );
        }
    }

    fn image(&self) -> Image {
        let byte = |light: f32| (light.clamp(0.0, 1.0) * 255.0).round() as u8;
        let dots = self.dots.iter().flat_map(|Ink(red, green, blue, cover)| {
            // The screen wants the full color, and how much of it there is.
            let full = |light: f32| {
                byte(Color::linear_rgb(light / cover.max(1.0e-4), 0.0, 0.0).to_srgba().red)
            };
            [full(*red), full(*green), full(*blue), byte(*cover)]
        });
        image(self.size, dots.collect())
    }
}

/// White, as far as it's covered.
fn white(size: UVec2, covered: &[f32]) -> Image {
    let dot = |covered: &f32| [255, 255, 255, (covered * 255.0).round() as u8];
    image(size, covered.iter().flat_map(dot).collect())
}

fn image(size: UVec2, dots: Vec<u8>) -> Image {
    let size = Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 };
    let format = TextureFormat::Rgba8UnormSrgb;
    Image::new(size, TextureDimension::D2, dots, format, RenderAssetUsages::RENDER_WORLD)
}

/// The same layers as in `Sign::paint_line`, once the letters stand still.
fn title(words: &str, high: u32) -> Image {
    let around = (GLOW * high as f32 / HIGH).ceil() as u32;
    let step = high as f32 / HIGH;
    let (letters, size) = line(words, high, around);
    let moved = |by: f32| -> Vec<Shape> {
        let outline = |outline: &Vec<Vec2>| outline.iter().map(|at| *at + Vec2::X * by).collect();
        letters.iter().map(|shape| shape.iter().map(outline).collect()).collect()
    };
    let (body, other) = (vivid(SIGN.body), vivid(SIGN.blade));
    let mut sheet = Sheet::new(size);
    sheet.lay(&glow(words, size, around, step), |_| Ink(body.0, body.1, body.2, 0.42));
    sheet.lay(&covered(size, &grown(&letters, RIM * step)), |_| Ink(0.003, 0.002, 0.008, 0.94));
    sheet.lay(&covered(size, &moved(-0.95 * step)), |_| other.bright(1.4));
    sheet.lay(&covered(size, &moved(0.95 * step)), |_| body.bright(0.8));
    let white = Ink(1.0, 1.0, 1.0, 1.0);
    // How far up a dot is on the letters, not on the whole picture.
    let (room, all) = (around as f32, size.y as f32);
    let up = |share: f32| ((share * all - room) / high as f32).clamp(0.0, 1.0);
    sheet.lay(&covered(size, &letters), |share| body.mix(white, 0.25 + 0.60 * up(share)));
    sheet.image()
}

/// How bright the light around a title is at every dot. It's soft, so a look at
/// every step of the letters' grid is enough, and the rest is in between.
fn glow(words: &str, size: UVec2, around: u32, step: f32) -> Vec<f32> {
    let (letters, _) = lay_out(words);
    let across = (size.x as f32 / step) as usize + 3;
    let up = (size.y as f32 / step) as usize + 3;
    let light = |x: usize, y: usize| {
        let at = Vec2::new(x as f32, y as f32) - Vec2::splat(around as f32 / step);
        let at = Vec2::new(at.x - (HIGH - at.y) * LEAN, HIGH - at.y);
        let far = letters.iter().map(|(glyph, start)| glyph.distance(at - Vec2::X * *start));
        (1.0 - far.fold(f32::MAX, f32::min) / GLOW).max(0.0).powi(2)
    };
    let lights: Vec<f32> =
        (0..up).flat_map(|y| (0..across).map(move |x| (x, y))).map(|(x, y)| light(x, y)).collect();
    let mut dots = Vec::with_capacity((size.x * size.y) as usize);
    for y in 0..size.y {
        for x in 0..size.x {
            let at = (Vec2::new(x as f32, y as f32) + 0.5) / step;
            let (cell, part) = (at.floor(), at.fract());
            let first = cell.y as usize * across + cell.x as usize;
            let row = |i: usize| lights[i] + (lights[i + 1] - lights[i]) * part.x;
            dots.push(row(first) + (row(first + across) - row(first)) * part.y);
        }
    }
    dots
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much a dot of a white picture covers, from 0 to 1.
    fn dots(picture: &Image) -> Vec<f32> {
        let dots = picture.data.as_ref().map_or(&[][..], |data| data.as_chunks::<4>().0);
        dots.iter().map(|dot| dot[3] as f32 / 255.0).collect()
    }

    #[test]
    fn small_letters_are_crisp() {
        // On a television, a Steam Deck and a television with 2160 lines.
        for scale in [1.5, 1.0, 3.0] {
            let size = Painted::words("E", 14.0).dots(scale);
            assert_eq!(size.y % 5, 0);
            let picture = picture_of(&Motif::Words("E".into()), size);
            let wide = picture.width() as usize;
            let dots = dots(&picture);
            // Down through the middle of an E, there's either something or nothing.
            let column: Vec<f32> = dots.chunks(wide).map(|row| row[wide / 2]).collect();
            assert!(column.iter().all(|dot| *dot < 0.01 || *dot > 0.99), "{column:?}");
            let strokes = column.windows(2).filter(|two| two[0] < 0.5 && two[1] > 0.5).count();
            assert_eq!((strokes, column[0] > 0.99), (2, true), "{column:?}");
        }
    }

    #[test]
    fn every_picture_shows_a_shell_with_dark_eyes() {
        for head in 0..HEADS.len() {
            let picture = picture_of(&Motif::Head(head), UVec2::splat(96));
            let dots = picture.data.as_ref().map_or(&[][..], |dots| dots.as_chunks::<4>().0);
            let (shell, eyes): (Vec<&[u8; 4]>, Vec<&[u8; 4]>) =
                dots.iter().filter(|dot| dot[3] == 255).partition(|dot| dot[0] > 128);
            assert!(shell.len() > 1500, "{head}: {}", shell.len());
            assert!(eyes.len() > 300, "{head}: {}", eyes.len());
            // Nothing sticks out of the picture.
            let at_edge = |i: usize| [i % 96, i / 96].iter().any(|n| n % 95 == 0);
            assert!(dots.iter().enumerate().all(|(i, dot)| dot[3] == 0 || !at_edge(i)));
        }
    }

    #[test]
    fn a_title_has_a_glow_around_it_and_a_dark_rim() {
        let picture = picture_of(&Motif::Title("I".into()), UVec2::new(1, 100));
        let around = around(&Motif::Title("I".into()), 100) as usize;
        assert_eq!(picture.height() as usize, 100 + 2 * around);
        let wide = picture.width() as usize;
        let data = picture.data.unwrap();
        let row = &data.as_chunks::<4>().0[(around + 50) * wide..][..wide];
        let brightness = |dot: &[u8; 4]| dot[0] as u32 + dot[1] as u32 + dot[2] as u32;
        // From the left: nothing, the glow, the rim, and then the letter.
        assert_eq!(row[0][3], 0);
        assert!((1..150).contains(&row[around * 2 / 3][3]), "{:?}", row[around * 2 / 3]);
        assert!(row.iter().any(|dot| dot[3] > 230 && brightness(dot) < 200));
        assert!(brightness(&row[wide / 2]) > 600, "{:?}", row[wide / 2]);
    }
}
