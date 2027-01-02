//! Several machines in one test, on a pretend network. Time only passes when a
//! test says so, so a minute of play takes a few seconds.
#![allow(dead_code)] // every test file uses a different part of this

/// The frozen data and the bots of the sim's own tests.
#[path = "../../../sim/tests/common/mod.rs"]
pub mod sim_tests;
pub mod together;

pub use net::Conditions;
use net::{
    Address, Arrival, Departure, EndReason, FakeNetwork, Key, Me, OnlineGame, Session, Settings,
};
use net::{Stage, Table, Ticket, Transport};
use sim::{
    About, Buttons, Event, EventKind, GameData, Input, Mode, Origin, PlayerSetup, Recorder, Replay,
    WeaponPicks,
};
use sim_tests::Bot;
use sound::director::{Director, Ears};
use sound::mixer::{Order, Play};
use std::collections::BTreeMap;
use std::time::Duration;

/// How finely time is cut. Every machine draws its pictures at its own pace.
const TICK: Duration = Duration::from_millis(1);
const PICTURES_PER_SECOND: [f64; 4] = [60.0, 144.0, 90.0, 75.0];

pub const BUILD: &str = "test build";

pub const fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

/// The connections from the plan: about 100, 175 and 270 ms there and back.
pub const GOOD: Conditions =
    Conditions { delay: ms(40), jitter: ms(20), loss: 0.03, repeats: 0.01 };
pub const FAIR: Conditions =
    Conditions { delay: ms(75), jitter: ms(30), loss: 0.08, repeats: 0.01 };
pub const BAD: Conditions =
    Conditions { delay: ms(120), jitter: ms(40), loss: 0.10, repeats: 0.01 };

/// The map called "test": so little room that a round never takes long.
pub const CLOSET: &str = "name = \"Closet\"\nroom = [13.0, 6.0]\n\
    spawns = [[-5.0, -2.2], [5.0, -2.2], [-1.7, -2.2], [1.7, -2.2]]";

/// Two others like it, so that every round can have another map.
pub const SHED: &str = "name = \"Shed\"\nroom = [15.0, 5.0]\n\
    spawns = [[-6.0, -1.7], [6.0, -1.7], [-2.0, -1.7], [2.0, -1.7]]";
pub const SHAFT: &str = "name = \"Shaft\"\nroom = [10.0, 9.0]\n\
    spawns = [[-4.0, -3.7], [4.0, -3.7], [-1.4, -3.7], [1.4, -3.7]]\n\
    [[solid]]\nat = [0.0, 0.5]\nsize = [3.0, 0.6]";

/// All three, and all small.
pub const SMALL_MAPS: [&str; 3] = ["test", "shed", "shaft"];

pub fn data() -> GameData {
    let mut files = sim_tests::files(CLOSET, "");
    files.push(("maps/shed.toml", SHED.to_string()));
    files.push(("maps/shaft.toml", SHAFT.to_string()));
    GameData::from_files(&files).unwrap()
}

/// Every second machine is found by a key. That makes no difference to anybody.
pub fn address(machine: usize) -> Address {
    match machine % 2 {
        0 => Address::Ip(([10, 0, 0, machine as u8 + 1], 7777).into()),
        _ => Address::Key(Key([machine as u8; 32])),
    }
}

pub fn me(name: &str, players: usize) -> Me {
    let player = PlayerSetup::new("basic");
    Me { name: name.into(), build: BUILD.into(), players: vec![player; players] }
}

/// Someone whose players hold these spiders, so these swords.
pub fn me_with(name: &str, spiders: &[&str]) -> Me {
    Me { name: name.into(), build: BUILD.into(), players: holding(spiders) }
}

pub fn holding(spiders: &[&str]) -> Vec<PlayerSetup> {
    spiders.iter().map(|spider| PlayerSetup::new(*spider)).collect()
}

/// The real feel file and all three swords, and a small map just for tests.
pub fn sword_data() -> GameData {
    GameData::from_files(&[
        ("feel.toml", include_str!("../../../data/feel.toml")),
        ("spiders/basic.toml", include_str!("../../../data/spiders/basic.toml")),
        ("spiders/short.toml", include_str!("../../../data/spiders/short.toml")),
        ("spiders/long.toml", include_str!("../../../data/spiders/long.toml")),
        ("weapons/blade.toml", include_str!("../../../data/weapons/blade.toml")),
        ("modifiers/dust.toml", include_str!("../../../data/modifiers/dust.toml")),
        ("modifiers/overgrown.toml", include_str!("../../../data/modifiers/overgrown.toml")),
        ("maps/first.toml", include_str!("../../../sim/tests/fixtures/map.toml")),
        ("maps/bridge.toml", include_str!("../../../data/maps/bridge.toml")),
        ("maps/switchback.toml", include_str!("../../../data/maps/switchback.toml")),
    ])
    .unwrap()
}

pub fn table(seats: usize) -> Table {
    Table {
        seed: 5,
        mode: Mode::Versus,
        maps: vec!["first".into()],
        modifiers: Vec::new(),
        wins_needed: None,
        weapons: WeaponPicks::default(),
        seats,
    }
}

/// One computer, with bots at the controls.
pub struct Machine {
    pub game: OnlineGame,
    bots: Vec<Bot>,
    /// A person instead of the bots: what they press right now.
    pub hands: Option<Input>,
    /// The bots also throw, grab, and call weapons back.
    pub throws: bool,
    /// How fast its clock runs. Real ones differ a little.
    pub clock: f64,
    /// Stands still when this is off, like someone who pulled the plug.
    pub on: bool,
    picture_every: Duration,
    next_picture: Duration,
    last_picture: Duration,
    pub frames: u32,
    /// The most frames that were played for one picture.
    pub most_at_once: u32,
    /// The hash of every final frame.
    pub hashes: BTreeMap<u32, u64>,
    pub events: Vec<Event>,
    /// What its loudspeaker plays, with the frame that it was in.
    pub sounds: Vec<(u32, Play)>,
    director: Director,
    pub departures: Vec<Departure>,
    pub arrivals: Vec<Arrival>,
    was_away: bool,
    /// Writes down the match, once it runs.
    recorder: Option<Recorder>,
    /// What it plays with, for the replay.
    pub data: GameData,
}

impl Machine {
    pub fn new(game: OnlineGame, number: usize, players: usize) -> Self {
        let pictures = PICTURES_PER_SECOND[number % PICTURES_PER_SECOND.len()];
        Machine {
            game,
            bots: (0..players).map(|i| Bot::new((number * 100 + i + 1) as u64)).collect(),
            hands: None,
            throws: false,
            clock: 1.0,
            on: true,
            picture_every: Duration::from_secs_f64(1.0 / pictures),
            next_picture: ms(3 * number as u64),
            last_picture: Duration::ZERO,
            frames: 0,
            most_at_once: 0,
            hashes: BTreeMap::new(),
            events: Vec::new(),
            sounds: Vec::new(),
            director: Director::default(),
            departures: Vec::new(),
            arrivals: Vec::new(),
            was_away: false,
            recorder: None,
            data: data(),
        }
    }

    fn picture(&mut self, now: Duration) {
        self.next_picture += self.picture_every;
        // The bots turn their aim all the time, so every guess is wrong.
        let throws = self.throws;
        let bots = self.bots.iter_mut().map(|bot| {
            let input = bot.next();
            if !throws {
                return input;
            }
            let hands = match bot.number() % 24 {
                0 => Buttons::THROW,
                1 | 2 => Buttons::GRAB,
                _ => 0,
            };
            Input { buttons: input.buttons | hands, ..input }
        });
        let inputs: Vec<Input> = bots.map(|bot| self.hands.unwrap_or(bot)).collect();
        let elapsed = (now - self.last_picture).mul_f64(self.clock);
        let update = self.game.update(elapsed, &inputs);
        self.last_picture = now;
        self.frames += update.frames;
        self.most_at_once = self.most_at_once.max(update.frames);
        self.record(&update.events);
        if let Stage::Playing(session) = self.game.stage() {
            let (sim, ears) = (session.sim(), Ears { middle: 0.0, half: 20.0 });
            let orders = self.director.hear(&update.events, &sim.view(), sim.swords(), ears);
            let play = |order| if let Order::Play(play) = order { Some(play) } else { None };
            let plays = orders.into_iter().filter_map(play);
            self.sounds.extend(plays.map(|play| (sim.frame(), play)));
        }
        self.events.extend(update.events);
        self.departures.extend(update.departures);
        self.arrivals.extend(update.arrivals);
        if let Stage::Returning(_) = self.game.stage() {
            self.was_away = true;
        }
        if let Stage::Playing(session) = self.game.stage() {
            if std::mem::take(&mut self.was_away) {
                // It may have played on alone for a while.
                self.hashes.retain(|frame, _| *frame < session.began());
            }
            let known = self.hashes.last_key_value().map_or(0, |(frame, _)| frame + 1);
            let new = known..=session.final_frame();
            self.hashes.extend(new.filter_map(|it| Some((it, session.final_hash(it)?))));
        }
    }

    fn record(&mut self, news: &[Event]) {
        // Nobody can write down what they've missed.
        if let Stage::Returning(_) = self.game.stage() {
            self.recorder.iter_mut().for_each(Recorder::finish);
        }
        let Some(session) = self.game.session() else { return };
        let recorder = self.recorder.get_or_insert_with(|| {
            let config = session.sim().config();
            let names = vec![String::new(); config.players.len()];
            let about = About { origin: Origin::here(), began: 0, names };
            Recorder::new(about, config, &self.data).unwrap()
        });
        for event in news {
            if let EventKind::MatchOver { winner } = event.kind {
                recorder.decided(winner, event.frame);
            }
        }
        session.record(recorder);
    }

    /// What this machine has written down so far.
    pub fn take_replay(&mut self) -> Replay {
        let mut recorder = self.recorder.take().expect("nothing was played");
        recorder.finish();
        Replay::from_bytes(&recorder.take()).unwrap()
    }

    /// The running match.
    pub fn session(&self) -> &Session {
        match self.game.stage() {
            Stage::Playing(session) => session,
            Stage::Ended(reason) => panic!("the match is over: {reason}"),
            _ => panic!("the match hasn't started"),
        }
    }

    pub fn end(&self) -> Option<&EndReason> {
        match self.game.stage() {
            Stage::Ended(reason) => Some(reason),
            _ => None,
        }
    }
}

/// All machines together, and the network between them.
pub struct Party {
    pub network: FakeNetwork,
    pub machines: Vec<Machine>,
    pub now: Duration,
}

impl Party {
    /// An empty room. Machines get in through `open` and `join`.
    pub fn new(seed: u64, conditions: Conditions) -> Self {
        let network = FakeNetwork::new(seed, conditions);
        Party { network, machines: Vec::new(), now: Duration::ZERO }
    }

    pub fn open(&mut self, players: usize, seats: usize, settings: Settings) {
        self.open_as(me("Opener", players), data(), seats, settings);
    }

    pub fn open_as(&mut self, me: Me, data: GameData, seats: usize, settings: Settings) {
        let players = me.players.len();
        let transport = Box::new(self.network.connect(address(0)));
        let game = OnlineGame::open(transport, data.clone(), me, table(seats), settings);
        let mut machine = Machine::new(game, 0, players);
        machine.data = data;
        self.machines.push(machine);
    }

    pub fn join(&mut self, me: Me, data: GameData, settings: Settings) {
        let transport = Box::new(self.network.connect(address(self.machines.len())));
        self.join_through(transport, me, data, settings);
    }

    pub fn join_through(
        &mut self,
        transport: Box<dyn Transport>,
        me: Me,
        data: GameData,
        settings: Settings,
    ) {
        let (number, players) = (self.machines.len(), me.players.len());
        let game = OnlineGame::join(transport, data.clone(), me, address(0), settings);
        let mut machine = Machine::new(game, number, players);
        machine.data = data;
        machine.last_picture = self.now;
        machine.next_picture = self.now;
        self.machines.push(machine);
    }

    /// Somebody closes their game without a word, and opens it again at this address to get
    /// back into the match.
    pub fn restart(&mut self, machine: usize, address: Address, build: &str, data: GameData) {
        let ticket = self.machines[machine].game.ticket().expect("there's a match to go back to");
        // The way from the file.
        let ticket: Ticket = ticket.to_string().parse().unwrap();
        let (transport, settings) = (Box::new(self.network.connect(address)), Settings::default());
        let game = OnlineGame::come_back(transport, data, build, ticket, settings);
        let it = &mut self.machines[machine];
        it.game = game;
        it.on = true;
        (it.last_picture, it.next_picture) = (self.now, self.now);
    }

    /// Cuts the connection between two machines, in both directions, or mends it.
    pub fn connect(&self, a: usize, b: usize, on: bool) {
        for (from, to) in [(address(a), address(b)), (address(b), address(a))] {
            if on { self.network.unblock(from, to) } else { self.network.block(from, to) }
        }
    }

    /// A match that has started, with this many players on each machine.
    pub fn playing(players: &[usize], conditions: Conditions) -> Self {
        Self::playing_with(players, 1, conditions, |_| Settings::default())
    }

    pub fn playing_with(
        players: &[usize],
        seed: u64,
        conditions: Conditions,
        settings: impl Fn(usize) -> Settings,
    ) -> Self {
        Self::playing_to(None, players, seed, conditions, settings)
    }

    /// The same, in short rounds, up to this many won ones, and each on another map.
    pub fn playing_to(
        wins_needed: Option<u32>,
        players: &[usize],
        seed: u64,
        conditions: Conditions,
        settings: impl Fn(usize) -> Settings,
    ) -> Self {
        let mut party = Party::new(seed, conditions);
        party.open(players[0], players.iter().sum(), settings(0));
        for (i, players) in players.iter().enumerate().skip(1) {
            party.join(me(&format!("Guest {i}"), *players), data(), settings(i));
        }
        party.run_until("everyone is in the lobby", |party| party.in_lobby() == players.len());
        if wins_needed.is_some() {
            party.machines[0].game.set_wins_needed(wins_needed);
            party.machines[0].game.set_maps(SMALL_MAPS.map(String::from).into());
        }
        party.machines[0].game.start();
        party.run_until("the match has started", |party| {
            party.machines.iter().all(|it| matches!(it.game.stage(), Stage::Playing(_)))
        });
        party
    }

    pub fn in_lobby(&self) -> usize {
        match self.machines[0].game.stage() {
            Stage::Lobby(lobby) => lobby.machines.len(),
            _ => 0,
        }
    }

    pub fn tick(&mut self) {
        self.now += TICK;
        self.network.pass_time(TICK);
        for machine in &mut self.machines {
            if machine.on && machine.next_picture <= self.now {
                machine.picture(self.now);
            }
        }
    }

    pub fn run(&mut self, time: Duration) {
        let end = self.now + time;
        while self.now < end {
            self.tick();
        }
    }

    pub fn run_until(&mut self, what: &str, done: impl Fn(&Party) -> bool) {
        let limit = self.now + Duration::from_secs(20);
        while !done(self) {
            assert!(self.now < limit, "waited 20 seconds, but not yet: {what}");
            self.tick();
        }
    }

    pub fn end_of(&self, machine: usize) -> String {
        self.machines[machine].end().map(ToString::to_string).unwrap_or_default()
    }

    /// Checks that these machines had the same game in every final frame, and
    /// returns how many frames that were.
    pub fn assert_in_sync(&self, machines: &[usize]) -> u32 {
        let first = &self.machines[machines[0]].hashes;
        let mut last = u32::MAX;
        for other in machines {
            let hashes = &self.machines[*other].hashes;
            let end = *hashes.last_key_value().expect("nothing was played").0;
            assert_eq!(hashes.len() as u32, end + 1, "machine {other} skipped a frame");
            let differs =
                first.iter().find(|(it, hash)| hashes.get(it).is_some_and(|h| h != *hash));
            assert_eq!(differs, None, "machines {} and {other} differ", machines[0]);
            last = last.min(end);
        }
        last
    }
}
