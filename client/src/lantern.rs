//! An old oil lantern behind the fight. It swings when the air moves, and the
//! shadows swing with it.

use crate::light::Light;
use crate::paint::{Ink, Painter, towards, wander};
use sim::Vec2;
use std::f32::consts::FRAC_PI_2;

const FLAME: Ink = Ink::hex(0xffa05a);
const IRON: Ink = Ink::hex(0xcfc4d8);
const CHAIN: f32 = 2.6;

#[derive(Default)]
pub struct Lantern {
    hook: Vec2,
    /// 0 hangs straight down.
    angle: f32,
    turn: f32,
    time: f32,
}

impl Lantern {
    pub fn new(room: Vec2) -> Self {
        Lantern { hook: room / 2.0 * Vec2::new(0.385, 0.86), angle: 0.05, ..Self::default() }
    }

    fn down(&self) -> Vec2 {
        towards(self.angle - FRAC_PI_2)
    }

    pub fn at(&self) -> Vec2 {
        self.hook + self.down() * (CHAIN + 0.55)
    }

    /// `wind` is how fast the air around it moves.
    pub fn update(&mut self, wind: Vec2, seconds: f32) {
        self.time += seconds;
        let across = self.down().perp();
        let push = wind.clamp_length_max(14.0).dot(across) * 0.9;
        let draft = 0.10 * wander(self.time * 0.31, 5);
        // Small steps, so a slow picture can't make it swing wilder.
        for _ in 0..4 {
            let step = seconds / 4.0;
            self.turn += (push + draft - 6.5 * self.angle.sin()) * step;
            self.turn *= (-0.35 * step).exp();
            self.angle = (self.angle + self.turn * step).clamp(-1.3, 1.3);
        }
    }

    fn flicker(&self) -> f32 {
        1.0 + 0.10 * wander(self.time * 5.0, 6) + 0.06 * wander(self.time * 17.0, 7)
    }

    pub fn light(&self) -> Light {
        Light { at: self.at(), ink: FLAME.bright(1.25 * self.flicker()), reach: 12.0 }
    }

    pub fn paint(&self, painter: &mut Painter) {
        let (down, middle) = (self.down(), self.at());
        let right = Vec2::new(-down.y, down.x);
        let spot = |x: f32, y: f32| middle + right * x - down * y;
        painter.needs_light(None);
        let iron = IRON.faded(0.34).light();
        let links = (CHAIN / 0.16) as u32;
        for i in 0..links {
            let half = if i % 2 == 0 { Vec2::new(0.045, 0.07) } else { Vec2::new(0.018, 0.08) };
            painter.block(self.hook + down * (i as f32 + 0.5) * 0.16, half, right, iron);
        }
        painter.neon();
        let power = self.flicker();
        painter.glow(middle, 1.5, FLAME.bright(0.16 * power));
        // Glass that's brightest around the flame.
        let glass = [(-0.30, -0.42), (-0.36, 0.05), (-0.24, 0.42), (0.24, 0.42), (0.36, 0.05)];
        let rim = glass.iter().chain(&[(0.30, -0.42), (-0.30, -0.42)]);
        let rim = rim.map(|(x, y)| (spot(*x, *y), FLAME.bright(0.10 * power)));
        painter.blend(std::iter::once((spot(0.0, -0.12), FLAME.bright(0.75 * power))).chain(rim));
        let lean = 0.05 * wander(self.time * 3.0, 8) - 0.05 * self.turn;
        painter.limb(
            spot(0.0, -0.28),
            spot(lean, 0.16 * power),
            [0.17, 0.02],
            [FLAME.bright(4.0); 2],
        );
        // The cage around it, black against the light.
        let black = Ink(0.004, 0.003, 0.006, 1.0);
        for x in [-0.33, 0.0, 0.33] {
            painter.taper(spot(x, -0.45), spot(x * 0.8, 0.45), 0.045, 0.045, black);
        }
        for (y, wide, high) in [(-0.50, 0.44, 0.09), (0.47, 0.38, 0.06), (0.60, 0.20, 0.09)] {
            painter.block(spot(0.0, y), Vec2::new(wide, high), right, Ink(0.05, 0.03, 0.03, 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_swings_in_the_wind_and_calms_down_again() {
        let mut lantern = Lantern::new(Vec2::new(36.0, 20.0));
        for _ in 0..20 {
            lantern.update(Vec2::X * 12.0, 1.0 / 60.0);
        }
        assert!(lantern.at().x > lantern.hook.x + 0.4, "{}", lantern.angle);
        for _ in 0..60 * 25 {
            lantern.update(Vec2::ZERO, 1.0 / 60.0);
        }
        assert!(lantern.angle.abs() < 0.08, "{}", lantern.angle);
    }
}
