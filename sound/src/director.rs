//! Decides what a moment in a match sounds like.
//!
//! It gets what the drawing gets: what just happened, and where everyone is. An
//! event is only reported once, also when a frame is played again online, so no
//! sound comes twice.

use crate::bank::{SEATS, Sound, Sword};
use crate::mixer::{Motion, Order, Play};
use crate::synth::Noise;
use sim::{Event, EventKind, Phase, SpiderView, Vec2, View};

/// What the camera shows from left to right, in meters.
#[derive(Copy, Clone, Debug)]
pub struct Ears {
    pub middle: f32,
    pub half: f32,
}

impl Ears {
    /// Never all the way to one side: that's tiring with headphones.
    fn side(&self, x: f32) -> f32 {
        (0.75 * (x - self.middle) / self.half.max(1.0)).clamp(-0.75, 0.75)
    }
}

/// Blades that touch again within this many frames are still at it.
const LOCKED: u32 = 21;
/// So many bubbles rise in every second, all pools together, and this is how much
/// softer they are for each meter to the nearest spider, in decibels.
const BUBBLES: f32 = 3.0;
const FURTHER: f32 = 0.7;
/// Slower landings make no sound. Spiders step on and off edges all the time.
const SOFTEST_LANDING: f32 = 5.0;

#[derive(Default)]
struct Memory {
    /// The frame in which its leap was full last time.
    full_at: Option<u32>,
    /// Where the tip was, seen from the body.
    tip: Vec2,
    last_clash: Option<u32>,
}

pub struct Director {
    memories: Vec<Memory>,
    phase: Option<Phase>,
    round: u32,
    frame: u32,
    /// The last rounds that were counted in and that began. Online, the frames of
    /// that moment can be played again.
    counted: u32,
    begun: u32,
    dice: Noise,
}

impl Default for Director {
    fn default() -> Self {
        Director {
            memories: Vec::new(),
            phase: None,
            round: 0,
            frame: 0,
            counted: 0,
            begun: 0,
            dice: Noise::new(3),
        }
    }
}

/// Where a value lies between two others, from 0 to 1.
fn between(value: f32, least: f32, most: f32) -> f32 {
    ((value - least) / (most - least)).clamp(0.0, 1.0)
}

impl Director {
    /// Everything that's new since the last call. `swords` are the names from the
    /// feel file, by player.
    pub fn hear(
        &mut self,
        events: &[Event],
        view: &View,
        swords: &[String],
        ears: Ears,
    ) -> Vec<Order> {
        let mut orders = Vec::new();
        if view.round != self.round || self.memories.len() != view.spiders.len() {
            self.round = view.round;
            self.memories = view.spiders.iter().map(|_| Memory::default()).collect();
            for (memory, spider) in self.memories.iter_mut().zip(&view.spiders) {
                memory.tip = spider.blade.tip - spider.at;
            }
            self.frame = view.frame;
        }
        for event in events {
            let plays = self.plays(event, events, view, swords, ears);
            orders.extend(plays.into_iter().map(Order::Play));
        }
        orders.extend(self.count_down(view).map(|sound| Order::Play(Play::new(sound))));
        self.listen_to_motion(view, swords, ears, &mut orders);
        self.frame = view.frame;
        orders
    }

    /// Two low notes while everybody waits, and a high one when it begins.
    fn count_down(&mut self, view: &View) -> Option<Sound> {
        match (self.phase.replace(view.phase)?, view.phase) {
            (Phase::GetReady { frames_left: before }, Phase::GetReady { frames_left })
                if before > 30 && frames_left <= 30 && self.counted != view.round =>
            {
                self.counted = view.round;
                Some(Sound::Ready)
            }
            (Phase::GetReady { .. }, Phase::Fight) if self.begun != view.round => {
                self.begun = view.round;
                Some(Sound::Go)
            }
            _ => None,
        }
    }

    fn listen_to_motion(
        &mut self,
        view: &View,
        swords: &[String],
        ears: Ears,
        orders: &mut Vec<Order>,
    ) {
        // Between two frames nothing has moved, so everything goes on as it was.
        let frames = view.frame.saturating_sub(self.frame);
        if frames == 0 {
            return;
        }
        orders.extend(self.bubble(view, frames, ears).map(Order::Play));
        for (i, (memory, spider)) in self.memories.iter_mut().zip(&view.spiders).enumerate() {
            let tip = spider.blade.tip - spider.at;
            let moved = (tip - std::mem::replace(&mut memory.tip, tip)).length();
            let sword = sword(view, swords, i);
            let mut motion = Motion { sword, side: ears.side(spider.at.x), ..Motion::default() };
            if !spider.limp {
                // How fast the tip goes around, not how fast it's carried along.
                let speed = moved * sim::FRAMES_PER_SECOND as f32 / frames as f32;
                motion.swing = between(speed, 18.0, 110.0);
                motion.rush = between(spider.velocity.length(), 13.0, 44.0);
                motion.charge = spider.blade.charge;
            }
            if motion.charge >= 0.999 {
                // Once, and not again when a frame is corrected online.
                let last = memory.full_at.replace(view.frame);
                if last.is_none_or(|last| view.frame.abs_diff(last) > LOCKED) {
                    let play = Play { side: motion.side, ..Play::new(Sound::Charged) };
                    orders.push(Order::Play(play));
                }
            }
            orders.push(Order::Move(i, motion));
        }
    }

    /// Lava is always busy, but you only hear it well when it's near a spider.
    fn bubble(&mut self, view: &View, frames: u32, ears: Ears) -> Option<Play> {
        let share = BUBBLES * frames.min(10) as f32 / sim::FRAMES_PER_SECOND as f32;
        let whole: f32 = view.lava.iter().map(|pool| pool.size.x).sum();
        if whole <= 0.0 || self.dice.share() > share {
            return None;
        }
        // Any place on the surface, so more of them in the bigger pools.
        let mut place = self.dice.share() * whole;
        let pool = view.lava.iter().find(|pool| {
            place -= pool.size.x;
            place <= 0.0
        });
        let pool = pool.or(view.lava.last())?;
        let x = pool.at.x + pool.size.x / 2.0 + place.clamp(-pool.size.x, 0.0);
        let at = Vec2::new(x, pool.at.y + pool.size.y / 2.0);
        let spiders = view.spiders.iter().filter(|spider| !spider.limp);
        let far = spiders.map(|spider| spider.at.distance(at)).fold(40.0, f32::min);
        let (twin, higher) = ((self.dice.share() * 1000.0) as u32, 2.5 * self.dice.value());
        let gain = -FURTHER * (far - 3.0).max(0.0) - 6.0 * self.dice.share();
        Some(Play { side: ears.side(x), gain, twin, higher, ..Play::new(Sound::Bubble) })
    }

    /// What one event sounds like.
    fn plays(
        &mut self,
        event: &Event,
        all: &[Event],
        view: &View,
        swords: &[String],
        ears: Ears,
    ) -> Vec<Play> {
        let twin = (self.dice.share() * 1000.0) as u32;
        let new = |sound: Sound| Play { twin, ..Play::new(sound) };
        // A little higher or lower each time, but only what isn't a note.
        let bent = 0.6 * self.dice.value();
        let loose = |sound: Sound| Play { higher: bent, ..new(sound) };
        let spider = |i: usize| view.spiders.get(i);
        let side_of = |i: usize| spider(i).map_or(0.0, |spider| ears.side(spider.at.x));
        match event.kind {
            EventKind::RoundStarted { .. } => vec![new(Sound::Ready)],
            EventKind::Jumped { spider } => {
                vec![Play { side: side_of(spider), ..loose(Sound::Jump) }]
            }
            EventKind::Leapt { spider, power } => {
                let (hard, gain) = (power, -10.0 * (1.0 - power));
                vec![Play { hard, gain, side: side_of(spider), ..new(Sound::Leap) }]
            }
            EventKind::Landed { spider, speed } if speed > SOFTEST_LANDING => {
                let hard = between(speed, SOFTEST_LANDING, 38.0);
                let gain = -13.0 * (1.0 - hard);
                vec![Play { hard, gain, side: side_of(spider), ..loose(Sound::Land) }]
            }
            EventKind::WebStuck { spider: i, at } => {
                let long = spider(i).map_or(10.0, |spider| spider.at.distance(at));
                let hard = 1.0 - between(long, 3.0, 28.0);
                let higher = SEATS[player_of(view, i) % SEATS.len()];
                vec![Play { hard, higher, side: side_of(i), ..new(Sound::WebSticks) }]
            }
            EventKind::WebMissed { spider, .. } => {
                vec![Play { side: side_of(spider), ..loose(Sound::WebMisses) }]
            }
            EventKind::WebReleased { spider: i } if !is_busy(all, event.frame, i) => {
                let higher = SEATS[player_of(view, i) % SEATS.len()];
                vec![Play { higher, side: side_of(i), ..new(Sound::WebLetsGo) }]
            }
            EventKind::Clash { spiders: pair, at, speed } => {
                let mut is_locked = false;
                for i in pair {
                    if let Some(memory) = self.memories.get_mut(i) {
                        let last = memory.last_clash.replace(event.frame);
                        is_locked |= last.is_some_and(|it| event.frame.abs_diff(it) <= LOCKED);
                    }
                }
                let side = ears.side(at.x);
                let hard = (speed / 150.0).min(1.0).powf(0.6);
                let gain = -11.0 * (1.0 - hard);
                if is_locked {
                    let gain = gain * 0.5 - 7.0;
                    return vec![
                        Play { side, gain: gain * 0.5, ..loose(Sound::Scrape) },
                        Play { side, hard: hard * 0.5, gain, ..loose(Sound::Clash) },
                    ];
                }
                // Two swords of one kind ring as one, or they'd be twice as loud.
                let mut kinds = pair.map(|i| sword(view, swords, i)).to_vec();
                kinds.dedup();
                let blow = Play { side, hard, gain, ..loose(Sound::Clash) };
                let ring = |kind| Play { side, hard, gain, ..new(Sound::Ring(kind)) };
                std::iter::once(blow).chain(kinds.into_iter().map(ring)).collect()
            }
            EventKind::Hit { at, .. } => {
                vec![Play { side: ears.side(at.x), ..loose(Sound::Hit) }]
            }
            EventKind::TouchedLava { at, speed, .. } => {
                let gain = -7.0 * (1.0 - between(speed, 4.0, 30.0));
                vec![Play { side: ears.side(at.x), gain, ..loose(Sound::Hiss) }]
            }
            EventKind::KnockedOut { spider, by, burnt } => {
                let sound = match by {
                    _ if burnt => Sound::Burnt,
                    Some(_) => Sound::Knockout,
                    None => Sound::FallsOut,
                };
                // The blow comes first and the boom right behind it, or the boom
                // swallows the blow. It fills the room, so it stays closer to the
                // middle.
                let wait = if by.is_some() { 0.05 } else { 0.0 };
                vec![Play { wait, side: side_of(spider) * 0.5, ..new(sound) }]
            }
            // First the knockout, and then who won. The words wait that long too.
            EventKind::RoundOver { winner } => {
                let ends = |event: &Event| matches!(event.kind, EventKind::MatchOver { .. });
                match winner {
                    _ if all.iter().any(ends) => vec![],
                    Some(_) => vec![Play { wait: 0.45, ..new(Sound::RoundWon) }],
                    None => vec![Play { wait: 0.45, ..new(Sound::NobodyWins) }],
                }
            }
            EventKind::MatchOver { .. } => vec![Play { wait: 0.45, ..new(Sound::MatchWon) }],
            _ => vec![],
        }
    }
}

fn player_of(view: &View, spider: usize) -> usize {
    view.players.iter().position(|player| player.spider == Some(spider)).unwrap_or(spider)
}

fn sword(view: &View, swords: &[String], spider: usize) -> Sword {
    Sword::named(swords.get(player_of(view, spider)).map_or("", String::as_str))
}

/// Whether something else already tells you that this spider let go of its web.
fn is_busy(events: &[Event], frame: u32, me: usize) -> bool {
    events.iter().filter(|event| event.frame == frame).any(|event| {
        matches!(event.kind,
            EventKind::Landed { spider, speed } if spider == me && speed > SOFTEST_LANDING)
            || matches!(event.kind, EventKind::WebStuck { spider, .. } if spider == me)
            || matches!(event.kind, EventKind::KnockedOut { spider, .. } if spider == me)
    })
}

/// Everyone who's still in the fight, for whoever has no camera to ask.
pub fn ears_without_camera(spiders: &[SpiderView]) -> Ears {
    let all = || spiders.iter().filter(|spider| !spider.limp).map(|spider| spider.at.x);
    let (least, most) = (all().fold(f32::MAX, f32::min), all().fold(f32::MIN, f32::max));
    if least > most {
        return Ears { middle: 0.0, half: 20.0 };
    }
    Ears { middle: (least + most) / 2.0, half: ((most - least) / 2.0 + 6.0).max(12.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness::{bots::Bot, data};
    use sim::{MatchConfig, Mode, PlayerSetup, Sim};
    use std::path::Path;

    const EARS: Ears = Ears { middle: 0.0, half: 20.0 };

    fn fight(frames: usize, mut then: impl FnMut(&Sim)) {
        let data = data::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../data"))).unwrap();
        let player = |sword: &&str| PlayerSetup { spider: data::spider_with(sword) };
        let players = ["short", "regular", "long"].iter().map(player).collect();
        let map = data::MAP.into();
        let mut sim =
            Sim::new(&MatchConfig { seed: 7, mode: Mode::Versus, map, players }, &data).unwrap();
        let mut bots: Vec<Bot> = (1..=3).map(Bot::new).collect();
        let solids = sim.solids();
        for _ in 0..frames {
            let view = sim.view();
            let inputs = bots.iter_mut().enumerate().map(|(i, bot)| bot.next(&view, &solids, i));
            sim.step(&inputs.collect::<Vec<_>>());
            then(&sim);
        }
    }

    fn plays(orders: Vec<Order>) -> Vec<Play> {
        let play = |order| if let Order::Play(play) = order { Some(play) } else { None };
        orders.into_iter().filter_map(play).collect()
    }

    /// On a fast screen, several pictures show the same frame. They add nothing.
    #[test]
    fn more_pictures_make_no_more_sounds() {
        let (mut slow, mut fast) = (Director::default(), Director::default());
        let mut count = 0;
        fight(900, |sim| {
            let hear = |director: &mut Director, events| {
                director.hear(events, &sim.view(), sim.swords(), EARS)
            };
            let once = hear(&mut slow, sim.events());
            assert_eq!(hear(&mut fast, sim.events()), once);
            assert_eq!(hear(&mut fast, &[]), vec![]);
            count += plays(once).len();
        });
        assert!(count > 40, "only {count} sounds");
    }

    #[test]
    fn harder_is_louder() {
        fight(1, |sim| {
            let view = sim.view();
            let mut last = f32::MIN;
            for speed in [10.0, 30.0, 80.0, 200.0] {
                let kind = EventKind::Clash { spiders: [0, 1], at: Vec2::ZERO, speed };
                let event = Event { frame: 1, number: 0, kind };
                let mut director = Director::default();
                let all = plays(director.hear(&[event], &view, sim.swords(), EARS));
                // The blow, and each of the two swords.
                let sounds: Vec<Sound> = all.iter().map(|play| play.sound).collect();
                let rings = [Sword::Short, Sword::Regular].map(Sound::Ring);
                assert_eq!(sounds, [Sound::Clash, rings[0], rings[1]]);
                assert!(all[0].gain > last && all[0].gain <= 0.0);
                last = all[0].gain;
            }
        });
    }

    /// Lava bubbles all the time, but only near a spider you hear it well.
    #[test]
    fn lava_is_louder_when_somebody_is_near() {
        let mut views = Vec::new();
        fight(240, |sim| views.push(sim.view()));
        let loudest = |high: f32| {
            let mut director = Director::default();
            let mut all = Vec::new();
            for view in &views {
                let mut view = view.clone();
                let middle = view.spiders[0].at;
                view.lava.truncate(1);
                view.lava[0].at = middle - Vec2::Y * (high + view.lava[0].size.y / 2.0);
                view.lava[0].size.x = 2.0;
                all.extend(plays(director.hear(&[], &view, &[], EARS)));
            }
            let bubbles = all.iter().filter(|play| play.sound == Sound::Bubble);
            let gains: Vec<f32> = bubbles.map(|play| play.gain).collect();
            assert!((4..30).contains(&gains.len()), "{} bubbles in 4 seconds", gains.len());
            gains.into_iter().fold(f32::MIN, f32::max)
        };
        let (near, far) = (loudest(1.0), loudest(25.0));
        assert!(near > -4.0 && far < near - 6.0, "{near} near, {far} far");
    }

    #[test]
    fn lava_knocks_out_with_a_sound_of_its_own() {
        let mut director = Director::default();
        fight(1, |sim| {
            let view = sim.view();
            let out = EventKind::KnockedOut { spider: 0, by: None, burnt: true };
            let touch = EventKind::TouchedLava { spider: 1, at: Vec2::ZERO, speed: 20.0 };
            let events = [touch, out].map(|kind| Event { frame: view.frame, number: 0, kind });
            let heard = plays(director.hear(&events, &view, &[], EARS));
            let heard: Vec<Sound> = heard.iter().map(|play| play.sound).collect();
            assert!(heard.contains(&Sound::Hiss) && heard.contains(&Sound::Burnt), "{heard:?}");
        });
    }
}
