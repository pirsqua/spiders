//! A plain picture of the match, for looking at it without a graphics card.
//! It's not pretty, but everything that counts is where it belongs: walls,
//! bodies, blades and webs, in the colors of the players.
//!
//! Lines in the background are 5 meters apart and the ones through the middle
//! are brighter, so a place in the picture can be compared with the numbers
//! from `state`. Someone who's down is only a ring with a cross.

use crate::looks::{COLORS, colors_in};
use crate::png::{self, Color};
use sim::{Pool, Sim, SolidView, SpiderView, Vec2};

// A pixel is a number: one of these, or `FIRST_PLAYER` plus the player's color.
const AIR: u8 = 0;
const LINE: u8 = 1;
const MIDDLE: u8 = 2;
const WALL: u8 = 3;
const EDGE: u8 = 4;
const WORDS: u8 = 5;
const LAVA: u8 = 6;
const FIRST_PLAYER: u8 = 7;
const PLAIN: [Color; 7] = [
    [22, 18, 34],
    [34, 30, 50],
    [54, 48, 78],
    [92, 92, 108],
    [188, 188, 205],
    [255, 255, 255],
    [224, 60, 12],
];

/// Width and height of the biggest picture, in pixels.
const MOST: Vec2 = Vec2::new(1520.0, 880.0);
/// How much of the outer walls to show, in meters.
const AROUND: f32 = 1.0;

/// Draws the match as it is right now, as a PNG file.
pub fn of(sim: &Sim) -> Vec<u8> {
    let picture = Picture::of(sim);
    let mut colors = PLAIN.to_vec();
    colors.extend(COLORS.iter().map(|(_, color)| color));
    png::file(picture.width as u32, &colors, &picture.pixels)
}

struct Picture {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    /// Pixels per meter.
    scale: f32,
}

impl Picture {
    fn of(sim: &Sim) -> Self {
        let view = sim.view();
        let mut picture = Picture::empty(sim.room() + Vec2::splat(2.0 * AROUND));
        picture.draw_lines();
        // The rocks come after it, because its sides reach into them.
        for pool in &view.lava {
            picture.draw_lava(pool);
        }
        for solid in sim.solids() {
            picture.draw_wall(&solid);
        }
        let colors = colors_in(sim.config());
        let color_of = |player: usize| FIRST_PLAYER + colors[player] as u8;
        let color = |spider: usize| {
            let player = view.players.iter().position(|it| it.spider == Some(spider));
            color_of(player.unwrap_or(0))
        };
        for (i, spider) in view.spiders.iter().enumerate() {
            picture.draw_web(spider, color(i));
        }
        for item in view.items.iter().filter(|item| item.holder.is_none() && !item.gone) {
            let blade = &item.blade;
            picture.line(blade.handle, blade.tip, blade.width, color_of(blade.sword));
        }
        for shot in &view.shots {
            picture.line(shot.at - shot.velocity * 0.03, shot.at, 0.12, color(shot.by));
        }
        for (i, spider) in view.spiders.iter().enumerate() {
            picture.draw_spider(spider, color(i));
        }
        let mut right = 12;
        right = picture.write(&format!("FRAME {}  ROUND {}", view.frame, view.round), right, WORDS);
        for (i, player) in view.players.iter().enumerate() {
            let wins = format!("   P{i} WINS {}", player.wins);
            right = picture.write(&wins, right, color_of(i));
        }
        picture
    }

    /// Only air, `size` meters wide and high, as big as it may get.
    fn empty(size: Vec2) -> Self {
        let scale = (MOST.x / size.x).min(MOST.y / size.y);
        let [width, height] = [size.x, size.y].map(|it| (it * scale).round().max(1.0) as usize);
        Picture { width, height, pixels: vec![AIR; width * height], scale }
    }

    /// The pixel at a place in the room, as column and row. It can be outside.
    fn pixel(&self, at: Vec2) -> (f32, f32) {
        let middle = Vec2::new(self.width as f32, self.height as f32) / 2.0;
        (middle.x + at.x * self.scale, middle.y - at.y * self.scale)
    }

    /// The place in the room that a pixel shows.
    fn place(&self, column: usize, row: usize) -> Vec2 {
        let right = column as f32 + 0.5 - self.width as f32 / 2.0;
        let up = self.height as f32 / 2.0 - row as f32 - 0.5;
        Vec2::new(right, up) / self.scale
    }

    /// Colors every pixel whose place is `inside`. It only looks at a square
    /// around `at`, so that has to be big enough.
    fn fill(&mut self, at: Vec2, reach: f32, color: u8, inside: impl Fn(Vec2) -> bool) {
        let (left, top) = self.pixel(at + Vec2::new(-reach, reach));
        let (right, bottom) = self.pixel(at + Vec2::new(reach, -reach));
        // Numbers below 0 become 0 here.
        for row in top as usize..(bottom.ceil() as usize).min(self.height) {
            for column in left as usize..(right.ceil() as usize).min(self.width) {
                if inside(self.place(column, row)) {
                    self.pixels[row * self.width + column] = color;
                }
            }
        }
    }

    /// A line with round ends. If both are the same, it's a full circle.
    fn line(&mut self, from: Vec2, to: Vec2, width: f32, color: u8) {
        let way = to - from;
        let length = way.dot(way).max(f32::MIN_POSITIVE);
        let reach = way.length() / 2.0 + width;
        self.fill((from + to) / 2.0, reach, color, |place| {
            let share = ((place - from).dot(way) / length).clamp(0.0, 1.0);
            (place - from - way * share).length() <= width / 2.0
        });
    }

    fn draw_lines(&mut self) {
        let half = Vec2::new(self.width as f32, self.height as f32) / 2.0 / self.scale;
        let thin = 1.2 / self.scale;
        let count = (half.max_element() / 5.0) as i32;
        // The middle comes last, so that nothing crosses it.
        for number in (-count..=count).filter(|it| *it != 0).chain([0]) {
            let (at, color) = (number as f32 * 5.0, if number == 0 { MIDDLE } else { LINE });
            self.line(Vec2::new(at, -half.y), Vec2::new(at, half.y), thin, color);
            self.line(Vec2::new(-half.x, at), Vec2::new(half.x, at), thin, color);
        }
    }

    fn draw_lava(&mut self, pool: &Pool) {
        self.fill(pool.at, pool.size.length() / 2.0, LAVA, |place| pool.depth(place) > 0.0);
    }

    fn draw_wall(&mut self, wall: &SolidView) {
        let edge = 2.0 / self.scale;
        for (half, color) in [(wall.half_size, EDGE), (wall.half_size - edge, WALL)] {
            let reach = wall.half_size.length();
            self.fill(wall.at, reach, color, |place| {
                let from_middle = place - wall.at;
                let across = from_middle.dot(wall.right).abs();
                let along = from_middle.dot(wall.right.perp()).abs();
                across <= half.x && along <= half.y
            });
        }
    }

    fn draw_web(&mut self, spider: &SpiderView, color: u8) {
        if let Some(anchor) = spider.web {
            self.line(spider.at, anchor, 2.0 / self.scale, color);
            self.line(anchor, anchor, 0.3, color);
        }
    }

    fn draw_spider(&mut self, spider: &SpiderView, color: u8) {
        let (at, radius) = (spider.at, spider.radius);
        if spider.limp {
            self.line(at, at, radius * 2.0, color);
            self.line(at, at, radius * 1.4, AIR);
            for side in [-1.0, 1.0] {
                let corner = Vec2::new(radius, radius * side);
                self.line(at - corner, at + corner, 3.0 / self.scale, color);
            }
            return;
        }
        let blade = &spider.blade;
        if !blade.armed {
            self.line(at, at, radius * 2.0, color);
            return;
        }
        self.line(blade.handle, blade.tip, blade.width, color);
        // The hot middle of it, so that you can tell a blade from a web.
        self.line(blade.handle, blade.tip, 2.0 / self.scale, WORDS);
        self.line(at, at, radius * 2.0, color);
    }

    /// Writes at the top of the picture, and returns where the next word goes.
    fn write(&mut self, text: &str, mut left: usize, color: u8) -> usize {
        const DOT: usize = 3;
        const TOP: usize = 11;
        for letter in text.chars() {
            for (i, _) in dots(letter).match_indices('#') {
                for pixel in 0..DOT * DOT {
                    let column = left + i % 3 * DOT + pixel % DOT;
                    let row = TOP + i / 3 * DOT + pixel / DOT;
                    if column < self.width && row < self.height {
                        self.pixels[row * self.width + column] = color;
                    }
                }
            }
            left += 4 * DOT;
        }
        left
    }
}

/// The letters that `Picture::of` needs, three dots wide and five high.
fn dots(letter: char) -> &'static str {
    match letter {
        '0' => "####.##.##.####",
        '1' => ".#.##..#..#.###",
        '2' => "###..#####..###",
        '3' => "###..####..####",
        '4' => "#.##.####..#..#",
        '5' => "####..###..####",
        '6' => "####..####.####",
        '7' => "###..#..#..#..#",
        '8' => "####.#####.####",
        '9' => "####.####..####",
        'A' => "####.#####.##.#",
        'D' => "##.#.##.##.###.",
        'E' => "####..##.#..###",
        'F' => "####..##.#..#..",
        'I' => "###.#..#..#.###",
        'M' => "#.#####.##.##.#",
        'N' => "##.#.##.##.##.#",
        'O' => ".#.#.##.##.#.#.",
        'P' => "####.#####..#..",
        'R' => "##.#.###.#.##.#",
        'S' => "####..###..####",
        'U' => "#.##.##.##.####",
        'W' => "#.##.##.#####.#",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{MatchConfig, Mode, PlayerSetup};

    fn sim() -> Sim {
        let data = crate::data::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../data").as_ref());
        let mut files = data.unwrap().files;
        let map = include_str!("../../sim/tests/fixtures/map.toml");
        files.push(("maps/first.toml".into(), map.into()));
        let data = sim::GameData::from_files(&files);
        let mut players = vec![PlayerSetup::new("basic"); 3];
        players[1].look.color = "violet".into();
        let (mode, map, modifiers) = (Mode::Versus, "first".into(), Vec::new());
        let config = MatchConfig { seed: 1, mode, map, players, modifiers, wins_needed: None };
        Sim::new(&config, &data.unwrap()).unwrap()
    }

    #[test]
    fn everything_is_where_it_belongs() {
        let sim = sim();
        let picture = Picture::of(&sim);
        assert_eq!((picture.width, picture.height), (1520, 880));
        let at = |place: Vec2| {
            let (column, row) = picture.pixel(place);
            picture.pixels[row as usize * picture.width + column as usize]
        };
        let view = sim.view();
        for (player, spider) in view.spiders.iter().enumerate() {
            // Orange, what the second one picked, and pink is too close to that.
            let color = FIRST_PLAYER + [0, 6, 2][player];
            assert_eq!(at(spider.at), color);
            // Beside the bright line in the middle of the blade.
            let blade = spider.blade.tip - spider.blade.handle;
            let side = blade.normalize().perp() * spider.blade.width * 0.35;
            assert_eq!(at(spider.blade.handle + blade * 0.7 + side), color);
        }
        for solid in sim.solids().iter().skip(4) {
            assert_eq!(at(solid.at), WALL);
        }
        assert_eq!(at(Vec2::new(18.5, 0.0)), WALL);
        assert_eq!(at(Vec2::new(-6.0, 7.0)), AIR);
        assert_eq!((at(Vec2::new(-10.0, 7.0)), at(Vec2::new(0.0, 3.0))), (LINE, MIDDLE));
    }

    #[test]
    fn there_is_a_shape_for_every_letter() {
        for letter in "FRAME ROUND WINS P0123456789".chars().filter(|it| *it != ' ') {
            assert_eq!(dots(letter).len(), 15, "{letter}");
        }
    }

    /// Nothing says how big a room is, or that everybody stays inside.
    #[test]
    fn places_outside_do_no_harm() {
        let mut picture = Picture::empty(Vec2::new(1000.0, 0.5));
        assert!(picture.pixels.len() <= 1520 * 880);
        picture.line(Vec2::splat(-1e9), Vec2::splat(1e9), 1.0, WORDS);
        picture.line(Vec2::splat(9e9), Vec2::splat(9e9), 1.0, WORDS);
        picture.write("FRAME 1", usize::MAX / 2, WORDS);
    }
}
