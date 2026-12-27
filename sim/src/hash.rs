//! One number that stands for a whole state. If two machines get different
//! numbers, their games have drifted apart.

use postcard::ser_flavors::Flavor;
use serde::Serialize;

/// Hashes everything that `value` would write when it's saved.
pub fn hash_of<T: Serialize + ?Sized>(value: &T) -> u64 {
    postcard::serialize_with_flavor(value, Hasher::default()).expect("hashing never fails")
}

/// Takes the place of a file: bytes go in, and only the running hash is kept.
#[derive(Default)]
struct Hasher {
    hash: u64,
    word: u64,
    bytes: u64,
}

impl Hasher {
    fn mix(&mut self) {
        self.hash = (self.hash ^ self.word).wrapping_mul(0x9fb2_1c65_1e98_df25);
        self.hash ^= self.hash >> 29;
        self.word = 0;
    }
}

impl Flavor for Hasher {
    type Output = u64;

    fn try_push(&mut self, byte: u8) -> postcard::Result<()> {
        self.word |= u64::from(byte) << (8 * (self.bytes % 8));
        self.bytes += 1;
        if self.bytes.is_multiple_of(8) {
            self.mix();
        }
        Ok(())
    }

    fn finalize(mut self) -> postcard::Result<u64> {
        self.mix();
        self.word = self.bytes;
        self.mix();
        Ok(self.hash)
    }
}
