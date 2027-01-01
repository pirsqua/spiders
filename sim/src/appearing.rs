//! Which weapons appear around the map during a round, and how often. People pick it
//! before a match, and how long "few" and "many" make them wait is in the feel file.

use crate::WeaponKind;
use crate::data::{Pace, SpawnRules};
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// What's picked for a match. Without a pick it's just what the feel file says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponPicks {
    pub often: Often,
    /// The kinds that don't appear. `Blade` is a loose sword: everybody still begins
    /// with their own.
    pub off: Vec<WeaponKind>,
}

/// How many weapons appear.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Often {
    Never,
    Few,
    #[default]
    Normal,
    Many,
}

impl WeaponPicks {
    /// Nothing appears, so it's a fight with swords.
    pub fn is_swords_only(&self) -> bool {
        self.often == Often::Never || WeaponKind::ALL.iter().all(|kind| self.off.contains(kind))
    }
}

/// The feel file and the pick for this match, put together.
#[derive(Clone)]
pub struct Appearing {
    pub first: f32,
    pub every: f32,
    /// Nothing ever appears if this is 0.
    pub most: u8,
    /// How often each kind comes, compared with each other.
    weights: [(WeaponKind, usize); 5],
}

impl Appearing {
    pub fn new(rules: &SpawnRules, picks: &WeaponPicks) -> Self {
        let SpawnRules { first, every, most, .. } = *rules;
        let normal = Pace { first, every, most };
        let pace = match picks.often {
            Often::Never => Pace { most: 0, ..normal },
            Often::Few => rules.few.clone().unwrap_or(normal),
            Often::Normal => normal,
            Often::Many => rules.many.clone().unwrap_or(normal),
        };
        // This order counts for what a random number means, so it has to stay.
        let weights = [
            (WeaponKind::Pistol, rules.pistols),
            (WeaponKind::Shotgun, rules.shotguns),
            (WeaponKind::Grenade, rules.grenades),
            (WeaponKind::Spear, rules.spears),
            (WeaponKind::Blade, rules.swords),
        ];
        let weights = weights.map(|(kind, weight)| {
            (kind, if picks.off.contains(&kind) { 0 } else { usize::from(weight) })
        });
        let has_any = weights.iter().any(|(_, weight)| *weight > 0);
        let most = if has_any { pace.most } else { 0 };
        Appearing { first: pace.first, every: pace.every, most, weights }
    }

    /// Everything that a random number is drawn from in `kind`.
    pub fn sum(&self) -> usize {
        self.weights.iter().map(|(_, weight)| weight).sum()
    }

    /// The kind that this number below `sum` stands for.
    pub fn kind(&self, mut roll: usize) -> WeaponKind {
        for (kind, weight) in self.weights {
            if roll < weight {
                return kind;
            }
            roll -= weight;
        }
        WeaponKind::Blade
    }
}
