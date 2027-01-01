//! The heads to pick from, and the one of a bot. A new one needs an entry in `HEADS`, before
//! the last one, and its name in `harness/src/looks.rs`. A head only changes the looks, never a match. In a fight
//! `spider.rs` paints them, and on the menus `lettering.rs`.

use bevy::prelude::*;

/// A head, as shapes without dents. x goes the way it looks and y goes to its
/// back, and 1 is the radius of the part that can be hit. All corners get
/// rounded.
pub struct Head {
    pub shell: &'static [&'static [Vec2]],
    /// Holes in the shell.
    pub eyes: &'static [&'static [Vec2]],
}

const fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

pub const HEADS: [Head; 4] = [
    // Alien: a wide skull with a small chin, and two big almonds that slant down to the middle.
    Head {
        shell: &[&[
            v(-0.55, 1.28),
            v(0.60, 1.28),
            v(1.32, 0.88),
            v(1.34, 0.06),
            v(0.74, -0.96),
            v(0.32, -1.20),
            v(-0.26, -1.20),
            v(-0.68, -0.96),
            v(-1.28, 0.06),
            v(-1.26, 0.88),
        ]],
        eyes: &[
            &[
                v(0.12, -0.42),
                v(0.20, 0.12),
                v(0.66, 0.62),
                v(1.24, 0.66),
                v(1.10, -0.02),
                v(0.54, -0.46),
            ],
            &[
                v(-0.02, -0.42),
                v(-0.10, 0.12),
                v(-0.56, 0.62),
                v(-1.14, 0.66),
                v(-1.00, -0.02),
                v(-0.44, -0.46),
            ],
        ],
    },
    // Angry: round, with two half-closed eyes.
    Head {
        shell: &[&[
            v(0.50, 1.20),
            v(1.20, 0.50),
            v(1.20, -0.50),
            v(0.50, -1.20),
            v(-0.50, -1.20),
            v(-1.20, -0.50),
            v(-1.20, 0.50),
            v(-0.50, 1.20),
        ]],
        eyes: &[
            &[
                v(0.10, 0.02),
                v(0.16, 0.10),
                v(1.10, 0.66),
                v(1.16, 0.56),
                v(1.10, -0.10),
                v(0.62, -0.42),
                v(0.16, -0.26),
            ],
            &[
                v(0.04, 0.02),
                v(-0.02, 0.10),
                v(-0.96, 0.66),
                v(-1.02, 0.56),
                v(-0.96, -0.10),
                v(-0.48, -0.42),
                v(-0.02, -0.26),
            ],
        ],
    },
    // Skull: lumpy, with deep sockets and a hole for a nose.
    Head {
        shell: &[
            &[
                v(-0.46, 1.42),
                v(0.56, 1.30),
                v(1.20, 0.70),
                v(0.96, -0.24),
                v(-0.86, -0.24),
                v(-1.30, 0.66),
            ],
            &[v(0.40, 0.70), v(1.10, 0.62), v(1.58, 0.06), v(1.14, -0.52), v(0.40, -0.40)],
            &[v(-0.30, 0.70), v(-1.00, 0.62), v(-1.48, 0.06), v(-1.04, -0.52), v(-0.30, -0.40)],
            &[
                v(-0.78, 0.20),
                v(0.88, 0.20),
                v(0.66, -1.00),
                v(0.44, -1.34),
                v(-0.34, -1.34),
                v(-0.56, -1.00),
            ],
        ],
        eyes: &[
            &[
                v(0.14, 0.10),
                v(0.22, 0.66),
                v(0.78, 0.70),
                v(1.24, 0.04),
                v(1.00, -0.44),
                v(0.40, -0.40),
            ],
            &[
                v(-0.04, 0.10),
                v(-0.12, 0.66),
                v(-0.68, 0.70),
                v(-1.14, 0.04),
                v(-0.90, -0.44),
                v(-0.30, -0.40),
            ],
            &[v(0.05, -0.40), v(0.24, -0.84), v(0.05, -0.74), v(-0.14, -0.84)],
        ],
    },
    // Bot: a box with a bolt on each side, an antenna, and two square eyes over a slot.
    // Nobody can pick this one.
    Head {
        shell: &[
            &[
                v(-1.16, 1.06),
                v(-0.90, 1.14),
                v(0.90, 1.14),
                v(1.16, 1.06),
                v(1.20, 0.80),
                v(1.14, -0.86),
                v(0.96, -1.10),
                v(-0.96, -1.10),
                v(-1.14, -0.86),
                v(-1.20, 0.80),
            ],
            &[v(0.90, 0.42), v(1.52, 0.36), v(1.52, -0.36), v(0.90, -0.42)],
            &[v(-0.90, 0.42), v(-1.52, 0.36), v(-1.52, -0.36), v(-0.90, -0.42)],
            &[v(-0.20, 0.90), v(-0.16, 1.54), v(0.16, 1.54), v(0.20, 0.90)],
        ],
        eyes: &[
            &[v(0.16, 0.60), v(0.86, 0.60), v(0.86, -0.06), v(0.16, -0.06)],
            &[v(-0.16, 0.60), v(-0.86, 0.60), v(-0.86, -0.06), v(-0.16, -0.06)],
            &[v(-0.56, -0.48), v(0.56, -0.48), v(0.56, -0.72), v(-0.56, -0.72)],
        ],
    },
];

/// How far a place in a head is from the light in its middle: 0 is right there, and 1
/// is about the rim.
pub fn from_light(at: Vec2) -> f32 {
    at.distance(Vec2::new(0.03, 0.10)) / 1.30
}

/// Cuts every corner off twice, so that a few points are enough for a round
/// shape.
pub fn rounded(corners: &[Vec2]) -> Vec<Vec2> {
    cut(&cut(corners))
}

fn cut(corners: &[Vec2]) -> Vec<Vec2> {
    let next = corners.iter().cycle().skip(1);
    let cut = |(one, other): (&Vec2, &Vec2)| [one.lerp(*other, 0.25), one.lerp(*other, 0.75)];
    corners.iter().zip(next).flat_map(cut).collect()
}
