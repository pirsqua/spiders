//! Players that press buttons on their own. They only see what a person sees,
//! and the sim can't tell them from one.

use sim::{AIM_STEPS, Buttons, Input, Vec2, View};

/// Goes for the nearest other spider, with some randomness. The same seed and
/// the same match always give the same inputs.
#[derive(Clone)]
pub struct Bot {
    random: u64,
    /// What it does until it thinks again.
    plan: Input,
    frames_left: u32,
}

impl Bot {
    pub fn new(seed: u64) -> Self {
        let random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        Bot { random, plan: Input::default(), frames_left: 0 }
    }

    /// A random number below `end`.
    fn below(&mut self, end: u32) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 32) as u32 % end
    }

    pub fn next(&mut self, view: &View, player: usize) -> Input {
        let way = way_to_nearest(view, player);
        if self.frames_left == 0 {
            self.think(way);
        }
        self.frames_left -= 1;
        // The weapon waves past the other spider, to hit it with some speed.
        let wave = (view.frame * 45) % 512;
        let wave = wave.min(512 - wave) as u16;
        let aim = Input::steps(way, self.plan.aim) + AIM_STEPS - 128 + wave;
        Input { aim: aim % AIM_STEPS, ..self.plan }
    }

    fn think(&mut self, way: Vec2) {
        self.frames_left = 8 + self.below(40);
        let one_in = |bot: &mut Self, count, button| if bot.below(count) == 0 { button } else { 0 };
        let mut buttons = one_in(self, 3, Buttons::JUMP) | one_in(self, 4, Buttons::USE);
        // Far away, a web is the fastest way. But it lets go now and then, or it
        // could hang on one behind a wall for the rest of the match.
        let is_far = way.length() > 5.0;
        if (is_far && self.below(5) > 0) || self.below(4) == 0 {
            buttons |= Buttons::WEB;
        }
        // Mostly up, and a bit towards the other one.
        let web = Vec2::new(way.x.signum() * self.below(10) as f32 / 10.0, 0.8);
        let walk = Vec2::new(way.x.signum(), way.y.signum() * 0.5);
        let walk = if self.below(6) == 0 { -walk } else { walk };
        self.plan = Input::new(walk, Input::steps(way, 0), Input::steps(web, 0), buttons);
    }
}

fn way_to_nearest(view: &View, player: usize) -> Vec2 {
    let Some(me) = view.players[player].spider else { return Vec2::X };
    let others = view.spiders.iter().enumerate().filter(|(i, spider)| *i != me && !spider.limp);
    others
        .map(|(_, spider)| spider.at - view.spiders[me].at)
        .min_by(|a, b| a.length().total_cmp(&b.length()))
        .unwrap_or(Vec2::X)
}
