//! The match on this computer: runs the sim at its own fixed speed, whatever
//! the screen does. An online one is in `online.rs`.

use crate::again::Tail;
use crate::looks::Looks;
use crate::recording::Recording;
use harness::rivals::{Rival, Skills};
use sim::{BladeView, SpiderView};
use sim::{Event, GameData, Input, MatchConfig, Phase, SetupError, Sim, Snapshot, View};

pub const FRAME: f32 = 1.0 / sim::FRAMES_PER_SECOND as f32;

pub struct Game {
    sim: Sim,
    data: GameData,
    /// The last two frames. What you see is always somewhere between them.
    before: View,
    now: View,
    /// Time that has passed but hasn't been played yet.
    waiting: f32,
    /// Buttons pressed since the last frame, so that a quick tap isn't missed.
    taps: Vec<u16>,
    pub paused: bool,
    pub slow_motion: bool,
    /// Writes this match down. Nobody does that for the fight behind the menu.
    pub recording: Option<Recording>,
    /// The last seconds, to see how the match ended once more.
    pub tail: Tail,
    /// A script began this match and plays all of it (see `script.rs`).
    pub by_script: bool,
    /// The bots that people fight against, each in their seat.
    bots: Vec<Option<Rival>>,
    looks: Looks,
}

impl Game {
    pub fn new(data: GameData, config: &MatchConfig) -> Result<Self, SetupError> {
        let sim = Sim::new(config, &data)?;
        let now = sim.view();
        Ok(Game {
            sim,
            data,
            bots: Vec::new(),
            looks: Looks::of(&config.players),
            before: now.clone(),
            now,
            waiting: 0.0,
            taps: vec![0; config.players.len()],
            paused: false,
            slow_motion: false,
            recording: None,
            tail: Tail::default(),
            by_script: false,
        })
    }

    /// A match for a script. It stands still until the script lets time pass.
    pub fn for_script(data: GameData, config: &MatchConfig) -> Result<Self, SetupError> {
        Ok(Game { paused: true, by_script: true, ..Game::new(data, config)? })
    }

    /// A fresh match, with the current data.
    pub fn restart(&mut self, config: &MatchConfig) -> Result<(), SetupError> {
        let (paused, slow_motion) = (self.paused, self.slow_motion);
        *self = Game { paused, slow_motion, ..Game::new(self.data.clone(), config)? };
        Ok(())
    }

    /// Every seat from this one on gets a bot that's as good as `skill` says.
    pub fn add_bots(&mut self, first: usize, skill: &str, skills: &Skills) {
        let Some(skill) = skills.nearest(skill) else { return };
        let seed = self.sim.config().seed.wrapping_mul(1000);
        let bot = |seat: usize| {
            let seed = seed.wrapping_add(seat as u64 + 1);
            (seat >= first).then(|| Rival::new(skill, &self.sim, seed))
        };
        self.bots = (0..self.players()).map(bot).collect();
    }

    /// The file that says how good they are has changed.
    pub fn teach_bots(&mut self, skills: &Skills) {
        for bot in self.bots.iter_mut().flatten() {
            if let Some(skill) = skills.called(bot.skill()) {
                bot.learn(skill);
            }
        }
    }

    pub fn has_bot(&self, player: usize) -> bool {
        self.bots.get(player).is_some_and(Option::is_some)
    }

    /// Somebody goes on for this bot, with their own head.
    pub fn take_seat_of_bot(&mut self, player: usize, head: usize) {
        self.bots[player] = None;
        self.looks.change_head(player, head);
    }

    /// What everybody looks like. That's in the setup of the match, but people can take a
    /// bot's seat in the middle of it.
    pub fn looks(&self) -> &Looks {
        &self.looks
    }

    /// New feel values, right in the middle of the match.
    pub fn reload(&mut self, data: GameData) -> Result<(), SetupError> {
        self.sim.reload(&data)?;
        if let Some(recording) = &mut self.recording {
            recording.reload(&data);
        }
        self.data = data;
        self.tail.forget();
        Ok(())
    }

    /// Plays as many frames as fit into the time that passed, and returns what
    /// happened in them.
    pub fn advance(&mut self, seconds: f32, inputs: &[Input]) -> Vec<Event> {
        for (tap, input) in self.taps.iter_mut().zip(inputs) {
            *tap |= input.buttons;
        }
        let mut events = Vec::new();
        for _ in 0..self.frames_due(seconds) {
            events.extend(self.one_frame(inputs));
        }
        events
    }

    /// Lets time pass, and says how many frames have to be played for it.
    pub fn frames_due(&mut self, seconds: f32) -> u32 {
        if self.paused {
            return 0;
        }
        // After a long hiccup the game slows down instead of racing to catch up.
        self.waiting = (self.waiting + seconds * self.speed()).min(5.0 * FRAME);
        let mut frames = 0;
        while self.waiting >= FRAME {
            self.waiting -= FRAME;
            frames += 1;
        }
        frames
    }

    /// Goes back to a moment of this match. A recording can't follow there, so
    /// it ends.
    pub fn load(&mut self, snapshot: &Snapshot) {
        self.recording = None;
        self.tail.forget();
        self.sim.load(snapshot);
        self.now = self.sim.view();
        self.before = self.now.clone();
        self.waiting = 0.0;
        self.taps.fill(0);
    }

    /// Plays exactly one frame, also while paused.
    pub fn one_frame(&mut self, inputs: &[Input]) -> Vec<Event> {
        let mut inputs = inputs.to_vec();
        for (input, tap) in inputs.iter_mut().zip(&mut self.taps) {
            input.buttons |= std::mem::take(tap);
        }
        // They see every frame, whatever the screen shows, so a match with them goes the
        // same way on every screen. To the sim and the replay they're like people.
        for (player, bot) in self.bots.iter_mut().enumerate() {
            if let Some(bot) = bot {
                inputs.resize(inputs.len().max(player + 1), Input::default());
                inputs[player] = bot.next(&self.sim, &self.now, player);
            }
        }
        self.tail.add(&self.sim, &inputs);
        self.sim.step(&inputs);
        if let Some(recording) = &mut self.recording {
            recording.add(&inputs, self.sim.hash(), self.sim.events());
        }
        self.before = std::mem::replace(&mut self.now, self.sim.view());
        self.sim.events().to_vec()
    }

    /// The data files of this match, with all changes since it began.
    pub fn data(&self) -> &GameData {
        &self.data
    }

    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    pub fn players(&self) -> usize {
        self.now.players.len()
    }

    /// Rounds that win the match.
    pub fn wins_needed(&self) -> u32 {
        self.sim.wins_needed()
    }

    pub fn phase(&self) -> Phase {
        self.now.phase
    }

    /// How fast time passes: 1 is normal, and 0 means it stands still.
    pub fn speed(&self) -> f32 {
        match (self.paused, self.slow_motion) {
            (true, _) => 0.0,
            (_, true) => 0.25,
            _ => 1.0,
        }
    }

    /// What to draw: between the last two frames, so that motion looks smooth
    /// on fast screens too.
    pub fn view(&self) -> View {
        if self.paused {
            return self.now.clone();
        }
        blend(&self.before, &self.now, self.waiting / FRAME)
    }
}

/// A picture between two frames. `share` goes from 0, the first one, to 1.
pub fn blend(before: &View, now: &View, share: f32) -> View {
    let mut view = now.clone();
    // Between two rounds everyone jumps to a new place.
    if before.round == now.round {
        for (spider, before) in view.spiders.iter_mut().zip(&before.spiders) {
            *spider = between(before, spider, share.clamp(0.0, 1.0));
        }
    }
    view
}

fn between(before: &SpiderView, now: &SpiderView, share: f32) -> SpiderView {
    SpiderView {
        at: before.at.lerp(now.at, share),
        blade: BladeView {
            handle: before.blade.handle.lerp(now.blade.handle, share),
            tip: before.blade.tip.lerp(now.blade.tip, share),
            ..now.blade
        },
        ..now.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picks::Picks;
    use sim::Buttons;

    fn game() -> Game {
        let data = crate::files::DataFolder::find().unwrap().read().unwrap();
        Game::new(data, &Picks::default().config(2, 1)).unwrap()
    }

    #[test]
    fn plays_sixty_frames_per_second_on_any_screen() {
        for screen in [30.0, 60.0, 90.0, 144.0] {
            let mut game = game();
            for _ in 0..(screen * 2.0) as u32 {
                game.advance(1.0 / screen, &[]);
            }
            let frames = game.sim().frame();
            assert!((119..=121).contains(&frames), "{frames} frames in 2 seconds at {screen}");
        }
    }

    #[test]
    fn a_quick_tap_between_two_frames_still_counts() {
        let mut game = game();
        while game.phase() != Phase::Fight {
            game.advance(FRAME, &[]);
        }
        let tap = Input { buttons: Buttons::JUMP, ..Input::default() };
        // Pressed and let go again before the next frame is due.
        let mut events = game.advance(0.2 * FRAME, &[tap, Input::default()]);
        assert!(events.is_empty());
        for _ in 0..3 {
            events.extend(game.advance(0.5 * FRAME, &[Input::default(); 2]));
        }
        let jumped = |event: &Event| event.kind == sim::EventKind::Jumped { spider: 0 };
        assert!(events.iter().any(jumped), "{events:?}");
    }

    #[test]
    fn each_web_button_gives_a_web_while_another_one_is_down() {
        use crate::controls::{Device, Seats};
        use bevy::prelude::{ButtonInput, KeyCode, MouseButton};
        for screen in [30.0, 60.0, 90.0, 144.0, 240.0] {
            let mut game = game();
            while game.phase() != Phase::Fight {
                game.advance(FRAME, &[]);
            }
            let mut seats = Seats::default();
            seats.take(Device::KeyboardAndMouse);
            let (keys, mut mouse) = (ButtonInput::<KeyCode>::default(), ButtonInput::default());
            let mut anchors = Vec::new();
            let enemy = |_| Some(sim::Vec2::new(-1.0, 0.2));
            // The left button, then the right one too, and then the left one again.
            for picture in 0..(screen * 0.9) as u32 {
                mouse.clear();
                let now = |seconds: f32| picture == (screen * seconds) as u32;
                if now(0.6) {
                    mouse.release(MouseButton::Left);
                }
                if now(0.1) || now(0.7) {
                    mouse.press(MouseButton::Left);
                }
                if now(0.4) {
                    mouse.press(MouseButton::Right);
                }
                let inputs = seats.read(1, 1.0 / screen, &keys, &mouse, &[], enemy);
                for event in game.advance(1.0 / screen, &inputs) {
                    if let sim::EventKind::WebStuck { spider: 0, at } = event.kind {
                        anchors.push(at);
                    }
                }
            }
            let [first, second, third] = anchors[..] else {
                panic!("three webs, not {anchors:?} at {screen}");
            };
            assert!(first.y > second.y + 1.0 && third.y > second.y + 1.0, "{anchors:?}");
        }
    }

    #[test]
    fn pause_and_slow_motion() {
        let mut game = game();
        game.paused = true;
        game.advance(1.0, &[]);
        assert_eq!(game.sim().frame(), 0);
        game.one_frame(&[]);
        assert_eq!(game.sim().frame(), 1);
        game.paused = false;
        game.slow_motion = true;
        for _ in 0..80 {
            game.advance(FRAME, &[]);
        }
        assert!((20..=22).contains(&game.sim().frame()));
    }
}
