//! The mixer always makes 48,000 numbers per second. Some loudspeakers want
//! another count, and this finds the values in between.

use crate::SECOND;
use crate::mixer::{Mixer, Order};

pub struct Player {
    mixer: Mixer,
    /// How far to go in the mixer's time for one number.
    step: f64,
    at: f64,
    last: [[f32; 2]; 4],
}

impl Player {
    pub fn new(mixer: Mixer) -> Self {
        Player { mixer, step: 1.0, at: 0.0, last: [[0.0; 2]; 4] }
    }

    /// How many numbers per second the loudspeaker wants.
    pub fn set_rate(&mut self, rate: u32) {
        self.step = f64::from(SECOND) / f64::from(rate.max(1));
    }

    pub fn obey(&mut self, order: Order) {
        self.mixer.obey(order);
    }

    pub fn both(&mut self) -> [f32; 2] {
        if self.step == 1.0 {
            return self.mixer.both();
        }
        self.at += self.step;
        while self.at >= 1.0 {
            self.at -= 1.0;
            self.last.rotate_left(1);
            self.last[3] = self.mixer.both();
        }
        // A smooth curve through the four values around this moment.
        let t = self.at as f32;
        [0, 1].map(|ear| {
            let [a, b, c, d] = self.last.map(|both| both[ear]);
            let curve = (3.0 * (b - c) + d - a) * t + 2.0 * a - 5.0 * b + 4.0 * c - d;
            b + 0.5 * t * (c - a + t * curve)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::{Bank, Sound};
    use crate::mixer::Play;
    use std::sync::Arc;

    #[test]
    fn sounds_the_same_on_every_loudspeaker() {
        let bank = Arc::new(Bank::new());
        // How long it is and how much there is of it, whatever the count.
        let measure = |rate: u32| {
            let mut player = Player::new(Mixer::new(bank.clone()));
            player.set_rate(rate);
            player.obey(Order::Play(Play::new(Sound::RoundWon)));
            let sound: Vec<f32> = (0..rate).map(|_| player.both()[0]).collect();
            sound.iter().map(|value| value * value).sum::<f32>() / rate as f32
        };
        let right = measure(48_000);
        for rate in [22_050, 44_100, 96_000, 192_000] {
            let share = measure(rate) / right;
            assert!((0.95..1.05).contains(&share), "{share} at {rate}");
        }
    }
}
