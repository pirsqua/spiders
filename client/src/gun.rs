//! How a pistol and its shots look. It was first written
//! without a screen, from SpiderHeck's numbers (a gun about as long as five
//! bodies, a thin dark red line to aim with, a yellow shot with a short bright
//! tail and a round flash at the muzzle).

use crate::paint::{Ink, Painter};
use sim::{BladeView, ItemKind, ShotView, Vec2};

/// The pistol's hot stripe: orange, so that it stands out from every sword.
pub const BODY: Ink = Ink::hex(0xff9a2e);
/// The shotgun's: blue with a yellow pump, like SpiderHeck's blue-yellow one.
pub const SHOTGUN: Ink = Ink::hex(0x3d8bff);
const PUMP: Ink = Ink::hex(0xffd23a);

/// The color of a gun's stripe.
pub fn body(kind: ItemKind) -> Ink {
    if kind == ItemKind::Shotgun { SHOTGUN } else { BODY }
}
/// The shot: yellow and white-hot in the middle.
pub const SHOT: Ink = Ink::hex(0xffe14a);
/// The line that shows where it points.
const AIM: Ink = Ink(0.55, 0.04, 0.04, 1.0);

/// The gun from its grip to its muzzle. `power` dims one that lies around.
pub fn paint(painter: &mut Painter, gun: &BladeView, power: f32) {
    let along = (gun.tip - gun.handle).normalize_or(Vec2::X);
    let across = Vec2::new(-along.y, along.x);
    let long = gun.handle.distance(gun.tip);
    let half = gun.width / 2.0;
    let spot = |x: f32, y: f32| gun.handle + along * (x * long) + across * (y * half);
    let metal = Ink(0.32, 0.29, 0.36, 1.0).bright(power);
    // A soft light around the whole gun, so that a held one can be seen from afar.
    painter.glow(spot(0.45, 0.0), long * 0.45, body(gun.kind).deep().bright(0.45 * power));
    if gun.kind == ItemKind::Shotgun {
        // A stock behind the grip, a thick barrel and a yellow pump under it.
        painter
            .shape(&[spot(-0.28, -0.6), spot(0.0, -0.9), spot(0.0, 0.7), spot(-0.28, 0.2)], metal);
        painter.shape(&[spot(0.0, -0.9), spot(1.0, -0.6), spot(1.0, 0.7), spot(0.0, 0.9)], metal);
        painter
            .shape(&[spot(0.05, -0.9), spot(0.1, -2.0), spot(0.0, -2.0), spot(-0.04, -0.9)], metal);
        painter.taper(
            spot(0.45, -0.75),
            spot(0.75, -0.75),
            half * 0.5,
            half * 0.5,
            PUMP.bright(power),
        );
        painter.taper(
            spot(0.15, 0.2),
            spot(0.98, 0.2),
            half * 0.45,
            half * 0.4,
            SHOTGUN.bright(1.6 * power),
        );
        painter.glow(spot(1.0, 0.0), half * 1.8, SHOTGUN.bright(0.5 * power));
        return;
    }
    // The grip hangs down from the back, the barrel goes forward.
    painter.shape(&[spot(0.0, -1.0), spot(0.18, -1.0), spot(0.12, -2.4), spot(-0.04, -2.3)], metal);
    painter.shape(&[spot(0.0, -1.0), spot(1.0, -0.55), spot(1.0, 0.55), spot(0.0, 1.0)], metal);
    // A drum in the middle and a hot stripe along the barrel.
    let hot = BODY.bright(1.6 * power);
    painter.circle(spot(0.32, 0.0), half * 1.25, BODY.bright(0.9 * power));
    painter.taper(spot(0.3, 0.0), spot(0.98, 0.0), half * 0.7, half * 0.45, hot);
    painter.glow(spot(1.0, 0.0), half * 1.6, BODY.bright(0.5 * power));
}

/// The thin line it aims along, up to the first wall.
pub fn paint_aim(painter: &mut Painter, from: Vec2, to: Vec2) {
    painter.beam(from, to, 0.05, AIM.bright(1.6), AIM.bright(0.2));
}

/// A shot on its way: a short tail of light behind a white point.
/// A pellet of a shotgun has a shorter tail in a wider glow.
pub fn paint_shot(painter: &mut Painter, shot: &ShotView, ink: Ink, pellet: bool) {
    let speed = shot.velocity.length().max(1.0);
    let (tail, glow) = if pellet { (0.8, 0.9) } else { (1.4, 0.45) };
    let back = shot.at - shot.velocity / speed * tail;
    if pellet {
        painter.glow(shot.at, glow, SHOT.bright(0.7));
    }
    painter.glow(shot.at, 0.45, SHOT.mix(ink, 0.3).deep().bright(0.9));
    painter.beam(
        back,
        shot.at,
        0.16,
        SHOT.bright(0.2),
        SHOT.mix(Ink(1.0, 1.0, 1.0, 1.0), 0.6).bright(3.0),
    );
    painter.circle(shot.at, 0.07, Ink(1.0, 1.0, 1.0, 1.0).bright(4.0));
}
