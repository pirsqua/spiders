//! Paints the match: neon in a valley at dusk. Everything that moves is a light,
//! and the rest shows up in the color of whatever is near it.

use crate::aim::{self, Pointer};
use crate::blade::{Blade, paint_grip};
use crate::clarity::Mark;
use crate::comfort::Comfort;
use crate::effects::Effects;
use crate::girders;
use crate::grenade;
use crate::gun;
use crate::haze::Haze;
use crate::lamps::Lamp;
use crate::lava::{BLAZE, GLOW, Lava};
use crate::lens::{Lens, Spot};
use crate::light::Light;
use crate::looks::Looks;
use crate::paint::{Ink, Painter, towards};
use crate::ready::{Charge, paint_next_web};
use crate::scenery::scenery;
use crate::sign::{self, Entrance, Score, Sign, paint_score};
use crate::sparks::{Burst, METAL, STEEL};
use crate::spear;
use crate::spider::{Body, Colors};
use crate::splatter::{Knock, Splatter};
use crate::tunnel::Tunnels;
use crate::valley::Backdrop;
use crate::walls::Walls;
use sim::{
    AimFeel, CameraFeel, Event, EventKind, ItemKind, PaintFeel, Phase, SolidView, SpiderView, Vec2,
    View,
};

const WHITE: Ink = Ink(1.0, 1.0, 1.0, 1.0);
/// The light of steel on steel.
const HOT: Ink = Ink::hex(0xffbc60);

/// Name and color of everything a spider can be, in the same order as in
/// `harness/src/looks.rs`. Whoever doesn't pick one gets the color of their seat.
pub const PLAYERS: [(&str, Ink); 9] = [
    ("Orange", Ink::hex(0xff8a14)),
    ("Cyan", Ink::hex(0x14e0ff)),
    ("Pink", Ink::hex(0xff2e93)),
    ("Lime", Ink::hex(0x9dff2e)),
    ("Blue", Ink::hex(0x3d6bff)),
    ("Red", Ink::hex(0xff3030)),
    ("Violet", Ink::hex(0xb04dff)),
    ("Gold", Ink::hex(0xffd84d)),
    ("Mint", Ink::hex(0x14ffb4)),
];

/// The second color that goes with each of them, for the big words and the fireworks.
/// It's far from the first one, and no two of the first four look alike.
pub const BLADES: [Ink; 9] = [
    Ink::hex(0x2f62ff),
    Ink::hex(0xffdf20),
    Ink::hex(0x12ffa0),
    Ink::hex(0xff2430),
    Ink::hex(0xffa31a),
    Ink::hex(0x7fe9ff),
    Ink::hex(0xc8ff30),
    Ink::hex(0xff40d0),
    Ink::hex(0xff5a3c),
];

/// The color of each kind of sword, by its name in the feel file. The blade, its
/// light and the ends of the legs show which sword somebody holds, and the body
/// shows who it is.
pub const SWORDS: [(&str, Ink); 3] =
    [("short", Ink::hex(0x2f62ff)), ("regular", Ink::hex(0x1eff6a)), ("long", Ink::hex(0xff2430))];

pub fn sword_ink(name: &str) -> Ink {
    let found = SWORDS.iter().find(|(sword, _)| *sword == name);
    found.map_or(SWORDS[1].1, |(_, ink)| *ink)
}

/// A fighter's colors: the body is the player's, the rest is the sword's. Swords
/// change hands, so `sword` is the player whose sword it was at the start.
fn fighter_colors(looks: &Looks, swords: &[Ink], player: usize, sword: usize) -> Colors {
    let blade = swords.get(sword).copied().unwrap_or(SWORDS[1].1);
    Colors { body: looks.colors(player).body, blade }
}

/// How long a fresh web trembles, in seconds. Then it's as straight as a ruler,
/// before its pull gets really strong (`whip_time` in the feel file).
const TREMBLE: f32 = 0.24;
/// How fast the end of a blade has to move past its spider before the blade
/// starts to shine more, and when it's at its brightest, in meters per second.
const SWING: [f32; 2] = [8.0, 32.0];
/// Blades that stay locked clash again and again. After a pause this long, the
/// next one is a full blow again, in seconds.
const BREATH: f32 = 0.6;
/// How much a fresh blow of steel on steel fills the air with its color. 1 is as bright
/// as the color itself.
const CLASH_FILLS: f32 = 0.7;
/// The same for a blade that rests, and what a swing adds to that. And how far.
const BLADE_FILLS: [f32; 2] = [0.08, 0.13];
const BLADE_FLOODS: f32 = 3.2;
/// How many lights a blade is made of, on its way to the light picture.
const BLADE_LAMPS: u32 = 5;
/// How brightly a body and a web shine on what's around them, and how far, in meters.
/// It takes this much until you see it on the background. A light that reaches further
/// and is weaker right there only makes the whole room a little brighter.
const BODY_SHINES: (f32, f32) = (2.5, 6.0);
const WEB_SHINES: (f32, f32) = (1.4, 3.0);
/// How far the lights along a web are apart, in meters.
const WEB_LAMPS_APART: f32 = 1.6;

/// Where the words after a win can stand, as shares of the screen, the better place
/// first. And how long they stay about, in pictures.
const PLACES: [Vec2; 2] = [Vec2::new(0.5, 0.18), Vec2::new(0.5, 0.79)];
const WORDS_STAY: u32 = 120;
/// The words before a round stand as close to this place as they can without being in
/// anybody's way. They look in so many steps to each side and downwards, and always
/// leave this much of the screen free around them.
const HOME: Vec2 = Vec2::new(0.5, 0.61);
const SIDEWAYS: i32 = 6;
const DOWNWARDS: i32 = 16;
const EDGE: f32 = 0.03;
/// How long those words can be seen, in pictures, with the static in which they go.
const BEFORE: u32 = 73;
/// More room between them and the reach of a sword, in meters.
const AIR: f32 = 0.8;
/// From the middle of those words down to the note under them, as a share of the
/// screen's height.
const UNDER: f32 = 0.085;
/// Somebody who falls has landed after so many pictures.
const FALLEN: u32 = 30;

/// What the drawing remembers about one spider.
#[derive(Clone)]
struct Memory {
    body: Body,
    web: Option<Vec2>,
    /// Seconds since the web stuck.
    web_age: f32,
    charge: Charge,
    /// How much more its blade shines because it swings, from 0 to 1.
    power: f32,
    /// Seconds since its blade last met another one.
    quiet: f32,
    /// The furthest that the tip of its blade was from its middle. Charging makes
    /// a blade shorter, but only for a moment.
    longest: f32,
    /// It went down for good, and its legs are gone.
    broken: bool,
}

/// What one picture is made of, besides the match itself.
pub struct Scene<'a> {
    pub view: &'a View,
    pub solids: &'a [SolidView],
    pub room: Vec2,
    /// What its file says about how it looks.
    pub map: &'a sim::Map,
    /// Its place in the setup of the match. Every map keeps its own paint.
    pub map_place: usize,
    /// Where the players on this screen would shoot a web right now.
    pub next_webs: &'a [Option<Vec2>],
    /// What each player on this screen aims with. Nothing for everybody else.
    pub pointers: &'a [Option<Pointer>],
    /// Everybody's color and head.
    pub looks: &'a Looks,
    /// The sword of each player, by its name in the feel file, like `Sim::swords`.
    pub swords: &'a [String],
    /// Big words on the screen, and their color.
    pub words: (&'a str, Colors),
    /// How wide and high the note under the words before a round is, as shares of the
    /// screen. Zero if there's none.
    pub note: Vec2,
    /// Rounds that win the match.
    pub needed: u32,
    /// Names stand under the score.
    pub has_names: bool,
    /// Width of the window divided by its height.
    pub aspect: f32,
    pub camera: &'a CameraFeel,
    /// What shows where a weapon points.
    pub aim: &'a AimFeel,
    pub paint: &'a PaintFeel,
    /// For the last knockout in slow motion: who has to be in the picture, and how the
    /// camera follows them, in real time.
    pub closeup: Option<(Vec<Spot>, CameraFeel)>,
    /// Time since the last picture, 0 while the game is paused.
    pub seconds: f32,
    /// The same, but it also goes on during a pause.
    pub real_seconds: f32,
    /// Leaves out the spiders, to measure how well they stand out.
    pub hide_fighters: bool,
    /// What whoever is at this screen wants to see of a hit.
    pub comfort: Comfort,
}

/// Everything that's only there to look at. It never flows back into the sim.
#[derive(Clone, Default)]
pub struct Stage {
    /// The scene, painted again for every picture.
    pub painter: Painter,
    /// Light on its way to the light picture.
    pub lamps: Painter,
    /// The map, painted once.
    pub map: Painter,
    pub backdrop: Backdrop,
    /// Goes up when `map` and `backdrop` are new.
    pub map_version: u32,
    pub haze: Haze,
    pub lens: Lens,
    /// The paint of every knockout.
    pub splatter: Splatter,
    /// The light of the lamps under the platforms. They never move, so it's worked out
    /// once.
    still_light: Painter,
    walls: Walls,
    lava: Lava,
    /// Seconds since something in lava threw sparks.
    sizzled: f32,
    memories: Vec<Memory>,
    /// What the drawing remembers about each weapon of the round, for the light that
    /// a thrown one leaves behind.
    items: Vec<Blade>,
    effects: Effects,
    sign: Sign,
    /// For how many seconds somebody has been where the words are.
    covered_for: f32,
    /// Where the words before this round came, as long as the note under them may stay.
    note: Option<Vec2>,
    /// The camera jumped, so the words have to look for a place again.
    jumped: bool,
    /// The color of each player's sword.
    swords: Vec<Ink>,
    looks: Looks,
}

impl Stage {
    /// `looks` is the look of everybody in this match.
    pub fn react(&mut self, events: &[Event], view: &View, looks: Looks) {
        self.looks = looks;
        for event in events {
            self.react_to(event.kind, view);
        }
    }

    /// Whoever is knocked out leaves paint on the walls around them. `frame` is the last
    /// one that was played, and `map` is its place in the setup of the match.
    pub fn splash(&mut self, events: &[Event], frame: &View, map: usize, looks: &Looks) {
        for event in events {
            let EventKind::KnockedOut { spider, by, .. } = event.kind else { continue };
            let place = |spider: usize| frame.spiders.get(spider).map(|spider| spider.at);
            let Some(at) = place(spider) else { continue };
            let player = owner(frame, spider);
            let (from, ink) = (by.and_then(place), looks.colors(player).body);
            self.splatter.add(Knock { frame: event.frame, player, map, at, from, ink });
        }
    }

    /// After a jump in time: nothing that flew around or trembled a moment ago
    /// belongs here, and whoever is down is down already.
    pub fn settle(&mut self, view: &View, room: Vec2, camera: &CameraFeel) {
        self.effects.clear();
        self.splatter.go_to(view.frame);
        self.memories.clear();
        // Half a second of standing still, so that every leg finds its place.
        for _ in 0..30 {
            self.remember(view, 1.0 / 60.0);
        }
        for (memory, spider) in self.memories.iter_mut().zip(&view.spiders) {
            memory.broken = spider.limp;
        }
        // Long enough for the camera to be where it wants to be.
        self.lens.start_over();
        self.look(view, room, self.lens.aspect, 30.0, camera);
        self.jumped = true;
    }

    /// The same place without the big words, to show something else for a while.
    pub fn without_words(&self) -> Stage {
        Stage { sign: Sign::default(), ..self.clone() }
    }

    /// Goes on after something else was on the screen. Whoever isn't there anymore has
    /// gone meanwhile, and nobody needs to see how.
    pub fn come_back(&mut self, view: &View) {
        for (memory, spider) in self.memories.iter_mut().zip(&view.spiders) {
            memory.broken = spider.limp;
        }
    }

    /// Everybody who has to be in the picture.
    fn spots(&self, view: &View, camera: &CameraFeel) -> Vec<Spot> {
        let spot = |(spider, memory): (&SpiderView, &Memory)| {
            // Where it's going, but not through a wall.
            let way = spider.velocity.normalize_or_zero();
            let far = (spider.velocity.length() - camera.fast).max(0.0) * camera.ahead;
            let soon = spider.at + way * self.walls.distance(spider.at, way, far);
            Spot { at: spider.at, soon, tip: spider.blade.tip, reach: memory.longest }
        };
        let all = view.spiders.iter().zip(&self.memories);
        all.filter(|(spider, _)| !spider.limp).map(spot).collect()
    }

    /// Moves the camera on.
    fn look(&mut self, view: &View, room: Vec2, aspect: f32, seconds: f32, camera: &CameraFeel) {
        let spots = self.spots(view, camera);
        let is_fight = view.phase == Phase::Fight;
        self.lens.update(&spots, is_fight, room, aspect, seconds, camera);
    }

    /// Where on the screen fireworks went off since the last picture.
    pub fn take_pops(&mut self) -> Vec<f32> {
        self.effects.take_pops()
    }

    fn react_to(&mut self, event: EventKind, view: &View) {
        let effects = &mut self.effects;
        let (looks, swords) = (self.looks.clone(), self.swords.clone());
        let colors_of = |spider: usize| {
            let sword = view.spiders.get(spider).map_or(0, |it| it.blade.sword);
            fighter_colors(&looks, &swords, owner(view, spider), sword)
        };
        // A little dust from where the feet push off.
        let dust = |spider: &SpiderView, ink: Ink, count: u32, speed: f32| {
            let (at, out) = spider.grip.unwrap_or((spider.at, Vec2::Y));
            let ink = ink.mix(WHITE, 0.2).bright(0.5);
            Burst { at, ink, count, speed, towards: out * 0.5, width: 0.035, life: 0.3 }
        };
        match event {
            EventKind::RoundStarted { .. } => {
                self.memories.clear();
                self.lens.start_over();
                effects.clear();
                self.splatter.dry();
                for (i, spider) in view.spiders.iter().enumerate() {
                    let ink = colors_of(i).body;
                    effects.ring(spider.at, ink.bright(2.4), 2.6, 0.8);
                    effects.flash(spider.at, ink.bright(2.0), 7.0, 0.8);
                }
            }
            EventKind::Jumped { spider: i } => {
                if let Some(spider) = view.spiders.get(i) {
                    effects.sparks.burst(dust(spider, colors_of(i).body, 5, 6.0), METAL);
                    let down = spider.at - spider.velocity.normalize_or(Vec2::Y) * 0.7;
                    self.haze.drag(down, 1.8, -spider.velocity * 0.5, 0.8);
                }
            }
            EventKind::Leapt { spider: i, power } => {
                // It pushes the air away behind it. In front of it nothing
                // happens, because that's where you look. No ring here: a leap
                // ends in a hit a moment later, and then it would look like one.
                if let Some(spider) = view.spiders.get(i) {
                    let Colors { body, blade } = colors_of(i);
                    let way = (spider.blade.tip - spider.blade.handle).normalize_or_zero();
                    let at = spider.at - way * 0.6;
                    let (ink, count) = (body.mix(WHITE, 0.3), (4.0 + 12.0 * power) as u32);
                    let (speed, width, life) = (10.0 + 18.0 * power, 0.05, 0.4);
                    let burst = Burst { at, ink, count, speed, towards: -way, width, life };
                    effects.sparks.burst(burst, METAL);
                    effects.flash(at, blade.bright(1.0 + 2.0 * power), 10.0, 0.18);
                    self.haze.drag(at, 2.0, -way * 20.0 * power, 0.9);
                }
            }
            EventKind::Landed { spider: i, speed } if speed > 7.0 => {
                if let Some(spider) = view.spiders.get(i) {
                    let count = (speed * 0.35) as u32;
                    let dust = dust(spider, colors_of(i).body, count, speed * 0.5);
                    effects.sparks.burst(dust, METAL);
                    self.haze.blast(spider.at, 2.0, speed * 0.35, Ink(0.0, 0.0, 0.0, 0.25));
                    if let Some(memory) = self.memories.get_mut(i) {
                        memory.body.landed(speed);
                    }
                    self.lens.hit(((speed - 16.0) * 0.012).clamp(0.0, 0.25));
                }
            }
            EventKind::Shot { at, towards, pellets, .. } => {
                // A short round flash at the muzzle, and a few sparks forward. A
                // shotgun's is bigger, and its sparks hang along the blast a while.
                let blast = pellets > 1;
                let (reach, count, life) = if blast { (7.0, 14, 0.3) } else { (5.0, 6, 0.14) };
                effects.flash(at, gun::SHOT.bright(3.0), reach, 0.07);
                // SpiderHeck's is about two bodies across and gone after two or
                // three pictures.
                let size = if blast { 1.5 } else { 1.2 };
                effects.muzzle(at, gun::SHOT, size, if blast { 0.1 } else { 0.07 });
                let burst = Burst {
                    at,
                    ink: gun::SHOT.bright(1.5),
                    count,
                    speed: if blast { 14.0 } else { 10.0 },
                    towards: towards * 0.8,
                    width: 0.03,
                    life,
                };
                effects.sparks.burst(burst, METAL);
                self.lens.hit(0.06);
            }
            EventKind::ShotBounced { at, off_sword } => {
                let count = if off_sword { 14 } else { 6 };
                let burst = Burst {
                    at,
                    ink: gun::SHOT.bright(1.6),
                    count,
                    speed: 12.0,
                    towards: Vec2::ZERO,
                    width: 0.03,
                    life: 0.2,
                };
                effects.sparks.burst(burst, METAL);
            }
            EventKind::WebStuck { spider, at } => {
                let Colors { body, blade } = colors_of(spider);
                let (towards, width, life) = (Vec2::ZERO, 0.035, 0.25);
                let ink = body.mix(WHITE, 0.4);
                let burst = Burst { at, ink, count: 5, speed: 8.0, towards, width, life };
                effects.sparks.burst(burst, METAL);
                effects.ring(at, blade.bright(1.4), 0.55, 0.2);
                self.haze.blast(at, 1.3, 5.0, body.bright(0.05));
            }
            EventKind::Clash { at, speed, spiders: [a, b] } => {
                // Steel on steel: a light that throws shadows, and a shower of
                // sparks around both fighters. Locked blades clash 7 times a
                // second. Then all of it is smaller, or the picture flickers.
                let mut quiet = BREATH;
                for i in [a, b] {
                    if let Some(memory) = self.memories.get_mut(i) {
                        quiet = quiet.min(std::mem::take(&mut memory.quiet));
                    }
                }
                let fresh = (quiet / BREATH).max(0.25);
                let hard = (speed / 60.0).min(1.0);
                let count = (18.0 + 42.0 * fresh + 26.0 * hard * fresh) as u32;
                let clear = [a, b].map(|i| view.spiders.get(i).map_or(at, |spider| spider.at));
                effects.sparks.strike(at, count, 24.0 + 12.0 * hard, Vec2::ZERO, &clear);
                effects.star(at, HOT.mix(WHITE, 0.6).bright(4.0), 1.2 + 1.2 * fresh);
                let light = (0.2 + 0.8 * fresh) * (0.75 + 0.25 * hard);
                // Only a fresh blow fills the air, or locked blades would flicker.
                let fills = STEEL.deep().bright(CLASH_FILLS * light * fresh * fresh);
                effects.flood(at, HOT.bright(6.0 * light), 12.0, 0.24, fills);
                self.haze.blast(at, 2.2, 12.0, Ink::default());
                self.lens.hit(0.10 + 0.22 * fresh);
            }
            EventKind::Hit { at, by, .. } => {
                // These fly on in the direction of the blade.
                let handle = view.spiders.get(by).map_or(at, |spider| spider.at);
                let way = (at - handle).normalize_or_zero();
                effects.sparks.strike(at, 26, 36.0, way * 1.2, &[handle]);
                effects.star(at, HOT.mix(WHITE, 0.6).bright(4.0), 2.0);
                effects.flash(at, HOT.bright(3.0), 9.0, 0.2);
                self.lens.hit(0.25);
            }
            EventKind::TouchedLava { spider: i, at, speed } => {
                // Drops fly up and to both sides, and the spider in the middle of them
                // stays in sight.
                self.lava.splash(at, speed);
                let count = (8.0 + 0.7 * speed) as u32;
                for (side, ink) in [(-0.7, GLOW), (0.7, GLOW.mix(BLAZE, 0.6))] {
                    let towards = Vec2::new(side, 0.9);
                    let speed = 9.0 + 0.45 * speed;
                    let burst = Burst { at, ink, count, speed, towards, width: 0.06, life: 0.6 };
                    effects.sparks.burst(burst, METAL);
                }
                effects.flash(at + Vec2::Y * 0.3, GLOW.bright(2.6), 11.0, 0.3);
                self.haze.blast(at + Vec2::Y * 0.4, 1.8, 7.0, Ink(0.0, 0.0, 0.0, 0.2));
                if let Some(memory) = self.memories.get_mut(i) {
                    memory.body.landed(speed);
                }
            }
            EventKind::KnockedOut { spider: i, by, burnt } => {
                if let Some(spider) = view.spiders.get(i).filter(|_| burnt) {
                    // The lava throws up a fountain, on top of what every knockout does.
                    let at = spider.at - Vec2::Y * spider.radius;
                    self.lava.splash(at, 30.0);
                    for (ink, count, speed, life) in [(GLOW, 34, 24.0, 1.0), (BLAZE, 16, 30.0, 0.8)]
                    {
                        let towards = Vec2::Y * 1.5;
                        let burst = Burst { at, ink, count, speed, towards, width: 0.075, life };
                        effects.sparks.burst(burst, METAL);
                    }
                    effects.flash(at + Vec2::Y * 0.5, GLOW.bright(5.0), 14.0, 0.5);
                }
                if let (Some(spider), Some(memory)) =
                    (view.spiders.get(i), self.memories.get_mut(i))
                {
                    memory.broken = true;
                    let from = by.and_then(|by| view.spiders.get(by)).map(|by| by.at);
                    let way =
                        from.map_or(Vec2::ZERO, |from| (spider.at - from).normalize_or_zero());
                    let legs = memory.body.legs(spider);
                    let (haze, lens) = (&mut self.haze, &mut self.lens);
                    effects.explosion(spider.at, colors_of(i), way, &legs, haze, lens);
                }
            }
            EventKind::Blast { at, by, reach, .. } => {
                // In the color of whoever armed it, like a knockout's.
                let colors = by.map_or(Colors { body: grenade::GLOW, blade: WHITE }, colors_of);
                let (haze, lens) = (&mut self.haze, &mut self.lens);
                effects.grenade_blast(at, colors, reach, haze, lens);
            }
            EventKind::MatchOver { winner } => effects.fireworks(looks.colors(winner)),
            EventKind::RoundOver { winner: Some(player) } => {
                let spider = view.players.get(player).and_then(|player| player.spider);
                if let Some(spider) = spider.and_then(|i| view.spiders.get(i)) {
                    let colors = looks.colors(player);
                    effects.embers(spider.at, colors.body, 24);
                    effects.flash(spider.at, colors.body.bright(1.6), 10.0, 1.2);
                }
            }
            _ => {}
        }
    }

    pub fn paint(&mut self, scene: &Scene) {
        let Scene { view, room, seconds, comfort, .. } = *scene;
        self.lens.calmed = 1.0 - comfort.shake.share();
        self.effects.dimmed = 1.0 - comfort.flashes.share();
        if self.walls.solids != scene.solids || self.lava.pools != scene.map.lava {
            self.new_map(scene.solids, room, scene.map);
        }
        self.swords = scene.swords.iter().map(|name| sword_ink(name)).collect();
        self.looks.clone_from(scene.looks);
        self.splatter.update(scene.map_place, &self.walls, &self.lava, scene.paint, seconds);
        self.remember(view, seconds);
        self.stir(view, seconds);
        self.lava.update(seconds);
        self.sizzle(view, seconds);
        self.haze.update(seconds);
        self.effects.set_off(&self.lens, seconds);
        self.effects.update(&self.walls, &self.haze, room, seconds);
        match &scene.closeup {
            Some((spots, camera)) => {
                self.lens.update(spots, true, room, scene.aspect, scene.real_seconds, camera);
            }
            None => self.look(view, room, scene.aspect, seconds, scene.camera),
        }
        self.announce(scene);

        let mut lamps = std::mem::take(&mut self.lamps);
        lamps.clear();
        self.shine(&mut lamps, view);
        self.lamps = lamps;

        let mut painter = std::mem::take(&mut self.painter);
        painter.clear();
        // From back to front. Nothing that's only for show may cover a spider
        // that's still fighting, so all of it comes first. That goes for the big
        // words as well: whoever just won stands in front of them.
        self.splatter.paint_wet(&mut painter, &self.walls);
        self.effects.paint_floods(&mut painter, &self.walls);
        for light in self.blade_air(view) {
            light.fill_point(&mut painter, &self.walls);
        }
        self.lava.paint(&mut painter);
        self.effects.paint_behind(&mut painter);
        for (i, spider) in view.spiders.iter().enumerate() {
            if self.memories[i].broken {
                let colors = fighter_colors(
                    &self.looks,
                    &self.swords,
                    owner(view, i),
                    view.spiders[i].blade.sword,
                );
                self.memories[i].body.paint_down(&mut painter, spider, colors);
            }
        }
        self.paint_items(&mut painter, view);
        for shot in &view.shots {
            let ink = self.looks.colors(owner(view, shot.by)).body;
            // The pellets of a shotgun fly close together, and their light runs into
            // one yellow cloud that widens, like SpiderHeck's.
            let near = |other: &&sim::ShotView| other.at.distance(shot.at) < 3.0;
            let pellet = view.shots.iter().filter(near).count() > 2;
            gun::paint_shot(&mut painter, shot, ink, pellet);
        }
        self.splatter.paint_drops(&mut painter);
        self.effects.paint(&mut painter);
        let (top, size) = top(&self.lens);
        self.sign.paint(&mut painter, top, size);
        if !scene.hide_fighters {
            self.paint_shades(&mut painter, view);
        }
        // On top of the dark around the weapon it belongs to, and behind everybody.
        let time = view.frame as f32 / sim::FRAMES_PER_SECOND as f32;
        for spider in &view.spiders {
            aim::paint_line(&mut painter, spider, &self.walls, &self.lens, scene.aim, time);
        }
        self.paint_dots(&mut painter, scene, false);
        if !scene.hide_fighters {
            self.paint_fighters(&mut painter, scene);
        }
        self.paint_dots(&mut painter, scene, true);
        self.paint_score(&mut painter, scene);
        self.painter = painter;
    }

    /// Lets the big words come, stand and go.
    fn announce(&mut self, scene: &Scene) {
        let (words, colors) = scene.words;
        let is_over = is_over(scene.view);
        let entrance = match is_over {
            // First you see who got hit, and then you read who won.
            true => Entrance { wait: 0.3, slams: true, place: PLACES[0] },
            false => Entrance { wait: 0.0, slams: false, place: HOME },
        };
        let is_new = self.sign.is_new(words);
        let came_before = self.sign.stands_at().is_some();
        self.sign.update(words, colors, entrance, scene.real_seconds);
        if !is_over {
            if is_new | std::mem::take(&mut self.jumped) {
                let place = self.place_before(scene);
                self.sign.stand_at(place);
                self.note = Some(place);
            } else if self.is_note_in_the_way(scene) {
                self.note = None;
            }
            return;
        }
        let Some(place) = self.sign.stands_at() else { return };
        if !came_before {
            // Right before the first letter shows up.
            self.sign.stand_at(self.place_after(scene));
        } else if self.is_covered(scene, place) {
            // Whoever wins a match can go on jumping around for a long time.
            self.covered_for += scene.seconds;
            if self.covered_for > 0.4 {
                self.sign.glide_to(self.place_after(scene));
            }
        } else {
            self.covered_for = 0.0;
        }
    }

    /// Whether a spider that's still standing is where the words are.
    fn is_covered(&self, scene: &Scene, place: Vec2) -> bool {
        covers(scene.words.0, &self.lens, place, &scene.view.spiders)
    }

    /// What the camera shows in the next pictures and where everybody is by then, if
    /// nobody does anything. Not every picture is worth a look, so it's one in so many.
    fn soon(&self, scene: &Scene, pictures: u32, each: usize) -> Vec<(Lens, Vec<SpiderView>)> {
        let Scene { view, room, camera, .. } = *scene;
        let mut later = view.clone();
        let mut lens = self.lens.clone();
        let next = (0..pictures).map(|picture| {
            if picture == FALLEN {
                // Whoever isn't holding on to anything is on the ground by then.
                for spider in later.spiders.iter_mut() {
                    if spider.grip.is_none() && spider.web.is_none() {
                        let far = self.walls.distance(spider.at, -Vec2::Y, room.y);
                        let down = -Vec2::Y * (far - spider.radius).max(0.0);
                        spider.at += down;
                        spider.blade.handle += down;
                        spider.blade.tip += down;
                    }
                }
            }
            let spots = self.spots(&later, camera);
            lens.update(&spots, false, room, scene.aspect, 1.0 / 60.0, camera);
            (lens.clone(), later.spiders.clone())
        });
        next.step_by(each).collect()
    }

    /// Where the words after a win don't cover whoever won: usually near the top,
    /// or further down if that's where the winner is. They come once and then stay,
    /// so what counts is where the winner will be while people read. The camera is
    /// about to move in, and that puts everything in another place.
    fn place_after(&self, scene: &Scene) -> Vec2 {
        let mut covered = PLACES.map(|_| 0);
        for (lens, spiders) in self.soon(scene, WORDS_STAY, 10) {
            // Where the blade is now counts most. But it can swing a bit.
            for (turn, weight) in [(0.0, 2), (0.5, 1), (-0.5, 1)] {
                let turned: Vec<_> = spiders.iter().map(|spider| swung(spider, turn)).collect();
                for (place, covered) in PLACES.iter().zip(&mut covered) {
                    *covered += weight * covers(scene.words.0, &lens, *place, &turned) as u32;
                }
            }
        }
        // The first one, unless another one is really better.
        let least = covered.iter().min();
        let best = covered.iter().position(|covered| Some(covered) == least);
        PLACES[best.unwrap_or(0)]
    }

    /// Where the words before a round and the note under them are in nobody's way.
    /// Everybody stands still by then, but can point a sword wherever they like, so
    /// nobody's sword should even reach there. And the camera moves in meanwhile.
    fn place_before(&self, scene: &Scene) -> Vec2 {
        let words = scene.words.0;
        // During a pause, time stands still.
        let waits = matches!(scene.view.phase, Phase::GetReady { .. });
        let pictures = if waits { BEFORE } else { 1 };
        let soon = self.soon(scene, pictures, 6);
        let size = self.lens.size();
        let wide = |[low, high]: [Vec2; 2]| (high.x - low.x) / size.x;
        let wide =
            sign::boxes(words, size, HOME).into_iter().map(wide).fold(scene.note.x, f32::max);
        // As far to each side as there's room for all of it, with some air.
        let side = (0.5 - wide / 2.0 - EDGE).max(0.0);
        let low = 1.0 - self.lens.free - EDGE - scene.note.y - UNDER;
        let mut best = (u32::MAX, f32::MAX, HOME);
        for across in -SIDEWAYS..=SIDEWAYS {
            for down in 0..=DOWNWARDS {
                let (x, y) = (across as f32 / SIDEWAYS as f32, down as f32 / DOWNWARDS as f32);
                let place = Vec2::new(0.5 + side * x, PLACES[0].y + (low - PLACES[0].y) * y);
                let trouble = |(lens, spiders): &(Lens, Vec<SpiderView>)| {
                    let boxes =
                        [sign::boxes(words, lens.size(), place), note_box(scene, lens, place)];
                    let all = spiders.iter().zip(&self.memories);
                    let count = all.filter(|(spider, _)| !spider.limp).map(|(spider, memory)| {
                        let worst = boxes.iter().flatten().map(|corners| {
                            let corners = corners.map(|corner| corner + top(lens).0);
                            // Being in front of a letter is worst.
                            20 * is_behind(spider, corners) as u32
                                + is_in_reach(spider, memory.longest + AIR, corners) as u32
                        });
                        worst.max().unwrap_or(0)
                    });
                    count.sum::<u32>()
                };
                let trouble = soon.iter().map(trouble).sum();
                let far = ((place - HOME) * size).length();
                if (trouble, far) < (best.0, best.1) {
                    best = (trouble, far, place);
                }
            }
        }
        best.2
    }

    /// The note stays a bit longer than the words, when the fight is already on. But
    /// only until somebody could reach it.
    fn is_note_in_the_way(&self, scene: &Scene) -> bool {
        let Some(place) = self.note.filter(|_| scene.view.phase == Phase::Fight) else {
            return false;
        };
        note_box(scene, &self.lens, place).into_iter().any(|corners| {
            let corners = corners.map(|corner| corner + top(&self.lens).0);
            let mut all = scene.view.spiders.iter().zip(&self.memories);
            all.any(|(spider, memory)| !spider.limp && is_in_reach(spider, memory.longest, corners))
        })
    }

    /// Where the middle of the note's upper edge is, as shares of the screen from its
    /// upper left corner. Nothing if it's in the way.
    pub fn note_at(&self) -> Option<Vec2> {
        self.note.map(|words| words + Vec2::Y * UNDER)
    }

    /// Where every spider that's still fighting is on the screen right now.
    pub fn marks(&self, view: &View, window: Vec2) -> Vec<Mark> {
        let (shaken, turned) = self.lens.shaken();
        let scale = window.x / self.lens.size().x;
        let place = |at: Vec2| {
            let seen = towards(-turned).rotate(at - self.lens.center - shaken);
            window / 2.0 + seen * Vec2::new(scale, -scale)
        };
        let fighting = view.spiders.iter().enumerate().filter(|(_, spider)| !spider.limp);
        fighting
            .map(|(i, spider)| Mark {
                player: owner(view, i),
                body: place(spider.at),
                radius: spider.radius * scale,
                blade: [spider.blade.handle, spider.blade.tip].map(place),
                width: spider.blade.width * scale,
            })
            .collect()
    }

    /// Everybody who's still in one piece, and which player that is. Until the knockout is
    /// final, a limp spider still looks whole.
    fn fighters<'a>(
        &'a self,
        view: &'a View,
    ) -> impl Iterator<Item = (usize, &'a SpiderView, &'a Memory)> {
        let all = view.spiders.iter().zip(&self.memories).enumerate();
        all.filter(|(_, (_, memory))| !memory.broken)
            .map(|(i, (spider, memory))| (owner(view, i), spider, memory))
    }

    fn paint_shades(&self, painter: &mut Painter, view: &View) {
        for (_, spider, _) in self.fighters(view) {
            let lights = self.effects.floods().chain(self.blade_air(view));
            let flooded: f32 = lights.map(|light| light.fills(spider.at, &self.walls)).sum();
            paint_shade(painter, spider, flooded.min(1.0));
        }
    }

    /// The dots that show the players on this screen where they aim. One that goes with a
    /// stick lies behind everybody, so that it never hides who's there. The mouse is on
    /// top, or somebody could lose it.
    fn paint_dots(&self, painter: &mut Painter, scene: &Scene, on_top: bool) {
        let view = scene.view;
        for (player, pointer) in scene.pointers.iter().enumerate() {
            let Some(pointer) = *pointer else { continue };
            if matches!(pointer, Pointer::Mouse(_)) != on_top {
                continue;
            }
            let spider = view.players.get(player).and_then(|player| player.spider);
            let whole =
                spider.and_then(|i| self.memories.get(i)).map_or(0.0, |it| it.charge.whole());
            let spider = spider.and_then(|i| view.spiders.get(i));
            if let Some(at) = aim::dot(pointer, spider, whole, &self.lens, scene.aim) {
                let ink = self.looks.colors(player).body;
                aim::paint_dot(painter, at, pointer, &self.lens, scene.aim, ink);
            }
        }
    }

    fn paint_fighters(&self, painter: &mut Painter, scene: &Scene) {
        let view = scene.view;
        let fighters = || self.fighters(view);
        // Everything soft first, so that nobody's glow lies on somebody else.
        for (player, spider, memory) in fighters() {
            let colors = fighter_colors(&self.looks, &self.swords, player, spider.blade.sword);
            memory.body.paint_glow(painter, spider, colors, memory.power);
            self.paint_web(painter, spider, memory, colors);
            memory.charge.paint_arrows(painter, spider, colors.blade);
        }
        for (player, spider, memory) in fighters() {
            // Whoever sees a flash lights up with it, but keeps their color.
            let lit = self.effects.falls_on(spider.at, &self.walls);
            let Colors { body, blade } =
                fighter_colors(&self.looks, &self.swords, player, spider.blade.sword);
            let [body, blade] = [body, blade].map(|ink| ink.mix(WHITE, 0.4 * lit));
            // Lava makes them glow, and the body keeps enough of its own color.
            let body = body.mix(BLAZE.bright(1.5), 0.55 * spider.heat);
            memory.body.paint(painter, spider, Colors { body, blade });
        }
        for (player, spider, _) in fighters().filter(|(_, spider, _)| !spider.limp) {
            let Some(direction) = scene.next_webs.get(player).copied().flatten() else { continue };
            let ink = self.looks.colors(player).body;
            if spider.web.is_none() {
                let distance = self.walls.distance(spider.at, direction, spider.web_range);
                let end = spider.at + direction * distance;
                paint_next_web(painter, spider, end, distance < spider.web_range, ink);
            }
        }
    }

    fn new_map(&mut self, solids: &[SolidView], room: Vec2, map: &sim::Map) {
        let look = scenery(&map.look);
        self.walls = Walls::new(solids, room);
        self.lava = Lava::new(&map.lava, &self.walls);
        let tunnels = Tunnels::new(&map.tunnels, &self.walls);
        self.haze = Haze::new(room, &self.walls);
        self.backdrop = (look.backdrop)(room);
        let mut lamps = Lamp::under_platforms(&self.walls, &tunnels, room, look.lamps);
        lamps.extend(tunnels.lamps(look));
        self.map.clear();
        let ties = girders::hang(&self.walls, &tunnels, room);
        girders::paint(&ties, look.hangs_on, &mut self.map);
        tunnels.paint(&mut self.map, look);
        self.still_light.clear();
        for lamp in &lamps {
            lamp.paint_cone(&mut self.map, &self.walls);
            lamp.light().paint(&mut self.still_light, &self.walls, 0.25);
        }
        for light in self.lava.still_lights() {
            light.paint_point(&mut self.still_light, &self.walls);
        }
        self.walls.paint(&mut self.map, look.edges);
        self.splatter.new_map();
        self.map_version += 1;
    }

    /// Weapons that nobody holds. One in the air is a whole blade with its light,
    /// and spins. One on the ground is only its grip, with a little light that rises
    /// from it, so that it's easy to find and hides nothing.
    fn paint_items(&self, painter: &mut Painter, view: &View) {
        let time = view.frame as f32 / sim::FRAMES_PER_SECOND as f32;
        for (i, item) in view.items.iter().enumerate() {
            if item.holder.is_some() || item.gone {
                continue;
            }
            let Some(memory) = self.items.get(i) else { continue };
            let ink = self.swords.get(item.blade.sword).copied().unwrap_or(SWORDS[1].1);
            let flies = item.thrown_by.is_some() || item.called_by.is_some();
            // Whatever lies around still has two sparks rising from it, one after the
            // other, so that it's easy to find, like SpiderHeck's.
            let lies = !flies && item.velocity.length() < 4.0;
            let sparkle = |painter: &mut Painter, at: Vec2, ink: Ink| {
                for spark in 0..2 {
                    let age = (time * 0.8 + spark as f32 * 0.5 + i as f32 * 0.37).fract();
                    let at = at + Vec2::new(0.12 * (age * 9.0 + i as f32).sin(), 0.25 + age * 1.1);
                    painter.glow(at, 0.09, ink.mix(WHITE, 0.6).bright(1.4 * (1.0 - age)));
                }
            };
            if item.blade.kind == ItemKind::Grenade {
                if lies {
                    sparkle(painter, item.blade.handle.lerp(item.blade.tip, 0.5), grenade::GLOW);
                }
                grenade::paint(painter, &item.blade, 0.8);
                continue;
            }
            if item.blade.kind.is_gun() {
                painter.glow(
                    item.blade.handle.lerp(item.blade.tip, 0.4),
                    0.8,
                    gun::body(item.blade.kind).deep().bright(0.35),
                );
                gun::paint(painter, &item.blade, 0.8);
                if lies {
                    let at = item.blade.handle.lerp(item.blade.tip, 0.4);
                    sparkle(painter, at, gun::body(item.blade.kind));
                }
                continue;
            }
            if item.blade.kind == ItemKind::Spear {
                // A spear lies around whole, dimmed, since its shaft is what you see.
                let power = if flies { 1.0 } else { 0.7 };
                spear::paint_shaft(painter, &item.blade, power);
                memory.paint_glow(painter, &item.blade, spear::BLADE, power);
                memory.paint(painter, &item.blade, spear::BLADE.bright(power));
                if lies {
                    sparkle(painter, item.blade.handle.lerp(item.blade.tip, 0.5), spear::BLADE);
                }
                continue;
            }
            if flies || item.velocity.length() > 4.0 {
                memory.paint_glow(painter, &item.blade, ink, 1.0);
                memory.paint(painter, &item.blade, ink);
                continue;
            }
            let handle = item.blade.handle;
            painter.glow(handle, 0.55, ink.deep().bright(0.45));
            paint_grip(painter, &item.blade, ink, 1.0);
            sparkle(painter, handle, ink);
        }
    }

    fn remember(&mut self, view: &View, seconds: f32) {
        self.items.truncate(view.items.len());
        for (i, item) in view.items.iter().enumerate() {
            if self.items.len() <= i {
                self.items.push(Blade::new(i as u32 * 7919 + 13));
            }
            self.items[i].update(&item.blade, seconds);
        }
        self.memories.truncate(view.spiders.len());
        for (i, spider) in view.spiders.iter().enumerate() {
            if self.memories.len() <= i {
                let body = Body::new(spider, i as u32);
                let charge = Charge::default();
                self.memories.push(Memory {
                    body,
                    web: None,
                    web_age: 0.0,
                    charge,
                    power: 0.0,
                    quiet: BREATH,
                    longest: 0.0,
                    broken: false,
                });
            }
            let memory = &mut self.memories[i];
            memory.body.head = self.looks.head(owner(view, i));
            // Online, a knockout can turn out not to have happened.
            memory.broken &= spider.limp;
            if let (Some(anchor), None) = (memory.web, spider.web) {
                let ink = self.looks.colors(owner(view, i)).body.mix(WHITE, 0.45).bright(1.8);
                self.effects.loose_web(spider.at, anchor, ink);
            }
            memory.web_age = if memory.web == spider.web { memory.web_age + seconds } else { 0.0 };
            memory.web = spider.web;
            memory.body.update(spider, &self.walls, seconds);
            memory.charge.update(spider, seconds);
            memory.quiet += seconds;
            if !spider.limp {
                memory.longest = memory.longest.max(spider.blade.tip.distance(spider.at));
            }
            // It flares up at once and calms down slowly.
            let swing = (memory.body.tip_speed() - spider.velocity).length();
            let wanted = ((swing - SWING[0]) / (SWING[1] - SWING[0])).clamp(0.0, 1.0);
            let speed = if wanted > memory.power { 30.0 } else { 5.0 };
            memory.power += (wanted - memory.power) * (1.0 - (-speed * seconds).exp());
        }
    }

    /// Bodies and blades take the air along.
    fn stir(&mut self, view: &View, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        for (spider, memory) in view.spiders.iter().zip(&self.memories) {
            if spider.limp {
                continue;
            }
            self.haze.drag(spider.at, 1.1, spider.velocity, 0.35);
            let speed = memory.body.tip_speed().clamp_length_max(38.0);
            for (share, reach) in [(0.55, 0.8), (1.0, 1.0)] {
                let at = spider.blade.handle.lerp(spider.blade.tip, share);
                self.haze.drag(at, reach, speed * share * 0.7, 0.5);
            }
        }
    }

    /// Whoever is in lava throws sparks, and so does a blade that's dragged through it.
    fn sizzle(&mut self, view: &View, seconds: f32) {
        const APART: f32 = 0.035;
        self.sizzled += seconds;
        if self.sizzled < APART {
            return;
        }
        self.sizzled = 0.0;
        for spider in &view.spiders {
            if spider.burns {
                let at = spider.at - Vec2::Y * spider.radius;
                // Backwards and up, so that they don't fly along with the spider.
                let towards = Vec2::new(-spider.velocity.x.clamp(-8.0, 8.0) * 0.08, 0.9);
                let (ink, count) = (GLOW.mix(BLAZE, 0.4), if spider.limp { 1 } else { 3 });
                let speed = 8.0 + 0.25 * spider.velocity.length();
                let burst = Burst { at, ink, count, speed, towards, width: 0.05, life: 0.5 };
                self.effects.sparks.burst(burst, METAL);
            }
            let blade = &spider.blade;
            if let Some(at) = self.lava.dips(blade.handle, blade.tip).filter(|_| !spider.limp) {
                let (ink, towards) = (GLOW.mix(BLAZE, 0.7), Vec2::Y);
                let burst =
                    Burst { at, ink, count: 1, speed: 7.0, towards, width: 0.04, life: 0.35 };
                self.effects.sparks.burst(burst, METAL);
            }
        }
    }

    /// Everything that shines right now.
    fn shine(&self, painter: &mut Painter, view: &View) {
        painter.add(&self.still_light);
        for light in self.lava.lights() {
            light.paint_point(painter, &self.walls);
        }
        for light in self.effects.lights() {
            light.paint(painter, &self.walls, 0.35);
        }
        self.effects.sparks.shine(painter);
        for (i, spider) in view.spiders.iter().enumerate() {
            let colors = fighter_colors(
                &self.looks,
                &self.swords,
                owner(view, i),
                view.spiders[i].blade.sword,
            );
            let body = colors.body;
            if spider.limp {
                Light { at: spider.at, ink: body.bright(0.10), reach: 2.5 }.paint(
                    painter,
                    &self.walls,
                    0.2,
                );
                continue;
            }
            let (strong, reach) = BODY_SHINES;
            // Twice as deep, so that the body stands out from its own light, and twice as
            // even, because lime and cyan need less of it than the others.
            let ink = body.deep().deep().even().even().bright(strong);
            Light { at: spider.at, ink, reach }.paint(painter, &self.walls, 0.22);
            // The blade is a lamp along its whole length, so many small lights
            // in a row, and brighter while it swings.
            let blade = &spider.blade;
            let power = self.memories.get(i).map_or(0.0, |memory| memory.power);
            let (held, share) = held_light(blade, colors).unwrap_or((colors.blade, 0.0));
            let strong = share * 0.62 * (1.0 + 0.9 * power) * (1.0 + 0.6 * blade.charge);
            for at in self.blade_lamps(spider) {
                let ink = held.deep().even().bright(strong);
                Light { at, ink, reach: 6.5 + 1.5 * power }.paint_point(painter, &self.walls);
            }
            if let (Some(anchor), Some(memory)) = (spider.web, self.memories.get(i)) {
                self.shine_along_web(painter, spider.at, anchor, body, memory.web_age);
            }
        }
    }

    /// Places along a blade, and none of them inside a wall.
    fn blade_lamps(&self, spider: &SpiderView) -> impl Iterator<Item = Vec2> {
        let (at, blade) = (spider.at, &spider.blade);
        (0..BLADE_LAMPS).map(move |lamp| {
            let share = (lamp as f32 + 0.6) / BLADE_LAMPS as f32;
            let wanted = blade.handle.lerp(blade.tip, share);
            match self.walls.surface_around(wanted) {
                Some(_) => self.walls.until_wall(at, wanted),
                None => wanted,
            }
        })
    }

    /// Every blade fills the air next to it with its color, and more in a swing. Not right
    /// at the hand, so that nobody stands in their own light.
    fn blade_air(&self, view: &View) -> impl Iterator<Item = Light> {
        let armed = view.spiders.iter().enumerate().filter(|(_, spider)| !spider.limp);
        armed.flat_map(move |(i, spider)| {
            let power = self.memories.get(i).map_or(0.0, |memory| memory.power);
            let colors =
                fighter_colors(&self.looks, &self.swords, owner(view, i), spider.blade.sword);
            let (held, share) = held_light(&spider.blade, colors).unwrap_or((colors.blade, 0.0));
            let ink = held.deep().even().bright(share * (BLADE_FILLS[0] + BLADE_FILLS[1] * power));
            let lamps = self.blade_lamps(spider).skip(1);
            lamps.map(move |at| Light { at, ink, reach: BLADE_FLOODS })
        })
    }

    /// A web shines along its whole length, strongest where it sticks, and all of it
    /// flares up when it's fresh.
    fn shine_along_web(
        &self,
        painter: &mut Painter,
        from: Vec2,
        anchor: Vec2,
        body: Ink,
        age: f32,
    ) {
        let fresh = 1.0 + (1.0 - age / TREMBLE).max(0.0);
        let (strong, reach) = WEB_SHINES;
        let ink = body.deep().even().bright(strong * fresh);
        let back = from - anchor;
        let long = back.length();
        let way = back / long.max(1.0e-3);
        Light { at: anchor + way * 0.2, ink: ink.bright(1.6), reach: reach * 1.3 }.paint(
            painter,
            &self.walls,
            0.1,
        );
        // The same light on every meter, however many lamps it takes, or the web would
        // flicker while it gets shorter.
        let count = (long / WEB_LAMPS_APART).ceil();
        let ink = ink.bright(long / (count.max(1.0) * WEB_LAMPS_APART));
        for i in 1..count as u32 {
            let at = anchor + back * i as f32 / count;
            Light { at, ink, reach }.paint_point(painter, &self.walls);
        }
    }

    fn paint_web(
        &self,
        painter: &mut Painter,
        spider: &SpiderView,
        memory: &Memory,
        colors: Colors,
    ) {
        let Some(anchor) = spider.web else { return };
        let along = anchor - spider.at;
        let long = along.length();
        let across = Vec2::new(-along.y, along.x).normalize_or_zero();
        let age = memory.web_age;
        // It trembles after it sticks, and a bright spot runs along it.
        let calm = (1.0 - age / TREMBLE).max(0.0).powi(2);
        const PIECES: u32 = 28;
        let point = |i: u32, strand: f32| {
            let share = i as f32 / PIECES as f32;
            let loose = (share * std::f32::consts::PI).sin();
            let wave = (share * 11.0 - age * 60.0).sin() * 0.20 * calm * loose;
            // Two threads, twisted around each other.
            let twist =
                (share * long * 5.5 + strand * std::f32::consts::PI + age * 2.0).sin() * 0.026;
            spider.at + along * share + across * (wave + twist)
        };
        let ink = colors.body.mix(WHITE, 0.55);
        let light = |i: u32| {
            let share = i as f32 / PIECES as f32;
            let spot = 1.0 - (share - age / 0.16).abs() * 5.0;
            let glint = ((share * long * 1.3 - age * 9.0).sin() - 0.86).max(0.0) * 9.0;
            1.25 + 4.0 * spot.max(0.0) + glint
        };
        let glow = |i| (point(i, 0.0), 0.28, colors.body.bright(0.24 * light(i)));
        painter.ribbon(&(0..=PIECES).map(glow).collect::<Vec<_>>(), true);
        for strand in [0.0, 1.0f32] {
            // Thicker towards the wall.
            let thread = |i: u32| {
                let size = 0.022 + 0.024 * i as f32 / PIECES as f32;
                (point(i, strand), size, ink.bright(light(i)).light())
            };
            painter.ribbon(&(0..=PIECES).map(thread).collect::<Vec<_>>(), false);
        }
        // Where it sticks, it holds on with small threads of its own.
        let grown = (age / 0.07).min(1.0);
        let back = -along.normalize_or_zero();
        for (i, turn) in [-1.25, -0.8, -0.4, 0.4, 0.8, 1.25].into_iter().enumerate() {
            let way = towards(turn).rotate(back);
            let end = self.walls.nearest(anchor + way * (0.62 - 0.05 * i as f32) * grown);
            let end = end.unwrap_or(anchor);
            let start = anchor + back * 0.20;
            painter.taper(start, end, 0.035, 0.018, ink.bright(1.3).light());
        }
        painter.glow(anchor, 0.5, colors.body.bright(1.0));
        painter.circle(anchor + back * 0.04, 0.075, WHITE.bright(2.4));
    }

    fn paint_score(&self, painter: &mut Painter, scene: &Scene) {
        let scores: Vec<Score> = scene
            .view
            .players
            .iter()
            .enumerate()
            .map(|(i, player)| {
                let spider = player.spider.and_then(|i| scene.view.spiders.get(i));
                let standing = spider.is_some_and(|spider| !spider.limp);
                Score { ink: self.looks.colors(i).body, wins: player.wins, standing }
            })
            .collect();
        let (top, size) = top(&self.lens);
        let standing = scene.view.spiders.iter().filter(|spider| !spider.limp);
        let spiders: Vec<Vec2> = standing.map(|spider| spider.at).collect();
        paint_score(painter, top, size, &scores, scene.needed, scene.has_names, &spiders);
    }
}

/// Takes the light out of whatever is right behind a spider and its blade. In
/// the dark you don't notice it, and in front of an explosion it's what keeps
/// them easy to see.
fn paint_shade(painter: &mut Painter, spider: &SpiderView, flooded: f32) {
    // While a blow or an explosion fills the air with light, it takes more.
    let dark = Ink(0.0, 0.0, 0.0, 0.66 + 0.18 * flooded);
    // Its own light is brightest right there, so there's more to take away.
    let wide = 3.0 + 1.6 * flooded;
    painter.shade(spider.at, spider.radius * wide, Ink(0.0, 0.0, 0.0, 0.80 + 0.14 * flooded));
    let (from, to) = (spider.blade.handle, spider.blade.tip);
    let wide = 0.95;
    painter.ribbon_shade(&[
        (from, wide * 0.7, dark),
        (from.lerp(to, 0.5), wide, dark),
        (to, wide * 0.8, dark),
    ]);
}

/// Which player a spider belongs to.
fn owner(view: &View, spider: usize) -> usize {
    view.players.iter().position(|player| player.spider == Some(spider)).unwrap_or(spider)
}

/// The middle of the upper edge of the screen, and how big the screen is, in
/// meters. What's placed with this stays there while the camera moves.
fn top(lens: &Lens) -> (Vec2, Vec2) {
    let size = lens.size();
    (lens.center + Vec2::Y * size.y / 2.0, size)
}

/// A spider that holds its blade in another direction.
fn swung(spider: &SpiderView, turn: f32) -> SpiderView {
    let mut spider = spider.clone();
    let at = spider.at;
    for end in [&mut spider.blade.handle, &mut spider.blade.tip] {
        *end = at + towards(turn).rotate(*end - at);
    }
    spider
}

/// Whether anybody who's still standing is where these words are.
fn covers(words: &str, lens: &Lens, place: Vec2, spiders: &[SpiderView]) -> bool {
    let (top, size) = top(lens);
    let boxes = sign::boxes(words, size, place).into_iter();
    let mut boxes = boxes.map(|corners| corners.map(|corner| corner + top));
    boxes.any(|corners| spiders.iter().any(|spider| !spider.limp && is_behind(spider, corners)))
}

/// Whether a spider or its blade is where this box is. The box goes from its
/// lower left corner to its upper right one.
fn is_behind(spider: &SpiderView, [low, high]: [Vec2; 2]) -> bool {
    let near = |at: Vec2, reach: f32| at.distance(at.clamp(low, high)) < reach;
    let SpiderView { at, radius, blade, .. } = spider;
    // A look at every tenth of a blade is enough next to letters of that size.
    let on_blade = |i: i32| blade.handle.lerp(blade.tip, i as f32 / 10.0);
    near(*at, *radius) || (0..=10).any(|i| near(on_blade(i), blade.width / 2.0))
}

/// Whether this spider could touch the box with a sword that reaches so far.
fn is_in_reach(spider: &SpiderView, reach: f32, [low, high]: [Vec2; 2]) -> bool {
    spider.at.distance(spider.at.clamp(low, high)) < reach
}

/// The box of the note under words that stand here, if there is one.
fn note_box(scene: &Scene, lens: &Lens, words: Vec2) -> Vec<[Vec2; 2]> {
    if scene.note == Vec2::ZERO {
        return Vec::new();
    }
    let (upper, half) = (words + Vec2::Y * UNDER, scene.note.x / 2.0);
    let low = sign::from_top(upper + Vec2::new(-half, scene.note.y), lens.size());
    let high = sign::from_top(upper + Vec2::X * half, lens.size());
    vec![[low, high]]
}

/// Whether the round is decided.
fn is_over(view: &View) -> bool {
    matches!(view.phase, Phase::RoundOver { .. } | Phase::MatchOver { .. })
}

/// The light of what a spider holds, and how strong it is next to a sword's: a
/// blade is a lamp, a gun or a grenade glows only a little in its own color, and
/// empty hands give none. So the light of a sword that was dropped stays with it.
fn held_light(blade: &sim::BladeView, colors: Colors) -> Option<(Ink, f32)> {
    match (blade.armed, blade.kind) {
        (false, _) => None,
        (true, ItemKind::Sword) => Some((colors.blade, 1.0)),
        (true, ItemKind::Spear) => Some((spear::BLADE, 1.0)),
        (true, ItemKind::Pistol | ItemKind::Shotgun) => Some((gun::body(blade.kind), 0.25)),
        (true, ItemKind::Grenade) => Some((grenade::GLOW, 0.25)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::banner;
    use crate::files::{DataFolder, data_with_small_map};
    use crate::picks::{Picks, called};
    use harness::bots::Bot;
    use sim::{MatchConfig, Sim};

    /// Two spiders that stand somewhere, and what the drawing knows about them.
    fn stage() -> (Stage, View) {
        let data = DataFolder::find().unwrap().read().unwrap();
        let sim = Sim::new(&Picks::default().config(2, 1), &data).unwrap();
        let mut stage = Stage::default();
        stage.settle(&sim.view(), sim.room(), &data.camera);
        (stage, sim.view())
    }

    /// The first rule of the camera, in real fights: everybody who stands and
    /// their whole blade are in the picture, in every single one, also while it
    /// shakes. Only what's behind a wall of the room may be cut off.
    #[test]
    fn no_blade_ever_leaves_the_picture() {
        let data = DataFolder::find().unwrap().read().unwrap();
        for (players, seed, aspect, strip) in [
            (1, 1, 1.6, 0.064),
            (2, 2, 16.0 / 9.0, 0.0),
            (2, 3, 21.0 / 9.0, 0.064),
            (4, 4, 1.6, 0.128),
        ] {
            let mut sim = Sim::new(&Picks::default().config(players, seed), &data).unwrap();
            let (room, solids) = (sim.room(), sim.solids());
            let mut bots: Vec<Bot> = (0..players as u64).map(|i| Bot::new(seed * 10 + i)).collect();
            let mut stage = Stage { walls: Walls::new(&solids, room), ..Stage::default() };
            stage.lens.wants_free = strip;
            for _ in 0..60 * 25 {
                let view = sim.view();
                let inputs: Vec<_> = bots
                    .iter_mut()
                    .enumerate()
                    .map(|(i, bot)| bot.next(&view, &solids, i))
                    .collect();
                sim.step(&inputs);
                let view = sim.view();
                stage.react(sim.events(), &view, Looks::default());
                stage.remember(&view, 1.0 / 60.0);
                stage.look(&view, room, aspect, 1.0 / 60.0, &data.camera);

                let (shaken, turned) = stage.lens.shaken();
                let size = stage.lens.size();
                let low = Vec2::new(-size.x / 2.0, size.y * (stage.lens.free - 0.5));
                for spider in view.spiders.iter().filter(|spider| !spider.limp) {
                    for spot in [spider.at, spider.blade.tip] {
                        let place = towards(-turned).rotate(spot - stage.lens.center - shaken);
                        let is_in = place.cmpge(low) & place.cmple(size / 2.0);
                        let is_behind_a_wall = spot.abs().cmpgt(room / 2.0);
                        assert!(
                            (is_in | is_behind_a_wall).all(),
                            "frame {} of seed {seed}: {spot} is at {place} in {size}",
                            view.frame
                        );
                    }
                }
            }
        }
    }

    /// How long it takes to work out one picture, without the graphics card.
    /// `cargo test --release -p client picture_times -- --ignored --nocapture` prints it.
    #[test]
    #[ignore]
    fn picture_times() {
        let data = DataFolder::find().unwrap().read().unwrap();
        for map in data.maps.keys() {
            let config = MatchConfig { maps: vec![map.clone()], ..Picks::default().config(4, 3) };
            let mut sim = Sim::new(&config, &data).unwrap();
            let (room, solids) = (sim.room(), sim.solids());
            let mut bots: Vec<Bot> = (0..4).map(Bot::new).collect();
            let mut stage = Stage::default();
            let mut times = Vec::new();
            for _ in 0..60 * 20 {
                let view = sim.view();
                let bots = bots.iter_mut().enumerate();
                let inputs: Vec<_> = bots.map(|(i, bot)| bot.next(&view, &solids, i)).collect();
                sim.step(&inputs);
                let view = sim.view();
                stage.react(sim.events(), &view, Looks::default());
                let start = std::time::Instant::now();
                stage.paint(&scene(
                    &view,
                    &solids,
                    room,
                    sim.map(),
                    ("", &Looks::default()),
                    16.0 / 9.0,
                    &data,
                ));
                times.push(start.elapsed().as_secs_f32() * 1000.0);
            }
            times.sort_by(f32::total_cmp);
            let share = |share: f32| times[(times.len() as f32 * share) as usize];
            println!(
                "{map}, {} solids: {:.1} ms, and 1 in 100 takes {:.1}",
                solids.len(),
                share(0.5),
                share(0.99)
            );
        }
    }

    /// How wide the picture is in fights between bots, in body widths (0.6 meters),
    /// to compare with footage. `cargo test --release -p client camera_numbers --
    /// --ignored --nocapture` prints it.
    #[test]
    #[ignore]
    fn camera_numbers() {
        let data = DataFolder::find().unwrap().read().unwrap();
        for players in 2..=4 {
            let mut wide = Vec::new();
            let mut zoom = Vec::new();
            for seed in 1..=16 {
                let mut sim = Sim::new(&Picks::default().config(players, seed), &data).unwrap();
                let (room, solids) = (sim.room(), sim.solids());
                let mut bots: Vec<Bot> =
                    (0..players as u64).map(|i| Bot::new(seed * 10 + i)).collect();
                let mut stage = Stage::default();
                for _ in 0..60 * 60 {
                    let view = sim.view();
                    let bots = bots.iter_mut().enumerate();
                    let inputs: Vec<_> = bots.map(|(i, bot)| bot.next(&view, &solids, i)).collect();
                    sim.step(&inputs);
                    let view = sim.view();
                    stage.remember(&view, 1.0 / 60.0);
                    let before = stage.lens.wide;
                    stage.look(&view, room, 16.0 / 9.0, 1.0 / 60.0, &data.camera);
                    if view.phase == Phase::Fight {
                        wide.push(stage.lens.wide / 0.6);
                        zoom.push((stage.lens.wide / before).ln() * 6000.0);
                    }
                }
            }
            for numbers in [&mut wide, &mut zoom] {
                numbers.sort_by(f32::total_cmp);
            }
            let share =
                |numbers: &[f32], share: f32| numbers[(numbers.len() as f32 * share) as usize];
            println!(
                "{players} players: {:.0} to {:.0} bw wide, usually {:.0} to {:.0}, middle {:.0}. \
                 Zoom in {:.0} and out {:.0} percent per second",
                share(&wide, 0.0),
                share(&wide, 0.9999),
                share(&wide, 0.1),
                share(&wide, 0.9),
                share(&wide, 0.5),
                -share(&zoom, 0.01),
                share(&zoom, 0.99),
            );
        }
    }

    #[test]
    fn nothing_that_a_blade_does_draws_a_ring() {
        let (mut stage, view) = stage();
        let at = view.spiders[0].at + Vec2::Y;
        for event in [
            EventKind::Leapt { spider: 0, power: 1.0 },
            EventKind::Clash { spiders: [0, 1], at, speed: 90.0 },
            EventKind::Hit { by: 0, target: 1, at, speed: 50.0 },
            EventKind::KnockedOut { spider: 1, by: Some(0), burnt: false },
            EventKind::RoundOver { winner: Some(0) },
        ] {
            let sparks = stage.effects.sparks.count();
            stage.react_to(event, &view);
            assert_eq!(stage.effects.rings(), 0, "{event:?}");
            assert!(stage.effects.sparks.count() > sparks, "{event:?}");
        }
        // A web still shows where it sticks.
        stage.react_to(EventKind::WebStuck { spider: 0, at }, &view);
        assert_eq!(stage.effects.rings(), 1);
    }

    /// While the last knockout comes once more, the win waits with everything it has.
    #[test]
    fn a_stage_without_words_leaves_the_real_one_alone() {
        let (mut stage, view) = stage();
        stage.sign.update("Orange wins", Looks::default().colors(0), Entrance::default(), 0.0);
        stage.effects.fireworks(Looks::default().colors(0));
        let mut other = stage.without_words();
        assert!(stage.sign.stands_at().is_some() && other.sign.is_new("Orange wins"));
        let data = DataFolder::find().unwrap().read().unwrap();
        other.settle(&view, Vec2::new(36.0, 20.0), &data.camera);
        for _ in 0..600 {
            other.effects.set_off(&other.lens, 1.0 / 60.0);
            stage.effects.set_off(&stage.lens, 1.0 / 60.0);
        }
        assert_eq!((other.take_pops().len(), stage.take_pops().len()), (0, 14));
        // Whoever left meanwhile is simply gone.
        let mut later = view.clone();
        later.spiders[1].limp = true;
        stage.come_back(&later);
        assert_eq!([0, 1].map(|i| stage.memories[i].broken), [false, true]);
    }

    /// A whole match between bots, then its last seconds once more, and a replay of it: the
    /// same paint in the same places, and never any before its knockout.
    #[test]
    fn the_last_knockout_and_a_replay_show_the_paint_of_the_match() {
        let data = DataFolder::find().unwrap().read().unwrap();
        let config = MatchConfig { wins_needed: Some(2), ..Picks::default().config(3, 5) };
        let looks = Looks::of(&config.players);
        let mut sim = Sim::new(&config, &data).unwrap();
        let about = sim::About { origin: sim::Origin::here(), began: 0, names: vec!["".into(); 3] };
        let mut recorder = sim::Recorder::new(about, &config, &data).unwrap();
        let mut bots: Vec<Bot> = (0..3).map(Bot::new).collect();
        let mut stage = Stage::default();
        let show = |stage: &mut Stage, events: &[Event], sim: &Sim| {
            let (view, solids) = (sim.view(), sim.solids());
            stage.react(events, &view, looks.clone());
            stage.splash(events, &view, sim.map_place(), &looks);
            let scene = scene(&view, &solids, sim.room(), sim.map(), ("", &looks), 1.6, &data);
            stage.paint(&Scene { map_place: sim.map_place(), ..scene });
        };
        let (mut copy, mut last) = (sim.save(), 0);
        let (mut inputs_since, mut over) = (Vec::new(), 0);
        while over < 200 {
            if sim.frame().is_multiple_of(300) && over == 0 {
                (copy, inputs_since) = (sim.save(), Vec::new());
            }
            let (view, solids) = (sim.view(), sim.solids());
            let inputs: Vec<_> =
                bots.iter_mut().enumerate().map(|(i, bot)| bot.next(&view, &solids, i)).collect();
            sim.step(&inputs);
            recorder.add(&inputs, sim.hash());
            inputs_since.push(inputs);
            show(&mut stage, sim.events(), &sim);
            for event in sim.events() {
                if let EventKind::KnockedOut { .. } = event.kind {
                    last = event.frame;
                }
            }
            over += u32::from(matches!(sim.phase(), Phase::MatchOver { .. }));
        }
        recorder.finish();
        let all = stage.splatter.knocks().to_vec();
        let whole = stage.splatter.dried().corners.clone();
        assert!(all.len() > 2 && whole.len() > 500, "{} and {}", all.len(), whole.len());

        // Back to a moment before the last knockout, and on from there.
        let mut again = stage.without_words();
        sim.load(&copy);
        let early = |frame: u32| all.iter().filter(|(at, _)| *at <= frame).count();
        again.settle(&sim.view(), sim.room(), &data.camera);
        show(&mut again, &[], &sim);
        assert!(early(copy.frame()) < all.len());
        for inputs in &inputs_since {
            sim.step(inputs);
            show(&mut again, sim.events(), &sim);
            assert_eq!(again.splatter.knocks().len(), early(sim.frame()));
        }
        assert_eq!((again.splatter.knocks(), sim.frame() > last), (all.clone(), true));
        assert_eq!(again.splatter.dried().corners, whole);

        // The same from the file, straight to the end.
        let replay = sim::Replay::from_bytes(&recorder.take()).unwrap();
        let mut playback = sim::Playback::new(replay).unwrap();
        while !playback.look_ahead(600) {}
        let knocks = playback.knockouts().iter().map(|it| Knock {
            frame: it.frame,
            player: it.player,
            map: it.map,
            at: it.at,
            from: it.from,
            ink: looks.colors(it.player).body,
        });
        let mut watched = Stage::default();
        watched.splatter.follow(&knocks.collect::<Vec<_>>(), true);
        show(&mut watched, &[], &sim);
        assert_eq!(
            (watched.splatter.knocks(), watched.splatter.dried().corners.clone()),
            (all, whole)
        );
    }

    /// Online, somebody can go limp in a guess that turns out wrong. Only the event of a
    /// final knockout makes paint, and that one never comes too early (`net/src/events.rs`).
    #[test]
    fn a_limp_spider_alone_leaves_no_paint() {
        let (mut stage, mut view) = stage();
        let data = DataFolder::find().unwrap().read().unwrap();
        let sim = Sim::new(&Picks::default().config(2, 1), &data).unwrap();
        let (solids, looks) = (sim.solids(), Looks::default());
        for limp in [true, false] {
            view.spiders[1].limp = limp;
            for _ in 0..8 {
                let scene = scene(&view, &solids, sim.room(), sim.map(), ("", &looks), 1.6, &data);
                stage.paint(&scene);
            }
        }
        assert!(stage.splatter.knocks().is_empty());
    }

    #[test]
    fn locked_blades_throw_fewer_sparks_than_a_fresh_blow() {
        let (mut stage, view) = stage();
        let at = view.spiders[0].at + Vec2::Y;
        let mut clash = |pause: f32| {
            stage.memories.iter_mut().for_each(|memory| memory.quiet = pause);
            let before = stage.effects.sparks.count();
            stage.react_to(EventKind::Clash { spiders: [0, 1], at, speed: 20.0 }, &view);
            stage.effects.sparks.count() - before
        };
        let (fresh, locked) = (clash(2.0), clash(8.0 / 60.0));
        assert!((40..=90).contains(&fresh) && locked < fresh * 3 / 4, "{fresh} and {locked}");
    }

    #[test]
    fn a_spider_that_sees_a_flash_lights_up_and_one_behind_a_wall_does_not() {
        let half_size = Vec2::new(0.5, 3.0);
        let wall = SolidView { at: Vec2::ZERO, half_size, right: Vec2::X };
        let walls = Walls::new(&[wall], Vec2::splat(20.0));
        let mut effects = Effects::default();
        effects.flash(Vec2::new(-3.0, 0.0), HOT.bright(6.0), 12.0, 0.2);
        assert!(effects.falls_on(Vec2::new(-5.0, 0.0), &walls) > 0.5);
        assert_eq!(effects.falls_on(Vec2::new(3.0, 0.0), &walls), 0.0);
        effects.dimmed = 1.0;
        assert_eq!(effects.falls_on(Vec2::new(-5.0, 0.0), &walls), 0.0);
        assert_eq!(effects.lights().count(), 0);
    }

    #[test]
    fn an_explosion_fills_the_air_up_to_the_walls_and_only_as_much_as_people_want() {
        let half_size = Vec2::new(0.5, 3.0);
        let wall = SolidView { at: Vec2::ZERO, half_size, right: Vec2::X };
        let walls = Walls::new(&[wall], Vec2::splat(20.0));
        let mut effects = Effects::default();
        effects.flood(Vec2::new(-3.0, 0.0), HOT, 12.0, 0.4, Ink(1.0, 0.5, 0.0, 1.0));
        let filled = |effects: &Effects, x: f32| {
            effects.floods().map(|flood| flood.fills(Vec2::new(x, 0.0), &walls)).sum::<f32>()
        };
        assert!(filled(&effects, -5.0) > 0.5 && filled(&effects, -5.0) > filled(&effects, -8.0));
        assert_eq!(filled(&effects, 3.0), 0.0);
        effects.dimmed = 0.6;
        assert!((0.2..0.4).contains(&filled(&effects, -5.0)));
        effects.dimmed = 1.0;
        assert_eq!(filled(&effects, -5.0), 0.0);
    }

    #[test]
    fn locked_blades_hardly_fill_the_air() {
        let (mut stage, view) = stage();
        let at = view.spiders[0].at + Vec2::Y;
        let mut clash = |pause: f32| {
            stage.memories.iter_mut().for_each(|memory| memory.quiet = pause);
            stage.react_to(EventKind::Clash { spiders: [0, 1], at, speed: 20.0 }, &view);
            stage.effects.floods().last().unwrap().ink.0
        };
        let (fresh, locked) = (clash(2.0), clash(8.0 / 60.0));
        // Seven times a second, so nobody may notice it.
        assert!(fresh > 0.4 && locked < 0.05 * fresh, "{fresh} and {locked}");
    }

    /// In how many pictures of a real match the words after a win cover the winner
    /// or the winner's blade: all pictures with words, those where they would if
    /// they always stood at the top, and those where they do. The last number is
    /// how many wins that were. `restless` winners go on jumping and swinging.
    fn covered(
        map: &str,
        players: usize,
        seed: u64,
        aspect: f32,
        restless: bool,
        seconds: u32,
    ) -> [u32; 4] {
        let data = data_with_small_map();
        let config =
            MatchConfig { maps: vec![map.into()], ..Picks::default().config(players, seed) };
        let mut sim = Sim::new(&config, &data).unwrap();
        let (room, solids) = (sim.room(), sim.solids());
        let mut bots: Vec<Bot> = (0..players as u64).map(|i| Bot::new(seed * 10 + i)).collect();
        let mut stage = Stage { walls: Walls::new(&solids, room), ..Stage::default() };
        let mut count = [0; 4];
        for _ in 0..60 * seconds {
            let view = sim.view();
            let mut inputs: Vec<_> =
                bots.iter_mut().enumerate().map(|(i, bot)| bot.next(&view, &solids, i)).collect();
            if is_over(&view) && !restless {
                inputs.iter_mut().for_each(|input| input.buttons = 0);
            }
            sim.step(&inputs);
            let view = sim.view();
            stage.react(sim.events(), &view, Looks::default());
            stage.remember(&view, 1.0 / 60.0);
            stage.look(&view, room, aspect, 1.0 / 60.0, &data.camera);
            let (words, winner) = match view.phase {
                Phase::RoundOver { frames_left: 0..=crate::LEAVE_EARLY, .. } => ("", None),
                Phase::RoundOver { winner: Some(winner), .. } => ("Orange wins", Some(winner)),
                Phase::MatchOver { winner } => ("Orange wins\nthe match", Some(winner)),
                _ => ("", None),
            };
            let was_new = stage.sign.is_new(words);
            stage.announce(&scene(
                &view,
                &solids,
                room,
                sim.map(),
                (words, &Looks::default()),
                aspect,
                &data,
            ));
            count[3] += was_new as u32;
            let spider = winner.and_then(|winner| view.players[winner].spider);
            let Some(spider) = spider.map(|i| &view.spiders[i]) else { continue };
            let Some(down) = stage.sign.stands_at() else { continue };
            let covers =
                |place| covers(words, &stage.lens, place, std::slice::from_ref(spider)) as u32;
            count[0] += 1;
            count[1] += covers(PLACES[0]);
            count[2] += covers(down);
        }
        count
    }

    /// Over 124 matches of 40 seconds each, they would cover the winner in 18% of the
    /// pictures if they always stood at the top, and they do in 4%. With restless
    /// winners it's 19% and 5%. In 20 matches it can be 7%, by chance alone, and in 4
    /// even 10%, so fewer than 20 don't say much.
    ///
    /// Those numbers are from the small map. On the big one a winner is seldom under
    /// the words at all, about 4% at the top, so there's less to win by moving them.
    #[test]
    fn words_after_a_win_rarely_cover_the_winner() {
        for (map, restless) in [
            ("first", false),
            ("first", true),
            ("bridge", false),
            ("bridge", true),
            ("switchback", false),
        ] {
            let matches = (0..5u64).flat_map(|round| {
                [(2, 1, 16.0 / 9.0), (3, 2, 1.6), (4, 3, 16.0 / 9.0), (2, 4, 21.0 / 9.0)]
                    .map(|(players, seed, aspect)| (players, seed + 4 * round, aspect))
            });
            let matches: Vec<_> = matches
                .map(|(players, seed, aspect)| {
                    std::thread::spawn(move || covered(map, players, seed, aspect, restless, 40))
                })
                .collect();
            let mut all = [0; 4];
            for one in matches {
                all.iter_mut().zip(one.join().unwrap()).for_each(|(all, one)| *all += one);
            }
            let [pictures, before, now, wins] = all;
            println!(
                "{map}: {wins} wins, {pictures} pictures, covered in {before} before and {now} now"
            );
            // The bots lose sight of each other behind the long decks.
            let enough = if map == "switchback" { 12 } else { 40 };
            let is_worth_it = if map == "first" { now * 2 < before } else { now <= before };
            assert!(wins > enough && now * 10 < pictures && is_worth_it, "{map}: {all:?}");
        }
    }

    /// Every seat, one line and two, every shape of window: whoever wins under the
    /// ceiling is never where the words are, whatever the camera does meanwhile.
    /// Only a blade that hangs straight down leaves no free place at all.
    #[test]
    fn words_leave_the_ceiling_to_a_winner_who_hangs_there() {
        let data = DataFolder::find().unwrap().read().unwrap();
        let sim = Sim::new(&Picks::default().config(4, 1), &data).unwrap();
        let (room, solids) = (sim.room(), sim.solids());
        let ceiling = room.y / 2.0 - 0.6;
        for seat in 0..4 {
            for (x, words) in [(-12.0, "Orange wins"), (5.0, "Orange wins\nthe match")] {
                for (way, high, place) in
                    [(Vec2::NEG_X, ceiling, PLACES[1]), (Vec2::X, -ceiling, PLACES[0])]
                {
                    for aspect in [16.0 / 9.0, 1.6, 21.0 / 9.0] {
                        let mut view = sim.view();
                        view.phase = Phase::RoundOver { winner: Some(seat), frames_left: 100 };
                        let at = Vec2::new(x, high);
                        for (i, spider) in view.spiders.iter_mut().enumerate() {
                            spider.limp = view.players[seat].spider != Some(i);
                            if !spider.limp {
                                (spider.at, spider.velocity) = (at, Vec2::ZERO);
                                spider.grip = Some((at + Vec2::Y * high.signum() * 0.5, -Vec2::Y));
                                spider.blade.handle = at + way * 1.4;
                                spider.blade.tip = at + way * 5.2;
                            }
                        }
                        let walls = Walls::new(&solids, room);
                        let mut stage = Stage { walls, ..Stage::default() };
                        let looks = Looks::default();
                        for picture in 0..150 {
                            stage.remember(&view, 1.0 / 60.0);
                            stage.look(&view, room, aspect, 1.0 / 60.0, &data.camera);
                            stage.announce(&scene(
                                &view,
                                &solids,
                                room,
                                sim.map(),
                                (words, &looks),
                                aspect,
                                &data,
                            ));
                            let Some(down) = stage.sign.stands_at() else { continue };
                            assert_eq!(down, place, "seat {seat} at {at} in picture {picture}");
                            assert!(
                                !covers(words, &stage.lens, down, &view.spiders),
                                "{seat} {at}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Starts of a round where the words before it or the note under them are in the
    /// way of a spider or a blade in any picture, and those where a sword could reach
    /// them if its owner pointed it there. First as it would be if they always stood at
    /// `HOME`, and then as it is. `mods` are the modifiers, and all of them are strong.
    fn in_the_way(
        map: &str,
        players: usize,
        mods: &[&str],
        seeds: std::ops::Range<u64>,
    ) -> [[u32; 2]; 2] {
        let data = DataFolder::find().unwrap().read().unwrap();
        let level = sim::Level::Strong;
        let pick = |name: &&str| sim::ModifierPick { modifier: name.to_string(), level };
        let names: Vec<String> =
            mods.iter().map(|name| called(&data.modifiers[*name].name, level)).collect();
        let mut counts = [[0; 2]; 2];
        for seed in seeds {
            let aspect = [16.0 / 9.0, 1.6, 21.0 / 9.0][seed as usize % 3];
            // Every sword is in every seat once.
            let sword =
                |seat: usize| ["short", "regular", "long"][(seat + seed as usize) % 3].into();
            let picks = Picks {
                maps: vec![map.into()],
                swords: (0..players).map(sword).collect(),
                modifiers: mods.iter().map(pick).collect(),
                ..Picks::default()
            };
            let mut sim = Sim::new(&picks.config(players, seed), &data).unwrap();
            let (room, solids) = (sim.room(), sim.solids());
            let mut bots: Vec<Bot> = (0..players as u64).map(|i| Bot::new(seed * 10 + i)).collect();
            let mut stage = Stage { walls: Walls::new(&solids, room), ..Stage::default() };
            let mut found = [[false; 2]; 2];
            for _ in 0..BEFORE + 45 {
                let view = sim.view();
                let bots = bots.iter_mut().enumerate();
                let inputs: Vec<_> = bots.map(|(i, bot)| bot.next(&view, &solids, i)).collect();
                sim.step(&inputs);
                let view = sim.view();
                stage.react(sim.events(), &view, Looks::default());
                stage.remember(&view, 1.0 / 60.0);
                stage.look(&view, room, aspect, 1.0 / 60.0, &data.camera);
                let waits = matches!(view.phase, Phase::GetReady { .. });
                let words = if waits { "Round 1" } else { "" };
                let looks = Looks::default();
                let scene = scene(&view, &solids, room, sim.map(), (words, &looks), aspect, &data);
                let scene = Scene { note: banner::share(&names, aspect), ..scene };
                stage.announce(&scene);
                let stands = stage.sign.stands_at();
                for (place, note, which) in
                    [(stands.map(|_| HOME), Some(HOME), 0), (stands, stage.note, 1)]
                {
                    let words = place.map(|at| sign::boxes("Round 1", stage.lens.size(), at));
                    let note = note.map(|at| note_box(&scene, &stage.lens, at));
                    for corners in words.into_iter().chain(note).flatten() {
                        let corners = corners.map(|corner| corner + top(&stage.lens).0);
                        for (spider, memory) in view.spiders.iter().zip(&stage.memories) {
                            found[which][0] |= is_behind(spider, corners);
                            found[which][1] |= is_in_reach(spider, memory.longest, corners);
                        }
                    }
                }
            }
            for (counts, found) in counts.iter_mut().zip(found) {
                counts.iter_mut().zip(found).for_each(|(count, was)| *count += u32::from(was));
            }
        }
        counts
    }

    /// Over 180 starts without modifiers, a spider or a blade was in front of them in 97
    /// when they always stood at `HOME`, and now it's in 3, for a moment when they already
    /// break up and the fight is on. With all modifiers at once, giant swords among them,
    /// it's 154 and 15, because with four players there isn't always a free place.
    #[test]
    fn words_before_a_round_are_in_nobodys_way() {
        const STARTS: u32 = 30;
        const ALL: [&str; 5] = ["dust", "grasshopper", "live_wire", "overgrown", "shockwave"];
        for (mods, share) in [(&ALL[..0], 0.05), (&ALL[..], 0.15)] {
            let cases = ["bridge", "switchback"].map(|map| (2..=4).map(move |i| (map, i)));
            let counts: Vec<_> = cases
                .into_iter()
                .flatten()
                .map(|(map, players)| {
                    let count = move || in_the_way(map, players, mods, 0..STARTS as u64);
                    (map, players, std::thread::spawn(count))
                })
                .collect();
            let (mut starts, mut all) = (0, [0; 2]);
            for (map, players, count) in counts {
                let [before, now] = count.join().unwrap();
                println!(
                    "{map}, {players} players, {} modifiers, {STARTS} starts: covered in {} \
                     before and {} now, in reach in {} and {}",
                    mods.len(),
                    before[0],
                    now[0],
                    before[1],
                    now[1]
                );
                starts += STARTS;
                all = [all[0] + before[0], all[1] + now[0]];
            }
            let [before, now] = all;
            assert!(before * 3 > starts, "the measuring finds nothing: {before} of {starts}");
            assert!(now as f32 <= share * starts as f32, "{now} of {starts}");
        }
    }

    fn scene<'a>(
        view: &'a View,
        solids: &'a [SolidView],
        room: Vec2,
        map: &'a sim::Map,
        (words, looks): (&'a str, &'a Looks),
        aspect: f32,
        data: &'a sim::GameData,
    ) -> Scene<'a> {
        Scene {
            view,
            solids,
            room,
            map,
            map_place: 0,
            next_webs: &[],
            pointers: &[],
            looks,
            swords: &[],
            words: (words, looks.colors(0)),
            note: Vec2::ZERO,
            needed: 7,
            has_names: false,
            aspect,
            camera: &data.camera,
            aim: &data.aim,
            paint: &data.paint,
            closeup: None,
            seconds: 1.0 / 60.0,
            real_seconds: 1.0 / 60.0,
            hide_fighters: false,
            comfort: Comfort::default(),
        }
    }
}
