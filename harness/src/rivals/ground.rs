//! What a bot knows about the map: where there's something to web to, and which way
//! leads around things.

use sim::{Pool, Sim, SolidView, Vec2};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

/// The map is cut into squares of one meter.
const CELL: f32 = 1.0;
/// So many goals stay worked out. Somebody who fights goes back and forth between a few.
const FIELDS: usize = 64;

pub struct Ground {
    solids: Vec<SolidView>,
    lava: Vec<Pool>,
    pub room: Vec2,
    wide: usize,
    /// Where a spider fits, square by square.
    free: Vec<bool>,
    /// How far every square is from a goal, in tenths of a square, for the latest goals.
    fields: VecDeque<(usize, Vec<u16>)>,
}

impl Ground {
    pub fn new(sim: &Sim) -> Self {
        let (room, lava) = (sim.room(), sim.view().lava);
        let (wide, high) = ((room.x / CELL) as usize, (room.y / CELL) as usize);
        let (solids, fields) = (sim.solids(), VecDeque::new());
        let mut ground = Ground { solids, lava, room, wide, free: Vec::new(), fields };
        let fits = |at: Vec2| ground.gap(at) > 0.55 && ground.above_lava(at) > 1.0;
        ground.free = (0..wide * high).map(|cell| fits(ground.middle(cell))).collect();
        ground
    }

    /// Whether the match is still on this map. Another round can be on another one.
    pub fn is_of(&self, sim: &Sim) -> bool {
        self.room == sim.room() && self.solids == sim.solids()
    }

    /// Distance to the nearest wall. Below 0 is inside of it.
    pub fn gap(&self, at: Vec2) -> f32 {
        let gaps = self.solids.iter().map(|solid| {
            let from = at - solid.at;
            let up = Vec2::new(-solid.right.y, solid.right.x);
            let inside = Vec2::new(from.dot(solid.right), from.dot(up)).abs() - solid.half_size;
            inside.max(Vec2::ZERO).length() + inside.x.max(inside.y).min(0.0)
        });
        gaps.fold(f32::MAX, f32::min)
    }

    /// How high this is above lava, and a lot where there is none below.
    pub fn above_lava(&self, at: Vec2) -> f32 {
        let over = self.lava.iter().filter(|pool| (at.x - pool.at.x).abs() < pool.size.x / 2.0);
        let heights = over.map(|pool| at.y - pool.at.y - pool.size.y / 2.0);
        heights.filter(|high| *high > -4.0).fold(99.0, f32::min)
    }

    /// How far it is to the first wall in this direction, if there's one within `range`.
    pub fn ray(&self, from: Vec2, way: Vec2, range: f32) -> Option<f32> {
        crate::bots::first_wall(&self.solids, from, way, range)
    }

    pub fn clear(&self, from: Vec2, to: Vec2) -> bool {
        crate::bots::sees(&self.solids, from, to)
    }

    pub fn solids(&self) -> &[SolidView] {
        &self.solids
    }

    fn middle(&self, cell: usize) -> Vec2 {
        let (x, y) = ((cell % self.wide) as f32, (cell / self.wide) as f32);
        (Vec2::new(x, y) + 0.5) * CELL - self.room / 2.0
    }

    /// The square this is in, or a free one close to it.
    fn cell(&self, at: Vec2) -> Option<usize> {
        let high = self.free.len() / self.wide;
        let place = (at + self.room / 2.0) / CELL;
        let (x, y) = (place.x.max(0.0) as usize, place.y.max(0.0) as usize);
        let cell = y.min(high - 1) * self.wide + x.min(self.wide - 1);
        if self.free[cell] {
            return Some(cell);
        }
        let near = |cell: &usize| ((self.middle(*cell) - at).length() * 100.0) as u32;
        (0..self.free.len()).filter(|cell| self.free[*cell]).min_by_key(near)
    }

    /// The free squares around this one, and how far each is, in tenths.
    fn around(&self, cell: usize) -> impl Iterator<Item = (usize, u16)> + '_ {
        let (x, y) = ((cell % self.wide) as i32, (cell / self.wide) as i32);
        let (wide, high) = (self.wide as i32, (self.free.len() / self.wide) as i32);
        let steps = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)));
        steps.filter_map(move |(dx, dy)| {
            let (x, y) = (x + dx, y + dy);
            let inside = (0..wide).contains(&x) && (0..high).contains(&y);
            let next = (inside && (dx, dy) != (0, 0)).then_some((y * wide + x) as usize)?;
            self.free[next].then_some((next, if dx != 0 && dy != 0 { 14 } else { 10 }))
        })
    }

    /// Works out how far every square is from this one, unless that's known.
    fn look_from(&mut self, goal: usize) {
        if self.fields.iter().any(|(known, _)| *known == goal) {
            return;
        }
        let mut far = vec![u16::MAX; self.free.len()];
        far[goal] = 0;
        let mut next = BinaryHeap::from([(Reverse(0u16), goal)]);
        while let Some((Reverse(so_far), cell)) = next.pop() {
            if so_far > far[cell] {
                continue;
            }
            for (other, cost) in self.around(cell) {
                let total = so_far + cost;
                if total < far[other] {
                    far[other] = total;
                    next.push((Reverse(total), other));
                }
            }
        }
        self.fields.truncate(FIELDS - 1);
        self.fields.push_front((goal, far));
    }

    /// The furthest place on the way to `to` that can be seen from here.
    pub fn way(&mut self, from: Vec2, to: Vec2) -> Vec2 {
        if self.clear(from, to) {
            return to;
        }
        let (Some(goal), Some(mut cell)) = (self.cell(to), self.cell(from)) else { return to };
        self.look_from(goal);
        let Some((_, far)) = self.fields.iter().find(|(known, _)| *known == goal) else {
            return to;
        };
        let mut seen = self.middle(cell);
        while let Some((next, _)) =
            self.around(cell).min_by_key(|(next, cost)| far[*next].saturating_add(*cost))
        {
            let at = self.middle(next);
            if far[next] >= far[cell] || !self.clear(from, at) {
                break;
            }
            (cell, seen) = (next, at);
        }
        seen
    }
}
