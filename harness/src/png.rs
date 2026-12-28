//! Writes PNG files without a library. The pixels aren't compressed, which the
//! format allows, and each one is a number in a list of colors. That keeps the
//! file small enough anyway.

pub type Color = [u8; 3];

/// `pixels` go from left to right and from top to bottom, `width` in each row.
/// Each one is a place in `colors`, which can have up to 256.
pub fn file(width: u32, colors: &[Color], pixels: &[u8]) -> Vec<u8> {
    let rows = pixels.chunks(width as usize);
    let height = rows.len() as u32;
    // Every row begins with a 0, for "stored as it is".
    let rows: Vec<u8> = rows.flat_map(|row| [&[0], row].concat()).collect();

    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut size = [width.to_be_bytes(), height.to_be_bytes()].concat();
    // One byte per pixel, colors from a list, and the usual way for the rest.
    size.extend([8, 3, 0, 0, 0]);
    add_part(&mut file, b"IHDR", &size);
    add_part(&mut file, b"PLTE", &colors.concat());
    add_part(&mut file, b"IDAT", &wrapped(&rows));
    add_part(&mut file, b"IEND", &[]);
    file
}

fn add_part(file: &mut Vec<u8>, name: &[u8; 4], content: &[u8]) {
    let content = [name, content].concat();
    file.extend((content.len() as u32 - 4).to_be_bytes());
    file.extend(&content);
    file.extend(crc(&content).to_be_bytes());
}

/// The format wants compressed data. Blocks that say "not compressed" are part
/// of that, each with its length up front, twice.
fn wrapped(bytes: &[u8]) -> Vec<u8> {
    const MOST_IN_A_BLOCK: usize = 65_535;
    let mut result = vec![0x78, 0x01];
    let blocks = bytes.chunks(MOST_IN_A_BLOCK);
    let count = blocks.len();
    for (i, block) in blocks.enumerate() {
        let length = block.len() as u16;
        result.push(u8::from(i + 1 == count));
        result.extend(length.to_le_bytes());
        result.extend((!length).to_le_bytes());
        result.extend(block);
    }
    result.extend(adler(bytes).to_be_bytes());
    result
}

/// The checksum of a part, as the PNG format describes it.
fn crc(bytes: &[u8]) -> u32 {
    let mut sum = u32::MAX;
    for byte in bytes {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            sum = if sum & 1 == 1 { sum >> 1 ^ 0xedb8_8320 } else { sum >> 1 };
        }
    }
    !sum
}

/// The checksum of all pixels.
fn adler(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1, 0);
    for byte in bytes {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    b << 16 | a
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers that other programs get for these texts.
    #[test]
    fn checksums_are_right() {
        assert_eq!(crc(b"123456789"), 0xcbf4_3926);
        assert_eq!(adler(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn a_tiny_file_has_all_its_parts() {
        let file = file(2, &[[0, 0, 0], [255, 0, 0]], &[0, 1, 1, 0]);
        assert!(file.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x02\0\0\0\x02\x08\x03"));
        let pixels = [0x78, 0x01, 1, 6, 0, 0xf9, 0xff, 0, 0, 1, 0, 1, 0];
        assert!(file.windows(pixels.len()).any(|part| part == pixels));
        // Known from the format: this is what every PNG file ends with.
        assert!(file.ends_with(b"\0\0\0\0IEND\xae\x42\x60\x82"));
    }

    #[test]
    fn big_pictures_need_several_blocks() {
        let wrapped = wrapped(&[7; 70_000]);
        assert_eq!(wrapped[..7], [0x78, 0x01, 0, 0xff, 0xff, 0, 0]);
        let second = 2 + 5 + 65_535;
        assert_eq!(wrapped[second..second + 3], [1, 0x71, 0x11]);
        assert_eq!(wrapped.len(), 2 + 5 + 65_535 + 5 + 4_465 + 4);
    }
}
