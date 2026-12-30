//! What's behind the fight: a valley full of dead machines at dusk. Huge radio
//! dishes lean over, a mast has snapped, and the last embers of the day glow
//! behind them. Few shapes, all of them big and flat, because the fight happens
//! in front. It's drawn once, in three layers that slide past each other a
//! little when the camera moves.

use crate::paint::{Ink, Painter, chance, towards};
use sim::Vec2;

/// The colors of the sky, from the bottom to the top: how high, from -1 at the
/// floor to 1 at the ceiling, and which color.
const SKY: [(f32, Ink); 7] = [
    (-1.30, Ink::hex(0x331012)),
    (-0.62, Ink::hex(0x94331a)),
    (-0.45, Ink::hex(0x6d202e)),
    (-0.16, Ink::hex(0x3b1737)),
    (0.24, Ink::hex(0x22173a)),
    (0.62, Ink::hex(0x101d37)),
    (1.30, Ink::hex(0x072130)),
];
/// Everything that stands in the valley, from far to near. The sky is warm, so
/// all of it is cool: that's what sets the shapes apart without any detail.
const FAR: Ink = Ink::hex(0x20162f);
const FAR_INSIDE: Ink = Ink::hex(0x271b39);
const MIDDLE: Ink = Ink::hex(0x0f182e);
const MIDDLE_INSIDE: Ink = Ink::hex(0x152139);
const NEAR: Ink = Ink::hex(0x0b111e);
const NEAR_INSIDE: Ink = Ink::hex(0x111929);
/// The ground in front, with a last bit of warmth from the embers.
const GROUND: [Ink; 2] = [Ink::hex(0x0d101e), Ink::hex(0x25130f)];

/// How much of the camera's movement each layer follows. 1 would be glued to the
/// screen, like a star in the real sky.
pub const DEPTH: [f32; 3] = [0.20, 0.10, 0.04];

#[derive(Default)]
pub struct Valley {
    /// From far to near.
    pub layers: [Painter; 3],
}

impl Valley {
    pub fn new(room: Vec2) -> Self {
        let mut valley = Valley::default();
        let half = room / 2.0;
        let at = |x: f32, y: f32| Vec2::new(x, y) * half;
        // It was drawn for a room of 20 meters. In a higher one, all of it grows.
        let grow = half.y / 10.0;
        let [far, middle, near] = &mut valley.layers;

        paint_sky(far, half);
        ridge(
            far,
            half,
            &[(-1.3, -0.36), (-0.62, -0.50), (0.05, -0.42), (0.60, -0.52), (1.3, -0.30)],
        );
        let small = |x: f32, y: f32, size: f32, lean: f32| Dish {
            at: at(x, y),
            size: size * half.y,
            lean,
            foot: at(x, -0.55),
            inks: [FAR, FAR_INSIDE],
        };
        small(0.13, -0.18, 0.21, 0.55).paint(far);
        small(0.40, -0.26, 0.13, 0.75).paint(far);
        small(-0.28, -0.30, 0.10, 0.60).paint(far);

        // The giant on the left still listens, and the mast on the right is broken.
        let giant = Dish {
            at: at(-0.60, 0.10),
            size: 0.78 * half.y,
            lean: -0.62,
            foot: at(-0.66, -0.9),
            inks: [MIDDLE, MIDDLE_INSIDE],
        };
        giant.paint(middle);
        let snapped = mast(middle, at(0.70, -0.95), at(0.64, 0.62), at(0.90, 0.24), grow);
        cable(middle, giant.focus(), snapped, 0.34 * half.y, grow);
        cable(middle, snapped, at(1.25, 0.80), 0.22 * half.y, grow);

        // One lies in the ground, half buried.
        let fallen = Dish {
            at: at(0.94, -0.72),
            size: 0.60 * half.y,
            lean: 0.95,
            foot: at(1.05, -1.2),
            inks: [NEAR, NEAR_INSIDE],
        };
        fallen.paint(near);
        ground(near, half);
        // The colors above are the ones that should end up on the screen.
        for painter in &mut valley.layers {
            for color in &mut painter.colors {
                let Ink(red, green, blue, cover) =
                    Ink(color[0], color[1], color[2], color[3]).pure();
                *color = [red, green, blue, cover];
            }
        }
        valley
    }
}

/// The sky, with stars where it's dark. The embers are strongest right of the
/// middle, where the valley opens.
fn paint_sky(painter: &mut Painter, half: Vec2) {
    let (wide, high) = (half.x * 1.35, half.y * 1.30);
    let color = |x: f32, y: f32| {
        let above = SKY.iter().position(|(from, _)| *from > y).unwrap_or(SKY.len() - 1).max(1);
        let ((low, one), (top, other)) = (SKY[above - 1], SKY[above]);
        let ink = one.mix(other, ((y - low) / (top - low)).clamp(0.0, 1.0));
        // To the sides the warm part cools down.
        let aside = ((x - 0.12).abs() * 0.9).min(1.0).powi(2) * ((0.35 - y) / 0.9).clamp(0.0, 1.0);
        ink.mix(FAR, 0.75 * aside)
    };
    const COLUMNS: i32 = 24;
    const ROWS: i32 = 40;
    let share = |i: i32, all: i32| (i as f32 / all as f32 * 2.0 - 1.0) * 1.3;
    for column in 0..COLUMNS {
        painter.band((0..=ROWS).map(|row| {
            let y = share(row, ROWS);
            [share(column, COLUMNS), share(column + 1, COLUMNS)]
                .map(|x| (Vec2::new(x / 1.3 * wide, y / 1.3 * high), color(x, y)))
        }));
    }
    for n in 0..22 {
        let spot = Vec2::new(chance(n) * 2.0 - 1.0, 0.45 + 0.6 * chance(n + 40)) * half;
        let size = (0.022 + 0.030 * chance(n + 80).powi(3)) * half.y / 10.0;
        painter.circle(spot, size, Ink(0.5, 0.55, 0.8, 0.0).bright(0.35 + chance(n + 120)));
    }
}

/// Far hills: points from left to right, as shares of the room.
fn ridge(painter: &mut Painter, half: Vec2, points: &[(f32, f32)]) {
    painter.band(points.iter().map(|(x, y)| {
        let top = Vec2::new(*x, *y) * half;
        [(top, FAR), (Vec2::new(top.x, -half.y * 1.3), FAR)]
    }));
}

/// The ground right behind the fight.
fn ground(painter: &mut Painter, half: Vec2) {
    let tops =
        [(-1.3, -0.52), (-0.80, -0.66), (-0.42, -0.72), (0.10, -0.86), (0.55, -0.80), (1.3, -0.72)];
    painter.band(tops.iter().map(|(x, y)| {
        let top = Vec2::new(*x, *y) * half;
        [(top, GROUND[0]), (Vec2::new(top.x, -half.y * 1.25), GROUND[1])]
    }));
}

/// A radio dish, seen from the side and a little from the front.
struct Dish {
    /// The middle of its rim, and half the width of the rim.
    at: Vec2,
    size: f32,
    /// Where it points: 0 is straight up, and positive is to the left.
    lean: f32,
    /// Where it stands.
    foot: Vec2,
    /// The back, and the inside.
    inks: [Ink; 2],
}

impl Dish {
    /// `x` goes along the rim and `y` where it points, and 1 is half its width.
    fn spot(&self, x: f32, y: f32) -> Vec2 {
        let right = towards(self.lean);
        self.at + (right * x + Vec2::new(-right.y, right.x) * y) * self.size
    }

    /// The end of its arms, where all the signals once met.
    fn focus(&self) -> Vec2 {
        self.spot(0.0, 0.62)
    }

    fn paint(&self, painter: &mut Painter) {
        let [back, inside] = self.inks;
        const STEPS: i32 = 28;
        let across = |i: i32| i as f32 / STEPS as f32 * 2.0 - 1.0;
        // The tower goes up to its back.
        let neck = self.spot(0.0, -0.40);
        painter.taper(self.foot, neck, 0.62 * self.size, 0.20 * self.size, back);
        painter
            .shape(&[self.spot(-0.30, -0.40), self.spot(0.30, -0.40), self.spot(0.0, -0.78)], back);
        // The bowl, and its opening as a flat ellipse on top.
        painter.shape(
            &(0..=STEPS)
                .map(|i| self.spot(across(i), -0.50 * (1.0 - across(i).powi(2))))
                .collect::<Vec<_>>(),
            back,
        );
        painter.shape(
            &(0..STEPS * 2)
                .map(|i| {
                    let turn = towards(i as f32 / STEPS as f32 * std::f32::consts::PI);
                    self.spot(turn.x, turn.y * 0.17)
                })
                .collect::<Vec<_>>(),
            inside,
        );
        // Three arms hold what's left of the receiver.
        for x in [-0.72, 0.10, 0.80] {
            let (from, to) = (self.spot(x, -0.02), self.focus());
            painter.taper(from, to, 0.030 * self.size, 0.022 * self.size, back);
        }
        let (low, top) = (self.spot(0.0, 0.52), self.spot(0.0, 0.76));
        painter.taper(low, top, 0.15 * self.size, 0.07 * self.size, back);
    }
}

/// A mast that has snapped: from its foot to the break, and its top hangs down
/// from there to `end`. Returns the break.
fn mast(painter: &mut Painter, foot: Vec2, snap: Vec2, end: Vec2, grow: f32) -> Vec2 {
    painter.taper(foot, snap, 0.95 * grow, 0.34 * grow, MIDDLE);
    let top = snap + Vec2::new(-0.1, 0.1) * grow;
    painter.taper(top, end, 0.34 * grow, 0.14 * grow, MIDDLE);
    let up = (snap - foot).normalize_or_zero();
    let side = Vec2::new(up.y, -up.x);
    for (share, wide) in [(0.62, 2.3), (0.80, 1.5)] {
        let middle = foot.lerp(snap, share);
        let (side, thick) = (side * wide * grow, 0.12 * grow);
        painter.taper(middle - side, middle + side, thick, thick, MIDDLE);
    }
    snap
}

/// A cable that sags by `sag` meters in its middle.
fn cable(painter: &mut Painter, from: Vec2, to: Vec2, sag: f32, grow: f32) {
    let points: Vec<_> = (0..=24)
        .map(|i| {
            let share = i as f32 / 24.0;
            let low = 4.0 * share * (1.0 - share) * sag;
            (from.lerp(to, share) - Vec2::Y * low, 0.09 * grow, MIDDLE)
        })
        .collect();
    painter.ribbon(&points, false);
}
