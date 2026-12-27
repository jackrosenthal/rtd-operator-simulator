//! Bus Race: the way from the menu through the lobby to the course and back.

pub mod arena;
pub mod chase;
pub mod film;
pub mod pavement;

use std::hash::Hasher;
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use rtd_core::files::DataFile;
use rtd_race::SEATS;
use rtd_race::body::Roster;
use rtd_race::bus::Controls;
use rtd_race::client::{Client, End, Run, join};
use rtd_race::course::{Course, IDS};
use rtd_race::driver::drive;
use rtd_race::find::{Finder, Found, addresses};
use rtd_race::host::{Plan, host};
use rtd_race::net::{Lost, PORT, parse};
use rtd_race::race::MOST_LAPS;
use rtd_race::wire::{Entry, Hello, Load, Refusal, Ride, Settings, clean};

use crate::config::{Config, Pick};
use crate::data::Pending;
use crate::log::VERSION;
use crate::ui::thumbs::Thumbs;
use arena::Arena;

/// Seconds during which the choice of a course settles before the streets load.
const SETTLE: f32 = 0.7;
/// The bus of a player who never chose one.
const USUAL: &str = "gillig-lf40-6300";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Front,
    Host,
    Join,
}

pub struct BusRace {
    pub page: Page,
    pub roster: Roster,
    pub courses: Vec<Arc<Course>>,
    /// Fingerprint of the map, which takes a moment.
    map: Result<u64, Pending<Result<u64>>>,
    pub name: String,
    pub address: String,
    pub race_name: String,
    /// Seats for people in a race which others can join.
    pub seats: usize,
    pub ride: Ride,
    /// Empty inside when the search did not start.
    finder: Option<Option<Finder>>,
    looked: Instant,
    pub client: Option<Client>,
    /// Waits for the map's fingerprint.
    wish: Option<Wish>,
    /// Where others reach this machine, while others can join.
    pub open: Option<(Vec<IpAddr>, u16)>,
    /// Why the last try did not work.
    pub trouble: Option<String>,
    /// Whether the player looks at the menu of a race under way.
    pub paused: bool,
    pub arena: Option<Arena>,
    /// Computer drivers behind the lobby.
    pub demo: Option<Run>,
    /// What the demo should show, and since when.
    wanted: Option<(Settings, Instant)>,
    /// Seed of the race which this machine called ready.
    told: Option<u64>,
    pub thumbs: Thumbs,
    /// Whether the computer drives the player's bus, for tests.
    pub robot: bool,
}

/// How the player wants to race.
#[derive(Clone, Debug)]
enum Wish {
    Alone,
    Host,
    Join(SocketAddr),
}

impl BusRace {
    pub fn new(config: &Config, dir: &Path) -> Result<Self> {
        let roster = Roster::load()?;
        let courses = IDS.map(|id| Course::load(id).map(Arc::new));
        let courses = courses.into_iter().collect::<Result<Vec<_>>>()?;
        let kept = &config.race;
        let pick = kept.pick.as_ref();
        let bus = pick.and_then(|p| Some((roster.find(&p.vehicle)?, p.livery.clone())));
        let bus = bus.or_else(|| Some((roster.find(USUAL)?, String::new())));
        let (bus, livery) = bus.unwrap_or_default();
        let (folder, prints) = (dir.to_owned(), courses.clone());
        Ok(Self {
            page: Page::Front,
            roster,
            map: Err(Pending::spawn(move || fingerprint(&folder, &prints))),
            courses,
            name: kept.name.clone(),
            address: kept.address.clone(),
            race_name: String::new(),
            seats: SEATS,
            ride: Ride { bus, livery },
            finder: None,
            looked: Instant::now(),
            client: None,
            wish: None,
            open: None,
            trouble: None,
            paused: false,
            arena: None,
            demo: None,
            wanted: None,
            told: None,
            thumbs: Thumbs::default(),
            robot: false,
        })
    }

    /// What the settings file keeps.
    pub fn keep(&self, config: &mut Config) {
        let spec = self.roster.get(self.ride.bus).map(|m| &m.spec);
        config.race = crate::config::Race {
            name: clean(&self.name),
            address: self.address.trim().to_owned(),
            pick: spec.map(|s| Pick {
                vehicle: s.id.clone(),
                livery: self.ride.livery.clone(),
            }),
        };
    }

    pub fn race_alone(&mut self) {
        self.wish = Some(Wish::Alone);
    }

    pub fn host(&mut self) {
        self.wish = Some(Wish::Host);
    }

    pub fn join(&mut self, to: SocketAddr) {
        self.trouble = None;
        self.wish = Some(Wish::Join(to));
    }

    /// Joins the race at the address which the player typed.
    pub fn join_typed(&mut self) {
        match parse(&self.address) {
            Ok(to) => self.join(to),
            Err(e) => self.trouble = Some(format!("{e:#}.")),
        }
    }

    /// Whether the player waits for an answer.
    pub fn waiting(&self) -> bool {
        self.wish.is_some() || self.client.as_ref().is_some_and(|c| c.lobby.is_none())
    }

    fn hello(&self, map: u64) -> Hello {
        Hello {
            version: VERSION.to_owned(),
            map,
            name: clean(&self.name),
            ride: self.ride.clone(),
        }
    }

    /// Opens the lobby which the player wished for.
    fn grant(&mut self, wish: Wish, config: &Config) -> Result<()> {
        let map = match &self.map {
            Ok(map) => *map,
            Err(_) => 0,
        };
        let net = &config.flags.net;
        let mut me = self.hello(map);
        let line = match wish {
            Wish::Join(to) => join(to, &me, net.rough(), self.roster.clone())?,
            Wish::Alone | Wish::Host => {
                if me.name.is_empty() {
                    me.name = "You".to_owned();
                }
                let open = matches!(wish, Wish::Host);
                if open && self.name.trim().is_empty() {
                    me.name = "Host".to_owned();
                }
                let mut name = clean(&self.race_name);
                if name.is_empty() {
                    name = "Bus Race".to_owned();
                }
                let plan = Plan {
                    name,
                    me,
                    settings: Settings::default(),
                    open: open.then_some(net.race_port),
                    seats: self.seats,
                    rough: net.rough(),
                    roster: self.roster.clone(),
                };
                let (line, port) = host(plan)?;
                self.open = port.map(|p| (addresses(), p));
                line
            }
        };
        self.client = Some(Client::new(line, self.roster.clone()));
        Ok(())
    }

    /// Looks for races while the player looks at the list.
    pub fn found(&mut self) -> Vec<Found> {
        let finder = self.finder.iter_mut().flatten().next();
        finder.map_or_else(Vec::new, |f| f.races().cloned().collect())
    }

    /// Seconds since the search began.
    pub fn searched(&self) -> f32 {
        self.looked.elapsed().as_secs_f32()
    }

    /// Whether a race on the list runs the same game and map.
    pub fn fits(&self, found: &Found) -> Option<Refusal> {
        if found.version != VERSION {
            Some(Refusal::Version)
        } else if self.map.as_ref().is_ok_and(|m| *m != found.map) {
            Some(Refusal::Map)
        } else {
            None
        }
    }

    pub fn alone(&self) -> bool {
        self.open.is_none() && self.client.as_ref().is_some_and(Client::host)
    }

    /// Whether a race is under way, though the course may still load.
    pub fn racing(&self) -> bool {
        self.client.as_ref().is_some_and(|c| c.run.is_some())
    }

    /// Whether the player sees the race.
    pub fn driving(&self) -> bool {
        self.racing() && self.arena.as_ref().is_some_and(Arena::clear)
    }

    /// Opens the menu of a race, or goes on.  Stops the clock only when nobody
    /// else races.
    pub fn pause(&mut self, paused: bool) {
        if !self.racing() || self.paused == paused {
            return;
        }
        self.paused = paused;
        let alone = self.alone();
        if let Some(c) = self.client.as_mut().filter(|_| alone) {
            c.hold(paused);
        }
    }

    /// What the computer would do in the player's place.
    pub fn robotic(&self) -> Controls {
        let run = self.client.as_ref().and_then(|c| c.run.as_ref());
        let place = run.and_then(|r| Some((r, r.me?)));
        place.map_or_else(Controls::default, |(r, me)| drive(&r.now, &r.track, me))
    }

    /// Leaves the lobby or the race.
    pub fn leave(&mut self) {
        (self.client, self.open, self.wish) = (None, None, None);
        self.paused = false;
        self.told = None;
        self.wanted = None;
    }

    /// Hears the others, and goes `dt` seconds ahead.
    pub fn update(&mut self, config: &Config, dt: f32, controls: Controls) {
        if let Err(p) = &self.map
            && let Some(done) = p.poll()
        {
            let map = done.context("an internal error").flatten();
            self.map = Ok(map.unwrap_or_else(|e| {
                tracing::warn!("cannot compare the map with others: {e:#}");
                0
            }));
        }
        let looks = self.page == Page::Join && self.client.is_none();
        if looks && self.finder.is_none() {
            self.looked = Instant::now();
            let finder = Finder::new();
            if let Err(e) = &finder {
                self.trouble = Some(format!("The search did not start: {e:#}."));
            }
            self.finder = Some(finder.ok());
        } else if !looks {
            self.finder = None;
        }
        // Racing alone needs no comparison of maps.
        let known = self.map.is_ok() || matches!(self.wish, Some(Wish::Alone));
        if let Some(wish) = self.wish.take_if(|_| known)
            && let Err(e) = self.grant(wish, config)
        {
            self.trouble = Some(format!("{e:#}."));
        }
        let Some(c) = &mut self.client else { return };
        c.update(dt, controls);
        self.paused &= c.run.is_some();
        // The results stay when the host leaves.
        let over = c.run.as_ref().is_some_and(|r| r.now.ended.is_some());
        if let Some(end) = c.end.clone().filter(|_| !over) {
            let raced = c.lobby.is_some();
            self.trouble = Some(why(&end, raced));
            self.leave();
        }
    }

    /// The race which the streets should show: the one under way, or a demo of
    /// the lobby's course.
    pub fn wants(&mut self, live: bool) -> Option<Load> {
        let client = self.client.as_ref()?;
        if let Some(run) = &client.run {
            self.demo = None;
            return Some(run.load.clone());
        }
        let settings = client.lobby.as_ref()?.settings.clone();
        if self.wanted.as_ref().is_none_or(|w| w.0 != settings) {
            self.wanted = Some((settings.clone(), Instant::now()));
        }
        let shown = self.demo.as_ref().map(|d| &d.load);
        let scene = |s: &Settings| (s.course, s.hour, s.sky);
        if let Some(load) = shown.filter(|l| scene(&l.settings) == scene(&settings)) {
            return Some(load.clone());
        }
        let (_, since) = self.wanted.as_ref()?;
        if !live || since.elapsed().as_secs_f32() < SETTLE {
            return shown.cloned();
        }
        let load = rehearsal(&self.roster, settings);
        let run = Run::rehearsal(load.clone(), &self.roster);
        self.demo = run
            .inspect_err(|e| tracing::error!("no race behind the lobby: {e:#}"))
            .ok();
        self.demo.is_some().then_some(load)
    }

    /// The race on the streets.
    pub fn shown(&self) -> Option<&Run> {
        let run = self.client.as_ref().and_then(|c| c.run.as_ref());
        run.or(self.demo.as_ref())
    }

    /// Goes ahead with the race behind the lobby.
    pub fn rehearse(&mut self, dt: f32) {
        if let Some(demo) = &mut self.demo {
            demo.rehearse(dt);
        }
    }

    /// Tells the host once this machine shows the course.
    pub fn report(&mut self) {
        let ready = self.arena.as_ref().is_some_and(|a| !a.loading());
        let Some(c) = self.client.as_ref().filter(|_| ready) else {
            return;
        };
        let seed = c.run.as_ref().map(|r| r.load.seed);
        if seed.is_some() && seed != self.told {
            c.loaded();
        }
        self.told = seed;
    }
}

/// Eight computer drivers for a race without an end.
fn rehearsal(roster: &Roster, settings: Settings) -> Load {
    let buses = roster.models().len();
    let entry = |k: usize| Entry {
        name: "RTD".to_owned(),
        ride: Ride {
            bus: (k * 3 % buses) as u8,
            livery: String::new(),
        },
        seat: None,
    };
    Load {
        settings: Settings {
            laps: MOST_LAPS,
            pickups: true,
            ..settings
        },
        seed: 7,
        grid: (0..SEATS).map(entry).collect(),
    }
}

/// Why a race is over, for the player.
fn why(end: &End, raced: bool) -> String {
    match end {
        End::Refused(Refusal::Version, theirs) => {
            format!("The host has version {theirs} of the game, and you have {VERSION}.")
        }
        End::Refused(Refusal::Map, _) => "The host has a different map.".to_owned(),
        End::Refused(Refusal::Full, _) | End::Lost(Lost::Full) => {
            "The race has no free place.".to_owned()
        }
        End::Refused(Refusal::Garbled, _) => "The host did not understand this game.".to_owned(),
        End::Lost(Lost::NoAnswer) => format!(
            "Nobody answered.  A firewall on the host's computer may block UDP port {PORT}."
        ),
        End::Lost(Lost::Closed) if raced => "The host ended the race.".to_owned(),
        End::Lost(_) => "The connection to the host is gone.".to_owned(),
    }
}

/// Tells maps apart whose streets differ.
fn fingerprint(dir: &Path, courses: &[Arc<Course>]) -> Result<u64> {
    let mut hash = rustc_hash::FxHasher::default();
    for name in ["roads.bin", "rails.bin"] {
        let mut file = DataFile::open(&dir.join("pack").join(name))?;
        let mut part = vec![0; 1 << 20];
        loop {
            let n = file.read(&mut part)?;
            if n == 0 {
                break;
            }
            hash.write(&part[..n]);
        }
    }
    for c in courses {
        hash.write_u64(c.fingerprint());
    }
    Ok(hash.finish())
}
