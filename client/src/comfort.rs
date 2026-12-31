//! How much the picture shakes and flashes when something hits. That's a matter of
//! taste, and some people get a headache from it, so everybody sets it for their own
//! screen. It's only about what one screen shows: a match never knows.

/// How much of something there is.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Amount {
    Off,
    Less,
    /// As it's meant to be.
    #[default]
    Full,
}

impl Amount {
    /// From left to right.
    pub const ALL: [Amount; 3] = [Amount::Off, Amount::Less, Amount::Full];

    pub fn name(self) -> &'static str {
        match self {
            Amount::Off => "off",
            Amount::Less => "less",
            Amount::Full => "full",
        }
    }

    /// Everything that isn't one of the names is what it's meant to be.
    pub fn read(name: &str) -> Self {
        Self::ALL.into_iter().find(|amount| amount.name() == name).unwrap_or_default()
    }

    /// What's left of it, from 0 to 1.
    pub fn share(self) -> f32 {
        match self {
            Amount::Off => 0.0,
            Amount::Less => 0.4,
            Amount::Full => 1.0,
        }
    }

    /// The next one to the left or to the right. It ends at both ends.
    pub fn turned(self, by: isize) -> Self {
        Self::ALL[(self as usize).saturating_add_signed(by).min(Self::ALL.len() - 1)]
    }

    /// The next one, and after the last one the first again.
    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Comfort {
    /// How far a hit pushes and turns the camera, and how far the colors slide apart.
    pub shake: Amount,
    /// How brightly it lights up the room.
    pub flashes: Amount,
}
