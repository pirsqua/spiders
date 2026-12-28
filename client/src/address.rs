//! Reads an address that someone typed, and finds out which one to tell the
//! others.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};

/// Where a match is open unless someone says otherwise.
pub const PORT: u16 = 7777;

/// Where to find the computer that opened a match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    /// Four numbers, or a name.
    host: String,
    port: u16,
}

impl Address {
    /// Understands `192.0.2.10`, `my-computer` and both with `:7777` behind it.
    /// The error is a sentence for the screen.
    pub fn read(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Type the address that the other player sees in the lobby.".into());
        }
        if text.starts_with('[') || text.matches(':').count() > 1 {
            return Err("Only addresses like 192.0.2.10 work, not the long ones (IPv6).".into());
        }
        let (host, port) = match text.split_once(':') {
            Some((host, port)) => (host, read_port(port)?),
            None => (text, PORT),
        };
        check_host(host)?;
        Ok(Address { host: host.into(), port })
    }

    /// Turns a name into numbers. That can take seconds, so it doesn't belong
    /// where pictures are drawn.
    pub fn look_up(&self) -> Result<SocketAddr, String> {
        let found = (self.host.as_str(), self.port).to_socket_addrs();
        found
            .ok()
            .and_then(|mut addresses| addresses.find(SocketAddr::is_ipv4))
            .ok_or(format!("I can't find a computer called {}.", self.host))
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", with_port(&self.host, self.port))
    }
}

/// The port only matters to people when it isn't the usual one.
pub fn with_port(host: &str, port: u16) -> String {
    if port == PORT { host.into() } else { format!("{host}:{port}") }
}

pub fn read_port(text: &str) -> Result<u16, String> {
    let port = text.parse().ok().filter(|port| *port > 0);
    port.ok_or("The port, behind the colon, is a number from 1 to 65535.".into())
}

fn check_host(host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Err("Before the colon there has to be an address.".into());
    }
    if host.chars().all(|c| c.is_ascii_digit() || c == '.') {
        let four_numbers = host.parse::<Ipv4Addr>();
        let for_one_computer =
            |ip: &Ipv4Addr| !ip.is_unspecified() && !ip.is_broadcast() && !ip.is_multicast();
        return match four_numbers.ok().filter(for_one_computer) {
            Some(_) => Ok(()),
            None => Err("An address has four numbers up to 255, like 192.0.2.10.".into()),
        };
    }
    let odd = host.chars().find(|c| !c.is_ascii_alphanumeric() && !"-._".contains(*c));
    match odd {
        Some(c) if c.is_whitespace() => Err("An address has no spaces in it.".into()),
        Some(c) => Err(format!("An address can't have {c} in it.")),
        None => Ok(()),
    }
}

/// An address of this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub ip: Ipv4Addr,
    /// Who can use it.
    pub reach: &'static str,
}

/// Any address on the internet will do. This one is set aside for examples in
/// texts, so nobody has it.
const OUTSIDE: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);
/// Tailscale answers here on every computer that it runs on.
const TAILSCALE: Ipv4Addr = Ipv4Addr::new(100, 100, 100, 100);

/// What the others can type to get here. Empty without a network.
pub fn own_addresses() -> Vec<Own> {
    let mut found: Vec<Own> = Vec::new();
    for towards in [OUTSIDE, TAILSCALE] {
        let ip = source(towards).filter(|ip| !ip.is_loopback() && !ip.is_unspecified());
        if let Some(ip) = ip.filter(|ip| found.iter().all(|own| own.ip != *ip)) {
            let reach = if is_tailscale(ip) { "through Tailscale" } else { "in the same network" };
            found.push(Own { ip, reach });
        }
    }
    found
}

/// Which address of ours the system would use to reach another one. Rust can't
/// list network cards, but this gives the same answer. Connecting a UDP socket
/// sends nothing, it only makes the system pick a way.
fn source(towards: Ipv4Addr) -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((towards, PORT)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    }
}

/// Tailscale hands out addresses from 100.64.0.0 to 100.127.255.255.
fn is_tailscale(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    first == 100 && (64..128).contains(&second)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<(String, u16), String> {
        Address::read(text).map(|address| (address.host, address.port))
    }

    #[test]
    fn an_address_works_with_and_without_a_port() {
        assert_eq!(read("192.0.2.10"), Ok(("192.0.2.10".into(), PORT)));
        assert_eq!(read(" 192.0.2.10:9000\n"), Ok(("192.0.2.10".into(), 9000)));
        assert_eq!(read("my-computer"), Ok(("my-computer".into(), PORT)));
        assert_eq!(read("deck.example.net:80"), Ok(("deck.example.net".into(), 80)));
    }

    #[test]
    fn a_typo_gets_a_sentence_that_says_what_to_change() {
        let typos = [
            ("", "Type the address"),
            ("   ", "Type the address"),
            (":7777", "Before the colon"),
            ("192.0.2", "four numbers"),
            ("192.0.2.256", "four numbers"),
            ("192.0.2.10.5", "four numbers"),
            ("0.0.0.0", "four numbers"),
            ("192.0.2.10:", "The port"),
            ("192.0.2.10:0", "The port"),
            ("192.0.2.10:65536", "The port"),
            ("192.0.2.10:seven", "The port"),
            ("192.0.2.10 7777", "no spaces"),
            ("http//example", "can't have /"),
            ("::1", "IPv6"),
            ("[::1]:7777", "IPv6"),
        ];
        for (typed, expected) in typos {
            let problem = read(typed).expect_err(typed);
            assert!(problem.contains(expected), "\"{typed}\" gives: {problem}");
        }
    }

    #[test]
    fn numbers_are_found_without_asking_anyone() {
        let address = Address::read("127.0.0.1:9000").unwrap();
        assert_eq!(address.look_up(), Ok(SocketAddr::from(([127, 0, 0, 1], 9000))));
    }

    #[test]
    fn the_port_is_only_shown_when_it_is_not_the_usual_one() {
        assert_eq!(Address::read("192.0.2.10:7777").unwrap().to_string(), "192.0.2.10");
        assert_eq!(Address::read("192.0.2.10:7778").unwrap().to_string(), "192.0.2.10:7778");
    }

    #[test]
    fn own_addresses_are_ones_that_others_can_use() {
        for own in own_addresses() {
            assert!(!own.ip.is_loopback() && !own.ip.is_unspecified());
        }
        assert!(is_tailscale(Ipv4Addr::new(100, 64, 0, 1)));
        assert!(!is_tailscale(Ipv4Addr::new(100, 128, 0, 1)));
    }
}
