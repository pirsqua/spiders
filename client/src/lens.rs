//! Where the camera looks. It breathes with the fight: close when the spiders are
//! close together, wide when they fly apart, and always soft. Whoever still
//! stands is in the picture, with their whole blade.
//!
//! Each of the four edges of the picture follows the fight for itself. When one
//! spider flies off, only the edge on that side has to move, and the rest of the
//! picture stays calm.

use crate::paint::{towards, wander};
use sim::{CameraFeel, Vec2};

/// How much of the walls around the room to show.
const WALLS: f32 = 1.6;
/// What always stays free around a blade: a bit more than half its width.
const LEAST: f32 = 0.1;

/// Somebody who's still standing.
#[derive(Copy, Clone, Debug)]
pub struct Spot {
    pub at: Vec2,
    /// Where it will be in a moment.
    pub soon: Vec2,
    pub tip: Vec2,
    /// From the middle of the body to the tip of the blade. A fifth of a second
    /// from now the blade can point somewhere else, so there's room for most of
    /// that on every side (`swing` in the feel file). If the picture only made
    /// room for where the blade is, it would never rest.
    pub reach: f32,
}

/// One edge of the picture. All places are measured outwards from the middle of
/// the room, so more always means that you see more.
#[derive(Copy, Clone, Debug, Default)]
struct Edge {
    /// Where it is.
    at: f32,
    /// It follows the fight in two steps: `first` goes to where the edge should
    /// be, and `at` goes to `first`. So its speed never jumps, and it can't
    /// shoot past.
    first: f32,
    /// What had to be in the picture last time.
    must: f32,
}

impl Edge {
    /// `wanted` is where it should be, and `must` what it has to show already.
    /// `closer` is how long it's behind on its way back in, if it may go there.
    fn follow(
        &mut self,
        wanted: f32,
        must: f32,
        closer: Option<f32>,
        seconds: f32,
        feel: &CameraFeel,
    ) {
        // Each step takes half of the delay. Only the first one changes its pace
        // or stands still, and the second one makes that soft.
        let share = |delay: f32| 1.0 - (-2.0 * seconds / delay.max(0.001)).exp();
        let way = wanted - self.first;
        let delay = if way > 0.0 { Some(feel.wider) } else { closer };
        self.first += way * delay.map_or(0.0, share);
        // When it's about to be overtaken, it gets as fast as what overtakes it.
        // The closer that is, the more. Nothing is faster than 60 meters per
        // second, except for a jump to another place, and there it can't help.
        let step = (must - self.must).clamp(0.0, 60.0 * seconds);
        let left = ((self.at - must) / (feel.air - LEAST).max(0.01)).clamp(0.0, 1.0);
        let pushed = self.at + step * (1.0 - left) / share(feel.wider).max(0.001);
        self.first = self.first.max(pushed.min(wanted));
        self.must = must;

        let way = self.first - self.at;
        self.at += way * share(if way > 0.0 { feel.wider } else { feel.closer });
        self.at = self.at.max(must);
    }
}

/// The smallest of these numbers, or a little less where two are about the same.
/// That way nothing jolts when another one becomes the smallest.
fn least(numbers: [f32; 3]) -> f32 {
    let least = numbers.into_iter().fold(f32::INFINITY, f32::min);
    if least <= 0.0 {
        return 0.0;
    }
    let sum: f32 = numbers.iter().map(|number| (least / number).powi(12)).sum();
    least * sum.powf(-1.0 / 12.0)
}

/// How far a box goes to the left, down, to the right and up.
fn sides(middle: Vec2, half_size: Vec2) -> [f32; 4] {
    let (low, high) = (half_size - middle, half_size + middle);
    [low.x, low.y, high.x, high.y]
}

#[derive(Clone, Default)]
pub struct Lens {
    pub center: Vec2,
    /// Width of what it shows, in meters. 0 before the first picture.
    pub wide: f32,
    /// Whether it follows a fight already.
    follows: bool,
    pub aspect: f32,
    /// How much of the window is taken away at the bottom, as a share of its
    /// height, and how much will be. Whatever has to be in view stays above it.
    pub free: f32,
    pub wants_free: f32,
    /// Left, bottom, right and top of the part of the room that the fight needs.
    edges: [Edge; 4],
    /// How many were standing.
    standing: usize,
    /// How long it still stands before any edge moves in, in seconds.
    rest: f32,
    /// How badly it was hit, from 0 to 1. The shaking is the square of this, so
    /// small bumps stay small.
    trouble: f32,
    /// How far the shaking may push the picture, down and left, and up and right.
    slack: [Vec2; 2],
    /// How much of the shaking is taken away, from 0 to 1. Whoever is at the screen
    /// decides (`comfort.rs`).
    pub calmed: f32,
    time: f32,
}

impl Lens {
    /// The next picture shows the whole room again, and moves in from there.
    pub fn start_over(&mut self) {
        self.follows = false;
    }

    /// `spots` is everyone who has to be in the picture. `is_fight` is false before
    /// a round starts and once it's decided.
    pub fn update(
        &mut self,
        spots: &[Spot],
        is_fight: bool,
        room: Vec2,
        aspect: f32,
        seconds: f32,
        feel: &CameraFeel,
    ) {
        self.time += seconds;
        self.trouble = (self.trouble - 1.7 * seconds).max(0.0);
        self.aspect = aspect;
        self.free = match (self.wants_free - self.free) * (1.0 - (-6.0 * seconds).exp()) {
            // At the start of a match it's there right away.
            step if !self.follows || step.abs() < 1.0e-5 && seconds > 0.0 => self.wants_free,
            step => self.free + step,
        };
        // From here on it's only about the part above.
        let aspect = aspect / (1.0 - self.free);

        // It never looks further than a bit of the walls. Nothing in there has to
        // be in the picture, so an edge can slow down on that last bit.
        let all = room + Vec2::splat(WALLS);
        let most = sides(Vec2::ZERO, all / 2.0);
        let inside = sides(Vec2::ZERO, room / 2.0);
        if !self.follows {
            self.follows = true;
            self.edges = most.map(|at| Edge { at, first: at, must: at });
            (self.standing, self.rest) = (spots.len(), 0.0);
        }
        self.rest = (self.rest - seconds).max(0.0);
        // Nobody should miss how somebody went down.
        if spots.len() < self.standing {
            self.rest = feel.wait;
        }
        self.standing = spots.len();
        let pace = if is_fight { feel.closer } else { feel.calm };
        let closer = (self.rest == 0.0).then_some(pace);
        for (side, edge) in self.edges.iter_mut().enumerate() {
            // How far out it has to be when a spider is at this place.
            let around = |spot: &Spot, place: Vec2, air: f32| {
                let any_swing = sides(place, Vec2::splat(spot.reach * feel.swing + air));
                let tip = sides(place + spot.tip - spot.at, Vec2::splat(air));
                any_swing[side].max(tip[side])
            };
            let now = |air: f32| spots.iter().map(move |spot| around(spot, spot.at, air));
            let soon = spots.iter().map(|spot| around(spot, spot.soon, feel.air));
            let must = now(LEAST).reduce(f32::max).unwrap_or(-most[side]).min(inside[side]);
            // With nobody left, the whole room.
            let wanted = now(feel.air).chain(soon).reduce(f32::max).unwrap_or(most[side]);
            let wanted = wanted.min(most[side]);
            // While somebody still flies out on one side, no other side moves in,
            // or the picture would go back and forth.
            if wanted > edge.first + 0.1 {
                self.rest = self.rest.max(feel.rest);
            }
            edge.follow(wanted, must, closer, seconds, feel);
        }
        let [left, bottom, right, top] = self.edges.map(|edge| edge.at);

        // The picture has the shape of the window, so there's more in it than it
        // needs, either at the sides or above and below.
        let widest = all.x.max(all.y * aspect);
        let needs = [left + right, (bottom + top) * aspect, feel.closest];
        self.wide = widest - least(needs.map(|wide| widest - wide));
        // Don't look past the walls when there's something better to see.
        let half = Vec2::new(self.wide, self.wide / aspect) / 2.0;
        let limit = (all / 2.0 - half).max(Vec2::ZERO);
        let middle = (Vec2::new(right - left, top - bottom) / 2.0).clamp(-limit, limit);
        self.center = middle - Vec2::Y * self.size().y * self.free / 2.0;

        // Shaking may use what's free around the blades, and no more.
        let [left, bottom, right, top] = self.edges.map(|edge| edge.must);
        let (low, high) = (Vec2::new(-left, -bottom), Vec2::new(right, top));
        self.slack =
            [(high - middle - half).min(Vec2::ZERO), (low - middle + half).max(Vec2::ZERO)];
    }

    pub fn hit(&mut self, strength: f32) {
        self.trouble = (self.trouble + strength).min(1.0);
    }

    /// How badly the picture was hit, as far as whoever looks at it wants to know.
    pub fn trouble(&self) -> f32 {
        self.trouble * (1.0 - self.calmed)
    }

    /// Width and height of what it shows, in meters.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.wide, self.wide / self.aspect.max(0.1))
    }

    /// The place in the match behind a spot on the screen. That's given as shares of the
    /// screen, from its upper left corner.
    pub fn place(&self, share: Vec2) -> Vec2 {
        let (shaken, turned) = self.shaken();
        let seen = (share - 0.5) * self.size() * Vec2::new(1.0, -1.0);
        self.center + shaken + towards(turned).rotate(seen)
    }

    /// How far the shaking moves and turns the camera right now.
    pub fn shaken(&self) -> (Vec2, f32) {
        let strength = self.trouble * self.trouble * (1.0 - self.calmed);
        let wave = |seed| wander(self.time * 17.0, seed) * strength;
        let push = Vec2::new(wave(1), wave(2)) * 0.75;
        (push.clamp(self.slack[0], self.slack[1]), wave(3) * 0.022)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Vec2 = Vec2::new(36.0, 20.0);
    const WIDE: f32 = 16.0 / 9.0;
    const FRAME: f32 = 1.0 / 60.0;
    const REACH: f32 = 5.2;

    /// Someone who stands still.
    fn spot(x: f32, y: f32) -> Spot {
        let at = Vec2::new(x, y);
        Spot { at, soon: at, tip: at, reach: REACH }
    }

    fn update(lens: &mut Lens, spots: &[Spot], aspect: f32) {
        lens.update(spots, true, ROOM, aspect, FRAME, &CameraFeel::default());
    }

    fn settled(spots: &[Spot], aspect: f32, free: f32) -> Lens {
        let mut lens = Lens { wants_free: free, ..Lens::default() };
        for _ in 0..600 {
            update(&mut lens, spots, aspect);
        }
        lens
    }

    /// Left, bottom, right and top of what you see, without the strip.
    fn seen(lens: &Lens) -> [f32; 4] {
        let (low, high) = (lens.center - lens.size() / 2.0, lens.center + lens.size() / 2.0);
        [low.x, low.y + lens.size().y * lens.free, high.x, high.y]
    }

    /// The width in every picture while somebody leaps from one place to another
    /// at 15 meters per second, and somebody else stays.
    fn widths(from: Spot, to: Spot) -> Vec<f32> {
        let stays = spot(-3.0, -9.5);
        let mut lens = settled(&[stays, from], WIDE, 0.0);
        let mut widths = vec![lens.wide];
        for i in 1..=300 {
            let place = |i: i32| from.at.lerp(to.at, (i as f32 / 44.0).min(1.0));
            // It looks 3.5 meters ahead.
            let leaps = Spot { at: place(i), soon: place(i + 14), tip: place(i), reach: REACH };
            update(&mut lens, &[stays, leaps], WIDE);
            widths.push(lens.wide);
        }
        widths
    }

    #[test]
    fn a_blade_is_in_the_picture_wherever_it_points() {
        for aspect in [16.0 / 9.0, 16.0 / 10.0, 21.0 / 9.0, 4.0 / 3.0] {
            for free in [0.0, 0.064, 0.128] {
                for spots in [
                    vec![spot(-17.0, -9.0), spot(17.0, 9.0)],
                    vec![spot(-17.0, 9.0), spot(-15.0, 9.0)],
                    vec![spot(3.0, 1.0), spot(4.0, -2.0), spot(0.0, 0.0)],
                    vec![spot(9.0, -9.5)],
                ] {
                    for way in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
                        let point = |spot: &Spot| Spot { tip: spot.at + way * REACH, ..*spot };
                        let spots: Vec<Spot> = spots.iter().map(point).collect();
                        let [left, bottom, right, top] = seen(&settled(&spots, aspect, free));
                        for spot in spots {
                            // Behind the walls there's nothing to see.
                            let tip = spot.tip.clamp(-ROOM / 2.0, ROOM / 2.0);
                            assert!(left < tip.x && tip.x < right, "{tip} at {aspect}, {free}");
                            assert!(bottom < tip.y && tip.y < top, "{tip} at {aspect}, {free}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn it_gives_the_room_of_the_strip_back() {
        let mut lens = settled(&[spot(0.0, 0.0)], WIDE, 0.12);
        assert_eq!(lens.free, 0.12);
        lens.wants_free = 0.0;
        for _ in 0..200 {
            update(&mut lens, &[], WIDE);
        }
        assert_eq!(lens.free, 0.0);
    }

    #[test]
    fn closer_when_they_are_close_and_never_past_the_walls() {
        let close = settled(&[spot(15.0, -9.5), spot(16.0, -9.5)], WIDE, 0.0);
        assert!(close.wide < 16.0, "{}", close.wide);
        let [_, bottom, right, _] = seen(&close);
        assert!(right < 19.0 && bottom > -11.0, "{right} and {bottom}");
        let apart = settled(&[spot(-15.0, -9.5), spot(16.0, -9.5)], WIDE, 0.0);
        assert!(apart.wide > close.wide * 2.0);
        // With nobody in it, the whole room.
        assert!(settled(&[], WIDE, 0.0).wide > 36.0);
    }

    #[test]
    fn a_new_round_begins_with_the_whole_room() {
        let fighters = [spot(-3.0, -9.5), spot(3.0, -9.5)];
        let mut lens = settled(&fighters, WIDE, 0.0);
        lens.start_over();
        update(&mut lens, &fighters, WIDE);
        assert!(lens.wide > 36.0);
    }

    #[test]
    fn it_starts_softly_and_never_shoots_past() {
        let (near, far) = (spot(3.0, -9.5), spot(14.0, -9.5));
        for (widths, sign) in [(widths(near, far), 1.0), (widths(far, near), -1.0)] {
            let steps: Vec<f32> = widths.windows(2).map(|two| (two[1] - two[0]) * sign).collect();
            // The whole way in one direction.
            assert!(steps.iter().all(|step| *step > -1.0e-3), "{steps:?}");
            assert!((widths[300] - widths[0]) * sign > 8.0);
            // No step is much bigger than the one before it.
            let fastest = steps.iter().copied().fold(0.0, f32::max);
            let jolt = steps.windows(2).map(|two| (two[1] - two[0]).abs()).fold(steps[0], f32::max);
            assert!(jolt < fastest * 0.5, "{jolt} of {fastest}");
        }
    }

    #[test]
    fn it_stands_still_for_a_moment_after_a_knockout() {
        let fighters = [spot(-6.0, 0.0), spot(6.0, -9.5)];
        let mut lens = settled(&fighters, WIDE, 0.0);
        let before = lens.wide;
        for _ in 0..20 {
            update(&mut lens, &fighters[..1], WIDE);
        }
        assert!((lens.wide - before).abs() < 0.05, "{before} and {}", lens.wide);
        for _ in 0..200 {
            update(&mut lens, &fighters[..1], WIDE);
        }
        assert!(lens.wide < before - 3.0, "{before} and {}", lens.wide);
    }

    #[test]
    fn shaking_never_pushes_a_blade_out() {
        let point = |spot: Spot, way: Vec2| Spot { tip: spot.at + way * REACH, ..spot };
        let fighters = [point(spot(-6.0, 0.0), -Vec2::X), point(spot(6.0, 0.0), Vec2::Y)];
        let mut lens = settled(&fighters, WIDE, 0.0);
        for _ in 0..60 {
            lens.hit(1.0);
            update(&mut lens, &fighters, WIDE);
            let [left, _, _, top] = seen(&lens);
            let (push, _) = lens.shaken();
            assert!(left + push.x < -6.0 - REACH && top + push.y > REACH, "{push}");
            // Whoever doesn't want that gets less of it, or none at all.
            let calmer = |calmed: f32| Lens { calmed, ..lens.clone() }.shaken();
            assert!(calmer(0.6).0.length() <= push.length());
            assert_eq!(calmer(1.0), (Vec2::ZERO, 0.0));
        }
    }
}
