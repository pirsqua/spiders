//! An online match on this computer: opens or joins it, keeps it going, and
//! turns every way it can end into a sentence for the screen. How the computers
//! stay in step is the business of the `net` crate.

use crate::address::{self, Address, Own};
use crate::controls::MOST_PLAYERS;
use crate::game::blend;
use crate::looks::Looks;
use crate::picks::Picks;
use crate::recording::{self, Recording};
use crate::way_back::WayBack;
use net::packet::{Difference, Problem};
use net::{DriftReport, EndReason, Lobby, Me, OnlineGame, Refusal};
use net::{Returning, Settings, Stage, Table, Ticket, UdpTransport};
use sim::{Event, EventKind, GameData, Input, MatchConfig, Phase, View};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

/// After a match, everyone sees the result for this long and then meets in the
/// lobby again.
const RESULT_SHOWN: Duration = Duration::from_secs(8);
/// Nobody can skip the result before that. The others may still need our last
/// inputs to see the same one.
const RESULT_AT_LEAST: Duration = Duration::from_millis(1500);
/// How long to wait in the lobby for whoever is still looking at the result.
const WAIT_FOR_OPENER: Duration = Duration::from_secs(20);
/// How long it says that somebody left, or is back.
const NEWS_SHOWN: Duration = Duration::from_secs(5);
/// After every ten seconds of play there's a number to compare.
const FRAMES_BETWEEN_HASHES: u32 = 600;

#[derive(Clone, Debug, PartialEq)]
pub enum How {
    Open { port: u16 },
    Join(Address),
}

/// All it takes to get into a match, kept to do it again after the match.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub how: How,
    /// Who sits here. With several players on this computer, they share it.
    pub name: String,
    /// How many play on this computer.
    pub players: usize,
    /// Their swords and looks. The map only counts from the one who opens the match.
    pub picks: Picks,
    /// Only the opener's counts.
    pub seed: u64,
    /// Whether we've just played with the same people.
    pub again: bool,
    /// Into a match that already runs, instead of a new one.
    pub back: Option<Ticket>,
    pub settings: Settings,
}

pub struct Online {
    pub plan: Plan,
    data: GameData,
    /// The folder that has `data` in it. Replays go next to that, and reports if
    /// the computers get different results.
    home: PathBuf,
    /// Writes the match down.
    recording: Option<Recording>,
    /// Finds the computer behind a name. The system can take seconds for that,
    /// so it happens on the side.
    look_up: Option<JoinHandle<Result<SocketAddr, String>>>,
    game: Option<OnlineGame>,
    /// What to tell the others, for the one who opened the match.
    pub own_addresses: Vec<Own>,
    /// Why there's no match, or not anymore.
    over: Option<String>,
    /// Time since the match was won.
    since_result: Option<Duration>,
    /// How long after that everyone meets in the lobby again.
    result_shown: Duration,
    /// The last round whose winner is certain.
    decided_round: Option<u32>,
    /// Whose players just went or came back, and how long ago that was.
    news: Vec<(Range<usize>, Duration)>,
    /// Into the match here, or the last one if there's none yet. Nothing once that one is
    /// over.
    pub way_back: Option<WayBack>,
    /// A final frame and what the game looked like in it, as a number. It has
    /// to be the same on every computer.
    pub hash: Option<(u32, u64)>,
    /// How many computers are in the lobby, and since when it's that many.
    lobby: (usize, Duration),
}

/// Where things stand, for the screen.
pub enum Now<'a> {
    LookingUp,
    /// Nobody is in it until the opener has answered.
    Lobby(Lobby),
    Checking,
    Playing,
    /// Everybody else has dropped out, and the next round waits for them, but only for so
    /// long.
    Waiting(Duration),
    /// We've dropped out, and want back in.
    Returning(&'a Returning),
    Over(&'a str),
}

impl Online {
    pub fn start(plan: Plan, data: GameData, home: &Path) -> Self {
        let mut online = Online {
            data,
            home: home.into(),
            recording: None,
            look_up: None,
            game: None,
            own_addresses: Vec::new(),
            over: None,
            since_result: None,
            result_shown: RESULT_SHOWN,
            decided_round: None,
            news: Vec::new(),
            way_back: None,
            hash: None,
            lobby: (0, Duration::ZERO),
            plan,
        };
        if let Some(ticket) = online.plan.back.take() {
            online.come_back(ticket);
            return online;
        }
        match online.plan.how.clone() {
            How::Open { port } => online.open(port),
            How::Join(address) => {
                online.look_up = Some(std::thread::spawn(move || address.look_up()));
            }
        }
        online
    }

    fn open(&mut self, port: u16) {
        let transport = match bind(port) {
            Ok(transport) => transport,
            Err(problem) => return self.over = Some(problem),
        };
        // Port 0 means any free one, so this says which one it is.
        let port = transport.local_address().map_or(port, |address| address.port());
        self.plan.how = How::Open { port };
        self.own_addresses = address::own_addresses();
        let setup = self.plan.picks.config(self.plan.players, self.plan.seed);
        let MatchConfig { seed, mode, maps, modifiers, wins_needed, weapons, .. } = setup;
        let seats = MOST_PLAYERS;
        let table = Table { seed, mode, maps, modifiers, wins_needed, weapons, seats };
        let (data, settings) = (self.data.clone(), self.plan.settings.clone());
        let game = OnlineGame::open(Box::new(transport), data, self.me(), table, settings);
        self.game = Some(game);
    }

    fn join(&mut self, opener: SocketAddr) {
        let transport = match bind(0) {
            Ok(transport) => transport,
            Err(problem) => return self.over = Some(problem),
        };
        let mut settings = self.plan.settings.clone();
        if self.plan.again {
            settings.lobby_limit = settings.lobby_limit.max(WAIT_FOR_OPENER);
        }
        let data = self.data.clone();
        self.game =
            Some(OnlineGame::join(Box::new(transport), data, self.me(), opener.into(), settings));
    }

    /// Whoever has opened the match takes the same port as before, if it's free. The others
    /// know that one, and it may be the only one that a firewall lets through.
    fn come_back(&mut self, ticket: Ticket) {
        let port = match self.plan.how {
            How::Open { port } => port,
            How::Join(_) => 0,
        };
        let transport = match bind(port).or_else(|_| bind(0)) {
            Ok(transport) => transport,
            Err(problem) => return self.over = Some(problem),
        };
        let (data, settings) = (self.data.clone(), self.plan.settings.clone());
        let build = self.me().build;
        let game = OnlineGame::come_back(Box::new(transport), data, &build, ticket, settings);
        self.game = Some(game);
    }

    /// Somebody here wants something else. The others see it as long as the match
    /// hasn't started. The map, the weapons, the modifiers and how long it takes
    /// only count from the one who opened it.
    pub fn pick(&mut self, picks: &Picks) {
        self.plan.picks = picks.clone();
        let players = self.me().players;
        if let Some(game) = &mut self.game {
            game.set_players(players);
            game.set_maps(picks.maps.clone());
            game.set_modifiers(picks.modifiers.clone());
            game.set_wins_needed(picks.wins_needed);
            game.set_weapons(picks.weapons.clone());
        }
    }

    /// What everybody in the lobby or in the match looks like, and the first player on
    /// this computer. Nothing before the opener has answered.
    pub fn looks(&self) -> Option<(Looks, usize)> {
        if let Some(session) = self.session() {
            let looks = Looks::of(&session.sim().config().players);
            return Some((looks, session.my_players().start));
        }
        if let Now::Returning(returning) = self.now() {
            let plan = returning.plan()?;
            let before = plan.machines.iter().take(plan.you).map(|machine| machine.players);
            return Some((Looks::of(&plan.config.players), before.sum()));
        }
        let Now::Lobby(Lobby { machines, you, .. }) = self.now() else { return None };
        let players = || machines.iter().flat_map(|machine| &machine.players);
        let first = machines.iter().take(you).map(|machine| machine.players.len()).sum();
        (you < machines.len()).then(|| (Looks::new(players().map(|it| &it.look)), first))
    }

    fn me(&self) -> Me {
        Me {
            name: self.plan.name.clone(),
            build: env!("CARGO_PKG_VERSION").into(),
            players: self.plan.picks.config(self.plan.players, 0).players,
        }
    }

    pub fn now(&self) -> Now<'_> {
        if let Some(over) = &self.over {
            return Now::Over(over);
        }
        match self.game.as_ref().map(OnlineGame::stage) {
            None => Now::LookingUp,
            Some(Stage::Lobby(lobby)) => Now::Lobby(lobby),
            Some(Stage::Playing(session)) => match session.waits_for_others() {
                Some(left) => Now::Waiting(left),
                None => Now::Playing,
            },
            Some(Stage::Returning(returning)) => Now::Returning(returning),
            // The next update finds out why it ended.
            Some(Stage::Checking | Stage::Ended(_)) => Now::Checking,
        }
    }

    /// Has to be called for every picture, also in the lobby and for a while
    /// after the end. `inputs` has one entry per player on this computer.
    pub fn update(&mut self, elapsed: Duration, inputs: &[Input]) -> Vec<Event> {
        self.finish_look_up();
        let Some(game) = &mut self.game else { return Vec::new() };
        let update = game.update(elapsed, inputs);
        let lobby = match game.stage() {
            Stage::Lobby(lobby) => lobby.machines.len(),
            _ => 0,
        };
        let same = lobby == self.lobby.0;
        self.lobby = (lobby, if same { self.lobby.1 + elapsed } else { Duration::ZERO });
        for time in self.since_result.iter_mut().chain(self.news.iter_mut().map(|it| &mut it.1)) {
            *time += elapsed;
        }
        self.news.retain(|(_, shown)| *shown < NEWS_SHOWN);
        self.record(&update.events);
        self.notice_results(&update.events);
        self.notice_who_comes_and_goes(&update);
        self.notice_hash();
        self.notice_end();
        self.notice_way_back();
        update.events
    }

    fn finish_look_up(&mut self) {
        let Some(look_up) = self.look_up.take_if(|look_up| look_up.is_finished()) else { return };
        match look_up.join() {
            Ok(Ok(opener)) => self.join(opener),
            Ok(Err(problem)) => self.over = Some(problem),
            Err(_) => self.over = Some("Looking for that computer failed.".into()),
        }
    }

    /// Everyone writes their own replay, and all of them are the same. Whoever has closed
    /// the game and came back doesn't know how the match began, and has none.
    fn record(&mut self, news: &[Event]) {
        if self.recording.is_none() {
            let Some(session) = self.session().filter(|it| it.began() == 0) else { return };
            let config = session.sim().config();
            let name = |player| self.name(session, player).unwrap_or_default();
            let names = (0..config.players.len()).map(name).collect();
            let folder = self.home.join(recording::FOLDER);
            self.recording = Recording::start(&folder, names, config, &self.data).ok();
        }
        // Nobody can write down what they've missed. The others have all of the match.
        if let Some(Stage::Returning(_)) = self.game.as_ref().map(OnlineGame::stage) {
            self.recording.iter_mut().for_each(Recording::finish);
        }
        if let Some(recording) = &mut self.recording
            && let Some(session) = self.game.as_ref().and_then(OnlineGame::session)
        {
            recording.follow(session, news);
        }
    }

    /// What this match is played with, on every computer.
    pub fn data(&self) -> &GameData {
        &self.data
    }

    /// Shows the result for so many seconds more, if it isn't longer anyway.
    pub fn stay_for(&mut self, seconds: f32) {
        let shown = self.since_result.unwrap_or_default();
        self.result_shown = self.result_shown.max(shown + Duration::from_secs_f32(seconds));
    }

    pub fn recording(&mut self) -> Option<&mut Recording> {
        self.recording.as_mut()
    }

    /// These events only come once nothing can change them anymore.
    fn notice_results(&mut self, events: &[Event]) {
        for event in events {
            match event.kind {
                EventKind::RoundOver { .. } => {
                    self.decided_round = self.session().map(|session| session.views().1.round);
                }
                EventKind::MatchOver { .. } => self.since_result = Some(Duration::ZERO),
                _ => {}
            }
        }
    }

    /// After the match everyone goes, and that's no news.
    fn notice_who_comes_and_goes(&mut self, update: &net::Update) {
        if self.since_result.is_some() {
            return;
        }
        let gone = update.departures.iter().map(|it| &it.players);
        let back = update.arrivals.iter().map(|it| &it.players);
        for players in gone.chain(back) {
            self.news.retain(|(others, _)| others != players);
            self.news.push((players.clone(), Duration::ZERO));
        }
    }

    /// Whether this player has just gone, or just come back.
    pub fn is_news(&self, player: usize) -> bool {
        self.news.iter().any(|(players, _)| players.contains(&player))
    }

    /// Everybody who could still come back, by name.
    pub fn who_dropped_out(&self) -> Vec<String> {
        let connections = self.session().map(net::Session::connections).unwrap_or_default();
        connections.into_iter().filter(|it| it.gone && !it.for_good).map(|it| it.name).collect()
    }

    /// Why nobody has won this round, if that's because there's only one player left.
    pub fn why_nobody_won(&self, session: &net::Session) -> Option<String> {
        let others = session.connections();
        let is_alone = session.my_players().len() < 2 && others.iter().all(|it| it.gone);
        is_alone.then(|| match &others[..] {
            [one] => what_happened(one),
            _ => "all others are gone".into(),
        })
    }

    /// Nothing changes while there's no match yet, or while nobody answers. Maybe it's
    /// only the network here that doesn't work.
    fn notice_way_back(&mut self) {
        let Some(game) = &self.game else { return };
        self.way_back = match game.stage() {
            Stage::Playing(_) | Stage::Returning(_) => game.ticket().map(|ticket| {
                let port = match self.plan.how {
                    How::Open { port } => port,
                    How::Join(_) => 0,
                };
                WayBack { seen: recording::now(), port, players: self.plan.players, ticket }
            }),
            Stage::Lobby(_) | Stage::Checking => return,
            Stage::Ended(
                EndReason::NobodyThere
                | EndReason::Refused(_)
                | EndReason::NoAnswer(_)
                | EndReason::CodeLeadsNowhere(_)
                | EndReason::Closed
                | EndReason::NotStarted { .. },
            ) => return,
            Stage::Ended(_) => None,
        };
    }

    /// Whether another try could still lead back into the match.
    pub fn nobody_answered(&self) -> bool {
        let ended = self.game.as_ref().map(OnlineGame::stage);
        matches!(ended, Some(Stage::Ended(EndReason::NobodyThere)))
    }

    fn notice_hash(&mut self) {
        let Some(session) = self.session() else { return };
        let frame = session.final_frame() / FRAMES_BETWEEN_HASHES * FRAMES_BETWEEN_HASHES;
        if frame == 0 || self.hash.is_some_and(|(last, _)| last == frame) {
            return;
        }
        if let Some(hash) = session.final_hash(frame) {
            // Not the ordinary output: that belongs to the answers for a script.
            eprintln!(
                "After {frame} frames the match is at {hash:016x}. Everyone has to have this."
            );
            self.hash = Some((frame, hash));
        }
    }

    fn notice_end(&mut self) {
        if self.over.is_some() {
            return;
        }
        let Some(Stage::Ended(reason)) = self.game.as_ref().map(OnlineGame::stage) else { return };
        let mut why = self.explain(reason);
        if let EndReason::Drifted(report) = reason {
            let saved = match save_report(&self.home.join("reports"), report) {
                Ok(path) => {
                    if let Some(recording) = &mut self.recording {
                        recording.finish_with_copy(path.with_extension("replay"));
                    }
                    let path = path.display();
                    format!(
                        "What's needed to find out why is in {path} and in the replay next to it."
                    )
                }
                Err(error) => format!("I couldn't save a report about it: {error}"),
            };
            why = format!("{why}\n{saved}");
        }
        self.over = Some(why);
    }

    fn explain(&self, reason: &EndReason) -> String {
        const DATA: &str = "That's usually a changed number in data/feel.toml. Copy the data \
            folder from one computer to the others and try again.";
        match reason {
            EndReason::Alone => {
                let others = self.session().map(net::Session::connections).unwrap_or_default();
                let all: Vec<_> = others.iter().map(|it| what_happened(it) + ".").collect();
                format!("{}\n{reason}", all.join(" "))
            }
            EndReason::NoAnswer(_) | EndReason::CodeLeadsNowhere(_) if self.plan.again => {
                EndReason::Closed.to_string()
            }
            EndReason::Refused(Refusal::Data { .. })
            | EndReason::NotStarted {
                problem: Problem::Different { what: Difference::Data, .. },
                ..
            } => format!("{reason}\n{DATA}"),
            _ => reason.to_string(),
        }
    }

    /// The match, from its first frame until long after its end.
    pub fn session(&self) -> Option<&net::Session> {
        self.game.as_ref()?.session()
    }

    pub fn has_played(&self) -> bool {
        self.session().is_some()
    }

    /// Whether the match is really running, without a result or a problem.
    pub fn is_playing(&self) -> bool {
        matches!(self.now(), Now::Playing) && self.since_result.is_none()
    }

    /// The opener has to wait until somebody has joined. And for a moment
    /// longer, so that nobody who's just coming back from the last match is left
    /// out by someone who's still hammering on the jump button.
    pub fn can_start(&self) -> bool {
        self.lobby.0 >= 2 && self.lobby.1 > Duration::from_secs(1)
    }

    pub fn start_match(&mut self) {
        if self.can_start()
            && let Some(game) = &mut self.game
        {
            game.start();
        }
    }

    /// For a demo without anybody at the keyboard: whether everyone seems to be
    /// here.
    pub fn is_lobby_quiet(&self) -> bool {
        self.can_start() && self.lobby.1 > Duration::from_secs(5)
    }

    /// Whether to meet in the lobby again. `skip` is for people who have seen
    /// enough of the result.
    pub fn is_done(&self, skip: bool) -> bool {
        let ended = self.game.as_ref().map(OnlineGame::stage);
        // The others have finished without us, and that's where they are now.
        if let Some(Stage::Ended(EndReason::MatchIsOver)) = ended {
            return true;
        }
        let Some(shown) = self.since_result else { return false };
        // Someone who lost the others right after the match doesn't need to
        // know. But a different result on another computer is worth a look.
        let drifted = matches!(ended, Some(Stage::Ended(EndReason::Drifted(_))));
        !drifted
            && (shown > self.result_shown
                || skip && shown > RESULT_AT_LEAST
                || matches!(ended, Some(Stage::Ended(_))))
    }

    /// Tells the others that we're gone. Somebody who only closes the window may come back,
    /// and so may somebody who doesn't want to wait for an answer anymore.
    pub fn leave(&mut self, for_good: bool) {
        let Some(game) = &mut self.game else { return };
        let for_good = match game.stage() {
            Stage::Playing(_) => for_good,
            _ => false,
        };
        if for_good {
            self.way_back = None;
        }
        game.leave(for_good);
    }

    /// What to draw. The latest frames may still change a little, but a winner
    /// is only named once that's certain.
    pub fn view(&self, session: &net::Session) -> View {
        let (before, now, share) = session.views();
        let mut view = blend(before, now, share);
        if self.decided_round != Some(view.round) {
            let winner = match view.phase {
                Phase::RoundOver { winner, .. } => winner,
                Phase::MatchOver { winner } => Some(winner),
                _ => return view,
            };
            view.phase = Phase::Fight;
            if let Some(player) = winner.and_then(|winner| view.players.get_mut(winner)) {
                player.wins = player.wins.saturating_sub(1);
            }
        }
        view
    }

    /// Who plays this spider. Several players at one computer get a number.
    pub fn name(&self, session: &net::Session, player: usize) -> Option<String> {
        let here = session.my_players();
        let (name, seats) = if here.contains(&player) {
            (self.plan.name.clone(), here)
        } else {
            let there =
                session.connections().into_iter().find(|it| it.players.contains(&player))?;
            (there.name, there.players)
        };
        Some(if seats.len() == 1 { name } else { format!("{name} {}", player - seats.start + 1) })
    }

    /// Seconds until everyone meets in the lobby again.
    pub fn seconds_to_lobby(&self) -> u64 {
        let shown = self.since_result.unwrap_or_default();
        self.result_shown.saturating_sub(shown).as_secs() + 1
    }
}

fn what_happened(there: &net::Connection) -> String {
    let what = if there.for_good { "left" } else { "dropped out" };
    format!("{} {what}", there.name)
}

fn bind(port: u16) -> Result<UdpTransport, String> {
    let everywhere = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    UdpTransport::bind(everywhere).map_err(|error| match error.kind() {
        ErrorKind::AddrInUse => format!(
            "Another program on this computer already uses port {port}. Is the game open twice?"
        ),
        _ => format!("The network doesn't work: {error}"),
    })
}

fn save_report(folder: &Path, report: &DriftReport) -> std::io::Result<PathBuf> {
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let seconds = time.map_or(0, |time| time.as_secs());
    // Several copies of the game on one computer each write their own.
    let name = format!("drift-{seconds}-computer-{}.report", report.written_by + 1);
    std::fs::create_dir_all(folder)?;
    let path = std::path::absolute(folder.join(name))?;
    std::fs::write(&path, report.to_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::DataFolder;
    use sim::{Playback, Replay};

    fn data() -> GameData {
        DataFolder::find().unwrap().read().unwrap()
    }

    fn plan(how: How, name: &str) -> Plan {
        // Test machines pause a program now and then.
        let settings = Settings { silence_limit: Duration::from_secs(60), ..Settings::default() };
        Plan {
            how,
            name: name.into(),
            players: 1,
            picks: Picks::default(),
            seed: 1,
            again: false,
            back: None,
            settings,
        }
    }

    /// Where a test puts its replays and reports.
    fn home(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!("spiders-{}-{test}", std::process::id()))
    }

    fn join(opener: &Online) -> How {
        let How::Open { port } = opener.plan.how else { panic!("this one joins") };
        How::Join(Address::read(&format!("127.0.0.1:{port}")).unwrap())
    }

    /// Time passes a little faster than the real one, but the packets are real.
    fn run_until(all: &mut [Online], what: &str, done: impl Fn(&[Online]) -> bool) {
        // Everyone holds the blade up. Along the ground it would lean on a slope, and
        // then a small mistake in where it aims makes no difference.
        let up = Input { aim: sim::AIM_STEPS / 4, ..Input::default() };
        for _ in 0..10_000 {
            if done(all) {
                return;
            }
            for one in all.iter_mut() {
                one.update(Duration::from_millis(16), &[up]);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("not after a long time either: {what}");
    }

    fn end(online: &Online) -> &str {
        match online.now() {
            Now::Over(why) => why,
            _ => "",
        }
    }

    /// Two computers in a match.
    fn match_between(open: Plan, joining: Plan, home: &Path) -> [Online; 2] {
        let opener = Online::start(open, data(), home);
        let guest = Online::start(Plan { how: join(&opener), ..joining }, data(), home);
        let mut both = [opener, guest];
        run_until(&mut both, "the guest is in the lobby", |both| both[0].can_start());
        both[0].start_match();
        run_until(&mut both, "the match runs", |both| both.iter().all(Online::is_playing));
        both
    }

    #[test]
    fn everyone_has_a_name_and_can_leave() {
        let open = Plan { players: 2, ..plan(How::Open { port: 0 }, "Ann") };
        let mut both = match_between(open, plan(How::Open { port: 0 }, "Bo"), &home("names"));
        for online in &both {
            let session = online.session().unwrap();
            let names: Vec<_> = (0..3).map(|player| online.name(session, player)).collect();
            assert_eq!(names, ["Ann 1", "Ann 2", "Bo"].map(|name| Some(name.to_string())));
        }
        assert_eq!(both[1].session().unwrap().my_players(), 2..3);
        both[0].leave(true);
        run_until(&mut both, "the guest is alone", |both| !end(&both[1]).is_empty());
        assert_eq!(end(&both[1]), "Ann left.\nNobody else is in the match anymore.");
    }

    #[test]
    fn different_results_end_the_match_and_leave_a_report() {
        let home = home("drift");
        let mut joining = plan(How::Open { port: 0 }, "Bo");
        joining.settings.nudge_at = Some(40);
        let mut both = match_between(plan(How::Open { port: 0 }, "Ann"), joining, &home);
        run_until(&mut both, "both noticed", |both| both.iter().all(|it| !end(it).is_empty()));
        assert!(end(&both[0]).contains("it went differently for player"), "{}", end(&both[0]));
        let reports = home.join("reports");
        assert!(end(&both[0]).contains(&reports.display().to_string()), "{}", end(&both[0]));
        both.iter_mut().filter_map(Online::recording).for_each(Recording::finish_and_wait);
        let files: Vec<_> = std::fs::read_dir(&reports).unwrap().flatten().collect();
        let mut were_right = Vec::new();
        for path in files.iter().map(|file| file.path()) {
            let bytes = std::fs::read(&path).unwrap();
            if path.extension().unwrap() == "report" {
                DriftReport::from_bytes(&bytes).unwrap();
            } else {
                let mut playback = Playback::new(Replay::from_bytes(&bytes).unwrap()).unwrap();
                assert_eq!(playback.replay().about().names, ["Ann", "Bo"]);
                were_right.push(playback.verify().is_ok());
            }
        }
        // One replay shows the match as it should be, and one the mistake.
        were_right.sort_unstable();
        assert_eq!((files.len(), were_right), (4, vec![false, true]));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn other_data_files_get_a_hint_what_to_do() {
        const SPIDER: &str = include_str!("../../data/spiders/basic.toml");
        let folder = home("data");
        let opener = Online::start(plan(How::Open { port: 0 }, "Ann"), data(), &folder);
        // One more kind of spider is enough of a difference.
        let other = GameData::from_files(&[
            ("feel.toml", include_str!("../../data/feel.toml")),
            ("maps/bridge.toml", include_str!("../../data/maps/bridge.toml")),
            ("spiders/basic.toml", SPIDER),
            ("spiders/other.toml", SPIDER),
            ("weapons/blade.toml", include_str!("../../data/weapons/blade.toml")),
        ]);
        let joining = plan(join(&opener), "Bo");
        let guest = Online::start(joining, other.unwrap(), &folder);
        let mut both = [opener, guest];
        run_until(&mut both, "the guest got an answer", |both| !end(&both[1]).is_empty());
        let guest = &both[1];
        assert!(end(guest).starts_with("Your data files differ from the ones Ann has."));
        assert!(end(guest).contains("data/feel.toml"));
    }
}
