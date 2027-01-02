//! How bytes get from one machine to another. There are three versions: plain UDP here, the
//! way into other homes in `iroh.rs`, and a pretend network for tests in `fake.rs`.

use crate::address::Address;
use crate::iroh::IrohTransport;
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};

/// Sends and receives packets without ever waiting. Packets can get lost, come
/// late, twice or in another order. Everything built on top expects that.
pub trait Transport: Send + Sync {
    fn send(&mut self, to: Address, bytes: &[u8]);

    /// The next packet that has arrived, if there is one, and who sent it.
    fn receive(&mut self) -> Option<(Address, Vec<u8>)>;

    /// There will soon be something to say to this machine. Where it takes a while to find
    /// the way, that can begin now.
    fn prepare(&mut self, _to: Address) {}

    /// How packets get to this machine at the moment.
    fn route(&self, _to: Address) -> Route {
        Route::Direct
    }

    /// Whether others can find us.
    fn signal(&self) -> Signal {
        Signal::Good
    }

    /// Waits until everything is on its way, but never for long. Only for the moment before
    /// the program ends.
    fn finish(&mut self) {}
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// From one to the other, without anybody in between.
    Direct,
    /// Through a computer on the internet that passes them on, because the routers let
    /// nothing else through. That makes the way longer.
    Relay,
    /// There's none yet, and this is why.
    None(Trouble),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// It's too early to say.
    Looking,
    /// It's us who can't reach the internet.
    Offline,
    /// Nobody has used this key lately.
    Unknown,
    /// Somebody has, but doesn't answer.
    Silent,
}

/// Like the bars on a telephone.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    Looking,
    Good,
    Offline,
}

/// More than any packet of ours, so a bigger one shows up as too long.
const BUFFER: usize = 2048;

pub struct UdpTransport {
    socket: UdpSocket,
}

impl UdpTransport {
    /// Listens on this address, for example `0.0.0.0:7777` for everyone who
    /// can reach this computer. Port 0 lets the system pick a free one.
    pub fn bind(address: SocketAddr) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(address)?;
        socket.set_nonblocking(true)?;
        Ok(UdpTransport { socket })
    }

    pub fn local_address(&self) -> std::io::Result<SocketAddr> {
        self.socket.local_addr()
    }
}

impl Transport for UdpTransport {
    fn send(&mut self, to: Address, bytes: &[u8]) {
        let Address::Ip(to) = to else { return };
        // A packet that can't be sent is the same as a lost one: whatever
        // matters is sent again anyway.
        let _ = self.socket.send_to(bytes, to);
    }

    fn receive(&mut self) -> Option<(Address, Vec<u8>)> {
        let mut buffer = [0; BUFFER];
        // Windows reports "nobody listens there" for an earlier send as an
        // error of the next receive. The packets behind it still count.
        for _ in 0..16 {
            match self.socket.recv_from(&mut buffer) {
                Ok((length, from)) => return Some((from.into(), buffer[..length].to_vec())),
                Err(error) if error.kind() == ErrorKind::ConnectionReset => {}
                Err(_) => return None,
            }
        }
        None
    }
}

/// Both ways at once, for whoever opens a match: friends in the same network can type an
/// address, and the others a code. Either of them can be missing.
pub struct Ways {
    pub udp: Option<UdpTransport>,
    pub iroh: Option<IrohTransport>,
}

impl Ways {
    fn to(&self, address: Address) -> Option<&dyn Transport> {
        match address {
            Address::Ip(_) => self.udp.as_ref().map(|it| it as _),
            Address::Key(_) => self.iroh.as_ref().map(|it| it as _),
        }
    }
}

impl Transport for Ways {
    fn send(&mut self, to: Address, bytes: &[u8]) {
        match to {
            Address::Ip(_) => self.udp.iter_mut().for_each(|it| it.send(to, bytes)),
            Address::Key(_) => self.iroh.iter_mut().for_each(|it| it.send(to, bytes)),
        }
    }

    fn receive(&mut self) -> Option<(Address, Vec<u8>)> {
        let udp = self.udp.as_mut().and_then(Transport::receive);
        udp.or_else(|| self.iroh.as_mut()?.receive())
    }

    fn prepare(&mut self, to: Address) {
        self.iroh.iter_mut().for_each(|it| it.prepare(to));
    }

    fn route(&self, to: Address) -> Route {
        self.to(to).map_or(Route::None(Trouble::Silent), |it| it.route(to))
    }

    fn signal(&self) -> Signal {
        self.iroh.as_ref().map_or(Signal::Good, Transport::signal)
    }

    fn finish(&mut self) {
        self.iroh.iter_mut().for_each(Transport::finish);
    }
}
