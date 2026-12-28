//! What the drawing needs to know about the map: where light, sparks and feet
//! meet a wall. The sim has its own answers, and these never reach it.

use sim::{SolidView, Vec2};

use crate::paint::{Ink, Painter, chance, wander};

/// The inside of a wall.
const WALL: Ink = Ink::hex(0x050509);
/// Its hand-cut edge, as wood that waits for light, and the little it shines
/// by itself so that you always see where you can stand.
const EDGE: Ink = Ink::hex(0xf4ecff);
const EDGE_GLOW: Ink = Ink::hex(0x857fc4);

/// One side of a wall, as far as it's in the open.
pub struct Edge {
    pub ends: [Vec2; 2],
    /// Points away from the wall.
    pub out: Vec2,
    /// How thick the wall is behind it, up to its middle.
    pub depth: f32,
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
                        walls.edges.push(Edge { ends, out, depth });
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
        for (n, edge) in self.edges.iter().enumerate() {
            let [from, to] = edge.ends;
            let along = (to - from).normalize_or_zero();
            // Light sinks a little way into the wood, and shows its grain.
            painter.needs_light(Some(edge.out));
            let deep = edge.depth.min(1.1);
            let (near, far) = (EDGE.faded(0.10), Ink::default());
            painter.band([
                [(from, near.light()), (from - edge.out * deep, far)],
                [(to, near.light()), (to - edge.out * deep, far)],
            ]);
            for line in 0..3u32 {
                let depth = |at: Vec2| {
                    let place = at.dot(along);
                    let base = 0.24 + 0.2 * line as f32;
                    base + 0.05 * wander(place * 0.7 + 9.0 * line as f32, 3) + 0.02 * edge.depth
                };
                let share = 0.16 - 0.045 * line as f32;
                if depth(from).max(depth(to)) < edge.depth {
                    let (a, b) = (from - edge.out * depth(from), to - edge.out * depth(to));
                    let size = 0.018 + 0.02 * chance(n as u32 * 3 + line);
                    painter.taper(a, b, size, size, EDGE.faded(share).light());
                }
            }
        }
        // The edge itself: a stroke of uneven width with a nick here and there,
        // like paper cut by hand.
        for (n, edge) in self.edges.iter().enumerate() {
            let [from, to] = edge.ends;
            let along = (to - from).normalize_or_zero();
            let cut = |at: Vec2, end: u32| {
                let place = at.dot(along) + 40.0 * edge.out.x + 90.0 * edge.out.y;
                let thick = 0.135 + 0.050 * wander(place * 0.9, 1) + 0.035 * wander(place * 2.3, 2);
                let nick = if chance(n as u32 * 2 + end) > 0.75 { 0.03 } else { 0.0 };
                thick + nick
            };
            let strokes = [from, to, to - edge.out * cut(to, 0), from - edge.out * cut(from, 1)];
            painter.neon();
            painter.shape(&strokes, EDGE_GLOW.bright(0.20));
            painter.needs_light(Some(edge.out));
            painter.shape(&strokes, EDGE.bright(1.25).light());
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
