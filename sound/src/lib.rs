//! Every sound of the game. The swords are made of real recordings, and everything
//! else from scratch when the game starts: sines, noise and filters.
//!
//! `bank` makes the sounds, `director` decides what a moment in a match sounds
//! like, and `mixer` plays it all together. Nothing here can change a match, and
//! nothing here knows about Bevy or a loudspeaker: it only fills in numbers.

pub mod bank;
pub mod director;
pub mod hum;
pub mod loudness;
pub mod mixer;
pub mod recordings;
pub mod speed;
pub mod synth;
pub mod wav;

/// Numbers per second and ear.
pub const RATE: u32 = 48_000;
pub const SECOND: f32 = RATE as f32;

/// From decibels to a factor. 0 is as it was, -6 is about half, and from -60 on
/// there's nothing left.
pub fn decibels(value: f32) -> f32 {
    if value <= -60.0 { 0.0 } else { 10.0_f32.powf(value / 20.0) }
}
