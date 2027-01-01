//! A pretend network inside one program. Its clock only moves when a test says
//! so, and the same seed loses the same packets, so a test can play minutes of
//! a bad connection in a moment and repeat it exactly.

use crate::Transport;
use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How bad the connection is, in each direction.
#[derive(Copy, Clone, Debug, Default)]
pub struct Conditions {
    /// The least time a packet needs.
    pub delay: Duration,
    /// Up to this much more, different for every packet. That's also what makes
    /// packets overtake each other.
    pub jitter: Duration,
    /// Share of packets that get lost, from 0 to 1.
    pub loss: f64,
    /// Share of packets that arrive twice.
    pub repeats: f64,
}

/// Hands out connections, one per address, and moves time forward.
#[derive(Clone)]
pub struct FakeNetwork {
    shared: Arc<Mutex<Shared>>,
}

/// Packets by arrival time. The number keeps those apart that arrive at the
/// same moment. Each comes with its sender.
type Queue = BTreeMap<(Duration, u64), (SocketAddr, Vec<u8>)>;

struct Shared {
    now: Duration,
    random: u64,
    conditions: Conditions,
    /// From and to, for packets that never arrive.
    blocked: BTreeSet<(SocketAddr, SocketAddr)>,
    /// What's on its way to each address.
    on_the_way: BTreeMap<SocketAddr, Queue>,
    packets: u64,
    bytes: u64,
}

impl FakeNetwork {
    pub fn new(seed: u64, conditions: Conditions) -> Self {
        let shared = Shared {
            now: Duration::ZERO,
            random: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            conditions,
            blocked: BTreeSet::new(),
            on_the_way: BTreeMap::new(),
            packets: 0,
            bytes: 0,
        };
        FakeNetwork { shared: Arc::new(Mutex::new(shared)) }
    }

    /// Whatever was on its way to somebody who had this address before is lost.
    pub fn connect(&self, address: SocketAddr) -> FakeTransport {
        self.lock().on_the_way.remove(&address);
        FakeTransport { address, network: self.clone() }
    }

    pub fn pass_time(&self, time: Duration) {
        self.lock().now += time;
    }

    pub fn set_conditions(&self, conditions: Conditions) {
        self.lock().conditions = conditions;
    }

    /// Nothing gets from one address to the other anymore. The way back still works.
    pub fn block(&self, from: SocketAddr, to: SocketAddr) {
        self.lock().blocked.insert((from, to));
    }

    pub fn unblock(&self, from: SocketAddr, to: SocketAddr) {
        self.lock().blocked.remove(&(from, to));
    }

    /// How many packets and how many bytes were sent, lost ones included.
    pub fn traffic(&self) -> (u64, u64) {
        let shared = self.lock();
        (shared.packets, shared.bytes)
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Shared {
    /// From 0 up to, but not including, 1.
    fn chance(&mut self) -> f64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 11) as f64 / (1u64 << 53) as f64
    }

    fn send(&mut self, from: SocketAddr, to: SocketAddr, bytes: &[u8]) {
        self.packets += 1;
        self.bytes += bytes.len() as u64;
        let Conditions { delay, jitter, loss, repeats } = self.conditions;
        let copies = if self.chance() < repeats { 2 } else { 1 };
        for copy in 0..copies {
            let lost = self.chance() < loss;
            let arrives = self.now + delay + jitter.mul_f64(self.chance());
            if !lost && !self.blocked.contains(&(from, to)) {
                let number = self.packets * 2 + copy;
                let queue = self.on_the_way.entry(to).or_default();
                queue.insert((arrives, number), (from, bytes.to_vec()));
            }
        }
    }

    fn receive(&mut self, at: SocketAddr) -> Option<(SocketAddr, Vec<u8>)> {
        let queue = self.on_the_way.get_mut(&at)?;
        let next = queue.first_entry()?;
        (next.key().0 <= self.now).then(|| next.remove())
    }
}

/// One machine's connection to a [`FakeNetwork`].
pub struct FakeTransport {
    address: SocketAddr,
    network: FakeNetwork,
}

impl Transport for FakeTransport {
    fn send(&mut self, to: SocketAddr, bytes: &[u8]) {
        self.network.lock().send(self.address, to, bytes);
    }

    fn receive(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        self.network.lock().receive(self.address)
    }
}
