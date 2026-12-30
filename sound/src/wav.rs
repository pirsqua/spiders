//! Sound files with two channels, 16 bits each.

use crate::RATE;
use std::path::Path;

pub fn write(file: &Path, sound: &[[f32; 2]]) -> Result<(), String> {
    let mut bytes = Vec::new();
    let size = sound.len() as u32 * 4;
    bytes.extend(b"RIFF");
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend([1_u16, 2].map(u16::to_le_bytes).concat());
    bytes.extend([RATE, RATE * 4].map(u32::to_le_bytes).concat());
    bytes.extend([4_u16, 16].map(u16::to_le_bytes).concat());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for value in sound.as_flattened() {
        bytes.extend(((value * 32767.0).round() as i16).to_le_bytes());
    }
    std::fs::write(file, bytes).map_err(|error| format!("{}: {error}", file.display()))
}
