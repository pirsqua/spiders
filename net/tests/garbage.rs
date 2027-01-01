//! Nothing that comes from the network may crash the game or change a match,
//! no matter how broken it is.

mod common;

use common::sim_tests::Bot;
use common::{BUILD, GOOD, Party, address, data, me, ms};
use net::packet::{LobbyMessage, MAX_PACKET, Packet};
use net::{FakeTransport, OnlineGame, Settings, Stage, Transport};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Writes down every packet that goes out.
struct Listening {
    inner: FakeTransport,
    heard: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Transport for Listening {
    fn send(&mut self, to: SocketAddr, bytes: &[u8]) {
        self.heard.lock().unwrap().push(bytes.to_vec());
        self.inner.send(to, bytes);
    }

    fn receive(&mut self) -> Option<(SocketAddr, Vec<u8>)> {
        self.inner.receive()
    }
}

/// Something that looks more or less like one of these packets.
fn garbage(random: &mut Bot, real: &[Vec<u8>]) -> Vec<u8> {
    let number = |random: &mut Bot, below: usize| random.number() as usize % below;
    let mut bytes = real[number(random, real.len())].clone();
    match number(random, 5) {
        0 => {
            let length = number(random, 2 * MAX_PACKET);
            bytes = (0..length).map(|_| random.number() as u8).collect();
        }
        // The right start, and nonsense behind it.
        1 => {
            bytes.truncate(4);
            bytes.extend((0..number(random, 60)).map(|_| random.number() as u8));
        }
        2 => bytes.truncate(number(random, bytes.len())),
        // Huge numbers, for lengths and frames.
        3 => {
            let at = 4 + number(random, bytes.len() - 4);
            bytes.splice(at..at, [255; 9]);
        }
        _ => {
            for _ in 0..1 + number(random, 4) {
                let at = number(random, bytes.len());
                bytes[at] ^= 1 << number(random, 8);
            }
        }
    }
    bytes
}

const HELLO: Packet = Packet::Lobby(LobbyMessage::Leave { visit: 7 });

#[test]
fn reading_garbage_never_crashes() {
    let mut random = Bot::new(1);
    let real = [HELLO.to_bytes()];
    for _ in 0..200_000 {
        let _ = Packet::from_bytes(&garbage(&mut random, &real));
    }
    assert!(Packet::from_bytes(&[]).is_err());
    assert!(Packet::from_bytes(&vec![0; MAX_PACKET + 1]).is_err());
}

/// Strangers send garbage all the time, in the lobby and during the match. The
/// match doesn't even notice.
#[test]
fn garbage_from_strangers_changes_nothing() {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let mut party = Party::new(1, GOOD);
    party.open(1, 3, Settings::default());
    for (i, name) in ["Ann", "Bo"].into_iter().enumerate() {
        let inner = party.network.connect(address(i + 1));
        let transport = Box::new(Listening { inner, heard: heard.clone() });
        party.join_through(transport, me(name, 1), data(), Settings::default());
    }
    party.run(ms(500));
    let mut stranger = party.network.connect(address(50));
    let mut random = Bot::new(2);
    for step in 0..4000 {
        if step == 500 {
            party.machines[0].game.start();
        }
        // Real packets from the match, once it runs. Even those are ignored
        // when they come from somebody else. Before that, a stranger who copies
        // one of them would simply be another guest.
        let mut real = vec![HELLO.to_bytes()];
        if step > 1500 {
            let heard = heard.lock().unwrap();
            real = heard[heard.len() - 200..].to_vec();
        }
        for machine in 0..3 {
            stranger.send(address(machine), &garbage(&mut random, &real));
            stranger.send(address(machine), &real[random.number() as usize % real.len()]);
        }
        party.run(ms(2));
    }
    assert!(party.assert_in_sync(&[0, 1, 2]) > 300);
    assert!(party.machines.iter().all(|it| it.departures.is_empty()));
}

/// The same while somebody tries to come back, from them and from everybody they talk to.
#[test]
fn garbage_around_somebody_who_comes_back_never_crashes() {
    for seed in 0..8 {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let mut party = Party::new(seed, GOOD);
        party.open(1, 3, Settings::default());
        for (i, name) in ["Ann", "Bo"].into_iter().enumerate() {
            let inner = party.network.connect(address(i + 1));
            let transport = Box::new(Listening { inner, heard: heard.clone() });
            party.join_through(transport, me(name, 1), data(), Settings::default());
        }
        party.run(ms(500));
        party.machines[0].game.set_maps(vec!["test".into()]);
        party.machines[0].game.start();
        party.run(ms(1500));
        let ticket = party.machines[1].game.ticket().unwrap();
        let inner = party.network.connect(address(9));
        let transport = Box::new(Listening { inner, heard: heard.clone() });
        party.machines[1].game =
            OnlineGame::come_back(transport, data(), BUILD, ticket, Settings::default());
        let mut fakes = [1, 2, 9].map(|it| party.network.connect(address(it)));
        let mut random = Bot::new(seed + 20);
        for step in 0..3000 {
            let heard = heard.lock().unwrap();
            let recent = &heard[heard.len().saturating_sub(150)..];
            let bytes = garbage(&mut random, recent);
            fakes[step % 3].send(address([0, 9, 2][step / 3 % 3]), &bytes);
            drop(heard);
            party.run(ms(3));
        }
    }
}

/// Someone in the match sends garbage: broken software, or a forged sender.
/// That may end the match for them or for everyone, but nothing crashes.
#[test]
fn garbage_from_a_player_never_crashes() {
    for seed in 0..6 {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let mut party = Party::new(seed, GOOD);
        party.open(1, 3, Settings::default());
        for (i, name) in ["Ann", "Bo"].into_iter().enumerate() {
            let inner = party.network.connect(address(i + 1));
            let transport = Box::new(Listening { inner, heard: heard.clone() });
            party.join_through(transport, me(name, 1), data(), Settings::default());
        }
        party.run(ms(500));
        party.machines[0].game.start();
        // The same address as Ann, but not the same program.
        let mut fake_ann = party.network.connect(address(1));
        let mut random = Bot::new(seed + 10);
        for step in 0..1500 {
            let real = heard.lock().unwrap().clone();
            let recent = &real[real.len().saturating_sub(100)..];
            if step % 3 == 0 {
                fake_ann.send(address(0), &garbage(&mut random, recent));
                fake_ann.send(address(2), &garbage(&mut random, recent));
            }
            party.run(ms(3));
        }
        for machine in &party.machines {
            assert!(!matches!(machine.game.stage(), Stage::Lobby(_)));
        }
        party.run(Duration::from_secs(3));
    }
}
