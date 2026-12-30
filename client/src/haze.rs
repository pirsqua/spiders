//! Smoke that hangs in the room. Blades stir it, explosions blow it apart, and
//! the light picture makes it visible. It's a small fluid simulation on a
//! coarse grid, only to look at: the match never knows about it.

use crate::paint::{Ink, wander};
use crate::walls::Walls;
use sim::Vec2;

/// Size of a grid cell in meters, in a room of 36 by 20. In a bigger one the cells
/// grow with it, up to 1.7 times: the camera is further away there, and with small
/// ones the smoke of the big map would take five times as long to work out.
const CELL: f32 = 0.32;
/// Rounds of evening out the pressure. More looks more like a real fluid and
/// costs more time.
const ROUNDS: usize = 9;

#[derive(Clone, Default)]
pub struct Haze {
    /// Size of one cell.
    cell: f32,
    room: Vec2,
    wide: usize,
    high: usize,
    solid: Vec<bool>,
    speed: Vec<Vec2>,
    pressure: Vec<f32>,
    swirl: Vec<f32>,
    /// Smoke in each cell: the light of glowing smoke, and how thick it is.
    smoke: Vec<Ink>,
    /// What the air goes back to after a while.
    calm: Vec<f32>,
    old_speed: Vec<Vec2>,
    old_smoke: Vec<Ink>,
    time: f32,
}

impl Haze {
    pub fn new(room: Vec2, walls: &Walls) -> Self {
        let cell = CELL * (room.x * room.y / 720.0).sqrt().clamp(1.0, 1.7);
        // One extra cell all around, inside the outer walls.
        let wide = (room.x / cell).ceil().max(4.0) as usize + 2;
        let high = (room.y / cell).ceil().max(4.0) as usize + 2;
        let count = wide * high;
        let mut haze = Haze {
            cell,
            room: Vec2::new(wide as f32, high as f32) * cell,
            wide,
            high,
            speed: vec![Vec2::ZERO; count],
            pressure: vec![0.0; count],
            swirl: vec![0.0; count],
            old_speed: vec![Vec2::ZERO; count],
            old_smoke: vec![Ink::default(); count],
            ..Haze::default()
        };
        for i in 0..count {
            let at = haze.place(i);
            haze.solid.push(haze.is_border(i) || walls.surface_around(at).is_some());
            // Thicker in some corners, and near the floor.
            let low = 0.5 - at.y / room.y;
            let patch = wander(at.x * 0.13 + 5.0, 1) * wander(at.y * 0.21, 2);
            haze.calm.push((0.42 + 0.3 * low + 0.35 * patch).clamp(0.15, 1.0));
        }
        haze.smoke = haze.calm.iter().map(|thick| Ink(0.0, 0.0, 0.0, *thick)).collect();
        haze
    }

    /// Size of the grid, and of the world it covers.
    pub fn size(&self) -> [u32; 2] {
        [self.wide as u32, self.high as u32]
    }

    pub fn covers(&self) -> Vec2 {
        self.room
    }

    fn is_border(&self, i: usize) -> bool {
        let (x, y) = (i % self.wide, i / self.wide);
        x == 0 || y == 0 || x == self.wide - 1 || y == self.high - 1
    }

    /// The middle of a cell. Rows go from the bottom up.
    fn place(&self, i: usize) -> Vec2 {
        let cell = Vec2::new((i % self.wide) as f32, (i / self.wide) as f32);
        (cell + 0.5) * self.cell - self.room / 2.0
    }

    fn near(&self, at: Vec2, reach: f32, mut each: impl FnMut(usize, Vec2, f32)) {
        // Before the first picture there's no grid yet.
        if self.solid.is_empty() {
            return;
        }
        let cell = |at: Vec2| (at + self.room / 2.0) / self.cell;
        let low = cell(at - reach).max(Vec2::ONE).as_uvec2();
        let high = cell(at + reach).max(Vec2::ONE).as_uvec2();
        for y in low.y as usize..=(high.y as usize).min(self.high - 2) {
            for x in low.x as usize..=(high.x as usize).min(self.wide - 2) {
                let i = y * self.wide + x;
                let apart = self.place(i) - at;
                let share = 1.0 - apart.length() / reach;
                if share > 0.0 && !self.solid[i] {
                    each(i, apart, share);
                }
            }
        }
    }

    /// Something moves through the air and takes some of it along.
    pub fn drag(&mut self, at: Vec2, reach: f32, speed: Vec2, share: f32) {
        let mut changes = Vec::new();
        self.near(at, reach, |i, _, near| changes.push((i, near * share)));
        for (i, share) in changes {
            self.speed[i] = self.speed[i].lerp(speed, share.min(1.0));
        }
    }

    /// A blast: air rushes away, and glowing smoke stays behind.
    pub fn blast(&mut self, at: Vec2, reach: f32, speed: f32, smoke: Ink) {
        let mut changes = Vec::new();
        self.near(at, reach, |i, apart, near| changes.push((i, apart, near)));
        for (i, apart, near) in changes {
            // Uneven, so that it rolls instead of growing as a circle.
            let angle = apart.y.atan2(apart.x);
            let uneven = 1.0 + 0.55 * wander(angle * 2.2 + at.x * 3.0, 11);
            self.speed[i] += apart.normalize_or_zero() * speed * near.sqrt() * uneven;
            let add = smoke.faded(near * near * uneven);
            let old = self.smoke[i];
            self.smoke[i] = Ink(old.0 + add.0, old.1 + add.1, old.2 + add.2, old.3 + add.3);
        }
    }

    /// How fast the air moves somewhere.
    pub fn wind(&self, at: Vec2) -> Vec2 {
        if self.speed.is_empty() { Vec2::ZERO } else { self.read(&self.speed, at) }
    }

    pub fn update(&mut self, seconds: f32) {
        if seconds <= 0.0 || self.speed.is_empty() {
            return;
        }
        self.time += seconds;
        self.stir(seconds);
        self.even_out();
        // Everything moves along with the air.
        std::mem::swap(&mut self.speed, &mut self.old_speed);
        std::mem::swap(&mut self.smoke, &mut self.old_smoke);
        let slower = (-0.9 * seconds).exp();
        let cooler = (-2.4 * seconds).exp();
        let back = 1.0 - (-0.22 * seconds).exp();
        for i in 0..self.solid.len() {
            if self.solid[i] {
                self.speed[i] = Vec2::ZERO;
                self.smoke[i] = Ink::default();
                continue;
            }
            let from = self.place(i) - self.old_speed[i] * seconds;
            self.speed[i] = self.read(&self.old_speed, from) * slower;
            let Ink(red, green, blue, thick) = self.read(&self.old_smoke, from);
            let thick = thick + (self.calm[i] - thick) * back;
            self.smoke[i] = Ink(red * cooler, green * cooler, blue * cooler, thick);
        }
    }

    /// Keeps the small swirls alive that the coarse grid would swallow, and lets
    /// warm smoke rise.
    fn stir(&mut self, seconds: f32) {
        let wide = self.wide;
        for y in 1..self.high - 1 {
            for i in y * wide + 1..(y + 1) * wide - 1 {
                self.swirl[i] = self.speed[i + 1].y - self.speed[i - 1].y - self.speed[i + wide].x
                    + self.speed[i - wide].x;
            }
        }
        for y in 1..self.high - 1 {
            for i in y * wide + 1..(y + 1) * wide - 1 {
                if self.solid[i] {
                    continue;
                }
                let slope = Vec2::new(
                    self.swirl[i + 1].abs() - self.swirl[i - 1].abs(),
                    self.swirl[i + wide].abs() - self.swirl[i - wide].abs(),
                );
                let towards = slope.normalize_or_zero();
                let push = Vec2::new(towards.y, -towards.x) * self.swirl[i] * 2.0;
                let Ink(red, green, blue, _) = self.smoke[i];
                let warm = (red + green + blue).min(2.0) * 5.0;
                self.speed[i] += (push + Vec2::Y * warm) * seconds;
                self.speed[i] = self.speed[i].clamp_length_max(45.0);
            }
        }
    }

    /// Air can't pile up: what flows into a cell has to flow out again.
    fn even_out(&mut self) {
        let wide = self.wide;
        let across = |speed: &[Vec2], solid: &[bool], i: usize| {
            let go = |j: usize| if solid[j] { Vec2::ZERO } else { speed[j] };
            (go(i + 1).x - go(i - 1).x + go(i + wide).y - go(i - wide).y) * 0.5
        };
        for y in 1..self.high - 1 {
            for i in y * wide + 1..(y + 1) * wide - 1 {
                self.swirl[i] =
                    if self.solid[i] { 0.0 } else { across(&self.speed, &self.solid, i) };
            }
        }
        self.pressure.iter_mut().for_each(|pressure| *pressure *= 0.8);
        for round in 0..ROUNDS * 2 {
            for y in 1..self.high - 1 {
                // Every other cell, like the black and then the white squares
                // of a chess board.
                for i in (y * wide + 1 + (y + round) % 2..(y + 1) * wide - 1).step_by(2) {
                    if self.solid[i] {
                        continue;
                    }
                    let own = self.pressure[i];
                    let next = |j: usize| if self.solid[j] { own } else { self.pressure[j] };
                    let around = next(i + 1) + next(i - 1) + next(i + wide) + next(i - wide);
                    let wanted = (around - self.swirl[i]) / 4.0;
                    self.pressure[i] = own + (wanted - own) * 1.6;
                }
            }
        }
        for y in 1..self.high - 1 {
            for i in y * wide + 1..(y + 1) * wide - 1 {
                if self.solid[i] {
                    continue;
                }
                let own = self.pressure[i];
                let next = |j: usize| if self.solid[j] { own } else { self.pressure[j] };
                let slope = Vec2::new(next(i + 1) - next(i - 1), next(i + wide) - next(i - wide));
                self.speed[i] -= slope * 0.5;
            }
        }
    }

    /// A value between the four nearest cells.
    fn read<T: Blend>(&self, values: &[T], at: Vec2) -> T {
        let most = Vec2::new(self.wide as f32 - 1.01, self.high as f32 - 1.01);
        let cell = ((at + self.room / 2.0) / self.cell - 0.5).clamp(Vec2::ZERO, most);
        let (x, y) = (cell.x as usize, cell.y as usize);
        let share = cell - Vec2::new(x as f32, y as f32);
        let i = y * self.wide + x;
        let low = values[i].blend(values[i + 1], share.x);
        let high = values[i + self.wide].blend(values[i + self.wide + 1], share.x);
        low.blend(high, share.y)
    }

    /// The grid as a picture, rows from the top down.
    pub fn picture(&self, dots: &mut Vec<u8>) {
        dots.clear();
        // The square root keeps the thin parts smooth. The shader undoes it.
        let pack = |value: f32| ((value.max(0.0) / 4.0).sqrt().min(1.0) * 255.0 + 0.5) as u8;
        // The inside of a wall has the smoke of the open cell next to it. Nobody
        // sees it there, but without it there'd be a dark seam along every wall,
        // right where light should meet it.
        let seen = |i: usize| match self.solid[i] {
            true => {
                let around = [i + 1, i.wrapping_sub(1), i + self.wide, i.wrapping_sub(self.wide)];
                let open = around.into_iter().find(|i| self.solid.get(*i) == Some(&false));
                open.map_or(Ink::default(), |i| self.smoke[i])
            }
            false => self.smoke[i],
        };
        for row in (0..self.high).rev() {
            for i in row * self.wide..(row + 1) * self.wide {
                let Ink(red, green, blue, thick) = seen(i);
                dots.extend([pack(red), pack(green), pack(blue), pack(thick)]);
            }
        }
    }
}

trait Blend: Copy {
    fn blend(self, other: Self, share: f32) -> Self;
}

impl Blend for Vec2 {
    fn blend(self, other: Self, share: f32) -> Self {
        self + (other - self) * share
    }
}

impl Blend for Ink {
    fn blend(self, other: Self, share: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * share;
        Ink(mix(self.0, other.0), mix(self.1, other.1), mix(self.2, other.2), mix(self.3, other.3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::SolidView;

    fn room_with_a_box() -> (Haze, Walls) {
        let solid = SolidView { at: Vec2::ZERO, half_size: Vec2::new(1.0, 2.0), right: Vec2::X };
        let room = Vec2::new(16.0, 10.0);
        let walls = Walls::new(&[solid], room);
        (Haze::new(room, &walls), walls)
    }

    #[test]
    fn a_blast_blows_smoke_away_and_calms_down() {
        let (mut haze, _) = room_with_a_box();
        let at = Vec2::new(-4.0, 0.0);
        haze.blast(at, 2.5, 20.0, Ink(1.0, 0.0, 0.0, 1.0));
        haze.update(1.0 / 60.0);
        assert!(haze.wind(at + Vec2::Y * 1.5).y > 1.0);
        for _ in 0..60 * 20 {
            haze.update(1.0 / 60.0);
        }
        let most = haze.speed.iter().map(|speed| speed.length()).fold(0.0, f32::max);
        assert!(most < 1.0, "{most}");
        assert!(haze.smoke.iter().all(|smoke| smoke.0 < 0.01 && smoke.3.is_finite()));
    }

    #[test]
    fn smoke_stays_out_of_walls() {
        let (mut haze, walls) = room_with_a_box();
        for i in 0..200 {
            haze.drag(Vec2::new(-3.0, 0.0), 2.0, Vec2::new(25.0, 3.0 * (i % 3) as f32), 0.8);
            haze.update(1.0 / 60.0);
        }
        for i in 0..haze.solid.len() {
            if walls.surface_around(haze.place(i)).is_some() {
                assert_eq!(haze.smoke[i], Ink::default());
            }
        }
        let mut dots = Vec::new();
        haze.picture(&mut dots);
        assert_eq!(dots.len(), haze.wide * haze.high * 4);
    }
}
