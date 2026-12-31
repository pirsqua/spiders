//! How a spear looks: a long thin shaft from the spider out to a short, wide blade.
//! Nobody has seen this yet: it was written without a screen, from SpiderHeck's
//! numbers (a shaft as long as a sword, a blade about half as long and twice as
//! wide). The blade itself is drawn like a sword's, in its own color.

use crate::paint::{Ink, Painter};
use sim::{BladeView, Vec2};

/// The blade: pale violet, so that it stands out from every sword and the pistol.
pub const BLADE: Ink = Ink::hex(0xc9a8ff);

/// The shaft, from just behind the spider to the blade. `power` dims one that lies
/// around.
pub fn paint_shaft(painter: &mut Painter, spear: &BladeView, power: f32) {
    let along = (spear.handle - spear.butt).normalize_or(Vec2::X);
    let back = spear.butt - along * 0.35;
    let wood = Ink(0.30, 0.27, 0.36, 1.0).bright(power);
    painter.taper(back, spear.handle, 0.07, 0.05, wood);
    // A thin hot line down the middle, so the shaft reads against dark air.
    painter.taper(back, spear.handle, 0.02, 0.015, BLADE.deep().bright(0.8 * power));
}

/// Where the spider's hand goes on the shaft: close to itself, like in SpiderHeck.
pub fn hand(spear: &BladeView) -> Vec2 {
    let along = (spear.handle - spear.butt).normalize_or(Vec2::X);
    spear.butt + along * 0.55
}
