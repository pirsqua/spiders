//! What shows where a weapon points: a straight line for everything that shoots or
//! gets thrown, and a dot for a sword.
//!
//! Each weapon has a line of its own, so that you can tell from far away what you're
//! about to be hit with. They're all straight on purpose: how a throw falls and how a
//! blast spreads is for the player to find out. How far they go and how they fade was
//! measured in SpiderHeck (`[aim]` in the feel file, and DESIGN.md section 10).

use crate::grenade;
use crate::gun;
use crate::lens::Lens;
use crate::paint::{Ink, Painter};
use crate::spear;
use crate::walls::Walls;
use sim::{AimFeel, ItemKind, SpiderView, Vec2};

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);

/// On the screen, a line and a dot never get thinner than these shares of its width.
/// At 1280 pixels that's one and a half for a line and five for a dot.
const THINNEST: f32 = 0.0012;
const SMALLEST: f32 = 0.0042;
/// How much bigger the dot for a mouse is.
const MOUSE: f32 = 1.4;
/// How far the two lines of a shotgun and of a grenade are from the middle, in meters.
/// In SpiderHeck they're about 0.8 body widths apart.
const BARRELS: f32 = 0.20;
const BESIDE: f32 = 0.27;
/// From one dash of a spear's line to the next, in meters, and how fast they run
/// outwards, in meters per second.
const DASH: f32 = 0.95;
const RUNS: f32 = 1.5;
/// This much air between something that gets thrown and its line, in meters.
const AIR: f32 = 0.15;
/// How well it has to point where the stick does before its line shows up, and before
/// all of it is there. These are the cosines of 35 and 12 degrees.
const READY: [f32; 2] = [0.82, 0.978];

/// What somebody who plays on this screen aims with.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Pointer {
    /// A stick only has a direction.
    Stick,
    /// Where the mouse is, as shares of the screen from its upper left corner.
    Mouse(Vec2),
}

/// A straight line of light that fades away.
struct Line {
    from: Vec2,
    along: Vec2,
    /// How far it goes until nothing is left of it, and until there's a wall.
    long: f32,
    wall: f32,
    thick: f32,
    ink: Ink,
}

impl Line {
    fn at(&self, far: f32) -> Vec2 {
        self.from + self.along * far
    }

    /// How far you can see it.
    fn end(&self) -> f32 {
        self.long.min(self.wall)
    }

    /// The piece from `near` to `far` meters. `left` says how much light is left at a
    /// share of the whole length.
    fn paint(&self, painter: &mut Painter, near: f32, far: f32, left: impl Fn(f32) -> f32) {
        if far <= near {
            return;
        }
        // Close enough together that a curve in the light looks smooth.
        let steps = ((far - near) / 0.8).ceil().max(1.0) as u32;
        let points = |thick: f32, ink: Ink| -> Vec<(Vec2, f32, Ink)> {
            (0..=steps)
                .map(|i| {
                    let far = near + (far - near) * i as f32 / steps as f32;
                    (self.at(far), thick, ink.faded(left(far / self.long).max(0.0)))
                })
                .collect()
        };
        // Some light in the air around it, and then the line itself. That one covers what's
        // behind it, so that it's as easy to see in front of bright air.
        painter.ribbon(&points(self.thick * 6.0, self.ink.deep().bright(0.35).light()), true);
        painter.ribbon(&points(self.thick, self.ink.mix(WHITE, 0.10).pure()), false);
    }

    /// The same line, a bit to the side.
    fn beside(&self, aside: f32) -> Line {
        let across = Vec2::new(-self.along.y, self.along.x);
        Line { from: self.from + across * aside, ..*self }
    }
}

/// The line of whatever this spider holds. Everybody sees it, and it lies behind every
/// spider and every blade. `time` is in seconds.
pub fn paint_line(
    painter: &mut Painter,
    spider: &SpiderView,
    walls: &Walls,
    lens: &Lens,
    feel: &AimFeel,
    time: f32,
) {
    let held = &spider.blade;
    if !held.armed || spider.limp {
        return;
    }
    let (long, ink) = match held.kind {
        ItemKind::Sword => return,
        ItemKind::Pistol => (feel.pistol, gun::BODY),
        ItemKind::Shotgun => (feel.shotgun, gun::SHOTGUN),
        ItemKind::Grenade => (feel.grenade, grenade::GLOW),
        ItemKind::Spear => (feel.spear, spear::BLADE),
    };
    if long <= 0.0 || feel.bright <= 0.0 {
        return;
    }
    // A shot goes where the barrel points. A throw goes where the stick points, and the
    // weapon needs a moment until it does too. Its line comes up once they agree, or it
    // would float next to a spear that still swings.
    let (from, along, ready) = if held.kind.is_gun() {
        (held.tip, (held.tip - held.handle).normalize_or(spider.aim), 1.0)
    } else {
        let points = (held.tip - held.butt).normalize_or(spider.aim).dot(spider.aim);
        let ready = ((points - READY[0]) / (READY[1] - READY[0])).clamp(0.0, 1.0);
        (held.tip + spider.aim * AIR, spider.aim, ready * ready * (3.0 - 2.0 * ready))
    };
    // A throw doesn't get through a wall that the weapon already reaches into.
    let reach = spider.at.distance(held.tip);
    let towards = (held.tip - spider.at).normalize_or(along);
    let blocked = !held.kind.is_gun() && walls.distance(spider.at, towards, reach) < reach;
    if ready <= 0.0 || blocked {
        return;
    }
    let thick = feel.thick.max(lens.size().x * THINNEST);
    let wall = walls.distance(from, along, long);
    let line = Line { from, along, long, wall, thick, ink };
    let bright = feel.bright * ready;
    match held.kind {
        ItemKind::Sword => {}
        ItemKind::Pistol => {
            let left = |share: f32| bright * (1.0 - share).max(0.0).powf(1.2);
            line.paint(painter, 0.0, line.end(), left);
            if line.wall < line.long {
                // A spot of light on the wall that it meets.
                let (at, left) = (line.at(line.wall), left(line.wall / line.long));
                painter.glow(at, thick * 5.0, ink.bright(1.6 * left));
                painter.circle(at, thick * 1.1, ink.mix(WHITE, 0.5).pure().faded(left.min(1.0)));
            }
        }
        ItemKind::Shotgun => {
            let left = |share: f32| bright * (1.0 - share * share);
            for aside in [BARRELS, -BARRELS] {
                let line = line.beside(aside);
                let wall = walls.distance(line.from, along, long);
                let line = Line { wall, ..line };
                line.paint(painter, 0.0, line.end(), left);
            }
        }
        ItemKind::Grenade => {
            // Once it's armed they blink with it, and between two blinks they're weaker.
            let beat = match held.fuse {
                Some(left) if grenade::blinks(left) => 1.5,
                Some(_) => 0.6,
                None => 1.0,
            };
            let left = |share: f32| bright * beat * (1.0 - share.powi(3));
            for aside in [BESIDE, -BESIDE] {
                let line = line.beside(aside);
                let wall = walls.distance(line.from, along, long);
                let line = Line { wall, thick: thick * 0.85, ..line };
                line.paint(painter, 0.0, line.end(), left);
            }
        }
        ItemKind::Spear => {
            let left = |share: f32| bright * (1.0 - share * share);
            let moved = (time * RUNS / DASH).fract();
            let count = (line.end() / DASH).ceil() as i32;
            for i in -1..count {
                let near = (i as f32 + moved) * DASH;
                // The further away, the shorter.
                let share = (near / line.long).clamp(0.0, 1.0);
                let far = near + DASH * (0.68 - 0.5 * share);
                line.paint(painter, near.max(0.0), far.min(line.end()), left);
            }
        }
    }
}

/// Where the dot of somebody with this pointer is. With a stick only a sword has one:
/// past its tip, where the stick points. So it also shows how far the sword reaches, and
/// while a leap charges, or while the blade is still on its way, it's there already.
/// `whole` is how long the blade is when it isn't charged.
pub fn dot(
    pointer: Pointer,
    spider: Option<&SpiderView>,
    whole: f32,
    lens: &Lens,
    feel: &AimFeel,
) -> Option<Vec2> {
    if let Pointer::Mouse(share) = pointer {
        return Some(lens.place(share));
    }
    let spider = spider.filter(|spider| !spider.limp && spider.blade.armed)?;
    let blade = &spider.blade;
    (blade.kind == ItemKind::Sword).then(|| {
        let reach = blade.butt.distance(blade.handle) + whole + feel.sword;
        spider.at + spider.aim * reach
    })
}

/// The dot itself, in the color of the player. A dark rim keeps it easy to see in front
/// of something bright. The one for a mouse is a bit bigger, because it can be anywhere.
pub fn paint_dot(
    painter: &mut Painter,
    at: Vec2,
    pointer: Pointer,
    lens: &Lens,
    feel: &AimFeel,
    ink: Ink,
) {
    let is_mouse = matches!(pointer, Pointer::Mouse(_));
    if feel.dot <= 0.0 && !is_mouse {
        return;
    }
    let bigger = if is_mouse { MOUSE } else { 1.0 };
    let radius = bigger * feel.dot.max(lens.size().x * SMALLEST) / 2.0;
    painter.shade(at, radius * 2.4, Ink(0.0, 0.0, 0.0, 0.8));
    painter.glow(at, radius * 3.2, ink.deep().bright(0.5));
    painter.circle(at, radius, ink.pure());
    painter.circle(at, radius * 0.5, ink.mix(WHITE, 0.7).pure());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::towards;
    use sim::{BladeView, SolidView};

    const ROOM: Vec2 = Vec2::new(80.0, 50.0);

    fn lens() -> Lens {
        let mut lens = Lens::default();
        (lens.wide, lens.aspect, lens.center) = (30.0, 16.0 / 9.0, Vec2::new(3.0, -2.0));
        lens
    }

    /// A spider that holds this. Its weapon points up, and the stick wherever you say.
    fn spider(kind: ItemKind, hold: f32, long: f32, aim: Vec2) -> SpiderView {
        SpiderView {
            at: Vec2::ZERO,
            velocity: Vec2::ZERO,
            radius: 0.3,
            aim,
            grip: None,
            reach: 1.0,
            web: None,
            web_range: 20.0,
            web_wait: 0.0,
            blade: BladeView {
                handle: Vec2::Y * hold,
                tip: Vec2::Y * (hold + long),
                width: 0.13,
                charge: 0.0,
                armed: true,
                sword: 0,
                wear: 1.0,
                item: 0,
                kind,
                shots_left: 5,
                butt: Vec2::ZERO,
                fuse: None,
            },
            hits_left: 1,
            limp: false,
            heat: 0.0,
            burns: false,
        }
    }

    fn corners(spider: &SpiderView, walls: &Walls) -> Vec<Vec2> {
        let mut painter = Painter::default();
        let feel = AimFeel::default();
        paint_line(&mut painter, spider, walls, &lens(), &feel, 0.3);
        painter.corners.iter().map(|at| Vec2::new(at[0], at[1])).collect()
    }

    /// How far a line goes along this direction, and how far to the side.
    fn reach(corners: &[Vec2], along: Vec2) -> (f32, f32) {
        let far = corners.iter().map(|at| at.dot(along)).fold(0.0, f32::max);
        let aside = corners.iter().map(|at| at.perp_dot(along).abs()).fold(0.0, f32::max);
        (far, aside)
    }

    #[test]
    fn every_line_is_straight_and_as_long_as_the_feel_file_says() {
        let walls = Walls::new(&[], ROOM);
        let feel = AimFeel::default();
        for (kind, hold, long, line) in [
            (ItemKind::Pistol, 0.45, 2.6, feel.pistol),
            (ItemKind::Shotgun, 0.4, 3.2, feel.shotgun),
            (ItemKind::Grenade, 0.4, 1.0, feel.grenade),
            (ItemKind::Spear, 3.9, 2.5, feel.spear),
        ] {
            let (far, aside) = reach(&corners(&spider(kind, hold, long, Vec2::Y), &walls), Vec2::Y);
            let end = hold + long + line;
            // The soft end of its light is a bit wider, and a dash can be missing.
            assert!((end - 1.0..end + 0.5).contains(&far), "{kind:?}: {far}, not {end}");
            assert!(aside < 0.5, "{kind:?} is {aside} m wide");
        }
    }

    #[test]
    fn a_shot_follows_the_barrel_and_a_throw_waits_until_the_weapon_points_there() {
        let walls = Walls::new(&[], ROOM);
        // The stick points to the right, and everything still points up.
        let (far, aside) =
            reach(&corners(&spider(ItemKind::Pistol, 0.45, 2.6, Vec2::X), &walls), Vec2::Y);
        assert!(far > 14.0 && aside < 0.5, "{far} {aside}");
        for kind in [ItemKind::Grenade, ItemKind::Spear] {
            assert!(corners(&spider(kind, 0.4, 1.0, Vec2::X), &walls).is_empty(), "{kind:?}");
            // Nearly there: it's the stick that counts.
            let aim = towards(1.45);
            let corners = corners(&spider(kind, 0.4, 1.0, aim), &walls);
            let far = corners.iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            let way = (*far - Vec2::Y * 1.4).normalize();
            assert!(way.dot(aim) > 0.998, "{kind:?}: {way}");
        }
    }

    #[test]
    fn a_line_ends_at_the_first_wall() {
        let wall = SolidView { at: Vec2::Y * 9.0, half_size: Vec2::new(5.0, 1.0), right: Vec2::X };
        let walls = Walls::new(&[wall], ROOM);
        for kind in [ItemKind::Shotgun, ItemKind::Grenade, ItemKind::Spear] {
            let (far, _) = reach(&corners(&spider(kind, 0.5, 2.0, Vec2::Y), &walls), Vec2::Y);
            assert!((6.5..8.3).contains(&far), "{kind:?}: {far}");
        }
        // And none at all for a throw that starts behind one.
        assert!(corners(&spider(ItemKind::Spear, 4.0, 4.5, Vec2::Y), &walls).is_empty());
    }

    #[test]
    fn swords_empty_hands_and_whoever_is_down_have_no_line() {
        let walls = Walls::new(&[], ROOM);
        assert!(corners(&spider(ItemKind::Sword, 1.3, 4.8, Vec2::X), &walls).is_empty());
        let mut down = spider(ItemKind::Pistol, 0.45, 2.6, Vec2::X);
        down.limp = true;
        assert!(corners(&down, &walls).is_empty());
        let mut empty = spider(ItemKind::Pistol, 0.45, 2.6, Vec2::X);
        empty.blade.armed = false;
        assert!(corners(&empty, &walls).is_empty());
    }

    #[test]
    fn the_dot_is_just_past_the_tip_of_every_sword_where_the_stick_points() {
        let (feel, aim) = (AimFeel::default(), towards(2.5));
        for long in [3.6, 4.8, 6.0] {
            let mut spider = spider(ItemKind::Sword, 1.3, long, aim);
            let place = |spider: &SpiderView| {
                dot(Pointer::Stick, Some(spider), long, &lens(), &feel).unwrap()
            };
            let at = place(&spider);
            assert!((at.length() - (1.3 + long + feel.sword)).abs() < 1.0e-4, "{at}");
            assert!(at.normalize().distance(aim) < 1.0e-4, "{at}");
            // A charge pulls the blade in, and the dot stays.
            (spider.blade.charge, spider.blade.tip) = (1.0, Vec2::Y * (1.3 + long * 0.35));
            assert!(place(&spider).distance(at) < 1.0e-4);
        }
        let pistol = spider(ItemKind::Pistol, 0.45, 2.6, aim);
        assert_eq!(dot(Pointer::Stick, Some(&pistol), 0.0, &lens(), &feel), None);
        assert_eq!(dot(Pointer::Stick, None, 0.0, &lens(), &feel), None);
    }

    #[test]
    fn with_a_mouse_the_dot_is_the_mouse() {
        let (lens, feel) = (lens(), AimFeel::default());
        let place = |x, y| dot(Pointer::Mouse(Vec2::new(x, y)), None, 0.0, &lens, &feel).unwrap();
        assert!(place(0.5, 0.5).distance(lens.center) < 1.0e-4);
        let corner = lens.center + Vec2::new(-15.0, 15.0 * 9.0 / 16.0);
        assert!(place(0.0, 0.0).distance(corner) < 1.0e-4);
    }
}
