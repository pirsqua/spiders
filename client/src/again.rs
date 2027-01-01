//! The last knockout of a match once more, in slow motion and from close by.
//!
//! It's only a picture. When somebody wins, the last moments get played again in a
//! match of their own, from a copy and the inputs that this computer has anyway.
//! Online those are only final ones. The real match doesn't notice, and neither do
//! the others: everybody watches or skips it for themselves.

use crate::Session;
use crate::draw::Stage;
use crate::game::{FRAME, Game};
use crate::lens::Spot;
use crate::online::Online;
use crate::paint::towards;
use crate::shown::Shown;
use sim::{CameraFeel, Event, EventKind, GameData, Input, LastKnockoutFeel};
use sim::{MatchConfig, Phase, Sim, Snapshot, SpiderView, Vec2, View};
use std::collections::VecDeque;

/// Whatever the feel file says, nobody has to wait for longer than this, in seconds.
const LONGEST: f32 = 8.0;
/// With less than this many frames before the blow, there's nothing to see.
const FEWEST: usize = 12;
/// Time gets slower and faster again softly: how many frames before the blow that
/// begins, how long before it time is at its slowest, how long after it that ends,
/// and when it's over.
const SLOWEST: [f32; 4] = [-14.0, -4.0, 1.5, 9.0];
/// How far ahead the camera looks, in frames. Here it knows what's coming.
const AHEAD: usize = 8;

/// Whoever wins may still be jumping around. So the buttons for that skip nothing
/// in the first moment, in seconds. All the others do.
const STILL_PLAYS: f32 = 0.4;
/// Right after it's over, presses don't count for this long, in seconds. They were
/// meant to skip it, and shouldn't begin the next match.
const MEANT_TO_SKIP: f32 = 0.3;
/// Online, everybody gets at least so many seconds with the result afterwards.
const RESULT_AFTER: f32 = 2.5;

/// The last seconds of a match on this computer: copies of it, and what everyone
/// pressed since the oldest one.
#[derive(Default)]
pub struct Tail {
    copies: VecDeque<Snapshot>,
    inputs: VecDeque<Vec<Input>>,
}

impl Tail {
    /// How many frames there are from one copy to the next.
    const BETWEEN: u32 = 60;
    /// Enough for the longest time that the feel file can ask for.
    const COPIES: usize = 5;

    /// Before every frame, with the inputs for it.
    pub fn add(&mut self, sim: &Sim, inputs: &[Input]) {
        if self.copies.is_empty() || sim.frame().is_multiple_of(Self::BETWEEN) {
            self.copies.push_back(sim.save());
        }
        self.inputs.push_back(inputs.to_vec());
        if self.copies.len() > Self::COPIES {
            let oldest = self.copies.pop_front().map_or(0, |copy| copy.frame());
            let next = self.copies.front().map_or(0, Snapshot::frame);
            self.inputs.drain(..(next - oldest) as usize);
        }
    }

    /// The match can't be played again from here on back.
    pub fn forget(&mut self) {
        *self = Tail::default();
    }

    /// The latest copy that isn't from after this frame, or else the oldest one, and
    /// all inputs since then.
    fn since(&self, frame: u32) -> Option<(&Snapshot, impl Iterator<Item = &Vec<Input>>)> {
        let earlier = self.copies.iter().rev().find(|copy| copy.frame() <= frame);
        let oldest = self.copies.front()?;
        let copy = earlier.unwrap_or(oldest);
        Some((copy, self.inputs.iter().skip((copy.frame() - oldest.frame()) as usize)))
    }
}

struct Moment {
    view: View,
    events: Vec<Event>,
}

/// What there is to see again, and how far that is.
pub struct Again {
    /// One per frame.
    moments: Vec<Moment>,
    /// The one with the blow.
    blow: usize,
    /// Whoever went down, and whoever did that. The blade of the second one belongs
    /// into the picture as well.
    spiders: Vec<(usize, bool)>,
    /// Between two moments, most of the time.
    at: f32,
    /// How fast time passed since the last picture.
    speed: f32,
    /// How many of them have been passed on, with what happened in them.
    told: usize,
    /// Seconds since it began.
    age: f32,
}

impl Again {
    /// Plays the end of a match that was won in the frame `over`. Nothing if there's
    /// no knockout to see: somebody who leaves isn't one.
    fn new<'a>(
        config: &MatchConfig,
        data: &GameData,
        copy: &Snapshot,
        inputs: impl Iterator<Item = &'a Vec<Input>>,
        over: u32,
        feel: &LastKnockoutFeel,
    ) -> Option<Self> {
        let [first, last] = frames(feel, over);
        let mut sim = Sim::new(config, data).ok()?;
        sim.load(copy);
        let mut moments = Vec::new();
        for inputs in inputs.take(last.saturating_sub(copy.frame()) as usize) {
            sim.step(inputs);
            let frame = sim.frame();
            let events = sim.events().to_vec();
            let leaves =
                events.iter().any(|event| matches!(event.kind, EventKind::KnockedOut { .. }));
            if frame > over && leaves {
                // Somebody couldn't wait. That has nothing to do with it.
                break;
            }
            if frame >= first {
                moments.push(Moment { view: sim.view(), events });
            }
        }
        let blow = moments.iter().position(|moment| moment.view.frame == over)?;
        // Before a round, everybody was somewhere else.
        let round = moments[blow].view.round;
        let earlier = moments.iter().position(|moment| moment.view.round == round)?;
        moments.drain(..earlier);
        let blow = blow - earlier;
        if blow < FEWEST {
            return None;
        }

        let mut spiders = Vec::new();
        let Moment { view, events } = &moments[blow];
        for event in events {
            let EventKind::KnockedOut { spider, by, .. } = event.kind else { continue };
            let left = view.players.iter().any(|it| it.gone && it.spider == Some(spider));
            if !left {
                spiders.push((spider, false));
                spiders.extend(by.map(|by| (by, true)));
            }
        }
        if spiders.is_empty() {
            return None;
        }
        spiders.sort_unstable();
        spiders.dedup();
        for moment in &mut moments {
            // The win has had its moment, and a round that begins has its own signs.
            moment.view.phase = Phase::Fight;
            moment.events.retain(|event| {
                !matches!(
                    event.kind,
                    EventKind::RoundStarted { .. }
                        | EventKind::RoundOver { .. }
                        | EventKind::MatchOver { .. }
                )
            });
        }
        Some(Again { moments, blow, spiders, at: 0.0, speed: feel.speed, told: 1, age: 0.0 })
    }

    /// From a match on this computer.
    fn here(game: &Game, over: u32, feel: &LastKnockoutFeel) -> Option<Self> {
        let (copy, inputs) = game.tail.since(frames(feel, over)[0] - 1)?;
        Self::new(game.sim().config(), game.data(), copy, inputs, over, feel)
    }

    /// From an online one.
    fn online(
        online: &Online,
        session: &net::Session,
        over: u32,
        feel: &LastKnockoutFeel,
    ) -> Option<Self> {
        let copy = session.final_copy(frames(feel, over)[0] - 1)?;
        let inputs = session.final_inputs(copy.frame());
        Self::new(session.sim().config(), online.data(), copy, inputs.iter(), over, feel)
    }

    /// How fast time passes right now. Slowest at the blow.
    fn pace(&self, feel: &LastKnockoutFeel) -> f32 {
        let [begins, slowest, on, ends] = SLOWEST;
        let from_blow = self.at - self.blow as f32;
        let share = match from_blow {
            it if it < slowest => (it - begins) / (slowest - begins),
            it if it > on => (ends - it) / (ends - on),
            _ => 1.0,
        };
        let share = share.clamp(0.0, 1.0);
        let share = share * share * (3.0 - 2.0 * share);
        feel.speed + (feel.blow.min(feel.speed) - feel.speed) * share
    }

    /// Lets time pass, and returns what happened.
    fn advance(&mut self, seconds: f32, feel: &LastKnockoutFeel) -> Vec<Event> {
        self.age += seconds;
        // In small steps, or a slow computer would run past the slowest part.
        let steps = (seconds / FRAME).ceil().clamp(1.0, 60.0);
        let before = self.at;
        for _ in 0..steps as u32 {
            self.at += seconds / steps * self.pace(feel) / FRAME;
        }
        self.speed = (self.at - before) * FRAME / seconds.max(0.001);
        self.at = self.at.min((self.moments.len() - 1) as f32);
        // A moment has happened once the picture has arrived there.
        let there = self.at as usize + 1;
        let new = &self.moments[self.told.min(there)..there];
        let events = new.iter().flat_map(|moment| moment.events.iter().copied()).collect();
        self.told = self.told.max(there);
        events
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    fn is_over(&self) -> bool {
        self.at as usize + 1 >= self.moments.len() || self.age >= LONGEST
    }

    /// The last frame that it has arrived at.
    pub fn frame(&self) -> &View {
        &self.moments[self.at as usize].view
    }

    /// What to draw: between two frames. There are eight pictures and more from one
    /// to the next here, so a blade has to go around and not straight on.
    pub fn view(&self) -> View {
        let mut view = self.frame().clone();
        let share = self.at.fract();
        if let Some(next) = self.moments.get(self.at as usize + 1) {
            for (spider, next) in view.spiders.iter_mut().zip(&next.view.spiders) {
                *spider = between(spider, next, share);
            }
        }
        view
    }

    /// Everybody it's about, for the camera.
    fn spots(&self) -> Vec<Spot> {
        let now = self.view();
        let later = &self.moments[(self.at as usize + AHEAD).min(self.moments.len() - 1)].view;
        let spot = |(i, strikes): &(usize, bool)| {
            let (now, later) = (now.spiders.get(*i)?, later.spiders.get(*i)?);
            let tip = if *strikes { now.blade.tip } else { now.at };
            Some(Spot { at: now.at, soon: later.at, tip, reach: 0.0 })
        };
        self.spiders.iter().filter_map(spot).collect()
    }
}

/// The first and the last frame to show.
fn frames(feel: &LastKnockoutFeel, over: u32) -> [u32; 2] {
    let frames = |seconds: f32| (seconds / FRAME).round() as u32;
    [over.saturating_sub(frames(feel.before)).max(1), over + frames(feel.rest)]
}

fn between(before: &SpiderView, now: &SpiderView, share: f32) -> SpiderView {
    let at = before.at.lerp(now.at, share);
    // Seen from the body, so that it turns with a steady length.
    let turned = |before_end: Vec2, now_end: Vec2| {
        let (from, to) = (before_end - before.at, now_end - now.at);
        let (Some(way), Some(new)) = (from.try_normalize(), to.try_normalize()) else {
            return at + from.lerp(to, share);
        };
        let turn = way.perp_dot(new).atan2(way.dot(new));
        let long = from.length() + (to.length() - from.length()) * share;
        at + towards(turn * share).rotate(way) * long
    };
    let mut spider = before.clone();
    spider.at = at;
    spider.blade.handle = turned(before.blade.handle, now.blade.handle);
    spider.blade.tip = turned(before.blade.tip, now.blade.tip);
    spider
}

/// What happens on this screen after somebody has won the match.
pub struct Ending {
    /// The frame in which that was.
    over: u32,
    /// Seconds since then, as long as people see it.
    since: f32,
    stage: Step,
}

enum Step {
    /// The match may still have to go on a little until everything is there.
    Collecting,
    /// It waits until the win has had its moment.
    Ready(Box<Again>),
    /// With everything that was flying around when it began, for later.
    Showing(Box<Again>, Box<Stage>),
    /// Seconds since it was over.
    Over(f32),
}

/// What somebody pressed: any button at all, and whether one of them does nothing in
/// a fight.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Pressed {
    pub any: bool,
    pub other: bool,
}

/// The slow motion that's on the screen, if there is one.
pub fn showing(session: &Session) -> Option<&Again> {
    match &session.ending.as_ref()?.stage {
        Step::Showing(again, _) => Some(again),
        _ => None,
    }
}

/// How much the colors of the picture split, from 1 to 0: a short jolt when the slow
/// motion begins and when it's over, so that nobody takes it for the match going on.
pub fn jolt(session: &Session) -> f32 {
    const LASTS: f32 = 0.22;
    let since = match session.ending.as_ref().map(|ending| &ending.stage) {
        Some(Step::Showing(again, _)) => again.age,
        Some(Step::Over(since)) => *since,
        _ => return 0.0,
    };
    (1.0 - since / LASTS).max(0.0).powi(2)
}

/// Who has to be in the picture then, and how the camera follows them.
pub fn closeup(session: &Session) -> Option<(Vec<Spot>, CameraFeel)> {
    Some((showing(session)?.spots(), camera(&session.game.data().last_knockout)))
}

/// It knows what's coming, so it needs no room for surprises.
fn camera(feel: &LastKnockoutFeel) -> CameraFeel {
    CameraFeel {
        closest: feel.closeup,
        air: feel.around,
        swing: 0.0,
        ahead: 0.0,
        fast: 0.0,
        wider: 0.15,
        closer: 0.55,
        rest: 0.0,
        wait: 0.0,
        calm: 0.0,
    }
}

/// Notices that somebody has won, and moves on what comes after that. Once per
/// picture while there's a match on the screen. `events` just happened in that match,
/// and what comes back is what happens on the screen.
pub fn follow(session: &mut Session, events: Vec<Event>, seconds: f32) -> Vec<Event> {
    let won = events.iter().find(|event| matches!(event.kind, EventKind::MatchOver { .. }));
    if let Some(won) = won.filter(|_| !session.is_show()) {
        session.ending = Some(Ending { over: won.frame, since: 0.0, stage: Step::Collecting });
        return events;
    }
    let feel = session.game.data().last_knockout;
    let Some(mut ending) = session.ending.take() else { return events };
    ending.since += seconds;
    let mut happens = events;
    ending.stage = match ending.stage {
        Step::Collecting => collect(session, &feel, ending.over, ending.since),
        Step::Ready(again) if ending.since >= feel.after && !session.menu.is_open() => {
            let room = session.match_shown().sim().room();
            let mut stage = session.stage.without_words();
            stage.settle(&again.view(), room, &session.game.data().camera);
            let before = std::mem::replace(&mut session.stage, stage);
            session.speaker.forget();
            happens.clear();
            Step::Showing(again, Box::new(before))
        }
        Step::Showing(mut again, before) => {
            // The match itself has to wait with its sparks. They'd be in the wrong place.
            happens = again.advance(seconds, &feel);
            if let Some(online) = &mut session.online {
                online.stay_for(RESULT_AFTER);
            }
            if again.is_over() {
                happens.clear();
                end(session, *before)
            } else {
                Step::Showing(again, before)
            }
        }
        Step::Over(since) => Step::Over(since + seconds),
        waits => waits,
    };
    session.ending = Some(ending);
    happens
}

/// Plays it again as soon as the match has gone far enough, long before it's needed.
fn collect(session: &Session, feel: &LastKnockoutFeel, over: u32, since: f32) -> Step {
    let shown = session.match_shown();
    let frame = match shown {
        Shown::Online(_, session) => session.final_frame(),
        _ => shown.sim().frame(),
    };
    // With a bad connection it makes do with what there is.
    if frame < frames(feel, over)[1] && since < feel.after {
        return Step::Collecting;
    }
    let again = match shown {
        Shown::Here(game) => Again::here(game, over, feel),
        Shown::Online(online, session) => Again::online(online, session, over, feel),
        _ => None,
    };
    again.map_or(Step::Over(f32::INFINITY), |again| Step::Ready(Box::new(again)))
}

/// Everything goes on from where it was, fireworks and all.
fn end(session: &mut Session, before: Stage) -> Step {
    session.stage = before;
    session.stage.come_back(&session.match_shown().view());
    session.speaker.forget();
    Step::Over(0.0)
}

/// Lets people skip it. Returns whether what they pressed was about this, so that it
/// doesn't mean anything else.
pub fn skip(session: &mut Session, pressed: Pressed) -> bool {
    let Some(mut ending) = session.ending.take() else { return false };
    let (step, is_about_this) = match ending.stage {
        // Something more important came up, like a problem with the connection.
        Step::Showing(_, before) if session.menu.is_open() => (end(session, *before), false),
        Step::Showing(again, before) => {
            let skips = pressed.other || pressed.any && again.age > STILL_PLAYS;
            let step = if skips { end(session, *before) } else { Step::Showing(again, before) };
            (step, true)
        }
        Step::Over(since) => (Step::Over(since), since < MEANT_TO_SKIP),
        waits => (waits, false),
    };
    ending.stage = step;
    session.ending = Some(ending);
    is_about_this
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot_inputs;
    use crate::files::{DataFolder, data_with_small_map};
    use crate::picks::Picks;
    use sim::Buttons;

    fn data() -> GameData {
        DataFolder::find().unwrap().read().unwrap()
    }

    /// What was seen while somebody won, frame by frame, and when that was.
    struct Seen {
        game: Game,
        views: Vec<View>,
        over: u32,
    }

    /// Bots play until the first round is won. `inputs` can change what they press,
    /// and knows the frame.
    fn play(players: usize, seed: u64, change: impl Fn(u32, &mut Vec<Input>)) -> Seen {
        let mut data = data();
        data.round.wins_needed = 1;
        let mut game = Game::new(data, &Picks::default().config(players, seed)).unwrap();
        let (mut bots, solids) = (Vec::new(), game.sim().solids());
        let mut views = vec![game.sim().view()];
        let mut over = None;
        for frame in 0..60 * 120 {
            let mut inputs = bot_inputs(&mut bots, &game.sim().view(), &solids, seed);
            change(frame, &mut inputs);
            let events = game.one_frame(&inputs);
            views.push(game.sim().view());
            let is_won = |event: &&Event| matches!(event.kind, EventKind::MatchOver { .. });
            over = over.or(events.iter().find(is_won).map(|event| event.frame));
            if over.is_some_and(|over| game.sim().frame() >= over + 60) {
                break;
            }
        }
        Seen { game, views, over: over.expect("somebody wins") }
    }

    fn again(seen: &Seen, feel: &LastKnockoutFeel) -> Option<Again> {
        Again::here(&seen.game, seen.over, feel)
    }

    #[test]
    fn it_shows_exactly_what_happened() {
        let feel = LastKnockoutFeel::default();
        for (players, seed) in [(2, 1), (3, 2), (4, 3)] {
            let seen = play(players, seed, |_, _| {});
            let again = again(&seen, &feel).unwrap();
            assert_eq!(again.moments.len(), 48 + 1 + 24);
            for moment in &again.moments {
                let real = &seen.views[moment.view.frame as usize];
                assert_eq!(moment.view.spiders, real.spiders);
            }
            // The camera is with whoever went down and whoever did it.
            let blow = &again.moments[again.blow].view;
            assert_eq!((blow.frame, again.spiders.len()), (seen.over, 2));
            assert!(again.spiders.iter().any(|(i, _)| blow.spiders[*i].limp));
        }
    }

    #[test]
    fn everything_happens_once_on_any_screen_and_slowest_at_the_blow() {
        let feel = LastKnockoutFeel::default();
        let seen = play(2, 1, |_, _| {});
        let mut lengths = Vec::new();
        for screen in [20.0, 60.0, 144.0] {
            let mut again = again(&seen, &feel).unwrap();
            let first = again.moments[0].events.len();
            let all: Vec<Event> =
                again.moments.iter().flat_map(|it| it.events.iter().copied()).skip(first).collect();
            let (mut heard, mut slowest) = (Vec::new(), (f32::MAX, 0.0));
            while !again.is_over() {
                heard.extend(again.advance(1.0 / screen, &feel));
                if again.pace(&feel) < slowest.0 {
                    slowest = (again.pace(&feel), again.at);
                }
            }
            assert_eq!(heard, all);
            let is_result = |event: &Event| {
                matches!(event.kind, EventKind::MatchOver { .. } | EventKind::RoundOver { .. })
            };
            let is_down = |event: &Event| matches!(event.kind, EventKind::KnockedOut { .. });
            assert!(!heard.iter().any(is_result) && heard.iter().any(is_down));
            assert!((slowest.0 - feel.blow).abs() < 1.0e-4);
            assert!((slowest.1 - again.blow as f32).abs() < 6.0);
            lengths.push(again.age);
        }
        println!("{lengths:?} seconds");
        assert!(lengths.iter().all(|it| (3.0..6.0).contains(it)), "{lengths:?}");
        assert!((lengths[0] - lengths[2]).abs() < 0.15, "{lengths:?}");
        // However slow somebody wants it, it ends.
        let feel = LastKnockoutFeel { speed: 0.05, blow: 0.02, ..feel };
        let mut again = again(&seen, &feel).unwrap();
        (0..60 * 9).for_each(|_| _ = again.advance(FRAME, &feel));
        assert!(again.is_over());
    }

    /// Whoever went down and whoever did it are always in the picture, with the whole
    /// blade that did it, and it's closer than in the fight.
    #[test]
    fn the_camera_is_close_and_misses_nothing() {
        let (data, feel) = (data(), LastKnockoutFeel::default());
        for (players, seed, aspect) in
            [(2, 1, 1.6), (2, 4, 16.0 / 9.0), (3, 2, 21.0 / 9.0), (4, 3, 16.0 / 9.0)]
        {
            let seen = play(players, seed, |_, _| {});
            let mut again = again(&seen, &feel).unwrap();
            let room = seen.game.sim().room();
            let mut lens = crate::lens::Lens::default();
            lens.wants_free = 0.066;
            let camera = camera(&feel);
            let mut at_blow = f32::MAX;
            while !again.is_over() {
                again.advance(FRAME, &feel);
                lens.update(&again.spots(), true, room, aspect, FRAME, &camera);
                if again.at < again.blow as f32 {
                    at_blow = lens.wide;
                }
                let (half, view) = (lens.size() / 2.0, again.view());
                for (i, strikes) in &again.spiders {
                    let spider = &view.spiders[*i];
                    let ends = [spider.at, if *strikes { spider.blade.tip } else { spider.at }];
                    for place in ends.map(|end| end.clamp(-room / 2.0, room / 2.0) - lens.center) {
                        let low = -half.y + lens.size().y * lens.free;
                        let is_in = place.x.abs() < half.x && place.y < half.y && place.y > low;
                        assert!(is_in, "{place} in {half}, seed {seed}");
                    }
                }
            }
            println!("{at_blow} meters wide at the blow");
            // A wide screen shows more to the sides at the same height.
            let usual = at_blow / (aspect * 9.0 / 16.0).max(1.0);
            assert!(usual < data.camera.closest, "{at_blow}");
        }
    }

    #[test]
    fn a_blade_keeps_its_length_between_two_frames() {
        let feel = LastKnockoutFeel::default();
        let mut again = again(&play(2, 1, |_, _| {}), &feel).unwrap();
        let long = |spider: &SpiderView| spider.blade.tip.distance(spider.at);
        while !again.is_over() {
            again.advance(1.0 / 144.0, &feel);
            let (view, before) = (again.view(), again.frame());
            let next = &again.moments[(again.at as usize + 1).min(again.moments.len() - 1)].view;
            for ((now, before), next) in view.spiders.iter().zip(&before.spiders).zip(&next.spiders)
            {
                let (least, most) = (long(before).min(long(next)), long(before).max(long(next)));
                assert!((least - 0.01..most + 0.01).contains(&long(now)));
            }
        }
    }

    /// Two places to start that are so close that the blades hit right away, twice.
    #[test]
    fn a_knockout_at_the_very_beginning_starts_with_the_round() {
        let mut data = data_with_small_map();
        data.round.wins_needed = 2;
        data.round.end_delay = 0.5;
        let map = data.maps.get_mut("first").unwrap();
        map.spawns = vec![Vec2::new(-1.5, -9.25), Vec2::new(1.5, -9.25)];
        let setup = MatchConfig { maps: vec!["first".into()], ..Picks::default().config(2, 1) };
        let mut game = Game::new(data, &setup).unwrap();
        let (mut over, mut round_began) = (None, 0);
        // Only one of them has a chance.
        let up = Input { aim: sim::AIM_STEPS / 4, ..Input::default() };
        for _ in 0..60 * 20 {
            let [me, enemy] = [0, 1].map(|i| game.sim().view().spiders[i].at);
            // The blade comes down as soon as it can hurt somebody.
            let is_fight = game.sim().view().phase == Phase::Fight;
            let hits = if is_fight { Input { aim: Input::steps(enemy - me, 0), ..up } } else { up };
            for event in game.one_frame(&[hits, up]) {
                match event.kind {
                    EventKind::RoundStarted { round: 2 } => round_began = event.frame,
                    EventKind::MatchOver { .. } => over = Some(event.frame),
                    _ => {}
                }
            }
            if over.is_some_and(|over| game.sim().frame() > over + 60) {
                break;
            }
        }
        let over = over.unwrap();
        assert!(round_began > 0 && over < round_began + 90, "{round_began} and {over}");
        let feel = LastKnockoutFeel { before: 2.0, ..LastKnockoutFeel::default() };
        let again = Again::here(&game, over, &feel).unwrap();
        assert_eq!(again.moments[0].view.frame, round_began);
        // Without enough before it, there's nothing to see. That also turns it off.
        let feel = LastKnockoutFeel { before: 0.0, ..feel };
        assert!(Again::here(&game, over, &feel).is_none());
    }

    #[test]
    fn somebody_who_leaves_is_no_knockout() {
        let feel = LastKnockoutFeel::default();
        // One is out and watches. Then the next one leaves, so the third wins.
        let whole = play(3, 2, |_, _| {});
        let limp = |view: &View| view.spiders.iter().filter(|it| it.limp).count();
        let first_out = whole.views.iter().position(|view| limp(view) == 1).unwrap();
        let leaves = whole.views[first_out].spiders.iter().position(|it| !it.limp).unwrap();
        let seen = play(3, 2, |frame, inputs| {
            if frame as usize >= first_out + 5 {
                inputs[leaves].buttons |= Buttons::LEFT;
            }
        });
        assert!(seen.game.sim().view().players[leaves].gone);
        assert!(again(&seen, &feel).is_none());

        // Whoever leaves right after the last blow doesn't fall down in it either.
        let whole = play(2, 1, |_, _| {});
        let loser = whole.game.sim().view().spiders.iter().position(|it| it.limp).unwrap();
        let over = whole.over;
        let seen = play(2, 1, |frame, inputs| {
            if frame >= over + 10 {
                inputs[1 - loser].buttons |= Buttons::LEFT;
            }
        });
        let again = again(&seen, &feel).unwrap();
        assert_eq!(again.moments.last().unwrap().view.frame, over + 10);
        assert!(!again.moments.last().unwrap().view.spiders[1 - loser].limp);
    }

    /// Somebody who falls is alone in the picture, off the map or into lava. No map has
    /// an open floor for now, but the rules know it.
    #[test]
    fn a_fall_is_about_whoever_falls() {
        for into_lava in [false, true] {
            let mut data = data_with_small_map();
            data.round.wins_needed = 1;
            let map = data.maps.get_mut("first").unwrap();
            map.solids.truncate(4);
            map.spawns = vec![Vec2::new(-13.8, 3.1), Vec2::new(13.8, 3.1)];
            if into_lava {
                let (at, size) = (Vec2::new(0.0, -map.room.y / 2.0), Vec2::new(map.room.x, 4.0));
                map.lava = vec![sim::Pool { at, size }];
            } else {
                map.floor = sim::Floor::Open;
            }
            let setup = Picks::default().config(2, 1);
            let mut game =
                Game::new(data, &MatchConfig { maps: vec!["first".into()], ..setup }).unwrap();
            // One stays on the shelf, and the other one jumps off it.
            let inwards = -127 * game.sim().view().spiders[1].at.x.signum() as i8;
            let jump = |frame: u32| Input {
                move_x: inwards,
                buttons: if frame.is_multiple_of(2) { Buttons::JUMP } else { 0 },
                ..Input::default()
            };
            let mut over = None;
            for frame in 0..60 * 20 {
                for event in game.one_frame(&[Input::default(), jump(frame)]) {
                    if let EventKind::KnockedOut { spider, by, burnt } = event.kind {
                        assert_eq!((spider, by, burnt), (1, None, into_lava));
                        over = Some(event.frame);
                    }
                }
                if over.is_some_and(|over| game.sim().frame() > over + 60) {
                    break;
                }
            }
            let again = Again::here(&game, over.unwrap(), &LastKnockoutFeel::default()).unwrap();
            assert_eq!(again.spiders, [(1, false)]);
            assert_eq!(again.spots().len(), 1);
        }
    }

    #[test]
    fn the_tail_stays_short() {
        let mut game = Game::new(data(), &Picks::default().config(2, 1)).unwrap();
        for _ in 0..1000 {
            game.one_frame(&[]);
        }
        assert_eq!(game.tail.copies.len(), Tail::COPIES);
        let (copy, inputs) = game.tail.since(870).unwrap();
        assert_eq!((copy.frame(), inputs.count()), (840, 160));
        assert_eq!(game.tail.since(3).unwrap().0.frame(), 720);
        game.tail.forget();
        assert!(game.tail.since(1000).is_none());
    }
}
