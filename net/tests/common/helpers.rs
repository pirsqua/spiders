//! The computers on the internet that bring players together, in a small version on this
//! one: a relay, and a list where keys are looked up.

use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use net::Helpers;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;

/// Both work as long as this is there.
pub struct Internet {
    _runtime: Runtime,
    _relay: Server,
    helpers: Helpers,
}

impl Internet {
    pub fn new() -> Self {
        let runtime = Runtime::new().unwrap();
        let mut config = ServerConfig::default();
        config.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
        let relay = runtime.block_on(Server::spawn(config)).unwrap();
        let helpers = Helpers {
            relay: Some(format!("http://{}", relay.http_addr().unwrap())),
            lookup: Some(list()),
            ..Helpers::default()
        };
        Internet { _runtime: runtime, _relay: relay, helpers }
    }

    pub fn helpers(&self) -> Helpers {
        self.helpers.clone()
    }
}

type Entries = Arc<Mutex<HashMap<String, Vec<u8>>>>;

/// Keeps what it's given and gives it back, and knows nothing about what that is. Returns
/// where it can be reached.
fn list() -> String {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let entries = Entries::default();
    std::thread::spawn(move || {
        for visitor in listener.incoming().flatten() {
            let entries = entries.clone();
            std::thread::spawn(move || serve(&visitor, &entries));
        }
    });
    format!("http://{address}/pkarr")
}

/// Answers until the visitor goes away.
fn serve(stream: &TcpStream, entries: &Entries) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    loop {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                return Ok(());
            }
            if line.trim().is_empty() {
                break;
            }
            lines.push(line.to_lowercase());
        }
        let length = lines.iter().find_map(|line| line.strip_prefix("content-length:"));
        let mut body = vec![0; length.map_or(0, |it| it.trim().parse().unwrap())];
        reader.read_exact(&mut body)?;
        let (method, path) = lines[0].split_once(' ').unwrap();
        let mut entries = entries.lock().unwrap();
        let (status, answer) = match (method, entries.get(path)) {
            ("put", _) => {
                entries.insert(path.into(), body);
                ("200 OK", Vec::new())
            }
            (_, Some(entry)) => ("200 OK", entry.clone()),
            (_, None) => ("404 Not Found", Vec::new()),
        };
        drop(entries);
        let head = format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\n\r\n", answer.len());
        let mut stream = stream;
        stream.write_all(&[head.into_bytes(), answer].concat())?;
    }
}
