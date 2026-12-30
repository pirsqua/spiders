//! What the drawing needs to know about the map: where light, sparks and feet
//! meet a wall. The sim has its own answers, and these never reach it.

use sim::{SolidView, Vec2};

use crate::paint::{Ink, Painter, chance, wander};

/// The inside of a wall.
const WALL: Ink = Ink::hex(0x020104);
/// Its edge: pale stone that takes on the color of the light near it.
const EDGE: Ink = Ink::hex(0xf4ecff);
/// The little it shines by itself, so that you always see where you can stand:
/// what faces the sky is cool, and what faces the embers below is warm.
const SKY_SIDE: Ink = Ink::hex(0xb9b4ff);
const EMBER_SIDE: Ink = Ink::hex(0xd987b8);

/// One side of a wall, as far as it's in the open.
pub struct Edge {
    pub ends: [Vec2; 2],
    /// Points away from the wall.
    pub out: Vec2,
}

#[derive(Default)]
pub struct Walls {
    pub solids: Vec<SolidView>,
    pub edges: Vec<Edge>,
    /// The corners of all solids.
    pub corners: Vec<Vec2>,
}

/// Longest piece of an edge, in meters.
const PIECE: f32 = 0.5;

impl Walls {
    pub fn new(solids: &[SolidView], room: Vec2) -> Self {
        let mut walls = Walls { solids: solids.to_vec(), ..Walls::default() };
        for solid in solids {
            let up = quarter_turn(solid.right);
            for (out, along, depth, half) in [
                (solid.right, up, solid.half_size.x, solid.half_size.y),
                (-solid.right, up, solid.half_size.x, solid.half_size.y),
                (up, solid.right, solid.half_size.y, solid.half_size.x),
                (-up, solid.right, solid.half_size.y, solid.half_size.x),
            ] {
                let middle = solid.at + out * depth;
                walls.corners.push(middle + quarter_turn(out) * half);
                let pieces = (2.0 * half / PIECE).ceil().max(1.0) as i32;
                let place = |i: i32| middle + along * half * (2.0 * i as f32 / pieces as f32 - 1.0);
                for i in 0..pieces {
                    let ends = [place(i), place(i + 1)];
                    // Leave out what's hidden behind another wall or far outside.
                    let front = (ends[0] + ends[1]) / 2.0 + out * 0.01;
                    let seen = front.abs().cmple(room / 2.0).all();
                    if seen && walls.surface_around(front).is_none() {
                        walls.edges.push(Edge { ends, out });
                    }
                }
            }
        }
        walls
    }

    /// Paints the map. It never moves, so this happens once.
    pub fn paint(&self, painter: &mut Painter) {
        painter.neon();
        for solid in &self.solids {
            painter.block(solid.at, solid.half_size, solid.right, WALL);
        }
        // The edge itself: a thin stroke, rough on its inner side and with a chip
        // missing here and there. Its outer side is where the wall really ends.
        const STEP: f32 = 0.125;
        for edge in &self.edges {
            let [from, to] = edge.ends;
            let along = (to - from).normalize_or_zero();
            let steps = (from.distance(to) / STEP).round().max(1.0);
            let cut = |at: Vec2| {
                let place = at.dot(along) + 40.0 * edge.out.x + 90.0 * edge.out.y;
                let tooth = chance((place / STEP).round() as i32 as u32);
                let thick = 0.066 + 0.030 * wander(place * 0.8, 1) + 0.040 * (tooth - 0.5);
                let chip = if tooth > 0.90 { 0.045 } else { 0.0 };
                (thick + chip).max(0.030)
            };
            let glow = EMBER_SIDE.mix(SKY_SIDE, 0.5 + 0.5 * edge.out.y);
            let stroke = |ink: Ink| {
                let point = move |i: u32| from.lerp(to, i as f32 / steps);
                (0..=steps as u32).map(move |i| {
                    let at = point(i);
                    // A little rough on the outside too, but never by more than
                    // a hair, because that's where the feet stand.
                    let rough = 0.022 * wander(at.dot(along) * 7.0, 3).max(0.0);
                    [(at - edge.out * rough, ink), (at - edge.out * (cut(at) + rough), ink)]
                })
            };
            painter.neon();
            painter.band(stroke(glow.bright(0.62)));
            painter.needs_light(Some(edge.out));
            // This hides most of the line above where light falls on it.
            painter.band(stroke(Ink(EDGE.0, EDGE.1, EDGE.2, 0.92).bright(1.5)));
        }
        painter.neon();
    }

    /// The side of a wall next to a point: the closest point on it, the way out,
    /// and how far it goes on in both directions along its length.
    pub fn side_at(&self, at: Vec2) -> Option<(Vec2, Vec2)> {
        let points = self.solids.iter().map(|solid| {
            let (point, out, inside) = surface(solid, at);
            (point, out, if inside { 0.0 } else { point.distance(at) })
        });
        points.min_by(|a, b| a.2.total_cmp(&b.2)).map(|(point, out, _)| (point, out))
    }

    /// The nearest point on the outside of any solid.
    pub fn nearest(&self, from: Vec2) -> Option<Vec2> {
        let points = self.solids.iter().map(|solid| surface(solid, from).0);
        points.min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
    }

    /// Walks along the outside of the walls, up a wall in a corner and around the end
    /// of a shelf. It starts at a point on a surface with its way out, and goes
    /// clockwise around the solid for a positive `far`. Gives the point where it ends
    /// and the way out there. It's made for feet: none of them stands right in a
    /// corner, and around an end they don't reach as far.
    pub fn foothold(&self, from: Vec2, out: Vec2, far: f32) -> Option<(Vec2, Vec2)> {
        let away = |solid: &SolidView| surface(solid, from).0.distance(from);
        let mut on = self.solids.iter().min_by(|a, b| away(a).total_cmp(&away(b)))?;
        let mut out = face(on, out);
        let mut at = from;
        let mut left = far.abs();
        // Nobody has legs for more corners than this.
        for _ in 0..4 {
            let along = Vec2::new(out.y, -out.x) * far.signum();
            // A bit above the surface, or it would bump into its own wall.
            let free = self.distance(at + out * 0.02, along, left);
            let half =
                if along.dot(on.right).abs() > 0.5 { on.half_size.x } else { on.half_size.y };
            let end = (half - (at - on.at).dot(along)).max(0.0);
            let step = left.min(free).min(end);
            at += along * step;
            left -= step;
            if left <= 0.0 {
                break;
            }
            if end <= free {
                // Around the end.
                out = along;
                left *= 0.6;
            } else {
                let ahead = at + along * 0.02 + out * 0.02;
                let away = |solid: &SolidView| surface(solid, ahead).0.distance(ahead);
                let is_other = |solid: &&SolidView| !std::ptr::eq(*solid, on);
                let others = self.solids.iter().filter(is_other);
                on = others.min_by(|a, b| away(a).total_cmp(&away(b)))?;
                out = face(on, -along);
                left = 0.25 + left * 1.1;
            }
        }
        Some((at, out))
    }

    /// For a point inside a wall: the way out, as a point and a direction.
    pub fn surface_around(&self, at: Vec2) -> Option<(Vec2, Vec2)> {
        let inside = |solid: &SolidView| {
            let (point, out, inside) = surface(solid, at);
            inside.then_some((point, out))
        };
        self.solids.iter().find_map(inside)
    }

    /// How far it is to the first wall in this direction, at most `max`.
    pub fn distance(&self, from: Vec2, direction: Vec2, max: f32) -> f32 {
        let mut nearest = max;
        for solid in &self.solids {
            let up = quarter_turn(solid.right);
            let apart = from - solid.at;
            let start = Vec2::new(apart.dot(solid.right), apart.dot(up));
            let along = Vec2::new(direction.dot(solid.right), direction.dot(up));
            // When the line enters and leaves the box, sideways and upwards.
            let a = (-solid.half_size - start) / along;
            let b = (solid.half_size - start) / along;
            let enters = a.min(b).max_element();
            let leaves = a.max(b).min_element();
            if leaves > enters.max(0.0) {
                nearest = nearest.min(enters.max(0.0));
            }
        }
        nearest
    }

    /// A point on the way from one place to another, just before the first wall.
    pub fn until_wall(&self, from: Vec2, to: Vec2) -> Vec2 {
        let length = from.distance(to);
        let direction = (to - from) / length.max(1.0e-4);
        from + direction * (self.distance(from, direction, length) - 0.06).clamp(0.0, length)
    }
}

/// Which of its four sides looks most into a direction.
fn face(solid: &SolidView, out: Vec2) -> Vec2 {
    let up = quarter_turn(solid.right);
    let sides = [solid.right, up, -solid.right, -up];
    sides.into_iter().max_by(|a, b| a.dot(out).total_cmp(&b.dot(out))).unwrap_or(up)
}

/// The nearest point on the outside of a box, the direction away from the box
/// there, and whether `from` is inside.
fn surface(solid: &SolidView, from: Vec2) -> (Vec2, Vec2, bool) {
    let up = quarter_turn(solid.right);
    let apart = from - solid.at;
    let place = Vec2::new(apart.dot(solid.right), apart.dot(up));
    let mut edge = place.clamp(-solid.half_size, solid.half_size);
    let inside = edge == place;
    let mut out = place - edge;
    if inside {
        // Go to the closest side.
        let room = solid.half_size - place.abs();
        if room.x < room.y {
            edge.x = solid.half_size.x.copysign(place.x);
            out = Vec2::new(place.x.signum(), 0.0);
        } else {
            edge.y = solid.half_size.y.copysign(place.y);
            out = Vec2::new(0.0, place.y.signum());
        }
    }
    let turned = |v: Vec2| solid.right * v.x + up * v.y;
    (solid.at + turned(edge), turned(out).normalize_or_zero(), inside)
}

fn quarter_turn(v: Vec2) -> Vec2 {
    Vec2::new(-v.y, v.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One box in the middle of a room, 4 wide and 2 high.
    fn walls() -> Walls {
        let half_size = Vec2::new(2.0, 1.0);
        let solid = SolidView { at: Vec2::ZERO, half_size, right: Vec2::X };
        Walls::new(&[solid], Vec2::new(20.0, 10.0))
    }

    #[test]
    fn light_stops_at_a_wall() {
        let walls = walls();
        assert_eq!(walls.distance(Vec2::new(-5.0, 0.0), Vec2::X, 9.0), 3.0);
        assert_eq!(walls.distance(Vec2::new(-5.0, 0.0), Vec2::X, 2.0), 2.0);
        assert_eq!(walls.distance(Vec2::new(-5.0, 3.0), Vec2::X, 9.0), 9.0);
        assert_eq!(walls.distance(Vec2::new(-5.0, 0.0), -Vec2::X, 9.0), 9.0);
        let stops = walls.until_wall(Vec2::new(-5.0, 0.0), Vec2::new(5.0, 0.0));
        assert!((-2.1..-2.0).contains(&stops.x), "{stops}");
        // From inside a wall, no light gets out.
        assert_eq!(walls.distance(Vec2::ZERO, Vec2::X, 9.0), 0.0);
    }

    #[test]
    fn finds_the_way_out_of_a_wall() {
        let walls = walls();
        let (point, out) = walls.surface_around(Vec2::new(1.8, 0.1)).unwrap();
        assert_eq!((point, out), (Vec2::new(2.0, 0.1), Vec2::X));
        assert!(walls.surface_around(Vec2::new(2.1, 0.1)).is_none());
        assert_eq!(walls.nearest(Vec2::new(0.5, 4.0)), Some(Vec2::new(0.5, 1.0)));
    }

    #[test]
    fn edges_go_around_each_solid() {
        let walls = walls();
        let length: f32 = walls.edges.iter().map(|edge| edge.ends[0].distance(edge.ends[1])).sum();
        assert!((length - 12.0).abs() < 0.01, "{length}");
        assert_eq!(walls.corners.len(), 4);
    }
}
