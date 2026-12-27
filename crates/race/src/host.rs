//! The host's side of a race: seats, the lobby, and the race itself, which only
//! the host decides.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rand::RngExt;
use rand::seq::SliceRandom;

use crate::body::Roster;
use crate::bus::Controls;
use crate::course::{Course, IDS};
use crate::driver::drive;
use crate::net::{Event, FAST, Lost, Rough, SURE, Server};
use crate::race::{Race, Track};
use crate::wire::{
    self, Entry, Hello, Load, Lobby, Player, Refusal, Ride, Settings, Snapshot, ToHost, ToSeat,
};
use crate::{DT, SEATS, find};

/// Seconds which slow machines have to load a course.
const PATIENCE: Duration = Duration::from_secs(120);
/// Steps between two snapshots.
const EVERY: u32 = 2;
/// Steps into the future for which the host keeps controls.
const AHEAD: u32 = 60;
/// Steps without controls after which the computer drives until a player is
/// heard again.
const ABSENT: u32 = 60;
/// The host's place among the seats.
const HOST: usize = 0;

const NAMES: [&str; 12] = [
    "Late Again",
    "Not in Service",
    "Express Lane",
    "Double Bell",
    "Last Trip",
    "Park and Ride",
    "Short Turn",
    "Pull-Out",
    "Layover",
    "Exact Fare",
    "Rear Door",
    "Owl Service",
];

/// What a player's machine hears.
#[derive(Clone, Debug)]
pub enum News {
    Message(ToSeat),
    /// The host's reason, and the version of the host's game.
    Refused(Refusal, String),
    /// The last one.
    Lost(Lost),
}

/// Both directions between a player and the host.
pub struct Line {
    pub send: Sender<ToHost>,
    pub hear: Receiver<News>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    /// Name of the race.
    pub name: String,
    pub me: Hello,
    pub settings: Settings,
    /// Port for others, or nothing to race alone.
    pub open: Option<u16>,
    /// Seats for people, the host's included.
    pub seats: usize,
    pub rough: Rough,
    pub roster: Roster,
}

/// Starts a race on this machine.  The race ends when the line closes.  Returns
/// the port at which others can join.
pub fn host(plan: Plan) -> Result<(Line, Option<u16>)> {
    let server = match plan.open {
        Some(port) => {
            let seats = plan.seats.clamp(2, SEATS) - 1;
            Some(Server::open(port, seats, plan.rough).context("cannot open a port")?)
        }
        None => None,
    };
    let port = server.as_ref().map(|s| s.port);
    let (send, inbox) = mpsc::channel();
    let (outbox, hear) = mpsc::channel();
    std::thread::Builder::new()
        .name("race host".into())
        .spawn(move || Host::new(plan, server, inbox, outbox).run())?;
    Ok((Line { send, hear }, port))
}

struct Seat {
    player: Player,
    /// Of the connection, except for the host.
    id: Option<u64>,
    loaded: bool,
    /// By step.
    controls: BTreeMap<u32, Controls>,
    newest: u32,
}

impl Seat {
    fn new(hello: Hello, id: Option<u64>) -> Self {
        Self {
            player: Player {
                name: hello.name,
                ride: hello.ride,
                ready: false,
            },
            id,
            loaded: false,
            controls: BTreeMap::new(),
            newest: 0,
        }
    }
}

struct Run {
    load: Load,
    track: Track,
    race: Race,
    since: Instant,
    going: bool,
    held: bool,
}

struct Host {
    plan: Plan,
    server: Option<Server>,
    inbox: Receiver<ToHost>,
    outbox: Sender<News>,
    seats: [Option<Seat>; SEATS],
    /// Connections which have not said hello.
    guests: HashMap<u64, Instant>,
    run: Option<Run>,
    notice: Option<find::Notice>,
    changed: bool,
}

impl Host {
    fn new(
        plan: Plan,
        server: Option<Server>,
        inbox: Receiver<ToHost>,
        outbox: Sender<News>,
    ) -> Self {
        let mut seats = [const { None }; SEATS];
        seats[HOST] = Some(Seat::new(plan.me.clone(), None));
        let notice = server.as_ref().and_then(|s| {
            find::Notice::new(&plan.name, &plan.me.version, plan.me.map, s.port)
                .inspect_err(|e| tracing::warn!("others cannot find this race: {e:#}"))
                .ok()
        });
        let host = Self {
            plan,
            server,
            inbox,
            outbox,
            seats,
            guests: HashMap::new(),
            run: None,
            notice,
            changed: true,
        };
        host.tell_host(ToSeat::Welcome { seat: HOST as u8 });
        host
    }

    fn run(mut self) {
        let mut next = Instant::now();
        while self.hear_host() {
            self.hear_guests();
            self.step();
            if std::mem::take(&mut self.changed) {
                self.announce();
            }
            if let Some(server) = &mut self.server {
                server.flush();
            }
            next += Duration::from_secs_f32(DT);
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else if now - next > Duration::from_millis(250) {
                // The machine slept, so the race goes on from here.
                next = now;
            }
        }
        drop(self.notice);
        if let Some(server) = &mut self.server {
            server.close();
        }
    }

    /// Whether the host's player is still there.
    fn hear_host(&mut self) -> bool {
        loop {
            match self.inbox.try_recv() {
                Ok(message) => self.handle(HOST, message),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    fn hear_guests(&mut self) {
        let Some(server) = &mut self.server else {
            return;
        };
        for event in server.poll() {
            match event {
                Event::Joined(id) => {
                    self.guests.insert(id, Instant::now());
                }
                Event::Left(id) => {
                    self.guests.remove(&id);
                    if let Some(seat) = self.seat(id) {
                        self.leave(seat);
                    }
                }
                Event::Message(id, bytes) => match self.seat(id) {
                    Some(seat) => {
                        if let Some(m) = wire::from_player(&bytes, &self.plan.roster) {
                            self.handle(seat, m);
                        }
                    }
                    None => self.greet(id, &bytes),
                },
            }
        }
        // Lets a refusal arrive before the connection ends.
        let late = Duration::from_secs(3);
        let (guests, server) = (&mut self.guests, &mut self.server);
        guests.retain(|&id, since| {
            let stays = since.elapsed() < late;
            if !stays && let Some(server) = server.as_mut() {
                server.cut(id);
            }
            stays
        });
    }

    fn seat(&self, id: u64) -> Option<usize> {
        let mut seats = self.seats.iter();
        seats.position(|s| s.as_ref().is_some_and(|s| s.id == Some(id)))
    }

    fn greet(&mut self, id: u64, bytes: &[u8]) {
        if !self.guests.contains_key(&id) {
            return;
        }
        let me = &self.plan.me;
        let hello = wire::read_hello(bytes, &me.version, me.map, &self.plan.roster);
        let free = self.seats.iter().position(Option::is_none);
        let refused = match (hello, free) {
            (Err(reason), _) => reason,
            (Ok(_), None) => Refusal::Full,
            (Ok(mut hello), Some(seat)) => {
                if hello.name.is_empty() {
                    hello.name = format!("Player {}", seat + 1);
                }
                self.guests.remove(&id);
                self.seats[seat] = Some(Seat::new(hello, Some(id)));
                self.tell(seat, &ToSeat::Welcome { seat: seat as u8 }, SURE);
                self.changed = true;
                return;
            }
        };
        let bytes = wire::refusal(refused, &me.version);
        if let Some(server) = &mut self.server {
            server.send(id, SURE, bytes);
        }
    }

    /// The computer takes over from a player who left.
    fn leave(&mut self, seat: usize) {
        tracing::info!(seat, "a player left");
        self.seats[seat] = None;
        self.changed = true;
        if let Some(run) = &mut self.run {
            for (e, r) in run.load.grid.iter_mut().zip(&mut run.race.racers) {
                if e.seat == Some(seat as u8) {
                    e.seat = None;
                    r.robot = true;
                }
            }
        }
    }

    fn handle(&mut self, seat: usize, message: ToHost) {
        let Some(s) = &mut self.seats[seat] else {
            return;
        };
        let lobby = self.run.is_none();
        match message {
            ToHost::Ride(ride) => {
                s.player.ride = ride;
                self.changed = true;
            }
            ToHost::Ready(ready) => {
                s.player.ready = ready;
                self.changed = true;
            }
            ToHost::Loaded => s.loaded = true,
            ToHost::Input(input) => {
                let now = self.run.as_ref().map_or(0, |r| r.race.step);
                if input.step > now + AHEAD {
                    return;
                }
                s.newest = s.newest.max(input.step);
                for (k, &c) in input.controls.iter().enumerate() {
                    let step = input.step.saturating_sub(k as u32);
                    if step > now {
                        s.controls.entry(step).or_insert(c);
                    }
                }
            }
            ToHost::Settings(settings) if seat == HOST && lobby && settings.fits() => {
                self.plan.settings = settings;
                self.changed = true;
            }
            ToHost::Start if seat == HOST && lobby => {
                if let Err(e) = self.begin() {
                    tracing::error!("cannot start the race: {e:#}");
                }
            }
            ToHost::Again if seat == HOST && !lobby => {
                self.run = None;
                for s in self.seats.iter_mut().flatten() {
                    s.player.ready = false;
                }
                self.changed = true;
            }
            ToHost::Hold(held) => {
                if let Some(run) = &mut self.run {
                    run.held = held && self.server.is_none();
                }
            }
            ToHost::Settings(_) | ToHost::Start | ToHost::Again => {}
        }
    }

    fn begin(&mut self) -> Result<()> {
        let settings = self.plan.settings.clone();
        let mut rng = rand::rng();
        let mut grid: Vec<Entry> = Vec::new();
        for (i, s) in self.seats.iter_mut().enumerate() {
            let Some(s) = s else { continue };
            (s.loaded, s.newest) = (false, 0);
            s.controls.clear();
            grid.push(Entry {
                name: s.player.name.clone(),
                ride: s.player.ride.clone(),
                seat: Some(i as u8),
            });
        }
        if settings.fill {
            let mut names = NAMES;
            names.shuffle(&mut rng);
            let buses = self.plan.roster.models().len() as u8;
            let first = rng.random_range(0..buses);
            for (k, name) in names.iter().enumerate().take(SEATS - grid.len()) {
                let bus = (first + 3 * k as u8) % buses;
                let livery = String::new();
                grid.push(Entry {
                    name: (*name).to_owned(),
                    ride: Ride { bus, livery },
                    seat: None,
                });
            }
        }
        grid.shuffle(&mut rng);
        let load = Load {
            settings,
            seed: rng.random(),
            grid,
        };
        let track = track(&load, &self.plan.roster)?;
        let robots: Vec<bool> = load.grid.iter().map(|e| e.seat.is_none()).collect();
        for seat in 0..SEATS {
            self.tell(seat, &ToSeat::Load(load.clone()), SURE);
        }
        self.run = Some(Run {
            race: Race::new(&track, &robots),
            load,
            track,
            since: Instant::now(),
            going: false,
            held: false,
        });
        self.changed = true;
        Ok(())
    }

    fn step(&mut self) {
        let Some(run) = &mut self.run else { return };
        if !run.going {
            // Somebody who joins later waits for the next race.
            let races = |i: usize| run.load.grid.iter().any(|e| e.seat == Some(i as u8));
            let seats = self.seats.iter().enumerate();
            let mut racing = seats
                .filter(|(i, _)| races(*i))
                .filter_map(|(_, s)| s.as_ref());
            run.going = racing.all(|s| s.loaded) || run.since.elapsed() > PATIENCE;
            return;
        }
        if run.held {
            return;
        }
        let step = run.race.step + 1;
        for i in 0..run.load.grid.len() {
            let seat = run.load.grid[i].seat.map(usize::from);
            let seat = seat.and_then(|s| self.seats[s].as_mut());
            let done = run.race.finish(&run.track, i).is_some();
            let controls = match seat {
                Some(s) if !done && step <= s.newest + ABSENT => {
                    let given = s.controls.remove(&step);
                    s.controls = s.controls.split_off(&step);
                    given.unwrap_or(run.race.racers[i].controls)
                }
                _ => drive(&run.race, &run.track, i),
            };
            run.race.racers[i].controls = controls;
        }
        run.race.step(&run.track);
        if step.is_multiple_of(EVERY) {
            let race = run.race.clone();
            for seat in 0..SEATS {
                let Some(s) = &self.seats[seat] else { continue };
                let slack = i64::from(s.newest) - i64::from(race.step);
                let snapshot = Snapshot {
                    slack: slack.clamp(-999, 999) as i16,
                    race: race.clone(),
                };
                self.tell(seat, &ToSeat::Snapshot(snapshot), FAST);
            }
        }
    }

    /// Tells everybody who is here.
    fn announce(&mut self) {
        let player = |s: &Option<Seat>| s.as_ref().map(|s| s.player.clone());
        let lobby = Lobby {
            name: self.plan.name.clone(),
            settings: self.plan.settings.clone(),
            players: self.seats.iter().map(player).collect(),
            racing: self.run.is_some(),
        };
        if let Some(notice) = &mut self.notice {
            let here = lobby.players.iter().flatten().count();
            notice.update(here, self.plan.seats.min(SEATS), lobby.racing);
        }
        for seat in 0..SEATS {
            self.tell(seat, &ToSeat::Lobby(lobby.clone()), SURE);
        }
    }

    fn tell_host(&self, message: ToSeat) {
        // The main loop notices when nobody listens any more.
        let _ = self.outbox.send(News::Message(message));
    }

    fn tell(&mut self, seat: usize, message: &ToSeat, channel: u8) {
        if seat == HOST {
            self.tell_host(message.clone());
        } else if let Some(s) = &self.seats[seat]
            && let (Some(id), Some(server)) = (s.id, &mut self.server)
        {
            server.send(id, channel, wire::encode(message));
        }
    }
}

/// The track of a race, the same on every machine.
pub fn track(load: &Load, roster: &Roster) -> Result<Track> {
    let id = IDS.get(usize::from(load.settings.course));
    let bodies = load.grid.iter().map(|e| roster.get(e.ride.bus));
    Ok(Track {
        course: Arc::new(Course::load(id.context("no such course")?)?),
        bodies: bodies
            .map(|m| m.map(|m| m.body))
            .collect::<Option<_>>()
            .context("no such bus")?,
        laps: load.settings.laps,
        pickups: load.settings.pickups,
        seed: load.seed,
    })
}
