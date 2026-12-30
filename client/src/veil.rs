//! Secret tunnels. You always see where one opens, as a dark hole in the rock. What's
//! behind that looks like solid rock, until somebody comes near or is in there: then
//! the rock clears, for everybody on the screen, and the lamps in the tunnel go on.
//!
//! Nobody can hide with it. Spiders are painted on top of the rock, so whoever is in
//! a tunnel is always in the picture, and the rock clears faster than anybody flies.
//! It only follows what the match shows: where spiders are, how fast they go, and
//! where their webs stick. All computers in an online match know that, so all of them
//! see a tunnel clear at about the same moment. What only one of them knows, like where
//! somebody aims, must not count here.

use crate::light::Light;
use crate::paint::{Ink, Painter, wander};
use crate::scenery::Scenery;
use crate::walls::{WALL, Walls};
use sim::{SpiderView, Tunnel, Vec2, View};

/// This near to a way in, in meters, somebody counts as coming.
const NEAR: f32 = 4.5;
/// And also whoever will be this near to it in so many seconds.
const ABOUT_TO_BE: (f32, f32) = (3.0, 0.3);
/// It begins to clear where they are, and this many meters per second further on.
/// Nothing in the game is faster than 48.
const SPREADS: f32 = 130.0;
/// How long one place takes to clear, in seconds.
const CLEARS: f32 = 0.09;
/// How long it stays clear after everybody has left, and how long it takes to close.
const STAYS: f32 = 0.8;
const CLOSES: f32 = 0.5;
/// How much of the hole you always see, and where the dark is complete, in meters.
const OPEN: [f32; 2] = [1.5, 3.0];
/// The inside of the hole begins this deep and is complete a bit further in. Before
/// that you still see what's behind the map.
const INSIDE: [f32; 2] = [1.1, 2.0];
/// One slice of the rock every so many meters.
const SLICE: f32 = 0.4;
/// The rock reaches this far into the walls, to cover their edges.
const DEEP: f32 = 0.35;
/// A lamp every so many meters.
const LAMPS_APART: f32 = 4.2;

/// A piece of a tunnel, from wall to wall.
#[derive(Clone)]
struct Slice {
    /// To the walls on both sides.
    sides: [Vec2; 2],
    /// Meters from the first way in.
    along: f32,
    /// From 0, like rock, to 1.
    clear: f32,
}

#[derive(Clone)]
struct Veil {
    width: f32,
    line: Vec<Vec2>,
    long: f32,
    slices: Vec<Slice>,
    /// Under the ceiling, with how far along they are.
    lamps: Vec<(Vec2, f32)>,
    /// How far it has spread since somebody came.
    front: f32,
    /// Seconds since the last one left.
    alone: f32,
}

#[derive(Clone, Default)]
pub struct Veils {
    all: Vec<Veil>,
}

impl Veils {
    pub fn new(tunnels: &[Tunnel], walls: &Walls) -> Self {
        Veils { all: tunnels.iter().map(|tunnel| Veil::new(tunnel, walls)).collect() }
    }

    /// Whether this place is in a tunnel, clear or not.
    pub fn holds(&self, at: Vec2) -> bool {
        self.all.iter().any(|veil| veil.place(at).is_some())
    }

    /// How much this place looks like rock right now, from 0 to 1, although it isn't.
    pub fn hides(&self, at: Vec2) -> f32 {
        let of = |veil: &Veil| {
            let along = veil.place(at)?;
            let nearest = |slice: &&Slice| ((slice.along - along).abs() * 1000.0) as u32;
            veil.slices.iter().min_by_key(nearest).map(|slice| veil.rock(slice))
        };
        self.all.iter().filter_map(of).fold(0.0, f32::max)
    }

    /// How far you can see on the way from here to there before you see rock.
    pub fn until_hidden(&self, from: Vec2, to: Vec2) -> Option<Vec2> {
        if self.all.is_empty() || self.hides(to) < 0.5 {
            return None;
        }
        let steps = (from.distance(to) / 0.2).ceil().max(1.0) as u32;
        let mut spots = (0..=steps).map(|i| from.lerp(to, i as f32 / steps as f32));
        spots.find(|at| self.hides(*at) > 0.5)
    }

    pub fn update(&mut self, view: &View, seconds: f32) {
        for veil in &mut self.all {
            let mut from: Vec<f32> = Vec::new();
            view.spiders.iter().for_each(|spider| veil.noticed(spider, &mut from));
            veil.follow(&from, seconds);
        }
    }

    /// The inside, on the map behind everything else.
    pub fn paint_inside(&self, painter: &mut Painter, scenery: &Scenery) {
        for veil in &self.all {
            let ink = |slice: &Slice| {
                let deep = ease(veil.depth(slice.along), INSIDE);
                // Ribs of old concrete.
                let rib = if (slice.along / 1.6).fract() < 0.25 { 1.5 } else { 1.0 };
                Ink(0.0, 0.0, 0.0, deep).plus(scenery.inside.pure().bright(deep * rib))
            };
            painter.band(veil.slices.iter().map(|slice| slice.sides.map(|at| (at, ink(slice)))));
        }
    }

    /// The rock, as far as it's there. It belongs behind everything that moves.
    pub fn paint(&self, painter: &mut Painter) {
        // More columns than two, so that its end isn't a straight line.
        const COLUMNS: u32 = 6;
        for veil in &self.all {
            if veil.slices.iter().all(|slice| slice.clear >= 1.0) {
                continue;
            }
            for column in 0..COLUMNS {
                painter.band(veil.slices.iter().map(|slice| {
                    [column, column + 1].map(|i| {
                        let share = i as f32 / COLUMNS as f32;
                        let at = slice.sides[0].lerp(slice.sides[1], share);
                        let rough = 0.4 * wander(at.x * 1.7 + at.y * 2.3, 5);
                        let shut = ease(veil.depth(slice.along) + rough, OPEN);
                        (at, WALL.faded(shut * (1.0 - slice.clear)))
                    })
                }));
            }
        }
    }

    /// The lamps go on one after the other while it clears. In a closed tunnel they're
    /// off, or their light would come out of the hole and tell.
    pub fn lights(&self, scenery: &Scenery) -> impl Iterator<Item = Light> {
        let ink = scenery.inside_lamps;
        let lamps = self.all.iter().flat_map(|veil| {
            veil.lamps.iter().map(|(at, along)| {
                let nearest = |slice: &&Slice| ((slice.along - along).abs() * 1000.0) as u32;
                (*at, veil.slices.iter().min_by_key(nearest).map_or(0.0, |slice| slice.clear))
            })
        });
        lamps.filter(|(_, clear)| *clear > 0.0).map(move |(at, clear)| Light {
            at,
            ink: ink.bright(0.55 * clear),
            reach: 4.5,
        })
    }

    pub fn paint_lamps(&self, painter: &mut Painter, scenery: &Scenery) {
        for light in self.lights(scenery) {
            painter.glow(light.at, 0.55, light.ink.bright(0.9));
            let clear = light.ink.0 / scenery.inside_lamps.0.max(0.01) / 0.55;
            let bulb = Ink(1.0, 1.0, 1.0, 1.0).mix(scenery.inside_lamps, 0.5).bright(1.3);
            painter.circle(light.at, 0.07, bulb.faded(clear.min(1.0)));
        }
    }
}

/// From 0 to 1 between two places.
fn ease(at: f32, [from, to]: [f32; 2]) -> f32 {
    let share = ((at - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

impl Veil {
    fn new(tunnel: &Tunnel, walls: &Walls) -> Self {
        let line = tunnel.line.clone();
        let long: f32 = line.windows(2).map(|two| two[0].distance(two[1])).sum();
        let count = (long / SLICE).ceil().max(1.0) as u32;
        let mut veil = Veil {
            width: tunnel.width,
            line,
            long,
            slices: Vec::new(),
            lamps: Vec::new(),
            front: 0.0,
            alone: f32::MAX,
        };
        // Where it opens, and the way out there. No slice may lean out of the hole.
        let ends = [(0.0, 0.5), (long, long - 0.5)].map(|(end, inner)| {
            (veil.spot(end), (veil.spot(end) - veil.spot(inner)).normalize_or_zero())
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
            let at = veil.spot(along);
            // Around a bend, the slices turn a little at a time.
            let way = (veil.spot(along + 0.9) - veil.spot(along - 0.9)).normalize_or(Vec2::X);
            let sides = [way.perp(), -way.perp()].map(|side| to_wall(at, side));
            veil.slices.push(Slice { sides, along, clear: 0.0 });
        }
        // Not where it opens: there's no ceiling to hang on.
        let lamps = ((long - 3.6 * tunnel.width) / LAMPS_APART).floor().max(0.0) as u32;
        for i in 0..=lamps {
            let along = long / 2.0 + (i as f32 - lamps as f32 / 2.0) * LAMPS_APART;
            let at = veil.spot(along);
            let ceiling = at + Vec2::Y * (walls.distance(at, Vec2::Y, tunnel.width) - 0.18);
            veil.lamps.push((ceiling, along));
        }
        veil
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

    /// How deep that is, seen from the nearer way in.
    fn depth(&self, along: f32) -> f32 {
        along.min(self.long - along)
    }

    fn rock(&self, slice: &Slice) -> f32 {
        ease(self.depth(slice.along), OPEN) * (1.0 - slice.clear)
    }

    /// How far along a place in the tunnel is.
    fn place(&self, at: Vec2) -> Option<f32> {
        let mut so_far = 0.0;
        let mut best: Option<(f32, f32)> = None;
        for two in self.line.windows(2) {
            let (way, far) = (two[1] - two[0], two[0].distance(two[1]).max(1.0e-3));
            let share = (at - two[0]).dot(way) / (far * far);
            let away = at.distance(two[0] + way * share.clamp(0.0, 1.0));
            let before = self.line.first() == Some(&two[0]) && share < 0.0;
            let after = self.line.last() == Some(&two[1]) && share > 1.0;
            if !before && !after && away < self.width * 0.62 && best.is_none_or(|b| away < b.0) {
                best = Some((away, so_far + share.clamp(0.0, 1.0) * far));
            }
            so_far += far;
        }
        best.map(|(_, along)| along)
    }

    /// Where along the tunnel somebody makes it clear, if they do.
    fn noticed(&self, spider: &SpiderView, from: &mut Vec<f32>) {
        from.extend(self.place(spider.at));
        // Whoever is down doesn't come any nearer.
        if spider.limp {
            return;
        }
        from.extend(spider.web.and_then(|anchor| self.place(anchor)));
        let (near, seconds) = ABOUT_TO_BE;
        let soon = spider.at + spider.velocity * seconds;
        from.extend(self.place(soon));
        for (at, along) in [(self.spot(0.0), 0.0), (self.spot(self.long), self.long)] {
            // On the way there, a fast one can be past it already.
            let way = soon - spider.at;
            let share = (at - spider.at).dot(way) / way.length_squared().max(1.0e-6);
            let passes = at.distance(spider.at + way * share.clamp(0.0, 1.0));
            if at.distance(spider.at) < NEAR || passes < near {
                from.push(along);
            }
        }
    }

    fn follow(&mut self, from: &[f32], seconds: f32) {
        if from.is_empty() {
            self.alone += seconds;
            if self.alone > STAYS {
                self.front = 0.0;
                self.slices.iter_mut().for_each(|slice| {
                    slice.clear = (slice.clear - seconds / CLOSES).max(0.0);
                });
            }
            return;
        }
        self.alone = 0.0;
        self.front = (self.front + SPREADS * seconds).min(self.long * 2.0);
        for slice in &mut self.slices {
            let away = from.iter().map(|at| (at - slice.along).abs()).fold(f32::MAX, f32::min);
            if away <= self.front || slice.clear > 0.0 {
                slice.clear = (slice.clear + seconds / CLEARS).min(1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DataFolder;
    use harness::bots::Bot;
    use sim::{GameData, MatchConfig, Mode, PlayerSetup, Sim};

    const FRAME: f32 = 1.0 / 60.0;

    fn data() -> GameData {
        DataFolder::find().unwrap().read().unwrap()
    }

    fn sim(data: &GameData, players: usize, seed: u64) -> Sim {
        let players = vec![PlayerSetup { spider: "basic".into() }; players];
        let config = MatchConfig { seed, mode: Mode::Versus, map: "switchback".into(), players };
        Sim::new(&config, data).unwrap()
    }

    fn veils(sim: &Sim) -> Veils {
        Veils::new(&sim.map().tunnels, &Walls::new(&sim.solids(), sim.room()))
    }

    /// Deeper than this, no slice is cut off by the way in.
    fn tunnel_is_even(veil: &Veil) -> f32 {
        veil.width * 1.6
    }

    /// One spider somewhere, and everybody else far away.
    fn view_with(sim: &Sim, at: Vec2, velocity: Vec2) -> View {
        let mut view = sim.view();
        for spider in &mut view.spiders {
            (spider.at, spider.velocity, spider.web) = (Vec2::new(-38.0, 0.0), Vec2::ZERO, None);
        }
        (view.spiders[0].at, view.spiders[0].velocity) = (at, velocity);
        view
    }

    #[test]
    fn a_tunnel_is_open_space_with_rock_on_both_sides() {
        let sim = sim(&data(), 2, 1);
        let walls = Walls::new(&sim.solids(), sim.room());
        let veils = veils(&sim);
        assert_eq!(veils.all.len(), 2);
        for veil in &veils.all {
            for slice in &veil.slices {
                let at = veil.spot(slice.along);
                assert!(walls.surface_around(at).is_none(), "{at} is in the rock");
                if veil.depth(slice.along) > tunnel_is_even(veil) {
                    for side in slice.sides {
                        assert!(walls.surface_around(side).is_some(), "{side} is in the open");
                    }
                }
            }
        }
    }

    #[test]
    fn it_looks_closed_from_afar_and_shows_its_ends() {
        let sim = sim(&data(), 2, 1);
        let mut veils = veils(&sim);
        let view = view_with(&sim, Vec2::new(-38.0, 0.0), Vec2::ZERO);
        (0..60).for_each(|_| veils.update(&view, FRAME));
        for veil in &veils.all {
            let rock = |along: f32| veils.hides(veil.spot(along));
            assert_eq!((rock(0.1), rock(veil.long - 0.1)), (0.0, 0.0));
            assert_eq!(rock(veil.long / 2.0), 1.0);
        }
        assert_eq!(veils.lights(crate::scenery::scenery("pass")).count(), 0);
    }

    /// From standing right behind the point where they count as coming, straight in at
    /// the highest speed there is.
    #[test]
    fn nobody_is_faster_than_the_clearing_rock() {
        let data = data();
        let sim = sim(&data, 2, 1);
        let fastest = data.spiders["basic"].feel.body.max_speed;
        for tunnel in 0..2 {
            for (from_end, others) in [(false, 0.0), (true, 0.0), (false, 1.0), (true, 1.0)] {
                let mut veils = veils(&sim);
                let long = veils.all[tunnel].long;
                // A long straight run-up outside, and then all the way through.
                let mut along = -20.0;
                while along < long {
                    let place = |along: f32| if from_end { long - along } else { along };
                    let at = veils.all[tunnel].spot(place(along));
                    let next = veils.all[tunnel].spot(place(along + 0.1));
                    let view = view_with(&sim, at, (next - at) * 10.0 * fastest);
                    veils.update(&view, FRAME);
                    let veil = &veils.all[tunnel];
                    if along > OPEN[0] {
                        // Everything up to a blade's length and two steps ahead.
                        for slice in &veil.slices {
                            let ahead = place(slice.along) - along;
                            if (-1.0..8.0 + others).contains(&ahead) {
                                let rock = veil.rock(slice);
                                assert!(rock < 0.1, "{rock} at {ahead} ahead of {along}");
                            }
                        }
                    }
                    along += fastest * FRAME;
                }
            }
        }
    }

    /// In whole matches between bots: around everybody who's in a tunnel, the rock is
    /// gone, as far as the longest blade reaches.
    #[test]
    fn nobody_in_a_tunnel_misses_a_blade_that_comes() {
        let data = data();
        let mut looks = 0;
        for seed in 1..=6 {
            let mut sim = sim(&data, 4, seed);
            let (mut veils, solids) = (veils(&sim), sim.solids());
            let mut bots: Vec<Bot> = (0..4).map(|i| Bot::new(seed * 10 + i)).collect();
            for _ in 0..60 * 60 {
                let view = sim.view();
                let bots = bots.iter_mut().enumerate();
                let inputs: Vec<_> = bots.map(|(i, bot)| bot.next(&view, &solids, i)).collect();
                sim.step(&inputs);
                let view = sim.view();
                veils.update(&view, FRAME);
                for spider in view.spiders.iter().filter(|spider| !spider.limp) {
                    for veil in &veils.all {
                        let Some(along) = veil.place(spider.at) else { continue };
                        looks += 1;
                        for slice in &veil.slices {
                            if (slice.along - along).abs() < 7.6 {
                                assert!(veil.rock(slice) < 0.1, "seed {seed}, {}", spider.at);
                            }
                        }
                    }
                }
            }
        }
        assert!(looks > 200, "only {looks} looks");
    }

    #[test]
    fn it_closes_again_after_a_moment() {
        let sim = sim(&data(), 2, 1);
        let mut veils = veils(&sim);
        let middle = veils.all[0].spot(veils.all[0].long / 2.0);
        let (inside, away) = (
            view_with(&sim, middle, Vec2::ZERO),
            view_with(&sim, Vec2::new(-38.0, 0.0), Vec2::ZERO),
        );
        (0..60).for_each(|_| veils.update(&inside, FRAME));
        assert!(veils.all[0].slices.iter().all(|slice| slice.clear == 1.0));
        // Only that one, and not the other.
        assert!(veils.all[1].slices.iter().all(|slice| slice.clear == 0.0));
        (0..30).for_each(|_| veils.update(&away, FRAME));
        assert_eq!(veils.hides(middle), 0.0);
        (0..90).for_each(|_| veils.update(&away, FRAME));
        assert_eq!(veils.hides(middle), 1.0);
    }

    /// Two computers see the same match a few frames apart. Their tunnels clear just
    /// as far apart, and not more.
    #[test]
    fn two_computers_see_it_clear_at_about_the_same_moment() {
        const LATE: usize = 6;
        let data = data();
        let (mut apart, mut all) = (0, 0);
        for seed in 1..=4 {
            let mut sim = sim(&data, 2, seed);
            let solids = sim.solids();
            let mut here = veils(&sim);
            let mut there = veils(&sim);
            let mut bots: Vec<Bot> = (0..2).map(|i| Bot::new(seed * 10 + i)).collect();
            let mut views = Vec::new();
            for frame in 0..60 * 40 {
                let view = sim.view();
                let bots = bots.iter_mut().enumerate();
                let inputs: Vec<_> = bots.map(|(i, bot)| bot.next(&view, &solids, i)).collect();
                sim.step(&inputs);
                views.push(sim.view());
                here.update(&views[frame], FRAME);
                there.update(&views[frame.saturating_sub(LATE)], FRAME);
                for (here, there) in here.all.iter().zip(&there.all) {
                    let middle = here.slices.len() / 2;
                    all += 1;
                    apart += u32::from(
                        (here.slices[middle].clear - there.slices[middle].clear).abs() > 0.5,
                    );
                }
            }
        }
        // It opens and closes a few times a minute, for a tenth of a second each.
        assert!(apart * 20 < all, "{apart} of {all}");
    }
}
