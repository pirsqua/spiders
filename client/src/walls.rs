//! What the drawing needs to know about the map: where light, sparks and feet
//! meet a wall. The sim has its own answers, and these never reach it.

use sim::{SolidView, Vec2};

use crate::paint::{Ink, Painter, chance, wander};

/// The inside of a wall.
const WALL: Ink = Ink::hex(0x020104);
/// Its edge: pale stone that takes on the color of the light near it.
const EDGE: Ink = Ink::hex(0xf4ecff);

/// One side of a wall, as far as it's in the open.
#[derive(Clone)]
pub struct Edge {
    pub ends: [Vec2; 2],
    /// Points away from the wall.
    pub out: Vec2,
}

#[derive(Clone, Default)]
pub struct Walls {
    pub solids: Vec<SolidView>,
    pub edges: Vec<Edge>,
    /// The corners of all solids.
    pub corners: Vec<Vec2>,
    /// How much thicker the edges are than in a room of 20 meters. In a bigger one
    /// the camera is further away.
    thick: f32,
}

/// Two sides that lean less than this against each other, as a cosine, are a bend
/// in the ground. More is a corner.
const BEND: f32 = 0.7;
/// Longest piece of an edge, in meters.
const PIECE: f32 = 0.5;

impl Walls {
    pub fn new(solids: &[SolidView], room: Vec2) -> Self {
        let mut walls = Walls {
            solids: solids.to_vec(),
            thick: (room.y / 20.0).clamp(1.0, 1.9),
            ..Walls::default()
        };
        for solid in solids {
            let up = quarter_turn(solid.right);
            for (out, along, depth, half) in [
                (solid.right, up, solid.half_size.x, solid.half_size.y),
                (-solid.right, up, solid.half_size.x, solid.half_size.y),
                (up, solid.right, solid.half_size.y, solid.half_size.x),
                (-up, solid.right, solid.half_size.y, solid.half_size.x),
            ] {
                let middle = solid.at + out * depth;
                let corner = middle + quarter_turn(out) * half;
                // Not where it goes on into the next box of the same island.
                if walls.surface_around(corner + (corner - solid.at).normalize() * 0.05).is_none() {
                    walls.corners.push(corner);
                }
                let pieces = (2.0 * half / PIECE).ceil().max(1.0) as i32;
                let place = |i: i32| middle + along * half * (2.0 * i as f32 / pieces as f32 - 1.0);
                for i in 0..pieces {
                    // Leave out what's hidden behind another wall or far outside.
                    let is_seen = |at: Vec2| {
                        let front = at + out * 0.01;
                        front.abs().cmple(room / 2.0).all() && walls.surface_around(front).is_none()
                    };
                    let (from, to) = (place(i), place(i + 1));
                    if let Some(ends) = seen_part(from, to, is_seen) {
                        walls.edges.push(Edge { ends, out });
                    }
                }
            }
        }
        walls
    }

    /// Paints the map. It never moves, so this happens once. The edges also shine a
    /// little by themselves, so that you always see where you can stand: one color for
    /// what faces the sky, and one for what faces the ground.
    pub fn paint(&self, painter: &mut Painter, [sky_side, ground_side]: [Ink; 2]) {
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
                (thick + chip).max(0.030) * self.thick
            };
            let glow = ground_side.mix(sky_side, 0.5 + 0.5 * edge.out.y);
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
            let (free, next) = self.first_side(at + out * 0.02, along, left);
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
                if let Some(next) = self.goes_on(at, out, far.signum()) {
                    // The island bends a bit here, and its next box begins.
                    (on, out) = next;
                } else {
                    // Around the end.
                    out = along;
                    left *= 0.6;
                }
            } else {
                let (solid, way) = next?;
                // Up a wall, or only up a slope.
                if way.dot(out) < BEND {
                    left = 0.25 + left * 1.1;
                }
                (on, out) = (solid, way);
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

    /// The side of another box that goes on from this point on a surface, more or
    /// less in the same direction. `way` is 1 for clockwise and -1 for the other way.
    fn goes_on(&self, at: Vec2, out: Vec2, way: f32) -> Option<(&SolidView, Vec2)> {
        const CLOSE: f32 = 0.04;
        let sides = self.solids.iter().flat_map(|solid| {
            let up = quarter_turn(solid.right);
            let half = solid.half_size;
            [
                (up, half.y, half.x),
                (-up, half.y, half.x),
                (solid.right, half.x, half.y),
                (-solid.right, half.x, half.y),
            ]
            .map(|(out, depth, half)| (solid, out, depth, half))
        });
        let fits = |(solid, side, depth, half): &(&SolidView, Vec2, f32, f32)| {
            let from = at - solid.at;
            let along = from.dot(Vec2::new(side.y, -side.x) * way);
            (from.dot(*side) - depth).abs() < CLOSE
                && (-half - CLOSE..half - 2.0 * CLOSE).contains(&along)
                && side.dot(out) > BEND
        };
        let best = sides.filter(fits).max_by(|a, b| a.1.dot(out).total_cmp(&b.1.dot(out)));
        best.map(|(solid, side, ..)| (solid, side))
    }

    /// Where something that flies straight from one place to another hits a wall, and the
    /// way out there.
    pub fn hit(&self, from: Vec2, to: Vec2) -> Option<(Vec2, Vec2)> {
        let length = from.distance(to);
        let along = (to - from) / length.max(1.0e-4);
        let (far, hit) = self.first_side(from, along, length);
        hit.map(|(_, out)| (from + along * far, out))
    }

    /// How much thicker everything on the edges is than in a small room.
    pub fn thick(&self) -> f32 {
        self.thick
    }

    /// How far it is to the first wall in this direction, at most `max`.
    pub fn distance(&self, from: Vec2, direction: Vec2, max: f32) -> f32 {
        self.first_side(from, direction, max).0
    }

    /// The same, with the box that's in the way and the side of it that gets hit.
    fn first_side(
        &self,
        from: Vec2,
        direction: Vec2,
        max: f32,
    ) -> (f32, Option<(&SolidView, Vec2)>) {
        first_side(self.solids.iter(), from, direction, max)
    }

    /// The boxes that are at most this far away. A lamp looks in hundreds of
    /// directions, and most of a big map is out of its reach.
    pub fn around(&self, at: Vec2, reach: f32) -> Vec<&SolidView> {
        let is_near = |solid: &&SolidView| surface(solid, at).0.distance(at) < reach;
        self.solids.iter().filter(is_near).collect()
    }

    /// Like `distance`, among a few boxes.
    pub fn distance_among(solids: &[&SolidView], from: Vec2, direction: Vec2, max: f32) -> f32 {
        first_side(solids.iter().copied(), from, direction, max).0
    }

    /// A point on the way from one place to another, just before the first wall.
    pub fn until_wall(&self, from: Vec2, to: Vec2) -> Vec2 {
        let length = from.distance(to);
        let direction = (to - from) / length.max(1.0e-4);
        from + direction * (self.distance(from, direction, length) - 0.06).clamp(0.0, length)
    }
}

/// How far it is to the first of these boxes in a direction, at most `max`, with the
/// box that's in the way and the side of it that gets hit.
fn first_side<'a>(
    solids: impl Iterator<Item = &'a SolidView>,
    from: Vec2,
    direction: Vec2,
    max: f32,
) -> (f32, Option<(&'a SolidView, Vec2)>) {
    let (mut nearest, mut hit) = (max, None);
    for solid in solids {
        let up = quarter_turn(solid.right);
        let apart = from - solid.at;
        let start = Vec2::new(apart.dot(solid.right), apart.dot(up));
        let along = Vec2::new(direction.dot(solid.right), direction.dot(up));
        // When the line enters and leaves the box, sideways and upwards.
        let a = (-solid.half_size - start) / along;
        let b = (solid.half_size - start) / along;
        let enters = a.min(b);
        let leaves = a.max(b).min_element();
        let far = enters.max_element().max(0.0);
        if leaves > far && far < nearest {
            nearest = far;
            let side = if enters.x > enters.y {
                -solid.right * along.x.signum()
            } else {
                -up * along.y.signum()
            };
            hit = Some((solid, side));
        }
    }
    (nearest, hit)
}

/// The part of a line that's seen, when at most one of its ends is hidden.
fn seen_part(from: Vec2, to: Vec2, is_seen: impl Fn(Vec2) -> bool) -> Option<[Vec2; 2]> {
    let border = |mut seen: Vec2, mut hidden: Vec2| {
        for _ in 0..8 {
            let middle = (seen + hidden) / 2.0;
            *(if is_seen(middle) { &mut seen } else { &mut hidden }) = middle;
        }
        seen
    };
    match (is_seen(from), is_seen(to)) {
        (true, true) => Some([from, to]),
        (true, false) => Some([from, border(from, to)]),
        (false, true) => Some([border(to, from), to]),
        (false, false) => {
            let middle = (from + to) / 2.0;
            is_seen(middle).then(|| [border(middle, from), border(middle, to)])
        }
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

    /// Two boxes whose tops meet at 0, 0 and bend by about 11 degrees each: a
    /// hill for `up` = 1 and a dent for -1.
    fn bent(up: f32) -> Walls {
        let solid = |side: f32| {
            let right = Vec2::new(1.0, -0.2 * side * up).normalize();
            let below = Vec2::new(right.y, -right.x);
            SolidView { at: right * 3.0 * side + below, half_size: Vec2::new(3.0, 1.0), right }
        };
        Walls::new(&[solid(-1.0), solid(1.0)], Vec2::new(20.0, 10.0))
    }

    #[test]
    fn feet_walk_over_a_bend_in_the_ground() {
        for up in [1.0, -1.0] {
            let walls = bent(up);
            let from = Vec2::new(-1.0, -0.2 * up);
            let (_, out) = walls.side_at(from).unwrap();
            let (at, out) = walls.foothold(from, out, 2.0).unwrap();
            // Still on top, on the other box, and hardly any shorter.
            assert!(out.y > 0.9 && out.x * up > 0.1, "{out}");
            assert!(at.x > 0.8 && (at.y + 0.2 * up * at.x).abs() < 0.05, "{at}");
            // And back again.
            let (at, _) = walls.foothold(at, out, -2.0).unwrap();
            assert!(at.distance(from) < 0.1, "{at}");
        }
    }

    #[test]
    fn edges_stop_where_the_next_box_begins() {
        let walls = bent(1.0);
        for edge in &walls.edges {
            for end in edge.ends {
                let front = end + edge.out * 0.03;
                assert!(walls.surface_around(front).is_none(), "{end}");
            }
        }
    }

    #[test]
    fn edges_go_around_each_solid() {
        let walls = walls();
        let length: f32 = walls.edges.iter().map(|edge| edge.ends[0].distance(edge.ends[1])).sum();
        assert!((length - 12.0).abs() < 0.01, "{length}");
        assert_eq!(walls.corners.len(), 4);
    }
}
