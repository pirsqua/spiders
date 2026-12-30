//! What makes each map look like a place of its own: the view behind it, the color
//! of its edges and lamps, and what its islands hang on. A map file names one of
//! these as `look`.

use crate::paint::Ink;
use crate::pass;
use crate::valley::{self, Backdrop};
use sim::Vec2;

pub struct Scenery {
    pub backdrop: fn(Vec2) -> Backdrop,
    /// The little that edges shine by themselves: what faces the sky, and what faces
    /// the ground.
    pub edges: [Ink; 2],
    /// Under short platforms, and under long ones.
    pub lamps: [Ink; 2],
    pub hangs_on: Tie,
    /// What a tunnel looks like from the inside, once you can see into it, and its
    /// lamps.
    pub inside: Ink,
    pub inside_lamps: Ink,
}

/// What an island hangs on.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Tie {
    /// Old steel, two bars and a zigzag.
    Girder(Ink),
    /// Two thin ropes with a wheel at the top.
    Rope(Ink),
}

/// A valley of dead radio dishes at dusk. Every map has this one unless its file
/// says something else.
static VALLEY: Scenery = Scenery {
    backdrop: valley::paint,
    edges: [Ink::hex(0xb9b4ff), Ink::hex(0xd987b8)],
    lamps: [Ink::hex(0x3a56ff), Ink::hex(0xa03cff)],
    hangs_on: Tie::Girder(Ink::hex(0x2a2348)),
    inside: Ink::hex(0x120d1c),
    inside_lamps: Ink::hex(0xa03cff),
};

/// A mountain pass on a clear, cold night.
static PASS: Scenery = Scenery {
    backdrop: pass::paint,
    edges: [Ink::hex(0xb4f2ff), Ink::hex(0xe8c08a)],
    lamps: [Ink::hex(0x9fe8ff), Ink::hex(0xffce70)],
    hangs_on: Tie::Rope(Ink::hex(0x17343f)),
    inside: Ink::hex(0x1d1710),
    inside_lamps: Ink::hex(0xffc25c),
};

/// The names that map files can use.
const ALL: [(&str, &Scenery); 2] = [("valley", &VALLEY), ("pass", &PASS)];

/// A name that nobody knows is no reason not to play.
pub fn scenery(look: &str) -> &'static Scenery {
    ALL.iter().find(|(name, _)| *name == look).map_or(&VALLEY, |(_, scenery)| scenery)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DataFolder;

    #[test]
    fn every_look_in_a_map_file_exists_and_the_big_maps_differ() {
        let data = DataFolder::find().unwrap().read().unwrap();
        for (file, map) in &data.maps {
            let is_known = map.look.is_empty() || ALL.iter().any(|(name, _)| *name == map.look);
            assert!(is_known, "{file} wants to look like {}", map.look);
        }
        assert_ne!(data.maps["bridge"].look, data.maps["switchback"].look);
    }
}
