//! Where the camera looks. It keeps everyone who's still standing in view and
//! moves in when they're close together, so that spiders are as big as they
//! can be. Hard hits shake it.

use crate::paint::wander;
use sim::Vec2;

/// The camera never shows less than this, in meters from left to right.
const CLOSEST: f32 = 21.0;
/// Room to leave around everyone.
const MARGIN: Vec2 = Vec2::new(6.0, 4.4);
/// What everyone has to have around them right away, whatever the camera was
/// doing. At the start of a round they can be anywhere.
const EDGE: f32 = 1.4;
/// How much of the walls around the room to show.
const WALLS: f32 = 1.6;

#[derive(Default)]
pub struct Lens {
    pub center: Vec2,
    /// Width of what it shows, in meters. 0 before the first picture.
    pub wide: f32,
    pub aspect: f32,
    /// How much of the window is taken away at the bottom, as a share of its
    /// height, and how much will be. Whatever has to be in view stays above it.
    pub free: f32,
    pub wants_free: f32,
    /// The middle of what's left.
    middle: Vec2,
    /// How badly it was hit, from 0 to 1. The shaking is the square of this, so
    /// small bumps stay small.
    trouble: f32,
    time: f32,
}

impl Lens {
    /// `spots` are the places that have to be in the picture.
    pub fn update(&mut self, spots: &[Vec2], room: Vec2, aspect: f32, seconds: f32) {
        self.time += seconds;
        self.trouble = (self.trouble - 1.7 * seconds).max(0.0);
        self.aspect = aspect;
        self.free = match (self.wants_free - self.free) * (1.0 - (-6.0 * seconds).exp()) {
            // At the start of a match it's there right away.
            step if self.wide == 0.0 || step.abs() < 1.0e-5 && seconds > 0.0 => self.wants_free,
            step => self.free + step,
        };
        // From here on it's only about the part above.
        let aspect = aspect / (1.0 - self.free);
        let all = room + Vec2::splat(WALLS);
        let widest = all.x.max(all.y * aspect);
        let low = spots.iter().copied().reduce(Vec2::min);
        let high = spots.iter().copied().reduce(Vec2::max);
        let (middle, wanted) = match (low, high) {
            (Some(low), Some(high)) => {
                let size = high - low + MARGIN * 2.0;
                let wide = size.x.max(size.y * aspect).clamp(CLOSEST.min(widest), widest);
                ((low + high) / 2.0, wide)
            }
            _ => (Vec2::ZERO, widest),
        };
        // Don't look past the walls when there's something better to see.
        let limit = |wide: f32| {
            let half = Vec2::new(wide, wide / aspect) / 2.0;
            (all / 2.0 - half).max(Vec2::ZERO)
        };
        if self.wide == 0.0 {
            self.wide = widest;
        }
        // Out in a hurry, and back in without one.
        let speed = if wanted > self.wide { 5.0 } else { 1.1 };
        self.wide += (wanted - self.wide) * (1.0 - (-speed * seconds).exp());
        self.wide = self.wide.min(widest);
        let middle = middle.clamp(-limit(wanted), limit(wanted));
        self.middle += (middle - self.middle) * (1.0 - (-3.2 * seconds).exp());
        if let (Some(low), Some(high)) = (low, high) {
            let size = high - low + Vec2::splat(EDGE * 2.0);
            self.wide = self.wide.max(size.x.max(size.y * aspect).min(widest));
            let half = Vec2::new(self.wide, self.wide / aspect) / 2.0 - EDGE;
            self.middle = self.middle.max(high - half).min(low + half);
        }
        self.middle = self.middle.clamp(-limit(self.wide), limit(self.wide));
        self.center = self.middle - Vec2::Y * self.size().y * self.free / 2.0;
    }

    pub fn hit(&mut self, strength: f32) {
        self.trouble = (self.trouble + strength).min(1.0);
    }

    pub fn trouble(&self) -> f32 {
        self.trouble
    }

    /// Width and height of what it shows, in meters.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.wide, self.wide / self.aspect.max(0.1))
    }

    /// How far the shaking moves and turns the camera right now.
    pub fn shaken(&self) -> (Vec2, f32) {
        let strength = self.trouble * self.trouble;
        let wave = |seed| wander(self.time * 17.0, seed) * strength;
        (Vec2::new(wave(1), wave(2)) * 0.75, wave(3) * 0.022)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Vec2 = Vec2::new(36.0, 20.0);

    fn settled(spots: &[Vec2]) -> Lens {
        let mut lens = Lens::default();
        for _ in 0..1200 {
            lens.update(spots, ROOM, 16.0 / 9.0, 1.0 / 60.0);
        }
        lens
    }

    #[test]
    fn everyone_is_in_the_picture() {
        for spots in [
            [Vec2::new(-17.0, -9.0), Vec2::new(17.0, 9.0)],
            [Vec2::new(-17.0, 9.0), Vec2::new(-15.0, 9.0)],
            [Vec2::new(3.0, 1.0), Vec2::new(4.0, -2.0)],
        ] {
            let lens = settled(&spots);
            for spot in spots {
                let apart = (spot - lens.center).abs();
                assert!(apart.cmplt(lens.size() / 2.0 - 0.5).all(), "{spot} in {:?}", lens.size());
            }
        }
    }

    #[test]
    fn a_new_round_starts_with_everyone_in_the_picture() {
        let mut lens = settled(&[Vec2::new(15.0, 8.0)]);
        let spots = [Vec2::new(-16.0, -9.0), Vec2::new(-10.0, 8.0)];
        lens.update(&spots, ROOM, 16.0 / 9.0, 1.0 / 60.0);
        for spot in spots {
            let apart = (spot - lens.center).abs();
            assert!(apart.cmplt(lens.size() / 2.0 - 0.5).all(), "{spot} in {:?}", lens.size());
        }
    }

    #[test]
    fn nobody_is_behind_the_strip_at_the_bottom() {
        let mut lens = Lens { wants_free: 0.12, ..Lens::default() };
        for spots in [[Vec2::new(-17.0, -9.0), Vec2::new(3.0, 9.0)], [Vec2::new(9.0, -9.5); 2]] {
            for _ in 0..200 {
                lens.update(&spots, ROOM, 16.0 / 9.0, 1.0 / 60.0);
                let bottom = lens.center.y - lens.size().y * (0.5 - lens.free);
                assert!(spots.iter().all(|spot| spot.y > bottom + 0.5));
            }
        }
        // It gives the room back when nobody needs it any more.
        lens.wants_free = 0.0;
        for _ in 0..200 {
            lens.update(&[], ROOM, 16.0 / 9.0, 1.0 / 60.0);
        }
        assert_eq!(lens.free, 0.0);
    }

    #[test]
    fn moves_in_but_never_past_the_walls() {
        let lens = settled(&[Vec2::new(17.0, 9.0)]);
        assert!((lens.wide - CLOSEST).abs() < 0.1);
        let edge = lens.center + lens.size() / 2.0;
        assert!(edge.x < 19.0 && edge.y < 11.0, "{edge}");
        // With nobody in it, the whole room.
        assert!(settled(&[]).wide > 36.0);
    }
}
