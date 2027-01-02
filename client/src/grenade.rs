//! How a grenade looks. Nobody has seen this yet: it was written without a screen,
//! from SpiderHeck's clips (a white ball with three dark dots in a triangle like a
//! face, and a strong soft glow out to about twice its size). Armed, the glow
//! blinks once a second, and faster in the last one.

use crate::paint::{Ink, Painter};
use sim::{BladeView, Vec2};

/// The glow: pink, so that it stands out from every sword and both guns.
pub const GLOW: Ink = Ink::hex(0xff5fa8);
const SHELL: Ink = Ink(0.92, 0.92, 0.95, 1.0);
const DOTS: Ink = Ink(0.08, 0.06, 0.10, 1.0);

/// The ball and its glow. `power` dims one that lies around.
pub fn paint(painter: &mut Painter, grenade: &BladeView, power: f32) {
    let middle = (grenade.handle + grenade.tip) * 0.5;
    let size = grenade.width / 2.0;
    let along = (grenade.tip - grenade.handle).normalize_or(Vec2::X);
    let across = Vec2::new(-along.y, along.x);
    painter.glow(middle, size * 2.0, GLOW.deep().bright(0.5 * power + blink(grenade.fuse)));
    painter.circle(middle, size, SHELL.bright(power));
    // Two eyes and a mouth, looking where it points.
    for (x, y) in [(0.3, 0.28), (0.3, -0.28), (-0.25, 0.0)] {
        painter.circle(middle + (along * x + across * y) * size, size * 0.14, DOTS);
    }
}

/// How much brighter the glow is right now: a short blink at each second left,
/// and in the last second at each quarter.
fn blink(fuse: Option<f32>) -> f32 {
    fuse.map_or(0.0, |left| if blinks(left) { 2.0 } else { 0.25 })
}

/// Whether it lights up with so many seconds left.
pub fn blinks(left: f32) -> bool {
    let beat = if left < 1.0 { (left * 4.0).fract() } else { left.fract() };
    beat > 0.8
}
