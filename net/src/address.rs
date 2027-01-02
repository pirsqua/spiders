//! Where another machine is. There are two kinds of answers to that, and everything above
//! the transports treats them the same.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Address {
    /// In the same network, or wherever else a plain packet gets to.
    Ip(SocketAddr),
    /// In another home. Nobody knows where that is, only the key that this machine has made
    /// for itself, and `iroh.rs` finds the way there.
    Key(Key),
}

/// The public half of a pair of keys. Whoever answers to it has the secret half.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Key(pub [u8; 32]);

/// What a key begins with as text, so that it's never taken for the name of a computer.
const KEY: &str = "key:";

impl From<SocketAddr> for Address {
    fn from(address: SocketAddr) -> Self {
        Address::Ip(address)
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Address::Ip(address) => write!(f, "{address}"),
            Address::Key(Key(bytes)) => {
                write!(f, "{KEY}")?;
                bytes.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
            }
        }
    }
}

impl FromStr for Address {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("\"{text}\" is no address");
        let Some(digits) = text.strip_prefix(KEY) else {
            return text.parse().map(Address::Ip).map_err(|_| wrong());
        };
        let mut key = [0; 32];
        if digits.len() != 2 * key.len() || !digits.is_ascii() {
            return Err(wrong());
        }
        for (i, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&digits[2 * i..2 * i + 2], 16).map_err(|_| wrong())?;
        }
        Ok(Address::Key(Key(key)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds_survive_as_text() {
        let key = Address::Key(Key(std::array::from_fn(|i| (i * 8) as u8)));
        for address in [Address::Ip("10.0.0.1:7777".parse().unwrap()), key] {
            assert_eq!(address.to_string().parse(), Ok(address));
        }
        assert!(key.to_string().starts_with("key:00081018"));
        for wrong in ["", "10.0.0.1", "key:", "key:00", &format!("key:{}", "xy".repeat(32))] {
            assert!(wrong.parse::<Address>().is_err(), "{wrong}");
        }
    }
}
