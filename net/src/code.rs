//! The code that one friend sends to the others, so that they find the match.
//!
//! Nobody keeps a list of codes, so there's no server of ours. The code itself leads to the
//! key that the opener's computer answers to: everybody who has the code works out the same
//! key from it. That also means that whoever has the code can join, or open a match under it.

use crate::address::{Address, Key};
use ::iroh::SecretKey;
use std::fmt;
use std::str::FromStr;

/// So many letters are quick to type with a gamepad. There are a billion codes, and a
/// stranger who guesses one only gets into a lobby, where everybody sees them.
pub const CODE_LENGTH: usize = 6;

/// Digits and capital letters, without the ones that look like another one: I and L like 1,
/// O like 0, and U like V.
pub const CODE_LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Every version of the game has to find the same key, so this never changes.
const PURPOSE: &str = "spiders, from the code of an online match to its key";
/// Trying out all codes takes years like this, and one of them a few hundredths of a second.
const ROUNDS: u32 = 1 << 19;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Code([u8; CODE_LENGTH]);

impl Code {
    /// One that nobody else has.
    pub fn random() -> Self {
        let random = SecretKey::generate().to_bytes();
        Code(std::array::from_fn(|i| CODE_LETTERS[usize::from(random[i] % 32)]))
    }

    /// What the opener proves who they are with. Takes a moment, so it doesn't belong where
    /// pictures are drawn.
    pub(crate) fn secret(&self) -> SecretKey {
        let mut bytes = blake3::derive_key(PURPOSE, &self.0);
        for _ in 0..ROUNDS {
            bytes = *blake3::hash(&bytes).as_bytes();
        }
        SecretKey::from_bytes(&bytes)
    }

    /// Where the opener is. Takes as long.
    pub fn address(&self) -> Address {
        Address::Key(Key(*self.secret().public().as_bytes()))
    }
}

/// Two short pieces are easier to read out than a long one.
impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (i, letter) in self.0.iter().enumerate() {
            if i == CODE_LENGTH / 2 {
                write!(f, "-")?;
            }
            write!(f, "{}", char::from(*letter))?;
        }
        Ok(())
    }
}

/// Small letters, spaces and a missing dash don't matter, and neither does a letter that
/// was taken for the one that looks like it.
impl FromStr for Code {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let mut letters = text.chars().filter(|c| !matches!(c, '-' | ' '));
        let mut code = [0; CODE_LENGTH];
        for letter in &mut code {
            *letter = match letters.next().ok_or(())?.to_ascii_uppercase() {
                'O' => b'0',
                'I' | 'L' => b'1',
                'U' => b'V',
                other => u8::try_from(other).map_err(|_| ())?,
            };
            if !CODE_LETTERS.contains(letter) {
                return Err(());
            }
        }
        letters.next().map_or(Ok(Code(code)), |_| Err(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_can_be_typed_in_many_ways() {
        let code: Code = "K7M-2Q0".parse().unwrap();
        for text in ["k7m2q0", " K7M 2QO ", "K7M2QO", "k7m-2qo"] {
            assert_eq!(text.parse(), Ok(code), "{text}");
        }
        assert_eq!(code.to_string(), "K7M-2Q0");
        assert_eq!("iluiou".parse::<Code>().unwrap().to_string(), "11V-10V");
        for wrong in ["", "K7M2Q", "K7M2Q00", "K7M2Q.", "10.0.0.1", "K7M2Qé", "Kéééé0"] {
            assert!(wrong.parse::<Code>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn everybody_with_the_code_finds_the_same_key() {
        let code: Code = "K7M-2QX".parse().unwrap();
        // If this changes, older and newer games don't find each other anymore, and can't
        // even say so.
        let known = "key:9ef767d0fe7e12b6a54da874e97162e74f5d432e83b80e052cc34ce40e27e54e";
        assert_eq!(code.address().to_string(), known);
        assert_ne!(Code::random(), Code::random());
    }
}
