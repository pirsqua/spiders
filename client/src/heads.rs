//! The heads to pick from. A new one only needs a new entry in `HEADS`. A head
//! only changes the looks, so every machine can have its own idea of it.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// A head, as shapes without dents. x goes the way it looks and y goes to its
/// back, and 1 is the radius of the part that can be hit. All corners get
/// rounded.
pub struct Head {
    pub name: &'static str,
    pub shell: &'static [&'static [Vec2]],
    /// Holes in the shell.
    pub eyes: &'static [&'static [Vec2]],
}

const fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

pub const HEADS: [Head; 3] = [
    // A wide skull with a small chin, and two big almonds that slant down to the middle.
    Head {
        name: "Alien",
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
    // Round, with two half-closed eyes.
    Head {
        name: "Angry",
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
    // Lumpy, with deep sockets and a hole for a nose.
    Head {
        name: "Skull",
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
];

/// The head of a player. Whoever didn't pick one, like a player somewhere else,
/// gets it by their seat.
pub fn head_of(picked: &[usize], player: usize) -> usize {
    picked.get(player).copied().unwrap_or(player) % HEADS.len()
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

/// A small white picture of every head for the menu, which gives it a color.
#[derive(Resource)]
pub struct Pictures(pub Vec<Handle<Image>>);

pub fn set_up(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands
        .insert_resource(Pictures(HEADS.iter().map(|head| images.add(picture(head))).collect()));
}

/// How wide and high a picture is, in dots.
const DOTS: u32 = 96;

fn picture(head: &Head) -> Image {
    let shapes = |shapes: &[&[Vec2]]| shapes.iter().map(|shape| rounded(shape)).collect();
    let (shell, eyes): (Vec<_>, Vec<_>) = (shapes(head.shell), shapes(head.eyes));
    let mut dots = Vec::with_capacity((DOTS * DOTS * 4) as usize);
    for y in 0..DOTS {
        for x in 0..DOTS {
            // Sixteen looks at every dot make smooth edges.
            let (mut covered, mut light) = (0.0, 0.0);
            for look in 0..16 {
                let inside = Vec2::new((look % 4) as f32 + 0.5, (look / 4) as f32 + 0.5) / 4.0;
                let spot = (Vec2::new(x as f32, y as f32) + inside) / DOTS as f32 * 2.0 - 1.0;
                let spot = Vec2::new(spot.x, -spot.y) * 1.7;
                if shell.iter().any(|shape| is_inside(shape, spot)) {
                    covered += 1.0 / 16.0;
                    light += if eyes.iter().any(|eye| is_inside(eye, spot)) { 0.0 } else { 1.0 };
                }
            }
            let white = light / (covered * 16.0f32).max(1.0);
            let white = (white * 255.0) as u8;
            dots.extend([white, white, white, (covered * 255.0) as u8]);
        }
    }
    let size = Extent3d { width: DOTS, height: DOTS, depth_or_array_layers: 1 };
    let format = TextureFormat::Rgba8UnormSrgb;
    Image::new(size, TextureDimension::D2, dots, format, RenderAssetUsages::RENDER_WORLD)
}

/// The shape has no dents, so a spot inside is on the same side of every edge.
fn is_inside(shape: &[Vec2], spot: Vec2) -> bool {
    let next = shape.iter().cycle().skip(1);
    let mut sides = shape.iter().zip(next).map(|(a, b)| (*b - *a).perp_dot(spot - *a) >= 0.0);
    let first = sides.next();
    sides.all(|side| Some(side) == first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_has_a_head() {
        assert_eq!([0, 1, 2, 3].map(|player| head_of(&[], player)), [0, 1, 2, 0]);
        assert_eq!([0, 1, 2].map(|player| head_of(&[2, 2], player)), [2, 2, 2]);
    }

    #[test]
    fn every_picture_shows_a_shell_with_two_dark_eyes() {
        for head in &HEADS {
            let picture = picture(head);
            let dots = picture.data.as_ref().map_or(&[][..], |dots| dots.as_chunks::<4>().0);
            let (shell, eyes): (Vec<&[u8; 4]>, Vec<&[u8; 4]>) =
                dots.iter().filter(|dot| dot[3] == 255).partition(|dot| dot[0] > 128);
            assert!(shell.len() > 1500, "{}: {}", head.name, shell.len());
            assert!(eyes.len() > 300, "{}: {}", head.name, eyes.len());
            // Nothing sticks out of the picture.
            let edge = DOTS as usize - 1;
            let at_edge =
                |i: usize| [i % (edge + 1), i / (edge + 1)].iter().any(|n| *n % edge == 0);
            assert!(dots.iter().enumerate().all(|(i, dot)| dot[3] == 0 || !at_edge(i)));
        }
    }
}
