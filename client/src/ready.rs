//! What a player wants to know in the middle of a fight: when the next web can
//! go, and how far the leap is charged. Both are small, right where you look
//! anyway, and mostly behind the spiders.

use crate::paint::{Ink, Painter};
use sim::{SpiderView, Vec2};

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

/// Where the arrowheads stand, as shares of the whole blade. A full charge pulls
/// the tip in to about a third, so the last one to show up is close to it.
const ARROWHEADS: [f32; 3] = [0.52, 0.70, 0.88];

/// What has to be remembered about a blade to show its charge.
#[derive(Default)]
pub struct Charge {
    /// How long the blade is when it isn't charged.
    whole: f32,
    last: f32,
    /// It gets charged right now. If not, it snaps out.
    rising: bool,
    /// Seconds since the charge is full.
    full: f32,
}

impl Charge {
    pub fn update(&mut self, spider: &SpiderView, seconds: f32) {
        let blade = &spider.blade;
        if blade.charge <= 0.0 {
            self.whole = blade.handle.distance(blade.tip);
        }
        // During a pause nothing changes, and that includes this.
        if seconds > 0.0 {
            self.rising = blade.charge > 0.0 && blade.charge >= self.last;
            self.full = if blade.charge >= 1.0 { self.full + seconds } else { 0.0 };
            self.last = blade.charge;
        }
    }

    /// Arrowheads where the blade was before it was pulled in. They show where
    /// the leap goes and how strong it gets, and light up when it's all there.
    pub fn paint_arrows(&self, painter: &mut Painter, spider: &SpiderView, ink: Ink) {
        if !self.rising {
            return;
        }
        let blade = &spider.blade;
        let long = blade.handle.distance(blade.tip);
        let along = (blade.tip - blade.handle).normalize_or_zero();
        let across = Vec2::new(-along.y, along.x);
        let light = if blade.charge >= 1.0 {
            // One flash says that waiting longer brings nothing more.
            2.0 + 4.0 * (-self.full * 9.0).exp()
        } else {
            0.8
        };
        let ink = ink.mix(WHITE, if blade.charge >= 1.0 { 0.5 } else { 0.1 });
        for share in ARROWHEADS {
            let point = share * self.whole;
            // It fades in as soon as the tip has left its place.
            let shown = ((point - long - 0.12) / 0.25).clamp(0.0, 1.0);
            let point = blade.handle + along * point;
            for side in [0.23, -0.23] {
                let back = point - along * 0.20 + across * side;
                painter.taper(point, back, 0.10, 0.03, ink.bright(light * shown).light());
            }
        }
    }

    /// The shorter the blade gets, the thicker and hotter it is.
    pub fn paint_heat(&self, painter: &mut Painter, spider: &SpiderView, ink: Ink) {
        let blade = &spider.blade;
        let charge = blade.charge;
        if charge <= 0.0 {
            return;
        }
        let from = blade.handle.lerp(blade.tip, 0.18);
        let middle = from.lerp(blade.tip, 0.7);
        let glow = ink.bright(1.1 * charge);
        painter.tube(from, blade.tip, blade.width * 3.4, glow, glow);
        for (wide, ink) in [(1.7, ink.bright(2.6)), (1.1, WHITE.bright(5.0))] {
            let wide = blade.width * wide * charge;
            painter.taper(from, middle, wide * 0.7, wide, ink);
            painter.taper(middle, blade.tip, wide, 0.0, ink);
        }
    }
}

/// The thread to where the next web would stick, and a target there if it's
/// close enough. As long as the web isn't ready, the thread only gets part of
/// the way, and the target is an open circle. Both close when it can go.
pub fn paint_next_web(painter: &mut Painter, spider: &SpiderView, end: Vec2, hits: bool, ink: Ink) {
    let along = end - spider.at;
    let start = spider.at + along.clamp_length_max(spider.radius * 1.8);
    if spider.web_wait <= 0.0 {
        if hits {
            painter.ring(end, 0.3, 0.14, ink.mix(WHITE, 0.4).bright(1.4));
            painter.circle(end, 0.05, ink.mix(WHITE, 0.6).bright(1.6));
        }
        painter.beam(start, end, 0.05, ink.bright(0.5), ink.bright(0.12));
        return;
    }
    let done = 1.0 - spider.web_wait;
    let so_far = start.lerp(end, done);
    painter.beam(start, so_far, 0.05, ink.bright(0.4), ink.bright(0.4));
    painter.circle(so_far, 0.08, ink.mix(WHITE, 0.4).bright(1.6));
    if hits {
        painter.ring(end, 0.3, 0.10, ink.bright(0.30));
        paint_arc(painter, end, 0.28, done, ink.mix(WHITE, 0.2).bright(0.9));
    }
}

/// The first part of a circle, from the top and clockwise.
fn paint_arc(painter: &mut Painter, middle: Vec2, radius: f32, share: f32, ink: Ink) {
    const STEPS: u32 = 24;
    let points: Vec<_> = (0..=STEPS)
        .map(|i| {
            let turn = std::f32::consts::TAU * share * i as f32 / STEPS as f32;
            (middle + Vec2::new(turn.sin(), turn.cos()) * radius, 0.06, ink.light())
        })
        .collect();
    painter.ribbon(&points, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::BladeView;

    fn spider(charge: f32, long: f32) -> SpiderView {
        let tip = Vec2::X * (1.0 + long);
        SpiderView {
            at: Vec2::ZERO,
            velocity: Vec2::ZERO,
            radius: 0.3,
            aim: Vec2::X,
            grip: None,
            reach: 1.0,
            web: None,
            web_range: 20.0,
            web_wait: 0.0,
            blade: BladeView { handle: Vec2::X, tip, width: 0.16, charge },
            hits_left: 1,
            limp: false,
        }
    }

    #[test]
    fn arrows_only_show_while_it_charges() {
        let mut charge = Charge::default();
        let mut arrows = |now: f32, long: f32| {
            let spider = spider(now, long);
            charge.update(&spider, 1.0 / 60.0);
            let mut painter = Painter::default();
            charge.paint_arrows(&mut painter, &spider, WHITE);
            painter.corners.len()
        };
        assert_eq!(arrows(0.0, 3.0), 0);
        assert!(arrows(0.5, 2.0) > 0);
        assert!(arrows(1.0, 1.05) > 0);
        assert!(arrows(1.0, 1.05) > 0, "it stays while you hold it");
        assert_eq!(arrows(0.6, 1.8), 0, "it snaps out");
        assert_eq!(arrows(0.0, 3.0), 0);
    }
}
