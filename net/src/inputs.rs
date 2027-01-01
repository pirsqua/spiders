//! The inputs of one machine's players, frame by frame, without gaps.

use sim::Input;
use std::collections::VecDeque;

/// About two seconds. Nobody is ever that far behind anybody else.
const KEPT: usize = 128;

/// Inputs of which only the latest are kept.
pub struct InputLog {
    players: usize,
    /// The next frame to be added.
    next: u32,
    latest: VecDeque<Vec<Input>>,
}

impl InputLog {
    /// `next` is the first frame that it holds: 0, or later for somebody who has come
    /// back.
    pub fn new(players: usize, next: u32) -> Self {
        InputLog { players, next, latest: VecDeque::new() }
    }

    pub fn players(&self) -> usize {
        self.players
    }

    pub fn next(&self) -> u32 {
        self.next
    }

    pub fn push(&mut self, inputs: Vec<Input>) {
        self.latest.push_back(inputs);
        self.next += 1;
        if self.latest.len() > KEPT {
            self.latest.pop_front();
        }
    }

    /// Adds the inputs for one frame. Frames that were skipped before it repeat
    /// the last inputs, which is what GGRS does when the input delay grows.
    pub fn push_at(&mut self, frame: u32, inputs: Vec<Input>) {
        while self.next < frame {
            let last = self.latest.back().cloned();
            self.push(last.unwrap_or_else(|| vec![Input::default(); self.players]));
        }
        self.push(inputs);
    }

    /// Adds what's new in a packet and says whether anything was. The numbers
    /// come from the network: a packet that doesn't fit is left out as a whole.
    pub fn add(&mut self, first: u32, frames: &[Vec<Input>], up_to: u32) -> bool {
        let end = first as u64 + frames.len() as u64;
        let fits = first <= self.next && end <= u64::from(up_to);
        if !fits || frames.iter().any(|inputs| inputs.len() != self.players) {
            return false;
        }
        let known = (self.next - first) as usize;
        let new = frames.get(known..).unwrap_or_default();
        for inputs in new {
            self.push(inputs.clone());
        }
        !new.is_empty()
    }

    /// Up to `most` frames, starting at `first`. Empty if those aren't here
    /// anymore, or not yet.
    pub fn since(&self, first: u32, most: usize) -> Vec<Vec<Input>> {
        let oldest = self.next - self.latest.len() as u32;
        if first < oldest || first >= self.next {
            return Vec::new();
        }
        self.latest.iter().skip((first - oldest) as usize).take(most).cloned().collect()
    }

    pub fn get(&self, frame: u32) -> Option<&Vec<Input>> {
        let oldest = self.next - self.latest.len() as u32;
        self.latest.get(frame.checked_sub(oldest)? as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(aim: u16) -> Vec<Input> {
        vec![Input { aim, ..Input::default() }]
    }

    #[test]
    fn skipped_frames_repeat_the_last_input() {
        let mut log = InputLog::new(1, 0);
        log.push_at(2, frame(7));
        log.push_at(5, frame(9));
        let aims: Vec<u16> = log.since(0, 10).iter().map(|inputs| inputs[0].aim).collect();
        assert_eq!(aims, [0, 0, 7, 7, 7, 9]);
    }

    #[test]
    fn a_packet_adds_only_what_is_new_and_fits() {
        let mut log = InputLog::new(1, 0);
        assert!(log.add(0, &[frame(1), frame(2)], 100));
        assert!(log.add(1, &[frame(2), frame(3)], 100));
        assert_eq!(log.since(0, 10), [frame(1), frame(2), frame(3)]);
        assert!(!log.add(0, &[frame(1)], 100), "nothing new");
        assert!(!log.add(4, &[frame(5)], 100), "a frame is missing in between");
        assert!(!log.add(u32::MAX, &[frame(5)], u32::MAX), "nonsense");
        assert!(!log.add(3, &[frame(4)], 3), "too far ahead");
        assert!(!log.add(3, &[vec![Input::default(); 2]], 100), "too many players");
        assert_eq!(log.next(), 3);
    }

    #[test]
    fn a_log_can_begin_later() {
        let mut log = InputLog::new(1, 500);
        assert_eq!((log.next(), log.get(499), log.since(500, 9).len()), (500, None, 0));
        log.push_at(502, frame(7));
        assert_eq!(log.since(500, 9), [frame(0), frame(0), frame(7)]);
        assert!(log.since(499, 9).is_empty());
    }

    #[test]
    fn only_the_latest_frames_are_kept() {
        let mut log = InputLog::new(1, 0);
        (0..300).for_each(|i| log.push(frame(i)));
        assert_eq!(log.since(299, 10), [frame(299)]);
        assert_eq!(log.since(10, 10), Vec::<Vec<Input>>::new());
        assert_eq!(log.since(300, 10), Vec::<Vec<Input>>::new());
        assert_eq!(log.get(298), Some(&frame(298)));
        assert_eq!(log.get(10), None);
    }
}
