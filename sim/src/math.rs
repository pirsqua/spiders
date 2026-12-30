//! Small math helpers. Everything here gives the same bits on every machine.

use crate::Vec2;
use rapier2d::math::Rotation;

/// The unit vector that points in this direction. 0 is right, a quarter turn is up.
pub fn direction(radians: f32) -> Vec2 {
    Vec2::new(libm::cosf(radians), libm::sinf(radians))
}

/// `v` scaled to length 1, or `fallback` when `v` is too short to have a direction.
pub fn unit_or(v: Vec2, fallback: Vec2) -> Vec2 {
    let length = length(v);
    if length > 1.0e-4 { v / length } else { fallback }
}

pub fn length(v: Vec2) -> f32 {
    libm::sqrtf(v.x * v.x + v.y * v.y)
}

/// `v` turned a quarter turn counterclockwise.
pub fn quarter_turn(v: Vec2) -> Vec2 {
    Vec2::new(-v.y, v.x)
}

/// The shortest turn from one direction to another, in radians. Positive is
/// counterclockwise.
pub fn angle_between(from: Vec2, to: Vec2) -> f32 {
    let cross = from.x * to.y - from.y * to.x;
    libm::atan2f(cross, from.dot(to))
}

/// `v`, turned counterclockwise by the angle of `by`, which has length 1.
pub fn turned(v: Vec2, by: Vec2) -> Vec2 {
    Vec2::new(v.x * by.x - v.y * by.y, v.x * by.y + v.y * by.x)
}

/// `v`, shortened to `max` if it's longer.
pub fn limit(v: Vec2, max: f32) -> Vec2 {
    let length = length(v);
    if length > max { v * (max / length) } else { v }
}

/// How much of `whole` this is, from 0 to 1. It's all of it when there's no whole.
pub fn share(part: f32, whole: f32) -> f32 {
    if whole > 0.0 { (part / whole).clamp(0.0, 1.0) } else { 1.0 }
}

/// The point on the line from `a` to `b` that's closest to `p`.
pub fn closest_on_segment(a: Vec2, b: Vec2, p: Vec2) -> Vec2 {
    let along = b - a;
    let square = along.dot(along);
    if square < 1.0e-8 {
        return a;
    }
    a + along * ((p - a).dot(along) / square).clamp(0.0, 1.0)
}

/// A rotation that turns "right" into this direction.
pub fn rotation_to(direction: Vec2) -> Rotation {
    Rotation::from_cos_sin_unchecked(direction.x, direction.y)
}

/// Seconds from a data file, as a number of frames.
pub fn frames(seconds: f32) -> u16 {
    libm::roundf(seconds * crate::FRAMES_PER_SECOND as f32).clamp(0.0, 65535.0) as u16
}
