//! What's behind the fight: an old attic at night, cut out of dark paper. The
//! air has a color, and the further away something is, the more of that color
//! it takes on. So the map in front, which is black, always stands out. It's
//! drawn once, in three layers that slide past each other a little when the
//! camera moves.

use crate::light::Moonbeam;
use crate::paint::{Ink, Painter, chance, towards};
use sim::Vec2;
use std::f32::consts::{PI, TAU};

/// The color of the air where it's brightest, a little above the floor, and up
/// under the roof. Both keep away from all the colors that players have.
const AIR: Ink = Ink::hex(0x4e3a78);
const ROOF: Ink = Ink::hex(0x2a2350);
const DARK: Ink = Ink(0.0, 0.0, 0.0, 1.0);
const WOOD: Ink = Ink::hex(0x8f7fa6);
const PALE: Ink = Ink::hex(0xcfd2ff);
const MOON: Ink = Ink::hex(0xb9c4ff);

/// The air right behind everything. `high` is 1 at the ceiling and -1 at the
/// floor.
fn air(high: f32) -> Ink {
    let up = high + 0.45;
    if up > 0.0 {
        AIR.mix(ROOF, (up / 1.3).min(1.0))
    } else {
        AIR.bright((1.0 + 0.6 * up).max(0.3))
    }
}

#[derive(Default)]
pub struct Attic {
    /// From far to near.
    pub layers: [Painter; 3],
    pub moonbeam: Option<Moonbeam>,
}

/// How much of the camera's movement each layer follows. 1 would be glued to
/// the screen, like the moon in the real sky.
pub const DEPTH: [f32; 3] = [0.20, 0.10, 0.04];

/// How a shape looks: how much of the air's color it has, and how much its
/// surface and its edges show when light falls on it.
#[derive(Copy, Clone)]
struct Look {
    tone: f32,
    fill: f32,
    edge: f32,
    line: f32,
}
const FAR: Look = Look { tone: 0.66, fill: 0.02, edge: 0.14, line: 0.035 };
const MIDDLE: Look = Look { tone: 0.52, fill: 0.025, edge: 0.30, line: 0.05 };
const NEAR: Look = Look { tone: 0.33, fill: 0.03, edge: 0.50, line: 0.05 };

impl Attic {
    pub fn new(room: Vec2) -> Self {
        let mut attic = Attic::default();
        let half = room / 2.0;
        let window = Vec2::new(-0.40 * half.x, 0.54 * half.y);
        let size = 0.25 * half.y;
        let [far, middle, near] = &mut attic.layers;
        boards(far, half);
        frames(far, half);
        round_window(far, window, size);
        rafters(middle, half);
        furniture(near, half);
        let along = Vec2::new(0.60, -0.80).normalize();
        attic.moonbeam = Some(Moonbeam {
            from: window,
            towards: along,
            half_width: size,
            ink: MOON.bright(3.4),
        });
        attic
    }
}

/// A flat piece without dents: dark, with edges that catch the light.
fn piece(painter: &mut Painter, corners: &[Vec2], look: Look, tint: Ink) {
    painter.neon();
    painter.shape(corners, AIR.bright(look.tone));
    painter.needs_light(None);
    painter.shape(corners, tint.bright(look.fill).light());
    let middle = corners.iter().sum::<Vec2>() / corners.len() as f32;
    for (i, from) in corners.iter().enumerate() {
        let to = corners[(i + 1) % corners.len()];
        let along = (to - *from).normalize_or_zero();
        let mut out = Vec2::new(along.y, -along.x);
        if out.dot((*from + to) / 2.0 - middle) < 0.0 {
            out = -out;
        }
        let inside = out * look.line / 2.0;
        painter.needs_light(Some(out));
        painter.taper(
            *from - inside,
            to - inside,
            look.line,
            look.line * 0.7,
            tint.faded(look.edge).light(),
        );
    }
    painter.neon();
}

fn block(painter: &mut Painter, middle: Vec2, size: Vec2, angle: f32, look: Look, tint: Ink) {
    let (right, half) = (towards(angle), size / 2.0);
    let up = Vec2::new(-right.y, right.x);
    let corner = |x: f32, y: f32| middle + right * half.x * x + up * half.y * y;
    piece(
        painter,
        &[corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)],
        look,
        tint,
    );
}

/// A wooden beam between two points.
fn beam(painter: &mut Painter, from: Vec2, to: Vec2, thick: f32, look: Look) {
    let along = to - from;
    block(
        painter,
        (from + to) / 2.0,
        Vec2::new(along.length(), thick),
        along.y.atan2(along.x),
        look,
        WOOD,
    );
}

fn round(painter: &mut Painter, middle: Vec2, radii: Vec2, look: Look, tint: Ink) {
    let corners: Vec<Vec2> =
        (0..20).map(|i| middle + towards(i as f32 / 20.0 * TAU) * radii).collect();
    piece(painter, &corners, look, tint);
}

/// The far wall: the air itself, with thin gaps between the boards.
fn boards(painter: &mut Painter, half: Vec2) {
    let (wide, high) = (half.x + 4.0, half.y + 2.5);
    painter.band((0..=24).map(|i| {
        let y = (i as f32 / 12.0 - 1.0) * high;
        let ink = air(y / half.y);
        [(Vec2::new(-wide, y), ink), (Vec2::new(wide, y), ink)]
    }));
    let mut x = -wide;
    let mut n = 0;
    while x < wide {
        n += 1;
        let board = 1.15 + 0.7 * chance(n);
        let shade = Ink(0.0, 0.0, 0.0, 0.16 * chance(n + 50));
        painter.block(
            Vec2::new(x + board / 2.0, 0.0),
            Vec2::new(board / 2.0, high),
            Vec2::X,
            shade,
        );
        painter.block(Vec2::new(x, 0.0), Vec2::new(0.03, high), Vec2::X, Ink(0.0, 0.0, 0.0, 0.34));
        painter.needs_light(None);
        painter.block(
            Vec2::new(x + board / 2.0, 0.0),
            Vec2::new(board / 2.0 - 0.03, high),
            Vec2::X,
            WOOD.bright(0.022).light(),
        );
        painter.neon();
        x += board;
    }
}

fn frames(painter: &mut Painter, half: Vec2) {
    for (n, (x, y, wide, high, lean)) in [
        (0.30, 0.42, 2.2, 1.6, -0.05f32),
        (0.44, 0.66, 1.2, 1.5, 0.03),
        (-0.86, 0.60, 1.3, 1.7, 0.06),
        (0.80, 0.52, 1.5, 1.1, -0.09),
        (-0.12, 0.30, 1.4, 1.1, 0.04),
    ]
    .into_iter()
    .enumerate()
    {
        let at = Vec2::new(x, y) * half;
        block(painter, at, Vec2::new(wide, high), lean, MIDDLE, WOOD);
        let inner = Look { tone: 0.62, fill: 0.03, edge: 0.06, line: 0.03 };
        block(painter, at, Vec2::new(wide - 0.32, high - 0.32), lean, inner, PALE);
        // Something dark and round looks out of each one.
        let face = at + Vec2::new(0.1 * chance(n as u32) - 0.05, -0.08);
        round(painter, face, Vec2::new(0.24, 0.30), FAR, WOOD);
        round(painter, face - Vec2::Y * 0.42, Vec2::new(0.40, 0.2), FAR, WOOD);
    }
}

fn round_window(painter: &mut Painter, at: Vec2, size: f32) {
    let hole = Vec2::splat(size);
    painter.orb(at, hole, Vec2::X, AIR.mix(MOON, 0.10).bright(1.7), AIR.bright(1.25));
    for n in 0..26 {
        let spot = towards(chance(n) * TAU) * size * chance(n + 40).sqrt() * 0.95;
        painter.circle(at + spot, 0.018 + 0.02 * chance(n + 80), PALE.faded(0.6).light());
    }
    let moon = at + Vec2::new(0.26, 0.22) * size;
    painter.glow(moon, size * 1.05, MOON.bright(0.16));
    painter.orb(moon, Vec2::splat(size * 0.36), Vec2::X, MOON.bright(1.15), MOON.bright(0.8));
    for (x, y, r) in
        [(-0.12, 0.10, 0.09), (0.10, -0.06, 0.12), (0.02, 0.2, 0.05), (-0.1, -0.16, 0.06)]
    {
        painter.circle(moon + Vec2::new(x, y) * size, r * size, Ink(0.0, 0.0, 0.02, 0.16));
    }
    // The cross and the frame stand dark against the sky.
    for along in [Vec2::X, Vec2::Y] {
        let side = Vec2::new(-along.y, along.x);
        painter.block(at, Vec2::new(size, 0.09), along, AIR.bright(0.30));
        for way in [-1.0, 1.0f32] {
            painter.needs_light(Some(side * way));
            let edge = side * way * 0.075;
            let ink = PALE.faded(0.3).light();
            painter.taper(at - along * size + edge, at + along * size + edge, 0.03, 0.03, ink);
        }
        painter.neon();
    }
    let ring = |painter: &mut Painter, near: f32, far: f32, ink: Ink| {
        painter.band((0..=48).map(|i| {
            let spoke = towards(i as f32 / 48.0 * TAU);
            [(at + spoke * near, ink), (at + spoke * far, ink)]
        }));
    };
    ring(painter, size * 0.985, size * 1.17, AIR.bright(0.30));
    ring(painter, size * 0.965, size * 0.99, MOON.bright(0.30));
    painter.needs_light(None);
    ring(painter, size * 0.99, size * 1.17, WOOD.faded(0.10).light());
    ring(painter, size * 1.14, size * 1.17, PALE.faded(0.28).light());
    painter.neon();
}

fn rafters(painter: &mut Painter, half: Vec2) {
    let top = half.y + 0.6;
    for side in [-1.0, 1.0f32] {
        let at = |x: f32, y: f32| Vec2::new(side * x * half.x, y * half.y);
        beam(painter, at(1.04, 0.18), Vec2::new(side * 0.56 * half.x, top), 0.62, MIDDLE);
        beam(painter, at(0.69, -1.05), at(0.69, 0.86), 0.55, MIDDLE);
        beam(painter, at(0.69, 0.30), at(0.58, 0.84), 0.28, MIDDLE);
        beam(painter, at(0.69, 0.10), at(0.92, 0.46), 0.28, MIDDLE);
    }
    beam(
        painter,
        Vec2::new(-half.x - 0.5, 0.86 * half.y),
        Vec2::new(half.x + 0.5, 0.86 * half.y),
        0.48,
        MIDDLE,
    );
    // A cage hangs from the long beam.
    let hook = Vec2::new(-0.80 * half.x, 0.86 * half.y);
    chain(painter, hook, 1.2);
    let cage = hook - Vec2::Y * 2.2;
    painter.needs_light(None);
    for i in 0..7 {
        let x = (i as f32 / 6.0 * 2.0 - 1.0) * 0.72;
        let bow = |t: f32| {
            cage + Vec2::new(x * (t * PI * 0.5).cos().max(0.12), 0.25 + 0.75 * (t * PI * 0.5).sin())
        };
        let ink = PALE.faded(0.4).light();
        painter.taper(cage + Vec2::new(x, -0.85), bow(0.0), 0.03, 0.03, ink);
        for t in 0..6 {
            painter.taper(bow(t as f32 / 6.0), bow((t + 1) as f32 / 6.0), 0.03, 0.03, ink);
        }
    }
    painter.neon();
    block(painter, cage - Vec2::Y * 0.9, Vec2::new(1.6, 0.13), 0.0, NEAR, WOOD);
    block(painter, cage - Vec2::Y * 0.1, Vec2::new(1.46, 0.05), 0.0, MIDDLE, PALE);
}

fn chain(painter: &mut Painter, from: Vec2, length: f32) {
    painter.needs_light(None);
    let links = (length / 0.16) as u32;
    for i in 0..links {
        let at = from - Vec2::Y * (i as f32 + 0.5) * 0.16;
        let half = if i % 2 == 0 { Vec2::new(0.045, 0.07) } else { Vec2::new(0.018, 0.08) };
        painter.block(at, half, Vec2::X, PALE.faded(0.3).light());
    }
    painter.neon();
}

fn furniture(painter: &mut Painter, half: Vec2) {
    let floor = -half.y;
    let at = |x: f32, y: f32| Vec2::new(x * half.x, floor + y);

    // Suitcases, one on top of the other.
    for (x, y, wide, high, lean) in [
        (-0.86, 0.75, 3.2, 1.5, 0.0f32),
        (-0.88, 2.05, 2.4, 1.1, 0.03),
        (-0.85, 3.05, 1.7, 0.85, -0.06),
    ] {
        let middle = at(x, y);
        block(painter, middle, Vec2::new(wide, high), lean, NEAR, WOOD);
        for strap in [-0.3, 0.3f32] {
            let look = Look { tone: 0.26, fill: 0.02, edge: 0.14, line: 0.03 };
            let along = towards(lean) * wide * strap;
            block(painter, middle + along, Vec2::new(0.16, high - 0.06), lean, look, PALE);
        }
        block(
            painter,
            middle + Vec2::Y * (high * 0.5 + 0.09),
            Vec2::new(0.5, 0.1),
            lean,
            NEAR,
            WOOD,
        );
    }

    // A tall clock that stopped long ago.
    let clock = at(-0.52, 0.0);
    block(painter, clock + Vec2::Y * 0.45, Vec2::new(1.7, 0.9), 0.0, NEAR, WOOD);
    block(painter, clock + Vec2::Y * 2.5, Vec2::new(1.2, 3.2), 0.0, NEAR, WOOD);
    let glass = Look { tone: 0.42, fill: 0.02, edge: 0.14, line: 0.03 };
    block(painter, clock + Vec2::Y * 2.45, Vec2::new(0.7, 2.5), 0.0, glass, PALE);
    painter.needs_light(None);
    let bob = clock + Vec2::new(0.13, 1.75);
    painter.taper(clock + Vec2::Y * 3.6, bob, 0.03, 0.03, PALE.faded(0.4).light());
    painter.neon();
    round(painter, bob, Vec2::splat(0.2), NEAR, PALE);
    block(painter, clock + Vec2::Y * 4.9, Vec2::new(1.6, 1.6), 0.0, NEAR, WOOD);
    piece(
        painter,
        &[clock + Vec2::new(-0.95, 5.7), clock + Vec2::new(0.95, 5.7), clock + Vec2::new(0.0, 6.5)],
        NEAR,
        WOOD,
    );
    let face = clock + Vec2::Y * 4.9;
    round(
        painter,
        face,
        Vec2::splat(0.6),
        Look { tone: 0.62, fill: 0.05, edge: 0.2, line: 0.05 },
        PALE,
    );
    painter.needs_light(None);
    for hour in 0..12 {
        let spoke = towards(hour as f32 / 12.0 * TAU);
        painter.taper(
            face + spoke * 0.44,
            face + spoke * 0.54,
            0.04,
            0.04,
            PALE.faded(0.6).light(),
        );
    }
    painter.neon();
    painter.taper(face, face + towards(2.0) * 0.34, 0.07, 0.03, DARK);
    painter.taper(face, face + towards(0.9) * 0.47, 0.05, 0.02, DARK);

    // A ladder leans on something in the dark.
    let (left, right) = (at(-0.20, 0.0), at(-0.13, 0.0));
    let lean = Vec2::new(1.5, 7.6);
    for rung in 0..9 {
        let up = lean * (0.08 + rung as f32 * 0.105);
        beam(painter, left + up, right + up, 0.12, NEAR);
    }
    beam(painter, left, left + lean, 0.17, NEAR);
    beam(painter, right, right + lean, 0.17, NEAR);

    // A floor lamp without a bulb.
    let lamp = at(0.22, 0.0);
    round(painter, lamp + Vec2::Y * 0.1, Vec2::new(0.7, 0.14), NEAR, WOOD);
    beam(painter, lamp, lamp + Vec2::Y * 4.4, 0.10, NEAR);
    let shade = lamp + Vec2::Y * 4.2;
    piece(
        painter,
        &[
            shade + Vec2::new(-0.95, 0.0),
            shade + Vec2::new(0.95, 0.0),
            shade + Vec2::new(0.5, 1.25),
            shade + Vec2::new(-0.5, 1.25),
        ],
        Look { tone: 0.42, ..NEAR },
        PALE,
    );

    // A chair with a missing slat.
    let chair = at(0.40, 0.0);
    for x in [-0.55, 0.55f32] {
        beam(painter, chair + Vec2::new(x, 0.0), chair + Vec2::new(x, 1.5), 0.13, NEAR);
    }
    beam(painter, chair + Vec2::new(0.55, 1.5), chair + Vec2::new(0.8, 3.6), 0.14, NEAR);
    beam(painter, chair + Vec2::new(-0.75, 1.55), chair + Vec2::new(0.7, 1.55), 0.18, NEAR);
    beam(painter, chair + Vec2::new(-0.5, 0.7), chair + Vec2::new(0.5, 0.7), 0.08, NEAR);

    // Shelves full of books. So many small edges sparkle when a blade goes by.
    let shelf = at(0.76, 0.0);
    let (wide, high) = (4.6, 6.6);
    let back = Look { tone: 0.46, ..NEAR };
    block(painter, shelf + Vec2::Y * high / 2.0, Vec2::new(wide, high), 0.0, back, WOOD);
    let mut n = 200;
    for row in 0..4 {
        let board = shelf + Vec2::Y * (0.25 + 1.6 * row as f32);
        block(painter, board, Vec2::new(wide - 0.1, 0.14), 0.0, NEAR, WOOD);
        let mut x = -wide / 2.0 + 0.25;
        while x < wide / 2.0 - 0.45 {
            n += 1;
            let thick = 0.16 + 0.2 * chance(n);
            let tall = 0.75 + 0.5 * chance(n + 300);
            let lean = if chance(n + 600) > 0.86 { 0.18 } else { 0.0 };
            if chance(n + 900) > 0.14 {
                let middle = board + Vec2::new(x + thick / 2.0, 0.09 + tall / 2.0);
                let tint = WOOD.mix(PALE, chance(n + 1200));
                let tone = 0.24 + 0.14 * chance(n + 5);
                let look = Look { tone, fill: 0.03, edge: 0.18, line: 0.03 };
                block(painter, middle, Vec2::new(thick - 0.02, tall), lean, look, tint);
            }
            x += thick + if lean > 0.0 { 0.2 } else { 0.0 };
        }
    }

    // Real cobwebs in the corners.
    let corner = |x: f32, y: f32| Vec2::new(x * half.x, y * half.y);
    cobweb(painter, corner(-1.0, 1.0), 0.0, 3.6, 1);
    cobweb(painter, corner(1.0, 1.0), -PI / 2.0, 4.2, 2);
    cobweb(painter, corner(1.0, -1.0) + Vec2::Y * 6.6 - Vec2::X * 1.9, -PI / 2.0, 1.9, 3);
}

/// Threads that fan out over a quarter circle below `from`, with loops that sag
/// between them. `turn` picks the quarter.
fn cobweb(painter: &mut Painter, from: Vec2, turn: f32, size: f32, seed: u32) {
    painter.needs_light(None);
    const THREADS: u32 = 6;
    let ink = PALE.faded(0.30).light();
    let spoke = |i: u32| {
        let share = i as f32 / (THREADS - 1) as f32;
        let angle = turn - PI / 2.0 * share + 0.06 * (chance(seed * 10 + i) - 0.5);
        towards(angle) * size * (0.75 + 0.35 * chance(seed * 20 + i))
    };
    for i in 0..THREADS {
        painter.taper(from, from + spoke(i), 0.022, 0.012, ink);
    }
    for ring in 1..7u32 {
        let out = (ring as f32 / 7.0).powf(0.85) * (0.96 + 0.08 * chance(seed + ring));
        for i in 0..THREADS - 1 {
            let (a, b) = (spoke(i) * out, spoke(i + 1) * out);
            let middle = (a + b) / 2.0 * 0.90;
            let curve = |t: f32| {
                from + a * (1.0 - t) * (1.0 - t) + middle * 2.0 * t * (1.0 - t) + b * t * t
            };
            for step in 0..4 {
                let (t, next) = (step as f32 / 4.0, (step + 1) as f32 / 4.0);
                painter.taper(curve(t), curve(next), 0.014, 0.014, ink.faded(0.8));
            }
        }
    }
    painter.neon();
}
