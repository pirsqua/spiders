//! Reports what happened in the match, once, although frames get played again
//! with corrected inputs.
//!
//! Sounds and sparks can't wait, so most events are passed on right away. Now
//! and then one of them turns out not to have happened. What decides the match
//! is held back until nothing can change it anymore.

use sim::{Event, EventKind};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct EventLog {
    /// Passed on already, from frames that may still be played again.
    passed_on: Vec<Event>,
    /// The same, from frames that are being played again right now. If it
    /// happens again, it isn't news.
    before: Vec<Event>,
    /// Important ones, by frame, waiting for it to be final.
    held_back: BTreeMap<u32, Vec<Event>>,
    /// Ready for the caller.
    news: Vec<Event>,
}

impl EventLog {
    /// Everything after this frame is about to be played again.
    pub fn go_back_to(&mut self, frame: u32) {
        self.before.extend(self.passed_on.extract_if(.., |event| event.frame > frame));
        self.held_back.split_off(&(frame + 1));
    }

    /// What happened in one frame.
    pub fn add(&mut self, events: &[Event]) {
        for event in events {
            if is_decisive(&event.kind) {
                self.held_back.entry(event.frame).or_default().push(*event);
                continue;
            }
            // With corrected inputs, the same thing often happens a frame
            // earlier or later, or a little faster. That's no second sound.
            let same = self.before.iter().position(|old| is_same(&old.kind, &event.kind));
            match same {
                Some(i) => drop(self.before.remove(i)),
                None => self.news.push(*event),
            }
            self.passed_on.push(*event);
        }
    }

    /// Nothing up to this frame can change anymore.
    pub fn finish(&mut self, final_frame: u32) {
        self.before.clear();
        self.passed_on.retain(|event| event.frame > final_frame);
        let later = self.held_back.split_off(&(final_frame + 1));
        let ready = std::mem::replace(&mut self.held_back, later);
        self.news.extend(ready.into_values().flatten());
    }

    pub fn take(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.news)
    }
}

fn is_decisive(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::KnockedOut { .. } | EventKind::RoundOver { .. } | EventKind::MatchOver { .. }
    )
}

/// The same thing happening to the same spiders. Place and speed may differ.
fn is_same(a: &EventKind, b: &EventKind) -> bool {
    let who = |kind: &EventKind| match *kind {
        EventKind::RoundStarted { round } => (Some(round as usize), None),
        EventKind::Jumped { spider }
        | EventKind::Leapt { spider, .. }
        | EventKind::Landed { spider, .. }
        | EventKind::WebStuck { spider, .. }
        | EventKind::WebMissed { spider, .. }
        | EventKind::WebReleased { spider }
        | EventKind::TouchedLava { spider, .. }
        | EventKind::KnockedOut { spider, .. } => (Some(spider), None),
        EventKind::Grabbed { spider, item }
        | EventKind::Thrown { spider, item, .. }
        | EventKind::Recalled { spider, item }
        | EventKind::Armed { spider, item } => (Some(spider), Some(item)),
        EventKind::Stuck { item, on } => (Some(on), Some(item)),
        EventKind::Blast { item, by, .. } => (by, Some(item)),
        EventKind::Broke { item, .. } | EventKind::Spawned { item, .. } => (None, Some(item)),
        EventKind::Shot { spider, .. } => (Some(spider), None),
        EventKind::ShotBounced { .. } | EventKind::ShotEnded { .. } => (None, None),
        EventKind::Clash { spiders: [a, b], .. } => (Some(a), Some(b)),
        EventKind::Hit { by, target, .. } => (Some(by), Some(target)),
        EventKind::RoundOver { winner } => (winner, None),
        EventKind::MatchOver { winner } => (Some(winner), None),
    };
    std::mem::discriminant(a) == std::mem::discriminant(b) && who(a) == who(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(frame: u32, kind: EventKind) -> Event {
        Event { frame, number: 0, kind }
    }

    fn landed(frame: u32, speed: f32) -> Event {
        event(frame, EventKind::Landed { spider: 1, speed })
    }

    fn knocked_out(frame: u32, spider: usize) -> Event {
        event(frame, EventKind::KnockedOut { spider, by: None, burnt: false })
    }

    #[test]
    fn a_landing_that_moves_a_little_is_reported_once() {
        let mut log = EventLog::default();
        log.add(&[landed(10, 3.0)]);
        assert_eq!(log.take().len(), 1);
        log.go_back_to(8);
        log.add(&[]);
        log.add(&[]);
        log.add(&[landed(11, 3.2)]);
        log.finish(8);
        assert_eq!(log.take(), []);
        // Another landing later on is a new one.
        log.add(&[landed(14, 1.0)]);
        assert_eq!(log.take().len(), 1);
    }

    #[test]
    fn something_that_only_shows_up_after_going_back_is_reported() {
        let mut log = EventLog::default();
        log.add(&[]);
        log.go_back_to(4);
        log.add(&[landed(5, 2.0)]);
        assert_eq!(log.take(), [landed(5, 2.0)]);
    }

    #[test]
    fn a_knockout_waits_until_its_frame_is_final() {
        let mut log = EventLog::default();
        log.add(&[knocked_out(20, 0)]);
        log.finish(19);
        assert_eq!(log.take(), []);
        log.finish(20);
        assert_eq!(log.take(), [knocked_out(20, 0)]);
        log.finish(21);
        assert_eq!(log.take(), []);
    }

    #[test]
    fn a_wrong_knockout_is_never_reported() {
        let mut log = EventLog::default();
        log.add(&[knocked_out(20, 0)]);
        log.go_back_to(18);
        log.add(&[knocked_out(21, 1)]);
        log.finish(30);
        assert_eq!(log.take(), [knocked_out(21, 1)]);
    }
}
