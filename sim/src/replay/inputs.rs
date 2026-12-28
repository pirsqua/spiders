//! Inputs, stored so that only changes take up space. Most frames repeat what
//! was pressed in the frame before, at least for some players.
//!
//! Every frame begins with a number. If it's 0, then for each player comes a
//! byte that says which of their eight input bytes are new, and then those
//! bytes. Any other number counts frames in which nobody changed anything.

use crate::Input;
use alloc::vec;
use alloc::vec::Vec;

/// `inputs` has one entry per player, frame after frame. Before the first
/// frame, everyone counts as at rest, so each part can be read on its own.
pub fn pack(inputs: &[Input], players: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut before = vec![Input::default(); players];
    let mut same = 0;
    for frame in inputs.chunks_exact(players) {
        if frame == before && same < u8::MAX {
            same += 1;
            continue;
        }
        push_count(&mut same, &mut out);
        out.push(0);
        for (now, before) in frame.iter().zip(&mut before) {
            let bytes = now.to_bytes().into_iter().zip(before.to_bytes()).enumerate();
            let new: Vec<_> = bytes.filter(|(_, (now, before))| now != before).collect();
            out.push(new.iter().fold(0, |mask, (i, _)| mask | 1 << i));
            out.extend(new.iter().map(|(_, (now, _))| now));
            *before = *now;
        }
    }
    push_count(&mut same, &mut out);
    out
}

fn push_count(same: &mut u8, out: &mut Vec<u8>) {
    if *same > 0 {
        out.push(*same);
        *same = 0;
    }
}

/// The opposite of `pack`. Nothing if the bytes don't give exactly this many
/// frames.
pub fn unpack(bytes: &[u8], players: usize, frames: usize) -> Option<Vec<Input>> {
    let mut bytes = bytes.iter().copied();
    let mut now = vec![Input::default(); players];
    let mut out = Vec::with_capacity(players * frames);
    while out.len() < players * frames {
        let same = usize::from(bytes.next()?);
        if same > 0 {
            if out.len() + same * players > players * frames {
                return None;
            }
            out.extend((0..same).flat_map(|_| &now));
            continue;
        }
        for input in &mut now {
            let mask = bytes.next()?;
            let mut all = input.to_bytes();
            for (i, byte) in all.iter_mut().enumerate() {
                if mask & 1 << i != 0 {
                    *byte = bytes.next()?;
                }
            }
            *input = Input::from_bytes(all);
        }
        out.extend(&now);
    }
    bytes.next().is_none().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(aim: u16, buttons: u16) -> Input {
        Input { move_x: -127, aim, buttons, ..Input::default() }
    }

    #[test]
    fn inputs_come_back_the_way_they_were() {
        for players in [1, 2, 5] {
            // Some frames repeat the one before, and some don't.
            let frame =
                |i: usize| (0..players).map(move |p| input((i / 7 * p) as u16, i as u16 / 9));
            let inputs: Vec<Input> = (0..60).flat_map(frame).collect();
            let bytes = pack(&inputs, players);
            assert_eq!(unpack(&bytes, players, 60), Some(inputs));
            // More or fewer frames than there are, or a piece missing at the end.
            assert_eq!(unpack(&bytes, players, 59), None);
            assert_eq!(unpack(&bytes, players, 61), None);
            assert_eq!(unpack(&bytes[..bytes.len() - 1], players, 60), None);
        }
    }

    #[test]
    fn standing_still_takes_no_space() {
        let inputs = vec![input(200, 1); 4 * 60];
        // One frame where all four say what they press, and a count for the rest.
        assert_eq!(pack(&inputs, 4).len(), 1 + 4 * (1 + 3) + 1);
        assert_eq!(pack(&vec![Input::default(); 4 * 60], 4), [60]);
    }
}
