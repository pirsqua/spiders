//! Watching a replay: play, pause, slower, faster, and jumping around. No
//! graphics in here. Buttons and the time bar are in `watch_screen.rs`, and the
//! match itself is drawn like any other.

use crate::game::{FRAME, blend};
use crate::replays;
use sim::{Event, Knockout, Playback, Replay, Sim, View};
use std::path::Path;
use std::time::{Duration, Instant};

const SPEEDS: [f32; 7] = [0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
const NORMAL: usize = 3;

/// A jump to a knockout ends this long before it, so that you see it happen.
const BEFORE_KNOCKOUT: u32 = sim::FRAMES_PER_SECOND;

/// The time in every picture for running ahead, to find the knockouts and to
/// make jumps quick. Too short to be noticed.
const TIME_TO_LOOK_AHEAD: Duration = Duration::from_millis(4);

/// What someone at the controls wants.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Wish {
    PlayOrPause,
    Slower,
    Faster,
    /// A number of frames forward or back. Time stands still afterwards.
    Frames(i32),
    /// The same in seconds, and time goes on if it did.
    Seconds(i32),
    NextKnockout,
    KnockoutBefore,
    /// Any place, from 0 at the beginning to 1 at the end.
    Place(f32),
    /// Back to the list.
    Leave,
}

pub struct Watching {
    playback: Playback,
    pub names: Vec<String>,
    /// What to know about the file before believing what you see.
    pub warning: Option<String>,
    /// The last two frames. What you see is somewhere between them.
    before: View,
    now: View,
    /// Time that has passed but hasn't been played yet.
    waiting: f32,
    paused: bool,
    speed: usize,
    /// What happened in frames that were played one by one.
    events: Vec<Event>,
    /// The picture shows another moment than the one before.
    jumped: bool,
    /// How long the last picture took.
    last_picture: f32,
    /// For how many seconds nobody has done anything.
    pub untouched_for: f32,
    /// Someone has had enough.
    pub wants_to_leave: bool,
    /// A script opened it. Then no buttons cover its pictures.
    pub by_script: bool,
}

impl Watching {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::new(replays::read(path)?)
    }

    fn new(replay: Replay) -> Result<Self, String> {
        let names = replays::names(&replay);
        let playback = Playback::new(replay).map_err(|error| error.to_string())?;
        let mut warning = playback.warning();
        if !playback.replay().is_finished() {
            let text = "The end of this replay is missing. The game was closed too suddenly.";
            warning = Some(warning.map_or(text.into(), |other| format!("{other}\n{text}")));
        }
        let now = playback.sim().view();
        Ok(Watching {
            names,
            warning,
            before: now.clone(),
            now,
            waiting: 0.0,
            paused: false,
            speed: NORMAL,
            events: playback.sim().events().to_vec(),
            jumped: false,
            last_picture: 0.0,
            untouched_for: 0.0,
            wants_to_leave: false,
            by_script: false,
            playback,
        })
    }

    pub fn wish(&mut self, wish: Wish) {
        let frame = self.playback.frame();
        match wish {
            Wish::PlayOrPause if self.is_at_end() => {
                self.jump(0);
                self.paused = false;
            }
            Wish::PlayOrPause => self.paused = !self.paused,
            Wish::Slower => self.speed = self.speed.saturating_sub(1),
            Wish::Faster => self.speed = (self.speed + 1).min(SPEEDS.len() - 1),
            Wish::Frames(1) => {
                self.paused = true;
                self.play_frame();
                self.before = self.now.clone();
            }
            Wish::Frames(count) => {
                self.paused = true;
                self.jump(frame.saturating_add_signed(count));
            }
            Wish::Seconds(count) => {
                self.jump(frame.saturating_add_signed(count * sim::FRAMES_PER_SECOND as i32));
            }
            Wish::NextKnockout => {
                if let Some(place) = self.next_knockout() {
                    self.jump(place);
                }
            }
            Wish::KnockoutBefore => self.jump(self.knockout_before()),
            Wish::Place(share) => {
                let frame = share.clamp(0.0, 1.0) * self.frames() as f32;
                self.jump(frame as u32);
            }
            Wish::Leave => self.wants_to_leave = true,
        }
    }

    /// Runs ahead until there's one, if that hasn't happened yet.
    fn next_knockout(&mut self) -> Option<u32> {
        let frame = self.playback.frame();
        let mut at_the_end = false;
        loop {
            let places = self.playback.knockouts().iter().map(place_to_watch);
            let next = places.filter(|place| *place > frame).min();
            if next.is_some() || at_the_end {
                return next;
            }
            // The last look can still find one, so it doesn't stop here.
            at_the_end = self.playback.look_ahead(sim::FRAMES_PER_SECOND);
        }
    }

    /// Pressed twice in a row, it goes back by two, although the match went on a
    /// little in between. Before the first one, it goes to the beginning.
    fn knockout_before(&self) -> u32 {
        let frame = self.playback.frame().saturating_sub(BEFORE_KNOCKOUT / 2);
        let places = self.playback.knockouts().iter().map(place_to_watch);
        places.filter(|place| *place < frame).max().unwrap_or(0)
    }

    fn jump(&mut self, frame: u32) {
        self.playback.seek(frame);
        self.now = self.playback.sim().view();
        self.before = self.now.clone();
        self.waiting = 0.0;
        self.jumped = true;
        // Sparks and sounds belong to the moment where they happened.
        self.events.clear();
    }

    fn play_frame(&mut self) -> bool {
        if !self.playback.step() {
            return false;
        }
        self.events.extend(self.playback.sim().events());
        self.before = std::mem::replace(&mut self.now, self.playback.sim().view());
        true
    }

    /// Plays exactly one frame, also while paused, and returns what happened.
    /// It's nothing at the end.
    pub fn one_frame(&mut self) -> Option<Vec<Event>> {
        let went_on = self.play_frame();
        self.before = self.now.clone();
        went_on.then(|| std::mem::take(&mut self.events))
    }

    /// Stands still at this frame, and nothing from before it counts anymore.
    pub fn stand_at(&mut self, frame: u32) {
        self.paused = true;
        self.jump(frame);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Lets time pass, and returns what happened. After a jump that's nothing.
    pub fn advance(&mut self, seconds: f32) -> Vec<Event> {
        self.last_picture = seconds;
        let started = Instant::now();
        while !self.playback.look_ahead(10) && started.elapsed() < TIME_TO_LOOK_AHEAD {}
        if !self.paused {
            self.waiting += seconds.min(0.25) * SPEEDS[self.speed];
            while self.waiting >= FRAME {
                self.waiting -= FRAME;
                if !self.play_frame() {
                    self.before = self.now.clone();
                    self.waiting = 0.0;
                }
            }
        }
        std::mem::take(&mut self.events)
    }

    /// Whether the picture has to forget what was there a moment ago. Says so
    /// once for every jump.
    pub fn take_jump(&mut self) -> bool {
        std::mem::take(&mut self.jumped)
    }

    pub fn view(&self) -> View {
        if self.paused {
            return self.now.clone();
        }
        blend(&self.before, &self.now, self.waiting / FRAME)
    }

    pub fn sim(&self) -> &Sim {
        self.playback.sim()
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn is_at_end(&self) -> bool {
        self.playback.frame() == self.frames()
    }

    /// The speed that was picked, also during a pause.
    pub fn chosen_speed(&self) -> f32 {
        SPEEDS[self.speed]
    }

    /// How fast time passes for everything that's only there to look at. Smoke
    /// and sparks get wild when they move too far from one picture to the next.
    pub fn speed(&self) -> f32 {
        let most = 0.1 / self.last_picture.clamp(0.001, 0.1);
        if self.paused { 0.0 } else { self.chosen_speed().min(most) }
    }

    pub fn frame(&self) -> u32 {
        self.playback.frame()
    }

    pub fn frames(&self) -> u32 {
        self.playback.replay().frames()
    }

    /// All that have been found so far.
    pub fn knockouts(&self) -> &[Knockout] {
        self.playback.knockouts()
    }

    /// Those until now, in this match and not only in the part that somebody has seen.
    pub fn knockouts_until_now(&mut self) -> &[Knockout] {
        let frame = self.frame();
        while self.playback.known() < frame && !self.playback.look_ahead(1) {}
        let all = self.playback.knockouts();
        &all[..all.partition_point(|knockout| knockout.frame <= frame)]
    }

    /// From where on this isn't the match that was recorded, if that's so.
    pub fn difference(&self) -> Option<String> {
        let found = self.playback.difference()?;
        let place = replays::time(found.same);
        Some(format!("After {place} this isn't the match that was recorded: it was {found}."))
    }
}

fn place_to_watch(knockout: &Knockout) -> u32 {
    knockout.frame.saturating_sub(BEFORE_KNOCKOUT)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::bot_inputs;
    use crate::files::DataFolder;
    use crate::picks::Picks;
    use sim::{About, EventKind, Origin, Recorder};

    const FRAMES: u32 = 2400;

    /// A fight between two that play on their own.
    pub fn watching() -> Watching {
        let data = DataFolder::find().unwrap().read().unwrap();
        let mut sim = Sim::new(&Picks::default().config(2, 3), &data).unwrap();
        let about =
            About { origin: Origin::here(), began: 0, names: vec!["".into(), "Bo\n".into()] };
        let mut recorder = Recorder::new(about, sim.config(), &data).unwrap();
        let mut bots = Vec::new();
        for _ in 0..FRAMES {
            let inputs = bot_inputs(&mut bots, &sim.view(), &sim.solids(), 1);
            sim.step(&inputs);
            recorder.add(&inputs, sim.hash());
        }
        recorder.finish();
        Watching::new(Replay::from_bytes(&recorder.take()).unwrap()).unwrap()
    }

    #[test]
    fn it_plays_like_a_match_and_stops_at_the_end() {
        let mut watching = watching();
        assert_eq!(watching.names, ["Orange", "Bo"]);
        assert_eq!((&watching.warning, watching.difference()), (&None, None));
        let events = watching.advance(FRAME * 1.5);
        assert!(matches!(events[0].kind, EventKind::RoundStarted { .. }));
        assert_eq!(watching.frame(), 1);
        watching.wish(Wish::PlayOrPause);
        assert_eq!(watching.speed(), 0.0);
        watching.advance(1.0);
        assert_eq!(watching.frame(), 1);
        watching.wish(Wish::PlayOrPause);
        for _ in 0..10 {
            watching.wish(Wish::Faster);
        }
        for _ in 0..1000 {
            watching.advance(0.1);
        }
        assert!(watching.is_at_end());
        assert_eq!(watching.frame(), FRAMES);
        watching.wish(Wish::PlayOrPause);
        assert_eq!((watching.frame(), watching.is_paused()), (0, false));
    }

    #[test]
    fn a_jump_sets_off_nothing() {
        let mut watching = watching();
        watching.wish(Wish::Place(0.5));
        assert!(watching.take_jump() && !watching.take_jump());
        assert_eq!(watching.frame(), FRAMES / 2);
        assert_eq!(watching.advance(0.0), []);
        watching.wish(Wish::Seconds(-5));
        assert_eq!((watching.frame(), watching.is_paused()), (FRAMES / 2 - 300, false));
        watching.wish(Wish::Frames(-1));
        assert_eq!((watching.frame(), watching.is_paused()), (FRAMES / 2 - 301, true));
        assert!(watching.take_jump());
        // One frame forward is ordinary play, with everything that happens in it.
        watching.wish(Wish::Frames(1));
        assert!(!watching.take_jump());
        assert_eq!(watching.frame(), FRAMES / 2 - 300);
        watching.wish(Wish::Seconds(-1000));
        assert_eq!(watching.frame(), 0);
        watching.wish(Wish::Seconds(1000));
        assert_eq!(watching.frame(), FRAMES);
    }

    #[test]
    fn it_goes_from_knockout_to_knockout() {
        let mut watching = watching();
        let mut places = Vec::new();
        loop {
            let before = watching.frame();
            watching.wish(Wish::NextKnockout);
            if watching.frame() == before {
                break;
            }
            places.push(watching.frame());
        }
        assert!(places.len() >= 2, "{places:?}");
        let mut knockouts: Vec<_> = watching.knockouts().iter().map(place_to_watch).collect();
        // Two can go down at once.
        knockouts.dedup();
        assert_eq!(places, knockouts);
        for place in places.iter().rev().skip(1).chain([&0]) {
            // A moment passes until someone presses again.
            watching.advance(0.2);
            watching.wish(Wish::KnockoutBefore);
            assert_eq!(watching.frame(), *place);
        }
    }
}
