//! The paint that a knockout leaves on the platforms around it, in the color of whoever
//! went down. It stays there until the match is over, and every map keeps its own.
//!
//! What lands where only depends on the knockout itself: the frame, the place and who it
//! was. So a jump in a replay, the last knockout in slow motion and the match itself all
//! show the same patches. Nothing else is remembered, and the sim never hears of it.

use crate::lava::Lava;
use crate::paint::{Ink, Painter, chance, towards};
use crate::walls::Walls;
use sim::{PaintFeel, SolidView, Vec2};
use std::sync::Arc;

/// Most patches that a map keeps, or the oldest ones go. The longest match that people
/// can pick, with four players and ten round wins, has about 110 knockouts, and that's
/// still less.
const MOST: usize = 2000;
/// How fast a flying drop falls, in meters per second squared.
const GRAVITY: f32 = 26.0;
/// Its way gets worked out in pieces of so many seconds, and after the last one it's gone.
const PIECE: f32 = 0.05;
const LONGEST: f32 = 3.0;
/// Whoever goes down this close to a wall leaves a big patch right there.
const CLOSE: f32 = 3.0;
/// Every second big drop is aimed: at the closest wall in its own share of all
/// directions, if it's not further away than this. So also somebody who goes down high up
/// in the air paints the platforms around them, and not only the floor far below.
const AIMED: f32 = 12.0;
const AIMED_SPEED: f32 = 36.0;
const LOOKS: u32 = 48;
/// For every drop that makes a patch, so many small ones fly along.
const SMALL: u32 = 1;
/// How many seconds a patch spreads, and how many it takes to dry.
const SPREADS: f32 = 0.09;
const DRIES: f32 = 1.6;
/// Wet paint is this much brighter.
const WET: f32 = 0.7;
/// The torn edge never gets further than this, as a share of a patch's half size. The
/// same number as in `neon.wgsl`.
const TORN: f32 = 1.4;

/// Somebody went down.
#[derive(Copy, Clone, Debug)]
pub struct Knock {
    pub frame: u32,
    pub player: usize,
    /// The place of the map in the setup of the match.
    pub map: usize,
    pub at: Vec2,
    /// Where whoever did it was. Most of the paint flies on in the direction of the blow.
    pub from: Option<Vec2>,
    pub ink: Ink,
}

impl Knock {
    /// Whether that's the same knockout, wherever it was told from.
    fn is(&self, other: &Knock) -> bool {
        (self.frame, self.player) == (other.frame, other.player)
    }
}

/// Paint on a wall.
#[derive(Clone, Debug, PartialEq)]
struct Patch {
    /// Its pieces, one for each box that it's on. Every corner comes with its place in the
    /// patch: 0, 0 is the middle, and 1 is as far as it gets along the wall or into it.
    pieces: Vec<Vec<(Vec2, Vec2)>>,
    /// The edge of the wall below it, from one place to the next and the way out there. It
    /// still shines a little in the light that falls on it.
    rim: Vec<([Vec2; 2], Vec2)>,
}

/// A drop on its way.
#[derive(Clone, Debug, PartialEq)]
struct Flight {
    from: Vec2,
    velocity: Vec2,
    size: f32,
    /// When it lands or is gone, in seconds after the knockout.
    until: f32,
    /// What's left of it then. Nothing if it fell into lava or out of the map.
    patch: Option<Patch>,
}

/// One knockout, and everything that flew off.
#[derive(Clone)]
struct Hit {
    knock: Knock,
    /// Seconds since then. A jump in time makes that infinite.
    age: f32,
    /// Nothing as long as its map isn't the one on the screen.
    flights: Option<Vec<Flight>>,
}

impl Hit {
    /// Whether all of it has landed and dried.
    fn is_dry(&self) -> bool {
        let flights = self.flights.iter().flatten();
        self.age > flights.map(|flight| flight.until).fold(0.0, f32::max) + DRIES
    }

    fn patches(&self) -> impl Iterator<Item = (&Flight, &Patch)> {
        let flights = self.flights.iter().flatten();
        flights.filter_map(|flight| Some((flight, flight.patch.as_ref()?)))
    }
}

#[derive(Clone, Default)]
pub struct Splatter {
    /// Every knockout of this match, in order.
    hits: Vec<Hit>,
    /// Those that are still to come, after a jump back in time.
    later: Vec<Knock>,
    map: usize,
    feel: PaintFeel,
    /// The first hit that still shows, and the first one that isn't in `dried` yet.
    first: usize,
    wet_from: usize,
    /// All paint that doesn't change anymore. It's another one as soon as there's more, so
    /// whoever shows it only has to look whether it's still the same.
    dried: Arc<Painter>,
}

impl Splatter {
    /// Somebody went down just now.
    pub fn add(&mut self, knock: Knock) {
        if self.hits.iter().any(|hit| hit.knock.is(&knock)) {
            return;
        }
        // The same one as the first time, and not a hair beside it. Unless the match went
        // another way since then, which only a script can do.
        let is_known = |later: &&Knock| later.is(&knock) && later.at.distance(knock.at) < 4.0;
        let known = self.later.iter().find(is_known);
        let knock = known.copied().unwrap_or(knock);
        self.hits.push(Hit { knock, age: 0.0, flights: None });
    }

    /// In a replay all of them are known: these are the ones until now. After a jump they
    /// happened long ago.
    pub fn follow(&mut self, knocks: &[Knock], jumped: bool) {
        let both = self.hits.iter().zip(knocks);
        self.keep(both.take_while(|(hit, knock)| hit.knock.is(knock)).count());
        for knock in &knocks[self.hits.len()..] {
            self.hits.push(Hit { knock: *knock, age: 0.0, flights: None });
        }
        if jumped {
            self.dry();
        }
    }

    /// It's another moment of the match now, and only what happened until then is there.
    pub fn go_to(&mut self, frame: u32) {
        let until_then = self.hits.partition_point(|hit| hit.knock.frame <= frame);
        for Hit { knock, .. } in &self.hits[until_then..] {
            self.later.retain(|later| !later.is(knock));
            self.later.push(*knock);
        }
        self.keep(until_then);
        self.dry();
    }

    /// Nothing flies anymore, and everything has dried.
    pub fn dry(&mut self) {
        self.hits.iter_mut().for_each(|hit| hit.age = f32::INFINITY);
    }

    /// Only the first so many.
    fn keep(&mut self, count: usize) {
        self.hits.truncate(count);
        if self.wet_from > count {
            self.start_over();
        }
    }

    fn start_over(&mut self) {
        (self.first, self.wet_from) = (0, 0);
        self.dried = Arc::default();
    }

    /// Another map is on the screen, or its file has changed.
    pub fn new_map(&mut self) {
        self.hits.iter_mut().for_each(|hit| hit.flights = None);
        self.start_over();
    }

    /// Lets time pass. `map` is the place of this one in the setup of the match.
    pub fn update(
        &mut self,
        map: usize,
        walls: &Walls,
        lava: &Lava,
        feel: &PaintFeel,
        seconds: f32,
    ) {
        if (self.map, self.feel) != (map, *feel) {
            (self.map, self.feel) = (map, *feel);
            self.new_map();
        }
        for hit in &mut self.hits {
            hit.age += seconds;
            if hit.knock.map == map && hit.flights.is_none() {
                hit.flights = Some(throw(&hit.knock, walls, lava, feel));
            }
        }
        self.put_away_what_has_dried(walls);
    }

    fn put_away_what_has_dried(&mut self, walls: &Walls) {
        // In the order in which they happened, so that nothing changes places.
        let dry = self.hits[self.wet_from..].iter().take_while(|hit| hit.is_dry()).count();
        if dry == 0 {
            return;
        }
        let count = |hits: &[Hit]| hits.iter().map(|hit| hit.patches().count()).sum::<usize>();
        let mut from = self.wet_from;
        self.wet_from += dry;
        if count(&self.hits[self.first..self.wet_from]) > MOST {
            // A quarter at once, or this would happen with every knockout from now on.
            while count(&self.hits[self.first..self.wet_from]) > MOST * 3 / 4 {
                self.first += 1;
            }
            from = self.first;
            self.dried = Arc::default();
        }
        if count(&self.hits[from..self.wet_from]) > 0 {
            let mut all = Painter::clone(&self.dried);
            for hit in &self.hits[from..self.wet_from] {
                paint(&mut all, hit, walls, &self.feel);
            }
            self.dried = Arc::new(all);
        }
    }

    /// All that doesn't change anymore.
    pub fn dried(&self) -> &Arc<Painter> {
        &self.dried
    }

    /// Who went down when, as far as it shows.
    #[cfg(test)]
    pub fn knocks(&self) -> Vec<(u32, usize)> {
        self.hits.iter().map(|hit| (hit.knock.frame, hit.knock.player)).collect()
    }

    /// The rest of what's on the walls.
    pub fn paint_wet(&self, painter: &mut Painter, walls: &Walls) {
        for hit in &self.hits[self.wet_from..] {
            paint(painter, hit, walls, &self.feel);
        }
    }

    /// What's still in the air.
    pub fn paint_drops(&self, painter: &mut Painter) {
        for Hit { knock, age, flights } in &self.hits[self.wet_from..] {
            for drop in flights.iter().flatten().filter(|drop| *age < drop.until) {
                let velocity = drop.velocity - Vec2::Y * GRAVITY * *age;
                let along = velocity.normalize_or(Vec2::X);
                // About as much as ends up on the wall, in a ball.
                let round = 0.035 + 0.075 * drop.size.sqrt();
                let long = round * (1.0 + (velocity.length() * 0.05).min(1.4));
                let ink = color(knock.ink, self.feel.bright * (1.0 + WET));
                let shape = Vec2::new(long, round * 0.85);
                painter.orb(place(drop.from, drop.velocity, *age), shape, along, ink, ink);
            }
        }
    }
}

/// Where a drop is after so many seconds.
fn place(from: Vec2, velocity: Vec2, age: f32) -> Vec2 {
    from + velocity * age - Vec2::Y * GRAVITY * age * age / 2.0
}

/// Everything that flies off, and where it ends up.
fn throw(knock: &Knock, walls: &Walls, lava: &Lava, feel: &PaintFeel) -> Vec<Flight> {
    let seed = knock.frame.wrapping_mul(101).wrapping_add(7919 * knock.player as u32);
    let random = |n: u32| chance(seed.wrapping_add(n));
    // Whoever burns in lava sprays from its surface.
    let (at, count) = (lava.out_of(knock.at), feel.patches.round() as u32);
    let push = knock.from.map_or(Vec2::ZERO, |from| (at - from).normalize_or_zero() * 0.5);
    let turn = random(0) * std::f32::consts::TAU;
    let drop = |i: u32| {
        let [a, b, c] = [1, 2, 3].map(|n| random(10 * i + n));
        // All around, like the seeds of a sunflower.
        let way = towards(turn + i as f32 * 2.399_963) + push;
        let free = way * feel.spray * (0.25 + 0.75 * a);
        let aimed = (i < count && i.is_multiple_of(2))
            .then(|| aim(at, turn, [i / 2, count.div_ceil(2)], walls, lava));
        let velocity = aimed.flatten().unwrap_or(free);
        let size = match i < count {
            true => feel.size * (0.6 + 0.8 * b * b),
            false => feel.size * (0.12 + 0.20 * b * b),
        };
        fly(at, velocity, size, c, walls, lava)
    };
    let mut flights: Vec<Flight> = Vec::new();
    if count > 0
        && let Some(wall) = walls.nearest(at).filter(|wall| wall.distance(at) < CLOSE)
    {
        // The one that hits hardest. It's so quick that it hardly falls.
        let velocity = (wall - at).normalize_or(-Vec2::Y) * 30.0;
        flights.push(fly(at, velocity, feel.size * (1.7 + 0.5 * random(4)), 0.5, walls, lava));
    }
    flights.extend((0..count * (1 + SMALL)).map(drop));
    flights
}

/// How a drop has to fly to hit the closest wall in one of so many shares of all
/// directions. Nothing if there's none, or only one under lava.
fn aim(
    from: Vec2,
    turn: f32,
    [share, shares]: [u32; 2],
    walls: &Walls,
    lava: &Lava,
) -> Option<Vec2> {
    let looks = LOOKS / shares;
    let look = |i: u32| {
        let part = (share * looks + i) as f32 / (shares * looks) as f32;
        let far = towards(turn + part * std::f32::consts::TAU) * AIMED;
        let (point, _) = walls.hit(from, from + far)?;
        lava.dips(from, point).is_none().then_some(point)
    };
    let closest = (0..looks).filter_map(look);
    let point = closest.min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))?;
    let takes = (point.distance(from) / AIMED_SPEED).max(0.01);
    Some((point - from) / takes + Vec2::Y * GRAVITY * takes / 2.0)
}

fn fly(at: Vec2, velocity: Vec2, size: f32, thick: f32, walls: &Walls, lava: &Lava) -> Flight {
    let mut flight = Flight { from: at, velocity, size, until: LONGEST, patch: None };
    let mut before = at;
    for i in 1..=(LONGEST / PIECE) as u32 {
        let now = place(at, velocity, i as f32 * PIECE);
        let hit = walls.hit(before, now);
        let end = hit.map_or(now, |(point, _)| point);
        let share = before.distance(end) / before.distance(now).max(1.0e-3);
        if lava.dips(before, end).is_some() {
            // It burns up.
            flight.until = (i as f32 - 1.0 + share) * PIECE;
            break;
        }
        if let Some((point, out)) = hit {
            flight.until = (i as f32 - 1.0 + share) * PIECE;
            // Further away, less of it arrives.
            let size = size * (1.25 - 0.06 * at.distance(point)).clamp(0.7, 1.25);
            flight.patch = Some(Patch::new(point, out, size, thick, walls));
            break;
        }
        before = now;
    }
    flight
}

impl Patch {
    /// `size` is how long it is, in meters. `thick` goes from 0 to 1.
    fn new(at: Vec2, out: Vec2, size: f32, thick: f32, walls: &Walls) -> Self {
        let along = Vec2::new(-out.y, out.x);
        // A long one doesn't get as much deeper.
        let deep = (0.62 * size.sqrt()).min(0.6 * size) * (0.85 + 0.3 * thick);
        let half = Vec2::new(size / 2.0, deep);
        let in_patch = |spot: Vec2| Vec2::new((spot - at).dot(along), (spot - at).dot(out)) / half;
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let whole = corners.map(|(x, y)| {
            let place = Vec2::new(x, y) * TORN;
            (at + along * place.x * half.x + out * place.y * half.y, place)
        });
        let pieces = walls.around(at, half.length() * TORN).into_iter();
        let pieces = pieces.map(|solid| cut(whole.to_vec(), solid)).filter(|it| it.len() > 2);

        // A bit further than the paint, where nobody sees it, so that there are no gaps
        // where two patches meet.
        let rim = walls.edges.iter().filter_map(|edge| {
            let [start, end] = edge.ends.map(in_patch);
            let on = part_in_circle(start, end, 1.05)?;
            Some((on.map(|share| edge.ends[0].lerp(edge.ends[1], share)), edge.out))
        });
        let rim = rim.collect();
        Patch { pieces: pieces.collect(), rim }
    }
}

/// The part of a line that's in a circle around 0, 0: where it begins and where it ends, as
/// shares of its length.
fn part_in_circle(from: Vec2, to: Vec2, radius: f32) -> Option<[f32; 2]> {
    let way = to - from;
    let long = way.length_squared().max(1.0e-9);
    let middle = -from.dot(way) / long;
    let half = (radius * radius - (from + way * middle).length_squared()) / long;
    let half = (half > 0.0).then(|| half.sqrt())?;
    let part = [(middle - half).max(0.0), (middle + half).min(1.0)];
    (part[0] < part[1]).then_some(part)
}

/// The part of a shape that's in this box.
fn cut(mut shape: Vec<(Vec2, Vec2)>, solid: &SolidView) -> Vec<(Vec2, Vec2)> {
    let up = Vec2::new(-solid.right.y, solid.right.x);
    let half = solid.half_size;
    for (out, far) in [(solid.right, half.x), (-solid.right, half.x), (up, half.y), (-up, half.y)] {
        // How far inside of this side.
        let inside = |corner: &(Vec2, Vec2)| far - (corner.0 - solid.at).dot(out);
        let mut left = Vec::with_capacity(shape.len() + 1);
        for (i, now) in shape.iter().enumerate() {
            let next = &shape[(i + 1) % shape.len()];
            let (a, b) = (inside(now), inside(next));
            if a >= 0.0 {
                left.push(*now);
            }
            if (a >= 0.0) != (b >= 0.0) {
                let share = a / (a - b);
                left.push((now.0.lerp(next.0, share), now.1.lerp(next.1, share)));
            }
        }
        shape = left;
    }
    shape
}

/// All of a knockout's paint that has landed.
fn paint(painter: &mut Painter, hit: &Hit, walls: &Walls, feel: &PaintFeel) {
    for (flight, patch) in hit.patches() {
        let age = hit.age - flight.until;
        if age < 0.0 {
            continue;
        }
        // It spreads at once, bright and wet, and then it dries.
        let spread = 0.35 + 0.65 * (1.0 - (1.0 - (age / SPREADS).min(1.0)).powi(3));
        let wet = if age < DRIES { (-3.0 * age).exp() } else { 0.0 };
        let ink = color(hit.knock.ink, feel.bright * (1.0 + WET * wet));
        // Another pattern for everybody, or two colors in one place would have the same
        // holes.
        let pattern = (hit.knock.player % 8) as f32 / 8.0;
        for piece in &patch.pieces {
            painter.stain(piece.iter().map(|(at, place)| (*at, *place / spread)), ink, pattern);
        }
        for ([from, to], out) in &patch.rim {
            painter.needs_light(Some(*out));
            let deep = *out * 0.05 * walls.thick();
            painter.shape(&[*from, *to, *to - deep, *from - deep], SHINE);
        }
        painter.neon();
    }
}

/// The color of somebody's paint. A lime or gold spider is about as bright as it gets, and
/// red, blue and violet look darker to the eye. So bright colors give up more, or whoever
/// stands on their own paint would be hard to tell from it.
fn color(ink: Ink, bright: f32) -> Ink {
    let seen = 0.21 * ink.0 + 0.72 * ink.1 + 0.07 * ink.2;
    ink.bright(bright * (0.25 / seen.max(0.05)).powf(0.45)).pure()
}

/// What a painted edge still shows of the light that falls on it.
const SHINE: Ink = Ink(1.0, 0.95, 1.1, 0.40);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DataFolder;
    use sim::{GameData, MatchConfig, Sim};

    const FRAME: f32 = 1.0 / 60.0;

    /// A map from the data files, as the drawing knows it.
    struct Place {
        walls: Walls,
        lava: Lava,
        map: sim::Map,
    }

    impl Place {
        fn all() -> Vec<Place> {
            let data = DataFolder::find().unwrap().read().unwrap();
            data.maps.keys().map(|name| Place::new(&data, name)).collect()
        }

        fn new(data: &GameData, map: &str) -> Place {
            let config = MatchConfig {
                maps: vec![map.into()],
                ..crate::picks::Picks::default().config(1, 1)
            };
            let sim = Sim::new(&config, data).unwrap();
            let walls = Walls::new(&sim.solids(), sim.room());
            Place { lava: Lava::new(&sim.map().lava, &walls), map: sim.map().clone(), walls }
        }

        /// Places all over the map that aren't in a wall.
        fn spots(&self) -> Vec<Vec2> {
            let half = self.map.room / 2.0 - 0.5;
            let spot =
                |i: u32| Vec2::new(chance(i) * 2.0 - 1.0, chance(i + 999) * 2.0 - 1.0) * half;
            let free = |at: &Vec2| self.walls.surface_around(*at).is_none();
            (0..60).map(spot).filter(free).collect()
        }

        fn update(&self, splatter: &mut Splatter, map: usize, seconds: f32) {
            splatter.update(map, &self.walls, &self.lava, &PaintFeel::default(), seconds);
        }

        /// All of it, when nothing flies anymore.
        fn wait(&self, splatter: &mut Splatter) {
            for _ in 0..60 * 6 {
                self.update(splatter, 0, FRAME);
            }
            assert!(splatter.hits.iter().all(Hit::is_dry));
        }
    }

    fn knock(frame: u32, at: Vec2) -> Knock {
        let ink = Ink::hex(0xff8a14);
        Knock { frame, player: frame as usize % 4, map: 0, at, from: Some(at - Vec2::X), ink }
    }

    /// What a splatter shows, whichever way it got there.
    fn seen(splatter: &Splatter) -> Vec<(u32, usize, Vec<Flight>)> {
        let hits = splatter.hits.iter();
        hits.map(|hit| (hit.knock.frame, hit.knock.player, hit.flights.clone().unwrap())).collect()
    }

    #[test]
    fn paint_is_on_the_platforms_and_nowhere_else() {
        for place in Place::all() {
            let mut splatter = Splatter::default();
            let spots = place.spots();
            for (i, at) in spots.iter().enumerate() {
                splatter.add(knock(i as u32, *at));
            }
            place.wait(&mut splatter);
            let mut patches = 0;
            for hit in &splatter.hits {
                for (flight, patch) in hit.patches() {
                    patches += 1;
                    for (corner, _) in patch.pieces.iter().flatten() {
                        // In a box, or right at the side of one.
                        let is_in = place.walls.surface_around(*corner).is_some();
                        let at_side = || !place.walls.around(*corner, 1.0e-3).is_empty();
                        assert!(is_in || at_side(), "{corner}");
                    }
                    // Whatever falls into lava burns up.
                    let landed = super::place(flight.from, flight.velocity, flight.until);
                    for pool in &place.map.lava {
                        let far = (landed - pool.at).abs() - pool.size / 2.0;
                        let top = pool.at.y + pool.size.y / 2.0;
                        let is_in = far.x < -0.3 && far.y < 0.0 && landed.y < top - 0.1;
                        assert!(!is_in, "{landed} is in lava");
                    }
                }
            }
            // Wherever somebody goes down, people see it. Out of 15 drops, a few fly into
            // lava or far away. Only over the middle of a lake, all of them can burn up.
            assert!(patches > spots.len() * 9, "{patches} patches of {} knockouts", spots.len());
            let few = splatter.hits.iter().filter(|hit| hit.patches().count() < 3).count();
            assert!(few * 20 <= spots.len(), "{few} of {} with little paint", spots.len());
        }
    }

    /// How much paint knockouts in fights between bots leave. It prints numbers:
    /// `cargo test --release -p client how_much_paint -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn how_much_paint_there_is() {
        let data = DataFolder::find().unwrap().read().unwrap();
        let play = |map: String, seed: u64| {
            let place = Place::new(&data, &map);
            let config = MatchConfig {
                maps: vec![map],
                wins_needed: Some(10),
                ..crate::picks::Picks::default().config(4, seed)
            };
            let mut sim = Sim::new(&config, &data).unwrap();
            let mut bots: Vec<_> = (0..4).map(|i| harness::bots::Bot::new(seed * 10 + i)).collect();
            let solids = sim.solids();
            let mut splatter = Splatter::default();
            while !matches!(sim.phase(), sim::Phase::MatchOver { .. }) && sim.frame() < 60 * 900 {
                let view = sim.view();
                let inputs: Vec<_> = bots
                    .iter_mut()
                    .enumerate()
                    .map(|(i, bot)| bot.next(&view, &solids, i))
                    .collect();
                sim.step(&inputs);
                for event in sim.events() {
                    if let sim::EventKind::KnockedOut { spider, by, .. } = event.kind {
                        let spiders = sim.view().spiders;
                        let from = by.map(|by| spiders[by].at);
                        let at = spiders[spider].at;
                        splatter.add(Knock { player: spider, from, ..knock(event.frame, at) });
                    }
                }
            }
            splatter.dry();
            let start = std::time::Instant::now();
            place.update(&mut splatter, 0, FRAME);
            let took = start.elapsed().as_secs_f32() * 1000.0;
            let big = |hit: &Hit| hit.patches().filter(|(flight, _)| flight.size > 0.6).count();
            let counts: Vec<usize> = splatter.hits.iter().map(big).collect();
            // How much of the edges that people see is under paint.
            let (mut painted, mut all) = (0, 0);
            for edge in &place.walls.edges {
                let middle = edge.ends[0].lerp(edge.ends[1], 0.5);
                let on = |(from, to): (Vec2, Vec2)| (middle - from).dot(middle - to) <= 0.0;
                let patches = splatter.hits.iter().flat_map(Hit::patches);
                let mut rims = patches.flat_map(|(_, patch)| &patch.rim);
                all += 1;
                painted += u32::from(
                    rims.any(|(ends, _)| middle.distance(ends[0]) < 0.3 && on((ends[0], ends[1]))),
                );
            }
            (counts, painted as f32 / all as f32, took, splatter.dried().corners.len())
        };
        for map in data.maps.keys() {
            let mut all = Vec::new();
            for seed in 1..=6 {
                let (counts, painted, took, corners) = play(map.clone(), seed);
                println!(
                    "{map} {seed}: {} knockouts, {:.0}% of the edges, {corners} corners, {took:.1} ms at once",
                    counts.len(),
                    painted * 100.0
                );
                all.extend(counts);
            }
            let share = |most: usize| {
                all.iter().filter(|count| **count <= most).count() as f32 / all.len() as f32 * 100.0
            };
            println!(
                "{map}: none {:.0}%, up to 2 {:.0}%, up to 4 {:.0}%",
                share(0),
                share(2),
                share(4)
            );
        }
    }

    #[test]
    fn somebody_who_goes_down_at_a_wall_leaves_the_biggest_patch_there() {
        let place = &Place::all()[0];
        let wall = place.walls.nearest(Vec2::new(0.0, 6.0)).unwrap();
        let at = place.walls.side_at(wall).map(|(point, out)| point + out * 0.5).unwrap();
        let mut splatter = Splatter::default();
        splatter.add(knock(7, at));
        place.wait(&mut splatter);
        let (first, patch) = splatter.hits[0].patches().next().unwrap();
        assert!(first.until < 0.05 && !patch.pieces.is_empty());
        let others = splatter.hits[0].patches().skip(1);
        assert!(others.map(|(flight, _)| flight.size).all(|size| size < first.size));
    }

    #[test]
    fn it_stays_and_every_map_keeps_its_own() {
        let maps = Place::all();
        let mut splatter = Splatter::default();
        splatter.add(knock(5, Vec2::new(0.0, 5.0)));
        maps[0].wait(&mut splatter);
        let dried = splatter.dried().clone();
        assert!(!dried.corners.is_empty());
        // Nobody has to hand it to the graphics card again, however long the match takes.
        for _ in 0..60 * 60 {
            maps[0].update(&mut splatter, 0, FRAME);
        }
        assert!(Arc::ptr_eq(&dried, splatter.dried()));
        // The next round is on another map.
        splatter.new_map();
        maps[1].update(&mut splatter, 1, FRAME);
        assert!(splatter.dried().corners.is_empty());
        let mut wet = Painter::default();
        splatter.paint_wet(&mut wet, &maps[1].walls);
        splatter.paint_drops(&mut wet);
        assert!(wet.corners.is_empty());
        // And then it's the first one again.
        splatter.new_map();
        maps[0].update(&mut splatter, 0, FRAME);
        assert_eq!(splatter.dried().corners, dried.corners);
    }

    #[test]
    fn a_jump_in_time_shows_what_was_there_then() {
        let place = &Place::all()[0];
        let knocks: Vec<Knock> =
            place.spots().iter().take(8).zip(1..).map(|(at, i)| knock(100 * i, *at)).collect();
        // Played from the beginning.
        let played = |until: usize| {
            let mut splatter = Splatter::default();
            for knock in &knocks[..until] {
                splatter.add(*knock);
                place.wait(&mut splatter);
            }
            splatter
        };
        let whole = played(8);
        for (frame, until) in [(350, 3), (99, 0), (800, 8), (800, 8), (100, 1)] {
            // Back to there, as the last knockout in slow motion does it.
            let mut splatter = whole.clone();
            splatter.go_to(frame);
            place.update(&mut splatter, 0, 0.0);
            assert_eq!(seen(&splatter), seen(&played(until)));
            assert_eq!(splatter.dried().corners, played(until).dried().corners);
            // The next one comes again, and it's told from a hair beside it now.
            if let Some(next) = knocks.get(until) {
                splatter.add(Knock { at: next.at + Vec2::X * 0.1, ..*next });
                place.wait(&mut splatter);
                assert_eq!(seen(&splatter), seen(&played(until + 1)));
            }
        }
        // And in a replay, there and back.
        let mut splatter = Splatter::default();
        for until in [5, 2, 8, 0, 3] {
            splatter.follow(&knocks[..until], true);
            place.update(&mut splatter, 0, 0.0);
            assert_eq!(seen(&splatter), seen(&played(until)));
            assert_eq!(splatter.dried().corners, played(until).dried().corners);
        }
        // Without a jump, the next one flies first.
        splatter.follow(&knocks[..4], false);
        place.update(&mut splatter, 0, FRAME);
        let mut drops = Painter::default();
        splatter.paint_drops(&mut drops);
        assert!(!drops.corners.is_empty());
        assert_eq!(splatter.dried().corners, played(3).dried().corners);
    }

    #[test]
    fn a_very_long_match_only_loses_its_oldest_paint() {
        let place = &Place::all()[0];
        let spots = place.spots();
        let mut splatter = Splatter::default();
        let mut most = 0;
        for i in 0..400 {
            splatter.add(knock(i, spots[i as usize % spots.len()]));
            splatter.dry();
            place.update(&mut splatter, 0, FRAME);
            let shown = &splatter.hits[splatter.first..];
            let count: usize = shown.iter().map(|hit| hit.patches().count()).sum();
            most = most.max(count);
            assert!(count <= MOST);
            // The longest one that people can pick loses nothing.
            assert!(i > 110 || splatter.first == 0);
        }
        assert!(most > MOST * 9 / 10 && splatter.first > 0);
    }

    #[test]
    fn the_feel_file_changes_what_is_already_there() {
        let place = &Place::all()[0];
        let mut splatter = Splatter::default();
        splatter.add(knock(5, Vec2::new(0.0, 5.0)));
        place.wait(&mut splatter);
        let usual = splatter.dried().corners.len();
        let mut update = |patches: f32, bright: f32| {
            let feel = PaintFeel { patches, bright, ..PaintFeel::default() };
            splatter.update(0, &place.walls, &place.lava, &feel, FRAME);
            let brightest = |dried: &Painter| {
                dried.colors.iter().filter(|it| it[3] < -1.5).map(|it| it[0]).fold(0.0, f32::max)
            };
            (splatter.dried().corners.len(), brightest(splatter.dried()))
        };
        assert_eq!(update(0.0, 0.7), (0, 0.0));
        assert!(update(14.0, 0.7).0 > usual);
        assert!(update(7.0, 0.3).1 < update(7.0, 0.7).1);
        assert_eq!(update(7.0, 0.7).0, usual);
    }
}
