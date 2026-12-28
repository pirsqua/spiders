//! How bytes get from one machine to another. Two versions: real UDP here, and
//! a pretend network for tests in `fake.rs`.

use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};

/// Sends and receives packets without ever waiting. Packets can get lost, come
/// late, twice or in another order. Everything built on top expects that.
pub trait Transport: Send + Sync {
    fn send(&mut self, to: SocketAddr, bytes: &[u8]);

    /// The next packet that has arrived, if there is one, and who sent it.
    fn receive(&mut self) -> Option<(SocketAddr, Vec<u8>)>;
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
    fn send(&mut self, to: SocketAddr, bytes: &[u8]) {
        // A packet that can't be sent is the same as a lost one: whatever
        // matters is sent again anyway.
        let _ = self.socket.send_to(bytes, to);
    }

    fn receive(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        let mut buffer = [0; BUFFER];
        // Windows reports "nobody listens there" for an earlier send as an
        // error of the next receive. The packets behind it still count.
        for _ in 0..16 {
            match self.socket.recv_from(&mut buffer) {
                Ok((length, from)) => return Some((from, buffer[..length].to_vec())),
                Err(error) if error.kind() == ErrorKind::ConnectionReset => {}
                Err(_) => return None,
            }
        }
        None
    }
}
