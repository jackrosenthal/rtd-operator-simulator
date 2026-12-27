//! A player's side of a race.  The own bus answers at once, and the host's word
//! corrects everything a moment later.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use anyhow::Result;
use glam::Vec2;

use crate::body::Roster;
use crate::bus::{Bus, Controls};
use crate::driver::drive;
use crate::host::{Line, News, track};
use crate::net::{FAST, Link, Lost, Rough, SURE};
use crate::race::{GO, Race, Track};
use crate::wire::{
    self, Hello, Input, Load, Lobby, REPEATS, Refusal, Ride, Settings, ToHost, ToSeat,
};
use crate::{DT, RATE, SEATS, wrap};

/// Steps by which controls should reach the host early.
const SPARE: f32 = 1.5;
/// Steps which one correction may repeat.
const MOST_STEPS: u32 = 60;
/// Meters beyond which a correction shows at once.
const JUMP: f32 = 6.0;
/// How fast a correction fades, per second.
const FADE: f32 = 9.0;

/// Joins a race on the local network.
pub fn join(to: SocketAddr, me: &Hello, rough: Rough, roster: Roster) -> Result<Line> {
    let mut link = Link::open(to, rough)?;
    let (send, orders) = mpsc::channel::<ToHost>();
    let (news, hear) = mpsc::channel();
    let hello = wire::hello(me);
    std::thread::Builder::new()
        .name("race link".into())
        .spawn(move || {
            link.send(SURE, hello);
            let mut inbox = Vec::new();
            loop {
                loop {
                    match orders.try_recv() {
                        Ok(message) => {
                            let fast = matches!(message, ToHost::Input(_));
                            let channel = if fast { FAST } else { SURE };
                            link.send(channel, wire::encode(&message));
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            link.close();
                            return;
                        }
                    }
                }
                let state = link.poll(&mut inbox);
                for bytes in inbox.drain(..) {
                    let item = match wire::read_refusal(&bytes) {
                        Some((reason, version)) => News::Refused(reason, version),
                        None => match wire::from_host(&bytes, &roster) {
                            Some(message) => News::Message(message),
                            None => continue,
                        },
                    };
                    if news.send(item).is_err() {
                        link.close();
                        return;
                    }
                }
                if let Err(lost) = state {
                    tracing::info!(?lost, "the race link ended");
                    // Nobody may be left to hear this.
                    let _ = news.send(News::Lost(lost));
                    link.close();
                    return;
                }
                std::thread::sleep(Duration::from_millis(3));
            }
        })?;
    Ok(Line { send, hear })
}

/// Why a race is over for this player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// With the version of the host's game.
    Refused(Refusal, String),
    Lost(Lost),
}

/// How far the host's word was from what the player saw.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drift {
    pub count: u32,
    /// Meters.
    pub sum: f32,
    pub most: f32,
    /// Corrections of more than half a meter.
    pub large: u32,
}

impl Drift {
    fn add(&mut self, meters: f32) {
        self.count += 1;
        self.sum += meters;
        self.most = self.most.max(meters);
        self.large += u32::from(meters > 0.5);
    }
}

pub struct Run {
    pub load: Load,
    pub track: Track,
    /// The player's place on the grid.
    pub me: Option<usize>,
    /// One step ahead of what shows, and what shows is ahead of the host.
    pub now: Race,
    before: Race,
    /// Share of a step since `before`.
    share: f32,
    /// Newest first, with the step of each.
    given: VecDeque<(u32, Controls)>,
    /// What each shown bus still has to lose: position and heading.
    errors: [(Vec2, f32); SEATS],
    slacks: VecDeque<f32>,
    heard: u32,
    /// The player's bus, and all others.
    pub drift: [Drift; 2],
}

impl Run {
    fn new(load: Load, seat: u8, roster: &Roster) -> Result<Self> {
        let track = track(&load, roster)?;
        let robots: Vec<bool> = load.grid.iter().map(|e| e.seat.is_none()).collect();
        let race = Race::new(&track, &robots);
        Ok(Self {
            me: load.grid.iter().position(|e| e.seat == Some(seat)),
            before: race.clone(),
            now: race,
            load,
            track,
            share: 0.0,
            given: VecDeque::new(),
            errors: Default::default(),
            slacks: VecDeque::new(),
            heard: 0,
            drift: Default::default(),
        })
    }

    /// A race without a host or a countdown, in which the computer drives every
    /// bus.
    pub fn rehearsal(load: Load, roster: &Roster) -> Result<Self> {
        let mut run = Self::new(load, u8::MAX, roster)?;
        run.heard = GO;
        run.now.step = GO;
        run.before.step = GO;
        Ok(run)
    }

    /// Goes ahead with a race without a host.
    pub fn rehearse(&mut self, dt: f32) {
        self.share += dt.min(0.25) / DT;
        while self.share >= 1.0 {
            self.share -= 1.0;
            self.before.clone_from(&self.now);
            for i in 0..self.now.racers.len() {
                self.now.racers[i].controls = drive(&self.now, &self.track, i);
            }
            self.now.step(&self.track);
        }
    }

    /// Whether the host's race is on its way.
    pub fn going(&self) -> bool {
        self.heard > 0
    }

    fn between(&self, i: usize) -> Bus {
        let (a, b) = (&self.before.racers[i].bus, &self.now.racers[i].bus);
        if a.position.distance_squared(b.position) > JUMP * JUMP {
            return *b;
        }
        let t = self.share;
        let turn = |a: f32, b: f32| wrap(a + wrap(b - a) * t);
        Bus {
            position: a.position.lerp(b.position, t),
            heading: turn(a.heading, b.heading),
            tail: turn(a.tail, b.tail),
            steer: a.steer + (b.steer - a.steer) * t,
            ..*b
        }
    }

    /// Bus `i` as the player should see the bus now.
    pub fn shown(&self, i: usize) -> Bus {
        let mut bus = self.between(i);
        let (moved, turned) = self.errors[i];
        bus.position += moved;
        bus.heading = wrap(bus.heading + turned);
        bus.tail = wrap(bus.tail + turned);
        bus
    }

    fn step(&mut self) {
        self.before.clone_from(&self.now);
        let step = self.now.step + 1;
        if let Some(me) = self.me
            && self.now.finish(&self.track, me).is_none()
            && let Some((_, c)) = self.given.iter().find(|g| g.0 == step)
        {
            self.now.racers[me].controls = *c;
        }
        self.now.step(&self.track);
    }

    /// Takes the host's word, and catches up to the present.
    fn correct(&mut self, race: Race, slack: f32) {
        if !race.fits(&self.track) || race.step <= self.heard {
            return;
        }
        let first = self.heard == 0;
        self.heard = race.step;
        let guess = |i| (self.shown(i), self.between(i).position);
        let guesses: Vec<(Bus, Vec2)> = (0..race.racers.len()).map(guess).collect();
        let mut target = self.now.step;
        // Before any controls arrive, slack says little.
        if first || target < race.step || target > race.step + MOST_STEPS {
            target = race.step + 4;
            self.slacks.clear();
        } else if self.given.len() > REPEATS {
            self.slacks.push_front(slack);
            self.slacks.truncate(RATE as usize / 2);
        }
        self.now = race;
        self.before.clone_from(&self.now);
        while self.now.step < target {
            self.step();
        }
        for (i, (was, guess)) in guesses.into_iter().enumerate() {
            let is = self.between(i);
            let moved = was.position - is.position;
            self.errors[i] = if !first && moved.length() < JUMP {
                (moved, wrap(was.heading - is.heading))
            } else {
                Default::default()
            };
            // Nobody can guess who trades places or returns to the street.
            if !first && is.ghost == 0.0 {
                let drift = &mut self.drift[usize::from(self.me != Some(i))];
                drift.add(guess.distance(is.position));
            }
        }
    }

    /// Steps per step, to keep controls arriving a little early.
    fn pace(&self) -> f32 {
        let lowest = self.slacks.iter().copied().fold(f32::INFINITY, f32::min);
        if lowest.is_finite() {
            1.0 + ((SPARE - lowest) * 0.008).clamp(-0.05, 0.05)
        } else {
            1.0
        }
    }

    fn advance(&mut self, dt: f32, controls: Controls, send: &mut impl FnMut(Input)) {
        let fade = (-FADE * dt).exp();
        for (moved, turned) in &mut self.errors {
            *moved *= fade;
            *turned *= fade;
        }
        if !self.going() {
            return;
        }
        self.share += dt.min(0.25) / DT * self.pace();
        while self.share >= 1.0 {
            self.share -= 1.0;
            let step = self.now.step + 1;
            self.given.push_front((step, controls));
            self.given.truncate(2 * MOST_STEPS as usize);
            if self.me.is_some() {
                // A jump of the clock leaves a gap, which nobody may fill.
                let row = self.given.iter().enumerate();
                let row = row.take_while(|(k, g)| g.0 + *k as u32 == step);
                send(Input {
                    step,
                    controls: row.take(REPEATS).map(|(_, g)| g.1).collect(),
                });
            }
            self.step();
        }
    }
}

pub struct Client {
    line: Line,
    roster: Roster,
    pub seat: Option<u8>,
    pub lobby: Option<Lobby>,
    pub run: Option<Run>,
    pub end: Option<End>,
    held: bool,
}

impl Client {
    pub fn new(line: Line, roster: Roster) -> Self {
        Self {
            line,
            roster,
            seat: None,
            lobby: None,
            run: None,
            end: None,
            held: false,
        }
    }

    pub fn host(&self) -> bool {
        self.seat == Some(0)
    }

    fn tell(&self, message: ToHost) {
        // A closed line also closes the other direction, which `update` sees.
        let _ = self.line.send.send(message);
    }

    pub fn ride(&self, ride: Ride) {
        self.tell(ToHost::Ride(ride));
    }

    pub fn ready(&self, ready: bool) {
        self.tell(ToHost::Ready(ready));
    }

    pub fn set(&self, settings: Settings) {
        self.tell(ToHost::Settings(settings));
    }

    pub fn start(&self) {
        self.tell(ToHost::Start);
    }

    /// Says that this machine can show the course.
    pub fn loaded(&self) {
        self.tell(ToHost::Loaded);
    }

    /// Takes everybody back to the lobby.
    pub fn again(&self) {
        self.tell(ToHost::Again);
    }

    /// Stops the clock of a race alone, or lets the clock go on.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
        self.tell(ToHost::Hold(held));
    }

    /// Goes `dt` seconds ahead with the player's controls.
    pub fn update(&mut self, dt: f32, controls: Controls) {
        while self.end.is_none() {
            match self.line.hear.try_recv() {
                Ok(News::Message(message)) => self.hear(message),
                Ok(News::Refused(reason, version)) => {
                    self.end = Some(End::Refused(reason, version));
                }
                Ok(News::Lost(lost)) => self.end = Some(End::Lost(lost)),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.end = Some(End::Lost(Lost::Closed)),
            }
        }
        if let Some(run) = self.run.as_mut().filter(|_| !self.held) {
            let send = &self.line.send;
            run.advance(dt, controls, &mut |input| {
                let _ = send.send(ToHost::Input(input));
            });
        }
    }

    fn hear(&mut self, message: ToSeat) {
        match message {
            ToSeat::Welcome { seat } => self.seat = Some(seat),
            ToSeat::Lobby(lobby) => {
                if !lobby.racing {
                    self.run = None;
                }
                self.lobby = Some(lobby);
            }
            ToSeat::Load(load) => {
                let run = Run::new(load, self.seat.unwrap_or(u8::MAX), &self.roster);
                self.held = false;
                self.run = run
                    .inspect_err(|e| tracing::error!("cannot load the race: {e:#}"))
                    .ok();
            }
            ToSeat::Snapshot(snapshot) => {
                if let Some(run) = &mut self.run {
                    run.correct(snapshot.race, f32::from(snapshot.slack));
                }
            }
        }
    }
}
