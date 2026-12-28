//! Runs the sim at its own fixed speed, whatever the screen does.

use sim::{BladeView, SpiderView};
use sim::{Event, GameData, Input, MatchConfig, Mode, Phase, PlayerSetup, SetupError, Sim, View};

const FRAME: f32 = 1.0 / sim::FRAMES_PER_SECOND as f32;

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
}

impl Game {
    pub fn new(data: GameData, players: usize, seed: u64) -> Result<Self, SetupError> {
        let sim = Sim::new(&setup(players, seed), &data)?;
        let now = sim.view();
        Ok(Game {
            sim,
            data,
            before: now.clone(),
            now,
            waiting: 0.0,
            taps: vec![0; players],
            paused: false,
            slow_motion: false,
        })
    }

    /// A fresh match, with the current data.
    pub fn restart(&mut self, players: usize, seed: u64) -> Result<(), SetupError> {
        let (paused, slow_motion) = (self.paused, self.slow_motion);
        *self = Game { paused, slow_motion, ..Game::new(self.data.clone(), players, seed)? };
        Ok(())
    }

    /// New feel values, right in the middle of the match.
    pub fn reload(&mut self, data: GameData) -> Result<(), SetupError> {
        self.sim.reload(&data)?;
        self.data = data;
        Ok(())
    }

    /// Plays as many frames as fit into the time that passed, and returns what
    /// happened in them.
    pub fn advance(&mut self, seconds: f32, inputs: &[Input]) -> Vec<Event> {
        for (tap, input) in self.taps.iter_mut().zip(inputs) {
            *tap |= input.buttons;
        }
        if self.paused {
            return Vec::new();
        }
        let speed = if self.slow_motion { 0.25 } else { 1.0 };
        // After a long hiccup the game slows down instead of racing to catch up.
        self.waiting = (self.waiting + seconds * speed).min(5.0 * FRAME);
        let mut events = Vec::new();
        while self.waiting >= FRAME {
            self.waiting -= FRAME;
            events.extend(self.one_frame(inputs));
        }
        events
    }

    /// Plays exactly one frame, also while paused.
    pub fn one_frame(&mut self, inputs: &[Input]) -> Vec<Event> {
        let mut inputs = inputs.to_vec();
        for (input, tap) in inputs.iter_mut().zip(&mut self.taps) {
            input.buttons |= std::mem::take(tap);
        }
        self.sim.step(&inputs);
        self.before = std::mem::replace(&mut self.now, self.sim.view());
        self.sim.events().to_vec()
    }

    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    pub fn players(&self) -> usize {
        self.now.players.len()
    }

    /// Rounds that win the match.
    pub fn wins_needed(&self) -> u32 {
        self.data.round.wins_needed
    }

    pub fn phase(&self) -> Phase {
        self.now.phase
    }

    /// What to draw: between the last two frames, so that motion looks smooth
    /// on fast screens too.
    pub fn view(&self) -> View {
        let mut view = self.now.clone();
        if self.before.round != self.now.round || self.paused {
            return view;
        }
        let share = (self.waiting / FRAME).clamp(0.0, 1.0);
        for (spider, before) in view.spiders.iter_mut().zip(&self.before.spiders) {
            *spider = between(before, spider, share);
        }
        view
    }
}

fn setup(players: usize, seed: u64) -> MatchConfig {
    let player = PlayerSetup { spider: "basic".into() };
    MatchConfig { seed, mode: Mode::Versus, map: "first".into(), players: vec![player; players] }
}

fn between(before: &SpiderView, now: &SpiderView, share: f32) -> SpiderView {
    SpiderView {
        at: before.at.lerp(now.at, share),
        blade: BladeView {
            handle: before.blade.handle.lerp(now.blade.handle, share),
            tip: before.blade.tip.lerp(now.blade.tip, share),
            width: now.blade.width,
        },
        ..now.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Buttons;

    fn game() -> Game {
        let data = crate::files::DataFolder::find().unwrap().read().unwrap();
        Game::new(data, 2, 1).unwrap()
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
