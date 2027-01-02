//! The way to computers in other homes, without anything to set up there.
//!
//! A router throws away every packet that nobody behind it has asked for. So two computers
//! in two homes have to knock at the same moment, and somebody has to tell both of them when
//! and where. The library iroh does that, with the help of computers on the internet that
//! its makers run for everybody: a list where keys are looked up, and relays, which carry
//! the first words. Most of the time the relay isn't needed after that. Some routers let
//! nothing else through, and then it carries the whole match. Either way, nobody in between
//! can read along.
//!
//! All of that runs in a thread of its own. Nothing in here makes the game wait.

use crate::address::{Address, Key};
use crate::code::Code;
use crate::transport::{Route, Signal, Transport, Trouble};
use ::iroh::address_lookup::{DnsAddressLookup, PkarrPublisher, PkarrResolver};
use ::iroh::address_lookup::{N0_DNS_PKARR_RELAY_PROD, PkarrRelayClient};
use ::iroh::endpoint::{ConnectError, ConnectWithOptsError, Connection, presets};
use ::iroh::endpoint::{Controller, ControllerFactory, QuicTransportConfig, VarInt};
use ::iroh::endpoint_info::EndpointInfo;
use ::iroh::tls::CaTlsConfig;
use ::iroh::{Endpoint, EndpointId, RelayConfig, RelayMode, SecretKey, Watcher};
use bytes::Bytes;
use std::any::Any;
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

/// What we talk about, for the library. Versions of the game tell each other apart by
/// themselves, so this stays the same.
const ALPN: &[u8] = b"spiders";

/// A connection on which nothing has come for this long is given up. Until then it goes on
/// by itself as soon as the network is back.
const SILENCE: u32 = 10_000;
/// The direct way is given up sooner, if the relay still works. That's after everybody else
/// has gone on without us anyway, so shorter pauses change nothing.
const DIRECT_SILENCE: Duration = Duration::from_secs(4);
const SAY_SOMETHING: Duration = Duration::from_secs(1);
/// How long one try to reach somebody takes, and how long it is until the next one.
const ATTEMPT: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_millis(300);
/// When two look for each other at the same moment, one of them gives the other this long,
/// or they'd end up with two connections.
const PATIENCE: Duration = Duration::from_secs(2);
/// After this long without the internet we say so.
const NO_INTERNET: Duration = Duration::from_secs(6);
/// How often we look whether others can find us, until they can.
const LOOK_AGAIN: Duration = Duration::from_millis(500);
/// How long the last packets get to go out.
const LAST_WORDS: Duration = Duration::from_millis(250);

/// Nobody needs more than that, except to do harm.
const MOST_LINKS: usize = 64;
const MOST_WAITING: usize = 4096;

/// The computers on the internet that help with finding each other.
#[derive(Clone, Debug, Default)]
pub struct Helpers {
    /// The address of a relay, like `https://relay.example`. Nothing for the public ones.
    pub relay: Option<String>,
    /// Where keys are looked up, like `https://example/pkarr`. Nothing for the public one.
    pub lookup: Option<String>,
    /// A certificate that they show, if they aren't known to the whole internet.
    pub certificate: Option<Vec<u8>>,
    /// Never goes the direct way, to try out how it is without.
    pub only_relay: bool,
}

pub struct IrohTransport {
    shared: Arc<Shared>,
    /// What has arrived and who it's from.
    arrived: Mutex<Receiver<(Key, Bytes)>>,
    /// Only missing while it's being put away.
    runtime: Option<Runtime>,
}

struct Shared {
    links: Mutex<BTreeMap<Key, Link>>,
    signal: Mutex<Signal>,
    /// Our side of all connections, once it's there.
    endpoint: watch::Sender<Option<Endpoint>>,
    arrived: SyncSender<(Key, Bytes)>,
}

/// What we have to another machine.
#[derive(Default)]
struct Link {
    /// The latest one. Somebody who has closed the game and is back has a new one.
    connection: Option<Connection>,
    /// Somebody looks for the way right now.
    is_looking: bool,
    trouble: Option<Trouble>,
}

impl Link {
    fn connection(&self) -> Option<&Connection> {
        self.connection.as_ref().filter(|it| it.close_reason().is_none())
    }
}

impl IrohTransport {
    /// With a code, whoever has it finds us. Without one we only find others.
    pub fn new(code: Option<Code>, helpers: Helpers) -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("online")
            .enable_all()
            .build()?;
        let (sender, arrived) = sync_channel(MOST_WAITING);
        let shared = Arc::new(Shared {
            links: Mutex::default(),
            signal: Mutex::new(Signal::Looking),
            endpoint: watch::Sender::new(None),
            arrived: sender,
        });
        runtime.spawn(run(code, helpers, shared.clone()));
        Ok(IrohTransport { shared, arrived: Mutex::new(arrived), runtime: Some(runtime) })
    }

    /// Looks for the way, unless somebody does already.
    fn look_for(&self, key: Key, is_patient: bool) {
        let Some(runtime) = &self.runtime else { return };
        let mut links = self.shared.links();
        if !has_room(&mut links, key) {
            return;
        }
        let link = links.entry(key).or_default();
        if link.connection().is_none() && !std::mem::replace(&mut link.is_looking, true) {
            runtime.spawn(look_for(key, is_patient, self.shared.clone()));
        }
    }
}

impl Transport for IrohTransport {
    fn send(&mut self, to: Address, bytes: &[u8]) {
        let Address::Key(key) = to else { return };
        if let Some(connection) = self.shared.links().get(&key).and_then(Link::connection) {
            // One that can't be sent is the same as a lost one. All of ours are small enough.
            let _ = connection.send_datagram(Bytes::copy_from_slice(bytes));
            return;
        }
        // This one is lost, but whatever matters is sent again anyway.
        self.look_for(key, false);
    }

    fn receive(&mut self) -> Option<(Address, Vec<u8>)> {
        let arrived = self.arrived.get_mut().unwrap_or_else(PoisonError::into_inner);
        arrived.try_recv().ok().map(|(key, bytes)| (Address::Key(key), bytes.into()))
    }

    fn prepare(&mut self, to: Address) {
        if let Address::Key(key) = to {
            self.look_for(key, true);
        }
    }

    fn route(&self, to: Address) -> Route {
        let Address::Key(key) = to else { return Route::None(Trouble::Silent) };
        let links = self.shared.links();
        let link = links.get(&key);
        if let Some(connection) = link.and_then(Link::connection) {
            let is_direct = connection.paths().iter().any(|it| it.is_selected() && it.is_ip());
            return if is_direct { Route::Direct } else { Route::Relay };
        }
        Route::None(match self.signal() {
            Signal::Offline => Trouble::Offline,
            Signal::Looking => Trouble::Looking,
            Signal::Good => link.and_then(|link| link.trouble).unwrap_or(Trouble::Looking),
        })
    }

    fn signal(&self) -> Signal {
        *self.shared.signal.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn finish(&mut self) {
        let began = Instant::now();
        let all_room = quic().datagram_buffer;
        let is_busy = |link: &Link| {
            // A little is always taken.
            link.connection().is_some_and(|it| it.datagram_send_buffer_space() + 64 < all_room)
        };
        loop {
            // What has left the queue still needs a moment to get out of the computer.
            std::thread::sleep(Duration::from_millis(30));
            if began.elapsed() > LAST_WORDS || !self.shared.links().values().any(is_busy) {
                return;
            }
        }
    }
}

impl Drop for IrohTransport {
    /// The last packets still have to go out, and the others should hear that nobody is here
    /// anymore. But nobody has to wait for that.
    fn drop(&mut self) {
        let Some(runtime) = self.runtime.take() else { return };
        let endpoint = self.shared.endpoint.borrow().clone();
        std::thread::spawn(move || {
            if let Some(endpoint) = endpoint {
                runtime.block_on(async {
                    sleep(LAST_WORDS).await;
                    let _ = timeout(ATTEMPT, endpoint.close()).await;
                });
            }
            runtime.shutdown_background();
        });
    }
}

impl Shared {
    fn links(&self) -> MutexGuard<'_, BTreeMap<Key, Link>> {
        self.links.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_signal(&self, signal: Signal) {
        *self.signal.lock().unwrap_or_else(PoisonError::into_inner) = signal;
    }

    fn signal(&self) -> Signal {
        *self.signal.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new connection, no matter who was looking for whom.
    fn take(self: Arc<Self>, connection: Connection) {
        let key = Key(*connection.remote_id().as_bytes());
        {
            let mut links = self.links();
            if !has_room(&mut links, key) {
                return connection.close(VarInt::from_u32(0), b"full");
            }
            links.entry(key).or_default().connection = Some(connection.clone());
        }
        tokio::spawn(async move {
            while let Ok(bytes) = connection.read_datagram().await {
                // In a flood, the rest is lost.
                let _ = self.arrived.try_send((key, bytes));
            }
        });
    }
}

/// Makes room by forgetting everybody who's gone, if it takes that.
fn has_room(links: &mut BTreeMap<Key, Link>, key: Key) -> bool {
    if links.len() >= MOST_LINKS && !links.contains_key(&key) {
        links.retain(|_, link| link.is_looking || link.connection().is_some());
    }
    links.len() < MOST_LINKS || links.contains_key(&key)
}

/// Everything that goes on beside the game.
async fn run(code: Option<Code>, helpers: Helpers, shared: Arc<Shared>) {
    let secret = code.map_or_else(SecretKey::generate, |code| code.secret());
    let endpoint = loop {
        match open(secret.clone(), &helpers).await {
            Ok(endpoint) => break endpoint,
            Err(problem) => {
                eprintln!("Online play doesn't work yet: {problem}");
                shared.set_signal(Signal::Offline);
                sleep(ATTEMPT).await;
            }
        }
    };
    shared.endpoint.send_replace(Some(endpoint.clone()));
    tokio::spawn(watch_signal(endpoint.clone(), helpers, shared.clone()));
    while let Some(incoming) = endpoint.accept().await {
        let shared = shared.clone();
        tokio::spawn(async move {
            if let Ok(Ok(connection)) = timeout(ATTEMPT, incoming.into_future()).await {
                shared.take(connection);
            }
        });
    }
}

async fn open(secret: SecretKey, helpers: &Helpers) -> Result<Endpoint, String> {
    let wrong = |what: &str| format!("\"{what}\" isn't the address of a helper");
    let mut builder = Endpoint::builder(presets::Minimal)
        .secret_key(secret)
        .alpns(vec![ALPN.to_vec()])
        .transport_config(quic().config);
    builder = match &helpers.relay {
        None => builder.relay_mode(RelayMode::Default),
        Some(relay) => {
            let url = relay.parse().map_err(|_| wrong(relay))?;
            // Where it says from which address we come, on the usual port.
            let quic = relay.starts_with("https:").then(Default::default);
            let map = RelayConfig::new(url, quic).into();
            builder.relay_mode(RelayMode::Custom(map))
        }
    };
    builder = match &helpers.lookup {
        None => builder
            .address_lookup(PkarrPublisher::n0_dns())
            .address_lookup(PkarrResolver::n0_dns())
            .address_lookup(DnsAddressLookup::n0_dns()),
        Some(lookup) => {
            let url = || lookup.parse().map_err(|_| wrong(lookup));
            builder
                .address_lookup(PkarrPublisher::builder(url()?))
                .address_lookup(PkarrResolver::builder(url()?))
        }
    };
    if let Some(certificate) = &helpers.certificate {
        builder = builder.ca_tls_config(CaTlsConfig::custom_roots([certificate.clone().into()]));
    }
    if helpers.only_relay {
        builder = builder.clear_ip_transports();
    }
    builder.bind().await.map_err(|error| format!("{error:#}"))
}

/// Finds out whether others can find us: there's a relay that carries their first words, and
/// our key is on the list with it.
async fn watch_signal(endpoint: Endpoint, helpers: Helpers, shared: Arc<Shared>) {
    let list = helpers.lookup.as_deref().unwrap_or(N0_DNS_PKARR_RELAY_PROD);
    let (Ok(list), Ok(names)) = (list.parse(), endpoint.dns_resolver()) else { return };
    let list = PkarrRelayClient::new(list, endpoint.tls_config().clone(), names.clone());
    let mut relay = endpoint.home_relay_status();
    let mut good_at = Instant::now();
    loop {
        let now = relay.get().into_iter().find(|it| it.is_connected());
        let is_good = match &now {
            // That doesn't change anymore, and the list shouldn't hear from us all the time.
            Some(_) if shared.signal() == Signal::Good => true,
            Some(relay) => {
                let entry = timeout(ATTEMPT, list.resolve(endpoint.id())).await;
                let entry = entry.ok().and_then(Result::ok);
                let entry = entry.and_then(|it| EndpointInfo::from_pkarr_signed_packet(&it).ok());
                entry.is_some_and(|it| it.relay_urls().any(|url| url == relay.url()))
            }
            None => false,
        };
        if is_good {
            good_at = Instant::now();
            shared.set_signal(Signal::Good);
        } else if good_at.elapsed() > NO_INTERNET {
            shared.set_signal(Signal::Offline);
        }
        let _ = timeout(LOOK_AGAIN, relay.updated()).await;
    }
}

/// Keeps nobody waiting who wants to say something: until this is done, packets are lost.
async fn look_for(key: Key, is_patient: bool, shared: Arc<Shared>) {
    let mut endpoint = shared.endpoint.subscribe();
    let endpoint = endpoint.wait_for(Option::is_some).await.ok().and_then(|it| it.clone());
    let trouble = match (endpoint, EndpointId::from_bytes(&key.0)) {
        (Some(endpoint), Ok(id)) => {
            if is_patient && *endpoint.id().as_bytes() > key.0 {
                sleep(PATIENCE).await;
            }
            let has_come = shared.links().get(&key).is_some_and(|it| it.connection().is_some());
            if has_come { None } else { connect(&endpoint, id, &shared).await }
        }
        _ => Some(Trouble::Unknown),
    };
    if trouble.is_some() {
        sleep(PAUSE).await;
    }
    if let Some(link) = shared.links().get_mut(&key) {
        (link.is_looking, link.trouble) = (false, trouble);
    }
}

/// Returns what went wrong, if something did.
async fn connect(endpoint: &Endpoint, id: EndpointId, shared: &Arc<Shared>) -> Option<Trouble> {
    match timeout(ATTEMPT, endpoint.connect(id, ALPN)).await {
        Ok(Ok(connection)) => {
            shared.clone().take(connection);
            None
        }
        // The list knows nothing about them. Or we couldn't ask it, but then we aren't on it
        // ourselves, and that's what people get to hear.
        Ok(Err(ConnectError::Connect {
            source: ConnectWithOptsError::NoAddress { .. }, ..
        })) => Some(Trouble::Unknown),
        _ => Some(Trouble::Silent),
    }
}

/// How the library sends, where its own way doesn't fit a game.
struct Quic {
    config: QuicTransportConfig,
    /// In bytes, for each connection.
    datagram_buffer: usize,
}

fn quic() -> Quic {
    // When the network can't keep up, old packets are worth nothing. This is about a third of
    // a second of them, and then new ones push them out.
    let datagram_buffer = 4096;
    let config = QuicTransportConfig::builder()
        .max_idle_timeout(Some(VarInt::from_u32(SILENCE).into()))
        // The library makes an exception for the relay, which gets longer.
        .default_path_max_idle_timeout(DIRECT_SILENCE)
        .default_path_keep_alive_interval(SAY_SOMETHING)
        .datagram_send_buffer_size(datagram_buffer)
        .congestion_controller_factory(Arc::new(NeverSlower))
        .build();
    Quic { config, datagram_buffer }
}

/// A download slows down when packets get lost, to leave room for others. A match can't: a
/// packet that waits is worse than one that's lost. And it's small, about as much as a
/// telephone call, and never grows.
#[derive(Clone, Debug)]
struct NeverSlower;

/// So many bytes may be on their way. A match has less than a tenth of that.
const WINDOW: u64 = 128 * 1024;

impl ControllerFactory for NeverSlower {
    fn build(self: Arc<Self>, _now: Instant, _mtu: u16) -> Box<dyn Controller> {
        Box::new(NeverSlower)
    }
}

impl Controller for NeverSlower {
    fn on_congestion_event(
        &mut self,
        _now: Instant,
        _sent: Instant,
        _persistent: bool,
        _ecn: bool,
        _lost_bytes: u64,
        _largest_lost: u64,
    ) {
    }

    fn on_mtu_update(&mut self, _new_mtu: u16) {}

    fn window(&self) -> u64 {
        WINDOW
    }

    fn initial_window(&self) -> u64 {
        WINDOW
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(self.clone())
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}
