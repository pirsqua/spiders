//! The tunnels that a map file names: what they look like from the inside. Nothing about
//! them is hidden. They're open space like the rest of the room, only with old concrete
//! behind it instead of the view, and with lamps of their own.

use crate::lamps::Lamp;
use crate::paint::{Ink, Painter};
use crate::scenery::Scenery;
use crate::walls::Walls;
use sim::{Tunnel, Vec2};

/// The concrete begins this deep in the hole and is complete a bit further in. Before
/// that you still see what's behind the map.
const INSIDE: [f32; 2] = [1.1, 2.0];
/// One slice of it every so many meters.
const SLICE: f32 = 0.4;
/// It reaches this far into the rock, to end behind the edges.
const DEEP: f32 = 0.35;
/// A lamp every so many meters.
const LAMPS_APART: f32 = 4.2;

/// A piece of a tunnel, from wall to wall.
#[derive(Clone)]
struct Slice {
    sides: [Vec2; 2],
    /// Meters from the first way in.
    along: f32,
}

#[derive(Clone)]
struct Inside {
    width: f32,
    line: Vec<Vec2>,
    long: f32,
    slices: Vec<Slice>,
    /// Under the ceiling.
    lamps: Vec<Vec2>,
}

#[derive(Default)]
pub struct Tunnels {
    all: Vec<Inside>,
}

impl Tunnels {
    pub fn new(tunnels: &[Tunnel], walls: &Walls) -> Self {
        Tunnels { all: tunnels.iter().map(|tunnel| Inside::new(tunnel, walls)).collect() }
    }

    /// Whether this place is in a tunnel.
    pub fn holds(&self, at: Vec2) -> bool {
        self.all.iter().any(|tunnel| tunnel.holds(at))
    }

    pub fn paint(&self, painter: &mut Painter, scenery: &Scenery) {
        for tunnel in &self.all {
            let ink = |slice: &Slice| {
                let depth = slice.along.min(tunnel.long - slice.along);
                let share = ((depth - INSIDE[0]) / (INSIDE[1] - INSIDE[0])).clamp(0.0, 1.0);
                let deep = share * share * (3.0 - 2.0 * share);
                // Ribs of old concrete.
                let rib = if (slice.along / 1.6).fract() < 0.25 { 1.5 } else { 1.0 };
                Ink(0.0, 0.0, 0.0, deep).plus(scenery.inside.pure().bright(deep * rib))
            };
            painter.band(tunnel.slices.iter().map(|slice| slice.sides.map(|at| (at, ink(slice)))));
        }
    }

    pub fn lamps(&self, scenery: &Scenery) -> impl Iterator<Item = Lamp> {
        let ink = scenery.inside_lamps;
        self.all.iter().flat_map(|tunnel| &tunnel.lamps).map(move |at| Lamp::down(*at, ink))
    }
}

impl Inside {
    fn new(tunnel: &Tunnel, walls: &Walls) -> Self {
        let line = tunnel.line.clone();
        let long: f32 = line.windows(2).map(|two| two[0].distance(two[1])).sum();
        let count = (long / SLICE).ceil().max(1.0) as u32;
        let mut inside =
            Inside { width: tunnel.width, line, long, slices: Vec::new(), lamps: Vec::new() };
        // Where it opens, and the way out there. No slice may lean out of the hole.
        let ends = [(0.0, 0.5), (long, long - 0.5)].map(|(end, inner)| {
            (inside.spot(end), (inside.spot(end) - inside.spot(inner)).normalize_or_zero())
        });
        let to_wall = |at: Vec2, way: Vec2| {
            let mut far = walls.distance(at, way, tunnel.width * 1.3) + DEEP;
            for (end, out) in ends {
                let left = (end - at).dot(out) - INSIDE[0] * 0.8;
                if at.distance(end) < tunnel.width * 1.6 && way.dot(out) > 0.01 {
                    far = far.min((left / way.dot(out)).max(0.0));
                }
            }
            at + way * far
        };
        for i in 0..=count {
            let along = long * i as f32 / count as f32;
            let at = inside.spot(along);
            // Around a bend, the slices turn a little at a time.
            let way = (inside.spot(along + 0.9) - inside.spot(along - 0.9)).normalize_or(Vec2::X);
            let sides = [way.perp(), -way.perp()].map(|side| to_wall(at, side));
            inside.slices.push(Slice { sides, along });
        }
        // Not where it opens: there's no ceiling to hang on.
        let lamps = ((long - 3.6 * tunnel.width) / LAMPS_APART).floor().max(0.0) as u32;
        for i in 0..=lamps {
            let at = inside.spot(long / 2.0 + (i as f32 - lamps as f32 / 2.0) * LAMPS_APART);
            inside.lamps.push(at + Vec2::Y * walls.distance(at, Vec2::Y, tunnel.width));
        }
        inside
    }

    /// The place this many meters along. It goes straight on past both ends.
    fn spot(&self, along: f32) -> Vec2 {
        let mut left = along;
        for (i, two) in self.line.windows(2).enumerate() {
            let far = two[0].distance(two[1]);
            if left <= far || i + 2 == self.line.len() {
                return two[0] + (two[1] - two[0]) * (left / far.max(1.0e-3));
            }
            left -= far;
        }
        self.line.first().copied().unwrap_or_default()
    }

    fn holds(&self, at: Vec2) -> bool {
        self.line.windows(2).any(|two| {
            let way = two[1] - two[0];
            let share = (at - two[0]).dot(way) / way.length_squared().max(1.0e-6);
            let before = self.line.first() == Some(&two[0]) && share < 0.0;
            let after = self.line.last() == Some(&two[1]) && share > 1.0;
            let away = at.distance(two[0] + way * share.clamp(0.0, 1.0));
            !before && !after && away < self.width * 0.62
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DataFolder;
    use crate::scenery::scenery;
    use sim::{MatchConfig, Mode, PlayerSetup, Sim};

    #[test]
    fn a_tunnel_is_open_space_with_rock_on_both_sides_and_light() {
        let data = DataFolder::find().unwrap().read().unwrap();
        let players = vec![PlayerSetup::new("basic"); 2];
        let (mode, map, modifiers) = (Mode::Versus, "switchback".into(), Vec::new());
        let config = MatchConfig { seed: 1, mode, map, players, modifiers, wins_needed: None };
        let sim = Sim::new(&config, &data).unwrap();
        let walls = Walls::new(&sim.solids(), sim.room());
        let tunnels = Tunnels::new(&sim.map().tunnels, &walls);
        assert_eq!(tunnels.all.len(), 2);
        for tunnel in &tunnels.all {
            for slice in &tunnel.slices {
                let at = tunnel.spot(slice.along);
                assert!(walls.surface_around(at).is_none(), "{at} is in the rock");
                assert!(tunnels.holds(at), "{at}");
                // Deeper than this, no slice is cut off by the way in.
                if slice.along.min(tunnel.long - slice.along) > tunnel.width * 1.6 {
                    for side in slice.sides {
                        assert!(walls.surface_around(side).is_some(), "{side} is in the open");
                    }
                }
            }
            assert!(tunnel.lamps.len() >= 3, "{}", tunnel.lamps.len());
        }
        let lamps = tunnels.lamps(scenery("pass")).count();
        assert_eq!(lamps, tunnels.all.iter().map(|tunnel| tunnel.lamps.len()).sum::<usize>());
        assert!(!tunnels.holds(Vec2::ZERO));
    }
}
