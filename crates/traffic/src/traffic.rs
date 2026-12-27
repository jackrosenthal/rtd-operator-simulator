use std::hash::Hash;
use std::sync::Arc;

use glam::{DVec2, DVec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_core::network::Network;
use rtd_core::signals::SignalFacts;
use rtd_core::vehicle::{Blinker, VehicleSpec, VehicleState};
use rtd_core::world::{Control, JunctionIx, RoadGraph};
use rtd_schedule::{Curated, Day, Placement, Schedule, VehicleIx};
use rtd_world::{RoadPath, Turn, World};
use rustc_hash::FxHashMap;

use crate::DT;
use crate::course::{Choice, Course, Extension, Gate, Place, Track};
use crate::demand::Weather;
use crate::drive::{
    Ahead, Claim, Claims, Decision, OVER, Rank, SWING, Scratch, Sweep, Temper, YIELDS,
    YIELDS_UNLIT, ahead_of_merge, clear, decide, drift, obstructs, pleads, rank, stalled, vacated,
    waiting_point,
};
use crate::fleet::{Fleet, RTD, Run};
use crate::flow::Flow;
use crate::geom::{Rect, angle};
use crate::incidents::{Call, Incidents, Refuge, Way};
use crate::others;
use crate::rail;
use crate::shoulder::{Manner, Shoulders};
use crate::signals::{Aspect, BusAspect, Controller, Demand, Period, Plan, WalkSign};
use crate::space::{Body, Owner, Space};
use crate::streets::{Arm, Hub, Next, Streets};
use crate::vehicle::*;
use crate::walkers::Walkers;
use crate::watch::Watch;

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub seed: u64,
    /// Multiplies the usual amount of traffic.
    pub density: f64,
    /// Multiplies how often people make mistakes.
    pub mistakes: f64,
    /// Multiplies how often crashes, breakdowns, road work, and sirens occur.
    pub incidents: f64,
    /// Limits on what moves at once, apart from RTD vehicles.
    pub vehicles: usize,
    pub walkers: usize,
    /// Multiplies how far from the player traffic, signals, and crossings run.
    pub span: f64,
    /// Meters farther from the player where RTD's buses and trains appear and
    /// leave.
    pub buses: f64,
    pub trains: f64,
    /// No train runs except for the player's.
    pub empty_tracks: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            seed: 1,
            density: 1.0,
            mistakes: 1.0,
            incidents: 1.0,
            vehicles: 300,
            walkers: 200,
            span: 1.0,
            buses: 0.0,
            trains: 0.0,
            empty_tracks: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerKind {
    Bus,
    Train,
    /// A pedestrian camera, or a free camera, which nobody yields to.
    Observer,
}

/// The player's vehicle, as traffic sees it.
#[derive(Clone, Debug)]
pub struct Player {
    pub kind: PlayerKind,
    /// Front bumper, or the focus of an observer.
    pub position: DVec3,
    /// Each section's outline, front to back.
    pub sections: Vec<Rect>,
    pub velocity: DVec2,
    /// Along the vehicle.
    pub speed: f64,
    pub acceleration: f64,
    pub turning: Turning,
    pub hazard: bool,
    pub doors_open: bool,
    pub horn: bool,
    /// The lit "yield" sign on the back of a bus.
    pub yield_light: bool,
    /// Scheduled vehicle and position in its trips, which the player drives.
    pub trip: Option<(VehicleIx, usize)>,
    /// Meters along the trip's shape, when on the trip's path.
    pub dist: Option<f64>,
    /// The path of a drive without a trip, e.g., from the garage, and the
    /// meters along that path.
    pub way: Option<(Arc<RoadPath>, f64)>,
}

impl Player {
    pub fn observer(position: DVec3) -> Self {
        Self {
            kind: PlayerKind::Observer,
            position,
            sections: vec![],
            velocity: DVec2::ZERO,
            speed: 0.0,
            acceleration: 0.0,
            turning: Turning::Straight,
            hazard: false,
            doors_open: false,
            horn: false,
            yield_light: false,
            trip: None,
            dist: None,
            way: None,
        }
    }

    /// `cars` holds the state of a bus, or of each car of a train.
    pub fn new(
        spec: &VehicleSpec,
        cars: &[VehicleState],
        blinker: Blinker,
        trip: Option<(VehicleIx, usize)>,
        dist: Option<f64>,
    ) -> Self {
        use rtd_core::vehicle::VehicleClass::{CommuterRail, LightRail};
        let rail = matches!(spec.class, LightRail | CommuterRail);
        let mut sections = Vec::new();
        for c in cars {
            let forward = (c.orientation * DVec3::X).truncate().normalize_or(DVec2::X);
            let front = c.position.truncate();
            let joint = spec.articulation.unwrap_or(spec.length) as f64;
            let rect = |front: DVec2, axis: DVec2, length: f64| Rect {
                center: front - axis * (length / 2.0),
                axis,
                half: DVec2::new(length, spec.width as f64) / 2.0,
            };
            sections.push(rect(front, forward, joint));
            if spec.articulation.is_some() {
                let rear = DVec2::from_angle(forward.to_angle() + c.articulation as f64);
                sections.push(rect(
                    front - forward * joint,
                    rear,
                    spec.length as f64 - joint,
                ));
            }
        }
        let c = &cars[0];
        Self {
            kind: if rail {
                PlayerKind::Train
            } else {
                PlayerKind::Bus
            },
            position: c.position,
            sections,
            velocity: c.velocity.truncate(),
            speed: c.speed as f64,
            acceleration: c.acceleration as f64,
            turning: match blinker {
                Blinker::Left => Turning::Left,
                Blinker::Right => Turning::Right,
                _ => Turning::Straight,
            },
            hazard: blinker == Blinker::Hazard,
            doors_open: c.doors.iter().any(|d| *d > 0.05),
            horn: false,
            yield_light: false,
            trip,
            dist,
            way: None,
        }
    }

    pub(crate) fn length(&self) -> f64 {
        self.sections.iter().map(|s| s.half.x * 2.0).sum()
    }
}

/// The signals that face one approach of an intersection.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SignalHead {
    pub through: Option<Aspect>,
    pub left: Option<Aspect>,
    pub right: Option<Aspect>,
    /// For people crossing this approach.
    pub walk: Option<WalkSign>,
    /// Seconds since the through aspect began.
    pub since: f64,
    /// Where the approach has a bus priority signal.
    pub bus: Option<BusAspect>,
}

/// One approach of a signalized intersection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HeadId {
    pub junction: JunctionIx,
    pub(crate) arm: u8,
}

/// Where an approach meets its stop line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub id: HeadId,
    /// Middle of the entering lanes at the stop line.
    pub position: DVec2,
    /// Direction of travel of the traffic that obeys the head.
    pub heading: f64,
}

/// The next stop line on the player's way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StopLine {
    pub junction: JunctionIx,
    /// Meters from the front bumper; negative while inside the intersection.
    pub distance: f64,
    pub control: Control,
    pub turn: Turn,
    pub aspect: Option<Aspect>,
    /// Seconds since the aspect began.
    pub since: f64,
    /// Where the approach has a bus priority signal for the player's route.
    pub bus: Option<BusAspect>,
    /// Braking, in m/s2, which a stop would have taken when the light turned
    /// yellow, while the light is yellow or red.
    pub braking: Option<f64>,
}

/// The player's place in the order of those who wait at a sign.
#[derive(Clone, Copy, Debug)]
struct PlayerTurn {
    junction: JunctionIx,
    /// When the player came to a stop at the line.
    since: f64,
    /// Seconds for which the player could have gone, but stood.
    idle: f64,
}

impl PlayerTurn {
    fn take(
        old: Option<Self>,
        gate: &Gate,
        ahead: f64,
        p: &Player,
        others: &[Claim],
        now: f64,
    ) -> Option<Self> {
        /// Seconds until others go before a player who stands, on the player's
        /// turn and at the latest.
        const PATIENCE: f64 = 5.0;
        const LONGEST: f64 = 25.0;
        let sign = matches!(
            gate.control,
            Control::AllWayStop | Control::MinorStop | Control::Yield
        );
        if !sign || !(-4.0..4.0).contains(&ahead) {
            return None;
        }
        let stands = p.speed.abs() < 0.3;
        let new = Self {
            junction: gate.hub.ix,
            since: now,
            idle: 0.0,
        };
        let Some(mut turn) = old else {
            return stands.then_some(new);
        };
        let first = others.iter().all(|c| {
            let inside = c.ahead < OVER && c.ahead > -c.span - c.length;
            !inside && c.since.is_none_or(|s| s > turn.since)
        });
        turn.idle = if stands && first { turn.idle + DT } else { 0.0 };
        if stands && (turn.idle > PATIENCE || now - turn.since > LONGEST) {
            return Some(new);
        }
        Some(turn)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The player's front bumper crossed a stop line.
    StopLineCrossed(StopLine),
    Horn {
        vehicle: VehicleId,
    },
    /// Two vehicles, or a vehicle and the player, hit each other.  Without
    /// `other`, the vehicle hit the player or an obstacle.
    Collision {
        vehicle: VehicleId,
        other: Option<VehicleId>,
        speed: f64,
    },
    CrossingActive {
        crossing: u32,
        active: bool,
    },
}

pub(crate) enum Role {
    Bus(Box<Run>),
    Train(Box<rail::Run>),
    Car,
    /// Stands at a curb until a time.
    Idle {
        slot: u64,
        until: f64,
    },
    /// Drives with lights and siren.
    Call(Call),
}

pub(crate) struct Driver {
    pub course: Course,
    /// Course meters of the front bumper.
    pub x: f64,
    /// Meters left of the course, now and wanted.
    pub aside: f64,
    pub wanted_aside: f64,
    pub temper: Temper,
    pub rng: Pcg32,
    /// Seconds without moving.
    pub still: f64,
    /// When the vehicle stopped at an intersection's line.
    pub waiting: Option<(JunctionIx, f64)>,
    /// Meters before that line where the driver stops.
    pub setback: f64,
    pub role: Role,
    /// Fades out, and then goes.
    pub leaving: bool,
    pub signal: Turning,
    pub gate: Option<Gate>,
    /// Meters to the nearest thing in the way.
    pub lead: f64,
    /// Course meters where the obstacle being passed ends.
    pub passing: Option<f64>,
    /// Pulls back in after passing.
    pub returns: bool,
    /// The grade crossing where the driver last stopped to look.
    pub looked: Option<u32>,
    pub cause: Cause,
    /// The last decision.
    motion: Option<Motion>,
    /// Meters left to back up, and until when to wait after that.
    pub backing: f64,
    pub waits: f64,
    /// Until when to wait at most while the player's bus uses the room made by
    /// backing up.
    pub makes_room: f64,
    /// When a vehicle ahead last wanted to back up.
    pub asked: f64,
    /// Goes ahead inside an intersection until this time.
    pub pushes: f64,
    /// Until when the driver leaves tracks, or lets someone behind leave them.
    pub escapes: f64,
    /// Seconds of standing at a green light, or with another right of way.
    pub balk: f64,
    /// Seconds spent on letting someone in from a side street.
    pub favor: f64,
    /// Rises while the vehicle scrapes against another.
    pub squeeze: f64,
    /// The lane ends or turns off, and the street goes on beside it.
    pub trapped: bool,
    /// When the driver last changed lanes, and to which side.
    pub changed: f64,
    pub veer: Turning,
    /// Usual place in the lane, in meters left of the center.
    pub base: f64,
    /// Makes way for a siren.
    pub yields: bool,
    /// Until when a crash keeps the vehicle in place.
    pub trouble: Option<f64>,
    /// Where a crashed vehicle clears the lane.
    pub refuge: Option<Refuge>,
    /// Where a school bus stops next, and until when.
    pub halt: Option<(f64, f64)>,
    /// When the driver last used the horn.
    pub honked: f64,
    /// Until when the driver looks at something else.
    pub glance: f64,
    /// Whoever stands beyond a full intersection.
    pub beyond: Option<Owner>,
    /// Course meters of a place, and since when the vehicle is near there.
    pub spot: (f64, f64),
    /// The ramp and the bus on a shoulder which the driver has noticed.
    pub manner: Option<((usize, u32, Owner), Manner)>,
}

impl Driver {
    pub fn new(course: Course, x: f64, aside: f64, temper: Temper, rng: Pcg32, role: Role) -> Self {
        Self {
            course,
            x,
            aside,
            wanted_aside: aside,
            temper,
            rng,
            still: 0.0,
            waiting: None,
            setback: 0.0,
            role,
            leaving: false,
            signal: Turning::Straight,
            gate: None,
            lead: f64::INFINITY,
            passing: None,
            returns: false,
            looked: None,
            cause: Cause::Road,
            motion: None,
            backing: 0.0,
            waits: f64::NEG_INFINITY,
            makes_room: f64::NEG_INFINITY,
            asked: f64::NEG_INFINITY,
            pushes: f64::NEG_INFINITY,
            escapes: f64::NEG_INFINITY,
            balk: 0.0,
            favor: 0.0,
            squeeze: 0.0,
            trapped: false,
            changed: f64::NEG_INFINITY,
            veer: Turning::Straight,
            base: aside,
            yields: false,
            trouble: None,
            refuge: None,
            halt: None,
            honked: f64::NEG_INFINITY,
            glance: f64::NEG_INFINITY,
            beyond: None,
            spot: (f64::NEG_INFINITY, 0.0),
            manner: None,
        }
    }
}

pub(crate) struct Signal {
    pub hub: Arc<Hub>,
    /// Opposing left turns which need the same room.
    crowded: Vec<(u8, u8)>,
    pub plan: Plan,
    pub controller: Controller,
    period: Period,
    demand: Demand,
    /// Positions in the priority list.
    priority: Option<usize>,
    /// Position in the list of bus priority signals.
    bus: Option<usize>,
}

/// The simulation around the player.
pub struct Traffic {
    pub(crate) config: Config,
    pub(crate) day: Arc<Day>,
    pub(crate) streets: Streets,
    pub(crate) vehicles: Vec<Vehicle>,
    pub(crate) drivers: Vec<Driver>,
    pub(crate) space: Space,
    pub(crate) signals: FxHashMap<JunctionIx, Signal>,
    pub(crate) claims: Claims,
    pub(crate) fleets: [Fleet; 2],
    pub(crate) rail: rail::Rail,
    pub(crate) flow: Flow,
    pub(crate) shoulders: Shoulders,
    pub(crate) walkers: Walkers,
    pub(crate) incidents: Incidents,
    pub(crate) watch: Watch,
    /// Buses about to pull out into traffic.
    merging: Vec<Merging>,
    pub(crate) events: Vec<Event>,
    pub(crate) time: f64,
    pub(crate) weather: Weather,
    pub(crate) focus: DVec3,
    pub(crate) player: Option<Player>,
    pub(crate) player_course: Option<Course>,
    pub(crate) player_x: f64,
    /// The track of [`Player::way`].
    player_way: Option<(Arc<RoadPath>, Arc<Track>)>,
    /// Seconds for which the player's bus has stood with closed doors.
    pub(crate) player_waits: f64,
    /// Where the player's bus goes next while pulling into a street.
    player_enters: Option<Rect>,
    pub(crate) player_line: Option<StopLine>,
    player_turn: Option<PlayerTurn>,
    scratch: Scratch,
    /// Signalized intersections by 256 m cell.
    signal_cells: FxHashMap<(i32, i32), Vec<JunctionIx>>,
    facts: SignalFacts,
    pub(crate) ticks: u64,
    next_id: u32,
    pub(crate) work: Work,
}

/// Work done in the last step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Work {
    pub vehicles: usize,
    pub walkers: usize,
    pub signals: usize,
    /// Bodies tested against a vehicle's path.
    pub tests: usize,
    /// Vehicles taken away because they had no way out of a jam.
    pub jams: usize,
}

/// Traffic within this distance of the player gets full attention.
const CLOSE: f64 = 200.0;
/// Signals run within this distance of the player.
const SIGNAL_RANGE: f64 = 1000.0;
const CELL: f64 = 256.0;

fn cell(p: DVec2) -> (i32, i32) {
    let c = (p / CELL).floor();
    (c.x as i32, c.y as i32)
}

impl Traffic {
    pub fn new(world: &World, day: Arc<Day>, config: Config) -> Self {
        let graph: Arc<RoadGraph> = world.roads.clone();
        let mut signal_cells: FxHashMap<(i32, i32), Vec<JunctionIx>> = FxHashMap::default();
        for (i, j) in graph.junctions.iter().enumerate() {
            if j.control == Control::Signal {
                let p = DVec2::new(j.center[0] as f64, j.center[1] as f64);
                signal_cells
                    .entry(cell(p))
                    .or_default()
                    .push(JunctionIx(i as u32));
            }
        }
        let facts = SignalFacts::load();
        let others = others::day(world, &day).unwrap_or_else(|e| {
            tracing::warn!("no buses of other operators: {e:#}");
            Arc::new(Schedule::new(Network::default(), Curated::default()).day(day.date))
        });
        let rail = rail::Rail::new(world, &day.schedule);
        let mut streets = Streets::new(graph.clone());
        streets.level = rail.level_tracks();
        Self {
            rail,
            fleets: [&day, &others].map(|d| Fleet::new(config.seed, d.clone())),
            flow: Flow::new(&graph, &day.schedule.net),
            shoulders: Shoulders::new(&graph),
            walkers: Walkers::new(&graph),
            incidents: Incidents::default(),
            watch: Watch::default(),
            merging: vec![],
            streets,
            config,
            day,
            vehicles: vec![],
            drivers: vec![],
            space: Space::default(),
            signals: FxHashMap::default(),
            claims: Claims::default(),
            events: vec![],
            time: f64::NAN,
            weather: Weather::default(),
            focus: DVec3::ZERO,
            player: None,
            player_course: None,
            player_x: 0.0,
            player_way: None,
            player_waits: 0.0,
            player_enters: None,
            player_line: None,
            player_turn: None,
            scratch: Scratch::default(),
            signal_cells,
            facts,
            ticks: 0,
            next_id: 0,
            work: Work::default(),
        }
    }

    /// Everything on wheels, in no lasting order.
    pub fn vehicles(&self) -> &[Vehicle] {
        &self.vehicles
    }

    pub fn vehicle(&self, id: VehicleId) -> Option<&Vehicle> {
        self.vehicles.iter().find(|v| v.id == id)
    }

    /// Where a vehicle's way leads after `ahead` meters, or where the part ends
    /// which its driver has chosen.
    pub fn way(&self, id: VehicleId, ahead: f64) -> Option<DVec3> {
        let i = self.vehicles.iter().position(|v| v.id == id)?;
        let d = &self.drivers[i];
        let place = d.course.segs.back().map(|last| (d.x + ahead).min(last.end));
        place.map(|x| d.course.at(x).0)
    }

    /// Where a scheduled bus or train is at a time, with the usual delays.
    pub fn whereabouts(&mut self, v: VehicleIx, time: f64) -> Option<Placement> {
        let day = self.day.clone();
        Some(self.fleets[RTD].ghost(&day, v, time)?.0)
    }

    /// Seconds behind schedule that a trip is likely to be when due at `time`.
    pub fn forecast(&self, v: VehicleIx, trip: usize, time: f64) -> f64 {
        self.fleets[RTD].forecast(&self.day, v, trip, time)
    }

    /// What happened in the last step.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn work(&self) -> Work {
        self.work
    }

    /// Outlines of nearby vehicles for physics.
    pub fn shapes_near(&self, p: DVec2, radius: f64) -> impl Iterator<Item = Shape> + '_ {
        self.vehicles
            .iter()
            .flat_map(Vehicle::shapes)
            .filter(move |s| s.rect.center.distance(p) < radius + s.rect.half.x)
    }

    /// The signal head at a position which faces a heading, as
    /// [`rtd_core::world::Prop`] describes a traffic signal.
    pub fn signal_head(&self, position: DVec2, heading: f64) -> Option<HeadId> {
        let facing = DVec2::from_angle(heading);
        let mut best: Option<(f64, HeadId)> = None;
        for (&junction, s) in &self.signals {
            let gap = s.hub.center.distance(position);
            if gap > s.hub.radius + 25.0 {
                continue;
            }
            for (i, a) in s.hub.arms.iter().enumerate() {
                if a.entry.is_none() || a.dir.dot(facing) < 0.7 {
                    continue;
                }
                let cost = gap + (1.0 - a.dir.dot(facing)) * 40.0;
                if best.is_none_or(|b| (cost, junction) < (b.0, b.1.junction)) {
                    let arm = i as u8;
                    best = Some((cost, HeadId { junction, arm }));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Approaches of signalized intersections near a point.
    pub fn heads_near(&self, p: DVec2, radius: f64) -> Vec<Head> {
        let mut out = Vec::new();
        for (&junction, s) in &self.signals {
            if s.hub.center.distance(p) > radius {
                continue;
            }
            for (i, a) in s.hub.arms.iter().enumerate() {
                let Some(street) = a.entry.and_then(|c| self.streets.known(c.road)) else {
                    continue;
                };
                let ends = street
                    .lanes
                    .iter()
                    .map(|l| l.line.at(l.line.len()).0.truncate());
                let n = street.lanes.len().max(1) as f64;
                out.push(Head {
                    id: HeadId {
                        junction,
                        arm: i as u8,
                    },
                    position: ends.sum::<DVec2>() / n,
                    heading: (-a.dir).to_angle(),
                });
            }
        }
        out.sort_by_key(|h| (h.id.junction, h.id.arm));
        out
    }

    /// Centers of the lanes which traffic follows near a point, for debugging.
    /// Only streets that have been in use are listed.
    pub fn lanes_near(&self, p: DVec2, radius: f64) -> Vec<Vec<DVec2>> {
        self.streets
            .all()
            .flat_map(|s| &s.lanes)
            .filter(|l| l.line.p.iter().any(|q| q.truncate().distance(p) < radius))
            .map(|l| l.line.p.iter().map(|q| q.truncate()).collect())
            .collect()
    }

    /// `None` when the intersection is out of range, about 1 km.
    pub fn signal(&self, head: HeadId) -> Option<SignalHead> {
        let s = self.signals.get(&head.junction)?;
        let mut out = SignalHead::default();
        for (m, mv) in s.hub.moves.iter().enumerate() {
            if mv.from != head.arm || mv.banned {
                continue;
            }
            let (aspect, since) = s.controller.aspect(&s.plan, m);
            let slot = match mv.turn {
                Turn::Left | Turn::UTurn => &mut out.left,
                Turn::Right => &mut out.right,
                Turn::Through => {
                    out.since = since;
                    &mut out.through
                }
            };
            slot.get_or_insert(aspect);
        }
        if s.hub.arms[head.arm as usize].crosswalk.is_some() {
            out.walk = Some(s.controller.walk(&s.plan, head.arm as usize));
        }
        let governing = s.hub.governing(None, Some(head.arm));
        out.bus = governing.and_then(|m| Some(self.bus_aspect(s, m)?.0));
        Some(out)
    }

    /// The next intersection on the player's way within 200 m, or the signal
    /// behind an intersection where the player has the right of way.
    pub fn stop_line(&self) -> Option<StopLine> {
        self.player_line
    }

    pub(crate) fn fresh_id(&mut self) -> VehicleId {
        self.next_id += 1;
        VehicleId(self.next_id)
    }

    pub(crate) fn rng(&self, key: impl Hash) -> Pcg32 {
        Pcg32::seed_from_u64(hash((self.config.seed, key)))
    }

    /// Advances by [`DT`] to `time`.  Load tiles around the player first:
    /// vehicles stand on the ground where a tile is loaded.
    pub fn step(&mut self, world: &World, time: f64, weather: &Weather, player: &Player) {
        // A jump, e.g., when the player skips a layover, starts over.
        let jumped = self.time.is_nan() || (time - self.time).abs() > 2.0;
        if jumped || self.focus.distance(player.position) > 300.0 {
            self.reset();
        }
        self.time = time;
        self.weather = *weather;
        self.focus = player.position;
        self.player = Some(player.clone());
        let waits =
            player.kind == PlayerKind::Bus && !player.doors_open && player.velocity.length() < 0.3;
        self.player_waits = if waits { self.player_waits + DT } else { 0.0 };
        self.events.clear();
        self.work = Work::default();
        for v in &mut self.vehicles {
            for s in &mut v.sections {
                s.previous = s.pose;
            }
        }
        self.follow_player();
        self.player_enters = self.enters_street();
        self.run_signals();
        self.lay_out();
        self.watch_shoulders();
        self.feel_player();
        let mut scratch = std::mem::take(&mut self.scratch);
        self.watch_player(&mut scratch);
        self.scratch = scratch;
        self.stake_claims();
        self.manage_fleet(world);
        self.manage_rail();
        self.manage_incidents(world);
        self.manage_flow(world);
        self.step_walkers(world);
        self.drive(world);
        self.clear_tracks();
        self.run_trains();
        self.retire();
        self.ticks += 1;
        self.work.vehicles = self.vehicles.len();
    }

    /// Changes [`Config::span`] and [`Config::vehicles`].
    pub fn resize(&mut self, span: f64, vehicles: usize) {
        if (span, vehicles) != (self.config.span, self.config.vehicles) {
            (self.config.span, self.config.vehicles) = (span, vehicles);
            self.flow.surveyed = None;
        }
    }

    /// Sets for how many seconds RTD's buses stand at the stops of trips.  With 0,
    /// a bus passes the stop, except a timepoint, and the first and the last
    /// stop of the trip.  At stops without an entry, chance decides.  Keys are
    /// the vehicle, the trip of the vehicle, and the stop of the trip.
    pub fn expect_riders(&mut self, stands: FxHashMap<(VehicleIx, usize, usize), f64>) {
        self.fleets[RTD].expected = stands;
    }

    /// Sets the lights of vehicles for other weather, without a step.
    pub fn relight(&mut self, weather: &Weather) {
        for v in self.vehicles.iter_mut().filter(|v| v.kind != Kind::Train) {
            v.shine(weather.dark());
        }
    }

    fn reset(&mut self) {
        self.vehicles.clear();
        self.drivers.clear();
        self.signals.clear();
        self.claims.clear();
        for f in &mut self.fleets {
            f.clear();
        }
        self.rail.clear();
        self.flow.clear();
        self.walkers.clear();
        self.incidents.clear();
        self.player_course = None;
        self.player_line = None;
        self.player_turn = None;
        self.ticks = 0;
    }

    /// Whether the simulation has just started, so nobody has seen anything
    /// yet.
    pub(crate) fn opening(&self) -> bool {
        self.ticks == 0
    }

    fn enters_street(&self) -> Option<Rect> {
        /// Meters.
        const NEXT: f64 = 6.0;
        /// Seconds after which others no longer wait for a bus which stands.
        const PATIENCE: f64 = 30.0;
        let (course, p) = (self.player_course.as_ref()?, self.player.as_ref()?);
        let enters = course.joining(self.player_x) && self.player_waits < PATIENCE;
        enters.then_some(())?;
        let (at, axis) = course.at(self.player_x + NEXT / 2.0);
        Some(Rect {
            center: at.truncate(),
            axis,
            half: DVec2::new(NEXT / 2.0, p.sections.first()?.half.y),
        })
    }

    fn follow_player(&mut self) {
        /// Meters ahead to look for a stop line.
        const RANGE: f64 = 200.0;
        let player = self.player.as_ref().expect("a step has a player");
        self.player_course = None;
        let before = self.player_line.take();
        if player.kind != PlayerKind::Bus {
            return;
        }
        let way = if let (Some((v, trip)), Some(dist)) = (player.trip, player.dist) {
            let trip = self.day.vehicle(v).trips[trip];
            let net = &self.day.schedule.net;
            let shape = net.patterns[net.trips[trip.ix()].pattern.ix()].shape;
            let track = self.fleets[RTD].track(net, shape, &mut self.streets);
            Some((track, dist))
        } else if let Some((path, dist)) = &player.way {
            let known = self.player_way.as_ref();
            if known.is_none_or(|w| !Arc::ptr_eq(&w.0, path)) {
                let track = Track::new(&self.streets.graph, path);
                self.player_way = Some((path.clone(), Arc::new(track)));
            }
            self.player_way.as_ref().map(|w| (w.1.clone(), *dist))
        } else {
            None
        };
        if let Some((track, dist)) = way {
            let whole = track.line.len();
            let (x, left) = track.line.project(
                player.position.truncate(),
                (dist - 30.0).max(0.0)..(dist + 30.0).min(whole),
            );
            if left.abs() < 15.0 {
                let mut course = Course::default();
                course.push(Place::Track(track), 0.0, whole);
                course.prepare(&mut self.streets, x);
                self.player_course = Some(course);
                self.player_x = x;
            }
        }
        let Some(course) = &self.player_course else {
            return;
        };
        let Some(gate) = course.coming(self.player_x, RANGE, player.speed) else {
            return;
        };
        // Where the player has nobody to wait for, a signal beyond comes first.
        let open = |g: &Gate| {
            g.control == Control::None && self.aspect(g).is_none() && rank(g, None) >= Rank::Major
        };
        let reach = self.player_x + RANGE;
        let next = std::iter::successors(Some(gate.clone()), |g| {
            let from = g.exit + 0.01;
            open(g).then(|| course.gate(from, reach - from)).flatten()
        });
        let signal = next.last().filter(|g| self.aspect(g).is_some());
        let gate = signal.unwrap_or(gate);
        let (aspect, since) = self.aspect(&gate).unzip();
        let line = StopLine {
            junction: gate.hub.ix,
            distance: gate.enter - self.player_x,
            control: gate.control,
            turn: gate.turn,
            aspect,
            since: since.unwrap_or(0.0),
            bus: self.signals.get(&gate.hub.ix).and_then(|s| {
                let mv = s.hub.governing(gate.mv, gate.arm)?;
                let aspect = self.bus_aspect(s, mv)?.0;
                self.uses_bus_signal(Owner::Player, s).then_some(aspect)
            }),
            braking: aspect.filter(|a| !a.go()).and_then(|a| {
                let fresh = matches!(a, Aspect::Yellow | Aspect::YellowArrow)
                    && since.is_some_and(|s| s < 1.5 * DT);
                let gap = (gate.enter - self.player_x).max(0.1);
                match before.filter(|b| b.junction == gate.hub.ix) {
                    _ if fresh => Some(player.speed * player.speed / (2.0 * gap)),
                    Some(b) => b.braking,
                    None => None,
                }
            }),
        };
        if before.is_some_and(|b| {
            b.junction == line.junction && b.distance > 0.0 && line.distance <= 0.0
        }) {
            self.events.push(Event::StopLineCrossed(line));
        }
        self.player_line = Some(line);
    }

    pub(crate) fn aspect(&self, gate: &Gate) -> Option<(Aspect, f64)> {
        let s = self.signals.get(&gate.hub.ix)?;
        let m = s.hub.governing(gate.mv, gate.arm)?;
        let (a, since) = s.controller.aspect(&s.plan, m);
        // The arrow is for a turn which the graph knows.
        let bare = gate.mv.is_none() && gate.turn == Turn::Left && a == Aspect::GreenArrow;
        Some((if bare { Aspect::Green } else { a }, since))
    }

    /// What the bus priority signal shows on the approach of a move.
    fn bus_aspect(&self, s: &Signal, mv: usize) -> Option<(BusAspect, f64)> {
        let place = &self.facts.bus_signals[s.bus?];
        let arm = &s.hub.arms[s.hub.moves[mv].from as usize];
        place
            .serves(-arm.dir)
            .then(|| s.controller.bus_aspect(&s.plan, mv))
    }

    /// The signal as the driver of a vehicle sees it.
    fn seen(&self, owner: Owner, gate: &Gate) -> Option<(Aspect, f64)> {
        let go = self.signals.get(&gate.hub.ix).and_then(|s| {
            let mv = s.hub.governing(gate.mv, gate.arm)?;
            let (aspect, since) = self.bus_aspect(s, mv)?;
            let goes = aspect == BusAspect::Go && self.uses_bus_signal(owner, s);
            goes.then_some((Aspect::Green, since))
        });
        go.or_else(|| self.aspect(gate))
    }

    /// Whether a bus stands with open doors.
    fn boards(&self, owner: Owner) -> bool {
        match owner {
            Owner::Vehicle(i) => (self.vehicles.get(i as usize))
                .is_some_and(|v| matches!(v.activity, Activity::Boarding | Activity::Layover)),
            Owner::Player => self.player.as_ref().is_some_and(|p| p.doors_open),
            _ => false,
        }
    }

    /// Whether a bus in service has priority at a signal.
    fn uses_bus_signal(&self, owner: Owner, s: &Signal) -> bool {
        let Some(place) = s.bus.map(|k| &self.facts.bus_signals[k]) else {
            return false;
        };
        let trip = match owner {
            Owner::Vehicle(i) => (self.vehicles.get(i as usize))
                .and_then(|v| v.service.as_ref())
                .filter(|s| s.on_trip)
                .map(|s| (s.vehicle, s.trip)),
            Owner::Player => {
                (self.player.as_ref()).and_then(|p| p.trip.filter(|_| p.dist.is_some()))
            }
            _ => None,
        };
        trip.is_some_and(|(v, trip)| {
            let net = &self.day.schedule.net;
            let trip = &net.trips[self.day.vehicle(v).trips[trip].ix()];
            let route = &net.routes[net.patterns[trip.pattern.ix()].route.ix()];
            place.routes.is_empty() || place.routes.contains(&route.short_name)
        })
    }

    pub(crate) fn period(&self) -> Period {
        Period::at(self.time, self.weekday())
    }

    fn run_signals(&mut self) {
        let center = self.focus.truncate();
        let range = SIGNAL_RANGE * self.config.span;
        if self.ticks.is_multiple_of(10) {
            self.signals
                .retain(|_, s| s.hub.center.distance(center) < range * 1.2);
            let (a, b) = (cell(center - range), cell(center + range));
            let mut fresh: Vec<(f64, JunctionIx)> = Vec::new();
            for y in a.1..=b.1 {
                for x in a.0..=b.0 {
                    for &j in self.signal_cells.get(&(x, y)).into_iter().flatten() {
                        let c = self.streets.graph.junctions[j.ix()].center;
                        let gap = DVec2::new(c[0] as f64, c[1] as f64).distance(center);
                        if gap < range && !self.signals.contains_key(&j) {
                            fresh.push((gap, j));
                        }
                    }
                }
            }
            fresh.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            // Building a plan takes a while, so spread the far ones out.
            let limit = if self.opening() { usize::MAX } else { 6 };
            for (_, j) in fresh.into_iter().take(limit) {
                self.start_signal(j);
            }
        }
        let period = self.period();
        let time = self.time;
        let mut ids: Vec<JunctionIx> = self.signals.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let demand = self.demand(id);
            let Some(s) = self.signals.get_mut(&id) else {
                continue;
            };
            s.demand = demand;
            if s.period != period {
                let entries = entries(&s.hub, &mut self.streets);
                s.plan = Plan::new(&s.hub, &entries, &s.crowded, period);
                s.period = period;
            }
            s.controller.step(&s.plan, time, &s.demand);
            self.work.signals += 1;
        }
    }

    fn start_signal(&mut self, j: JunctionIx) {
        let hub = self.streets.hub(j);
        let period = self.period();
        let entries = entries(&hub, &mut self.streets);
        let crowded = self.crowded(&hub);
        let plan = Plan::new(&hub, &entries, &crowded, period);
        let names: Vec<&str> = hub
            .arms
            .iter()
            .filter_map(|a| a.name)
            .map(|n| self.streets.graph.names[n as usize].as_str())
            .collect();
        let priority = self.facts.priority.iter().position(|p| p.names(&names));
        let bus = (self.facts.bus_signals.iter()).position(|p| p.names(&names));
        self.signals.insert(
            j,
            Signal {
                controller: Controller::new(&plan, self.time),
                hub,
                crowded,
                plan,
                period,
                demand: Demand::default(),
                priority,
                bus,
            },
        );
    }

    /// What the detectors of one signal see.
    fn demand(&self, j: JunctionIx) -> Demand {
        let s = &self.signals[&j];
        let n = s.plan.phases.len();
        let near = s.hub.center.distance(self.focus.truncate()) < 350.0;
        let mut out = Demand {
            // Out of sight, every phase gets a turn.
            calls: vec![!near; n],
            full: vec![false; n],
            free: vec![!near; n],
            buttons: self.waits_at(j, &s.hub),
            transit: None,
            bus: None,
            left: None,
            held: self.rail.held(&s.hub),
            held_walks: self.rail.held_walks(&s.hub),
        };
        let claims = self.claims.get(&j).into_iter().flatten();
        let mut moving = vec![false; n];
        // Phase and way out of everyone who waits or approaches.
        let (mut ways, mut jammed) = (vec![], vec![]);
        // Everyone else stops for whoever has to get off the tracks.
        let caught = claims.clone().find(|c| match c.owner {
            Owner::Vehicle(i) => {
                let (d, v) = (self.drivers.get(i as usize), self.vehicles.get(i as usize));
                d.is_some_and(|d| self.time < d.escapes)
                    && v.is_some_and(|v| self.rail.endangers(v))
            }
            _ => false,
        });
        if let Some(arm) = caught.and_then(|c| c.arm) {
            out.held = s.hub.moves.iter().map(|m| m.from != arm).collect();
        }
        for c in claims {
            let Some(m) = s.hub.governing(c.mv, c.arm) else {
                continue;
            };
            let phase = s.plan.protected_in[m].or(s.plan.permissive_in[m]);
            if let Some(p) = phase
                && c.ahead < if c.stays { 90.0 } else { 45.0 }
                && c.ahead > -1.0
            {
                out.calls[p as usize] = true;
                let to = s.hub.moves[m].to;
                ways.push((p, to));
                let goes = match c.owner {
                    Owner::Vehicle(i) => {
                        let (d, v) = (self.drivers.get(i as usize), self.vehicles.get(i as usize));
                        let full = d.is_some_and(|d| d.cause == Cause::Full(j));
                        out.full[p as usize] |= full;
                        jammed.extend(full.then_some(to));
                        !full && v.is_some_and(|v| v.speed > 2.0)
                    }
                    _ => true,
                };
                moving[p as usize] |= goes;
            }
            if s.bus.is_some()
                && let Some(p) = phase
                && self.bus_aspect(s, m).is_some()
                && self.uses_bus_signal(c.owner, s)
            {
                let setback = match c.owner {
                    Owner::Vehicle(i) => self.drivers.get(i as usize).map_or(0.0, |d| d.setback),
                    _ => 0.0,
                };
                // Behind a car, a bus gains nothing from going first.
                if (0.0..setback + 6.0).contains(&c.ahead) && !self.boards(c.owner) {
                    out.bus = Some(p);
                } else if (-8.0..0.0).contains(&c.ahead) {
                    out.left = Some(p);
                }
            }
            if let (Some(k), Some(p)) = (s.priority, phase)
                && c.ahead > 0.0
                && c.ahead < 140.0
                && self.late(c.owner)
            {
                let arm = &s.hub.arms[s.hub.moves[m].from as usize];
                if self.facts.priority[k].serves(-arm.dir) {
                    out.transit = Some(p);
                }
            }
        }
        if let Some(p) = &self.player
            && p.kind == PlayerKind::Bus
            && self.player_course.is_none()
            && near
        {
            for (m, mv) in s.hub.moves.iter().enumerate() {
                let phase = s.plan.protected_in[m].or(s.plan.permissive_in[m]);
                if let Some(phase) = phase
                    && self.approaches(p, &s.hub.arms[mv.from as usize])
                {
                    out.calls[phase as usize] = true;
                }
            }
        }
        for (full, moving) in out.full.iter_mut().zip(moving) {
            *full &= !moving;
        }
        for (p, to) in ways {
            out.free[p as usize] |= !jammed.contains(&to);
        }
        out
    }

    /// Whether the bus drives or waits before the end of a lane of the arm.
    fn approaches(&self, bus: &Player, arm: &Arm) -> bool {
        let (Some(section), Some(street)) = (
            bus.sections.first(),
            arm.entry.and_then(|c| self.streets.known(c.road)),
        ) else {
            return false;
        };
        let (front, axis) = (bus.position.truncate(), section.axis);
        -arm.dir.dot(axis) > 0.7
            && street.lanes.iter().any(|l| {
                let to = l.line.at(l.line.len()).0.truncate() - front;
                (-3.0..45.0).contains(&to.dot(axis)) && axis.perp_dot(to).abs() < 2.5
            })
    }

    /// Whether a bus asks for signal priority.
    fn late(&self, owner: Owner) -> bool {
        match owner {
            Owner::Vehicle(i) => self.vehicles.get(i as usize).is_some_and(|v| {
                v.service
                    .as_ref()
                    .is_some_and(|s| s.on_trip && s.late > 60.0)
            }),
            Owner::Player => self.player.as_ref().is_some_and(|p| {
                let (Some((v, trip)), Some(dist)) = (p.trip, p.dist) else {
                    return false;
                };
                self.day.timeline(v, trip).deviation(dist, self.time) > 60.0
            }),
            _ => false,
        }
    }

    /// Records what stands where.
    fn lay_out(&mut self) {
        self.space.clear();
        self.merging.clear();
        for (v, d) in self.vehicles.iter().zip(&self.drivers) {
            let bus = matches!(d.role, Role::Bus(_));
            let pulls_out = bus && v.lights.turning == Turning::Left && v.doors <= 0.0;
            let returns = matches!(&d.role, Role::Bus(r) if r.leaves);
            if returns || v.speed < 6.0 && (pulls_out || d.trapped && d.veer != Turning::Straight) {
                self.merging.push(Merging {
                    toward: v.lights.turning,
                    front: v.front().truncate(),
                    axis: v.heading(),
                    length: v.length(),
                    speed: v.speed,
                    share: YIELDS,
                });
            }
        }
        if let Some(p) = &self.player
            && p.kind == PlayerKind::Bus
            && p.turning == Turning::Left
            && p.speed < 6.0
            && let Some(s) = p.sections.first()
        {
            self.merging.push(Merging {
                toward: Turning::Left,
                front: p.position.truncate(),
                axis: s.axis,
                length: p.length(),
                speed: p.speed,
                share: if p.yield_light { YIELDS } else { YIELDS_UNLIT },
            });
        }
        for (i, v) in self.vehicles.iter().enumerate() {
            for s in &v.sections {
                self.space.add(Body {
                    rect: s.rect(),
                    z: s.pose.position.z,
                    velocity: DVec2::from_angle(s.pose.heading) * v.speed,
                    owner: Owner::Vehicle(i as u32),
                });
            }
        }
        self.lay_out_incidents();
        self.lay_out_walkers();
        let player = self.player.as_ref().expect("a step has a player");
        for s in &player.sections {
            self.space.add(Body {
                rect: *s,
                z: player.position.z,
                velocity: player.velocity,
                owner: Owner::Player,
            });
        }
    }

    /// Has whoever stands over tracks, and the queue ahead, leave as soon as the
    /// way is clear.
    fn clear_tracks(&mut self) {
        if !self.ticks.is_multiple_of(5) {
            return;
        }
        for i in 0..self.vehicles.len() {
            let on_road = matches!(self.drivers[i].role, Role::Car | Role::Bus(_));
            if !on_road || !self.rail.covers(&self.vehicles[i].sections) {
                continue;
            }
            let mut k = i;
            for _ in 0..6 {
                self.drivers[k].escapes = self.time + 1.0;
                let Cause::Behind(Owner::Vehicle(j)) = self.drivers[k].cause else {
                    break;
                };
                // A cause may be from before others left.
                let here = self.vehicles[k].front();
                match self.vehicles.get(j as usize) {
                    Some(v) if v.front().distance(here) < 40.0 => k = j as usize,
                    _ => break,
                }
            }
        }
    }

    /// Lists who approaches or crosses each intersection.
    fn stake_claims(&mut self) {
        for v in self.claims.values_mut() {
            v.clear();
        }
        for i in 0..self.vehicles.len() {
            let d = &self.drivers[i];
            if matches!(d.role, Role::Train(_) | Role::Idle { .. }) {
                continue;
            }
            // The lane that ends at the stop line may be short.
            let at = d.gate.as_ref().map_or(d.x, |g| d.x.max(g.enter - 0.2));
            let mut near = d.course.lane(at).map(|l| (l.0.clone(), l.1));
            if let (Role::Bus(_), Some(g)) = (&d.role, &d.gate)
                && let Some(cut) = g.arm.and_then(|a| g.hub.arms[a as usize].entry)
            {
                let street = self.streets.street(cut.road);
                near = street.map(|s| (s.clone(), s.lanes.len() - 1));
            }
            let near = near.filter(|n| matches!(n.0.next, Next::Hub(..)));
            let back = near.map_or(0.0, |(s, lane)| self.setback(&s, lane));
            self.drivers[i].setback = back;
            let d = &mut self.drivers[i];
            let length = self.vehicles[i].length();
            // Until the rear is out, too.
            let from = d.x - length;
            d.gate = d.course.coming(d.x, 160.0, self.vehicles[i].speed);
            let leaving = d.course.gate(from, length);
            let both = [leaving, d.gate.clone()];
            let mut last = None;
            for gate in both.into_iter().flatten() {
                if last == Some(gate.hub.ix) {
                    continue;
                }
                last = Some(gate.hub.ix);
                // Merging traffic comes together with the lane, and not with
                // the shoulder.
                if gate.hub.merge
                    && matches!(&self.drivers[i].role, Role::Bus(r) if r.strip.is_some())
                {
                    continue;
                }
                let claim = self.claim(i, &gate, length);
                self.claims.entry(gate.hub.ix).or_default().push(claim);
            }
            self.claim_beyond(i, length);
        }
        if let (Some(course), Some(p)) = (&self.player_course, &self.player) {
            // Until the rear is out, and through every intersection in reach,
            // since the player may cross several without a stop.
            let mut from = self.player_x - p.length();
            let reach = self.player_x + 160.0;
            let mut turn = None;
            while let Some(gate) = course.gate(from, reach - from) {
                from = gate.exit + 0.01;
                let ahead = gate.enter - self.player_x;
                let aspect = self.seen(Owner::Player, &gate).map(|a| a.0);
                // A bus at a stop with open doors is not coming.
                let stays = p.doors_open && ahead > 1.0;
                let claims = self.claims.entry(gate.hub.ix).or_default();
                let old = self.player_turn.filter(|t| t.junction == gate.hub.ix);
                let taken = PlayerTurn::take(old, &gate, ahead, p, claims, self.time);
                turn = turn.or(taken);
                let claim = Claim {
                    owner: Owner::Player,
                    mv: gate.mv,
                    arm: gate.arm,
                    to: gate.to,
                    ahead,
                    span: gate.exit - gate.enter,
                    length: p.length(),
                    speed: p.speed.max(0.0),
                    accel: 0.9,
                    // The bus may speed up again, e.g., after a stop.
                    pace: course.limit(self.player_x).0.max(8.0),
                    rank: if stays {
                        Rank::Held
                    } else {
                        rank(&gate, aspect)
                    },
                    since: taken.map(|t| t.since),
                    responding: false,
                    behind: None,
                    root: None,
                    queued: false,
                    balks: false,
                    stays: false,
                };
                claims.push(claim);
            }
            self.player_turn = turn;
        } else {
            self.player_turn = None;
        }
        self.claims.retain(|_, v| !v.is_empty());
    }

    pub(crate) fn player_joins(&self, close: &mut Vec<u32>) -> Option<(f64, bool)> {
        let (course, p) = (self.player_course.as_ref()?, self.player.as_ref()?);
        let (curb, across) = course.join(self.player_x - 0.5, JOIN)?;
        let me = Joiner {
            owner: Owner::Player,
            course,
            x: self.player_x,
            speed: p.speed.max(0.0),
            front: p.position,
            half: p.sections.first()?.half,
            bold: false,
        };
        let clear = self.may_join(&me, across, close);
        Some((curb - self.player_x, clear))
    }

    /// The course of a vehicle on the road, how far along the front is, the
    /// vehicle's length, and the height.
    fn course_of(&self, owner: Owner) -> Option<(&Course, f64, f64, f64)> {
        match owner {
            Owner::Vehicle(j) => {
                let (o, od) = (&self.vehicles[j as usize], &self.drivers[j as usize]);
                let drives = !od.leaving && !matches!(od.role, Role::Train(_) | Role::Idle { .. });
                drives.then(|| (&od.course, od.x, o.length(), o.front().z))
            }
            Owner::Player => {
                let (c, p) = (self.player_course.as_ref()?, self.player.as_ref()?);
                Some((c, self.player_x, p.length(), p.position.z))
            }
            _ => None,
        }
    }

    /// Whom bus `i` meets head on after going on now, while the front axle is on
    /// the stretch `from..to` of the course.
    fn meets(&self, i: usize, from: f64, to: f64, close: &mut Vec<u32>) -> Option<Owner> {
        const STEP: f64 = 0.25;
        /// Speed in the turn.
        const PACE: f64 = 4.5;
        /// Seconds before others arrive.
        const ROOM: f64 = 1.5;
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let (first, nose) = (&v.sections[0], v.steered());
        let (half, axle) = (first.rect().half, first.length * 0.78);
        let front = v.front();
        let mut rear = front.truncate() - v.heading() * axle;
        let (mut x, mut speed) = (d.x - nose, v.speed.min(PACE));
        let mut way = Vec::new();
        for k in 1..100 {
            speed = (speed + 1.2 * STEP).min(PACE);
            x += speed * STEP;
            if x > to {
                break;
            }
            let steered = d.course.at(x).0.truncate();
            let axis = (steered - rear).normalize_or(v.heading());
            let tip = steered + axis * nose;
            rear = tip - axis * axle;
            if x > from {
                way.push((
                    f64::from(k) * STEP,
                    Rect {
                        center: tip - axis * half.x,
                        axis,
                        half: half + DVec2::splat(0.2),
                    },
                ));
            }
        }
        let middle = d.course.at((from + to) / 2.0).0.truncate();
        self.space.near([middle].into_iter(), 110.0, close);
        close.iter().find_map(|&k| {
            let b = &self.space.bodies[k as usize];
            let (course, x, length, z) = self
                .course_of(b.owner)
                .filter(|_| b.owner != Owner::Vehicle(i as u32))?;
            if (z - front.z).abs() > 3.0 {
                return None;
            }
            let pace = b.velocity.length();
            // Others stop behind their line for a red light or a stop sign.
            let stops = |g: &Gate| match self.aspect(g) {
                Some((a, _)) => !a.go(),
                None => matches!(g.control, Control::AllWayStop | Control::MinorStop),
            };
            let back = match b.owner {
                Owner::Vehicle(j) => self.drivers[j as usize].setback,
                _ => 0.0,
            };
            let end = course
                .gate(x, pace * 12.0)
                .filter(|g| g.enter - back > x && stops(g))
                .map_or(f64::INFINITY, |g| g.enter - back);
            let hits = way.iter().any(|(s, me)| {
                let front = (x + pace * (s + ROOM)).min(end);
                let long = length + pace * ROOM;
                let (p, axis) = course.at(front - long / 2.0);
                let half = DVec2::new(long / 2.0, b.rect.half.y);
                axis.dot(me.axis) < -0.5
                    && me.overlap(&Rect {
                        center: p.truncate(),
                        axis,
                        half,
                    }) > 0.0
            });
            hits.then_some(b.owner)
        })
    }

    /// Whether the traffic on a street leaves room to enter from a driveway or
    /// a bus lane, and to be `across` at that distance.
    fn may_join(&self, me: &Joiner, across: f64, close: &mut Vec<u32>) -> bool {
        const STEP: f64 = 0.5;
        /// Seconds before others arrive, and the same after a long wait.
        const ROOM: f64 = 2.5;
        const LEAST: f64 = 1.0;
        let Joiner { half, bold, .. } = *me;
        self.space
            .near([me.front.truncate()].into_iter(), 90.0, close);
        let mut way = Vec::new();
        let (mut x, mut speed) = (me.x, me.speed.max(1.0));
        while x < across + 2.0 * half.x && way.len() < 20 {
            speed = (speed + 1.2 * STEP).min(me.speed.max(6.0));
            x += speed * STEP;
            let (p, t) = me.course.at(x);
            way.push(Rect {
                center: p.truncate() - t * half.x,
                axis: t,
                half: half + DVec2::splat(0.3),
            });
        }
        let room = if bold { LEAST } else { ROOM };
        close.iter().all(|&k| {
            let b = &self.space.bodies[k as usize];
            let Some((course, x, length, z)) =
                self.course_of(b.owner).filter(|_| b.owner != me.owner)
            else {
                return true;
            };
            let pace = b.velocity.length();
            // Whoever crawls lets a bus in after a while.
            let crawls = pace < if bold { 3.0 } else { 0.5 };
            if crawls || (z - me.front.z).abs() > 3.0 || course.join(x - 0.5, JOIN).is_some() {
                return true;
            }
            let shut = |g: &Gate| self.aspect(g).is_some_and(|a| !a.0.go());
            let end = course
                .gate(x, pace * 12.0)
                .filter(|g| g.enter > x && shut(g))
                .map_or(f64::INFINITY, |g| g.enter);
            way.iter().zip(1..).all(|(me, k)| {
                let s = f64::from(k) * STEP;
                let front = (x + pace * (s + room)).min(end);
                let long = length + pace * room;
                let (p, t) = course.at(front - long / 2.0);
                let half = DVec2::new(long / 2.0, b.rect.half.y);
                me.overlap(&Rect {
                    center: p.truncate(),
                    axis: t,
                    half,
                }) <= 0.0
            })
        })
    }

    /// Someone on foot whom the side of this long vehicle would reach in a turn,
    /// where the front bumper passes just ahead of them, and meters to stop
    /// short of their way.
    fn cuts_off(&self, i: usize, close: &mut Vec<u32>) -> Option<(Owner, f64)> {
        /// Meters along the course.
        const STEP: f64 = 2.0;
        const REACH: f64 = 28.0;
        /// Meters beside the course which the rear may need in a turn.
        const ROOM: f64 = 1.0;
        /// Seconds.
        const HORIZON: f64 = 6.0;
        /// Meters.  The rear of a shorter vehicle follows the front closely.
        const LONG: f64 = 8.0;
        /// Radians.
        const TURN: f64 = 0.3;
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        if v.length() < LONG {
            return None;
        }
        let front = v.front();
        let pace = v.speed.max(3.0);
        let half = v.sections[0].width / 2.0 + ROOM;
        let rear = d.course.at((d.x - v.length()).max(0.0)).1;
        let turns = |ahead: f64| rear.angle_to(d.course.at(d.x + ahead).1).abs() > TURN;
        let at = |n: i32| {
            let (p, t) = d.course.at(d.x + STEP * f64::from(n));
            p.truncate() + t.perp() * d.aside
        };
        self.space
            .near([front.truncate()].into_iter(), REACH, close);
        let mut out: Option<(Owner, f64)> = None;
        for &k in close.iter() {
            let b = &self.space.bodies[k as usize];
            let Owner::Walker(w) = b.owner else { continue };
            let (way, stride) = (b.velocity, b.velocity.length());
            if stride < 0.3 || (b.z - front.z).abs() > crate::space::LEVEL {
                continue;
            }
            let meets = (0..(REACH / STEP) as i32).find_map(|n| {
                let (p, q) = (at(n), at(n + 1));
                let (r, step) = (p - b.rect.center, q - p);
                let cross = way.perp_dot(step);
                let sine = cross.abs() / (stride * step.length()).max(1e-6);
                let along = r.perp_dot(way) / cross;
                (sine > 0.3 && (0.0..1.0).contains(&along)).then(|| {
                    let time = r.perp_dot(step) / cross;
                    (STEP * (f64::from(n) + along), time, half / (sine * stride))
                })
            });
            let Some((ahead, time, wide)) = meets else {
                continue;
            };
            let (enters, leaves) = (time - wide, time + wide);
            let gap = ahead - ROOM - 0.5;
            if enters < HORIZON
                && enters * stride < self.walkers.to_curb[w as usize]
                && enters < (ahead + v.length()) / pace
                && leaves + 0.5 > ahead / pace
                && gap > 0.3
                && turns(ahead)
                && v.speed * v.speed / (2.0 * gap) < 4.0
                && out.is_none_or(|o| gap < o.1)
            {
                out = Some((b.owner, gap));
            }
        }
        out
    }

    /// Someone beside or a little ahead whose way comes together with this
    /// vehicle's within three seconds, e.g., where two lanes become one, or
    /// where a street joins another at an angle: meters of room, and their
    /// speed.  Whoever has farther to go yields.
    fn converge(&self, i: usize, close: &mut Vec<u32>) -> Option<(Owner, f64, f64)> {
        const MARGIN: f64 = 0.25;
        /// Cosines between lanes side by side, and of the sharpest join.
        const ABREAST: f64 = 0.95;
        const SHARPEST: f64 = 0.3;
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let (front, axis) = (v.front().truncate(), v.heading());
        self.space.near([front].into_iter(), 30.0, close);
        // The front section along a course after some seconds.
        let later = |c: &Course, x: f64, aside: f64, half: DVec2| {
            let (p, t) = c.at(x);
            Rect {
                center: p.truncate() + t.perp() * aside - t * half.x,
                axis: t,
                half,
            }
        };
        let mine = v.sections[0].rect().half;
        let mut out: Option<(Owner, f64, f64)> = None;
        for &k in close.iter() {
            let b = &self.space.bodies[k as usize];
            let (course, x, aside, length, tip, z) = match b.owner {
                Owner::Vehicle(j) if j as usize != i => {
                    let (o, od) = (&self.vehicles[j as usize], &self.drivers[j as usize]);
                    let waits = |(curb, _): (f64, f64)| curb - od.x > o.speed * o.speed / 5.0;
                    if od.leaving
                        || matches!(od.role, Role::Train(_) | Role::Idle { .. })
                        || od.course.join(od.x - 0.5, JOIN).is_some_and(waits)
                    {
                        continue;
                    }
                    let tip = o.front();
                    (
                        &od.course,
                        od.x,
                        od.aside,
                        o.length(),
                        tip.truncate(),
                        tip.z,
                    )
                }
                Owner::Player => {
                    let (Some(c), Some(p)) = (&self.player_course, &self.player) else {
                        continue;
                    };
                    let tip = p.position.truncate();
                    let (at, t) = c.at(self.player_x);
                    let aside = t.perp_dot(tip - at.truncate());
                    (c, self.player_x, aside, p.length(), tip, p.position.z)
                }
                _ => continue,
            };
            let pace = b.velocity.dot(axis);
            let (ahead, side) = ((tip - front).dot(axis), axis.perp_dot(tip - front).abs());
            // Those straight ahead count already.
            let beside = side > mine.y + b.rect.half.y - 0.2 && side < 7.0;
            let heading = course.at(x).1;
            let along = heading.dot(axis);
            let angled = (SHARPEST..ABREAST).contains(&along);
            let near = tip.distance(front) < 14.0;
            // Whoever may still stop at a line is for the junction to settle.
            let rolls = |c: &Course, x: f64, speed: f64| {
                c.gate(x, speed * 3.0).is_none_or(|g| g.enter <= x)
            };
            let speed = b.velocity.length();
            if !(beside && near)
                && !(angled && rolls(course, x, speed) && rolls(&d.course, d.x, v.speed))
            {
                continue;
            }
            // Meters which each has to go to pass the other's front.
            let theirs = if angled {
                (front - tip).dot(heading)
            } else {
                0.0
            };
            let favor = if b.owner == Owner::Player { 3.0 } else { 0.0 };
            if ahead <= theirs - favor || pace < 1.0 || (z - v.front().z).abs() > 3.0 {
                continue;
            }
            let half = DVec2::new(length / 2.0 + 1.0, b.rect.half.y + MARGIN);
            let meets = (1..=6).map(|k| f64::from(k) * 0.5).find(|s| {
                let me = later(&d.course, d.x + v.speed * s, d.aside, mine);
                me.overlap(&later(course, x + speed * s, aside, half)) > 0.0
            });
            let Some(s) = meets else { continue };
            let gap = if angled {
                v.speed * s - 1.0
            } else {
                ahead - length
            };
            if out.is_none_or(|o| gap < o.1) {
                out = Some((b.owner, gap, pace));
            }
        }
        out
    }

    /// Claims the intersections after the next one, too, when the vehicle
    /// comes through without stopping.
    fn claim_beyond(&mut self, i: usize, length: f64) {
        let x = self.drivers[i].x;
        let mut gate = self.drivers[i].gate.clone();
        while let Some(g) = gate {
            let aspect = self.aspect(&g).map(|a| a.0);
            // Whoever waits before tracks needs a green light past them.
            let waits = self.drivers[i].cause == Cause::Crossing && g.enter < x;
            if !waits && (self.vehicles[i].speed < 3.0 || rank(&g, aspect) < Rank::Major) {
                return;
            }
            let from = g.exit + 0.5;
            let next = self.drivers[i].course.gate(from, 120.0 - (from - x));
            gate = next.filter(|n| n.hub.ix != g.hub.ix && n.enter - x < 120.0);
            if let Some(n) = &gate {
                let claim = self.claim(i, n, length);
                self.claims.entry(n.hub.ix).or_default().push(claim);
            }
        }
    }

    /// Whoever is first in the queue in which a vehicle stands.
    fn head_of_queue(&self, i: usize) -> Option<Owner> {
        let mut at = Owner::Vehicle(i as u32);
        for _ in 0..40 {
            let Owner::Vehicle(j) = at else { break };
            let (v, d) = (self.vehicles.get(j as usize)?, &self.drivers[j as usize]);
            match d.cause {
                Cause::Behind(o) if v.speed < 0.3 && d.lead < 6.0 => at = o,
                _ => break,
            }
        }
        (at != Owner::Vehicle(i as u32)).then_some(at)
    }

    fn claim(&self, i: usize, gate: &Gate, length: f64) -> Claim {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let aspect = self.seen(Owner::Vehicle(i as u32), gate).map(|a| a.0);
        let ahead = gate.enter - d.x;
        let standing = matches!(v.activity, Activity::Boarding | Activity::Layover) && ahead > 1.0;
        Claim {
            owner: Owner::Vehicle(i as u32),
            mv: gate.mv,
            arm: gate.arm,
            to: gate.to,
            ahead,
            span: gate.exit - gate.enter,
            length,
            speed: v.speed,
            accel: d.temper.accel,
            pace: 8.0,
            rank: if v.activity == Activity::Responding {
                Rank::Protected
            } else if standing {
                Rank::Held
            } else {
                rank(gate, aspect)
            },
            since: d.waiting.filter(|w| w.0 == gate.hub.ix).map(|w| w.1),
            responding: v.activity == Activity::Responding,
            root: self.head_of_queue(i),
            queued: d.still > 4.0 && matches!(d.cause, Cause::Behind(_)),
            behind: match d.cause {
                Cause::Behind(o) if v.speed < 0.3 && d.lead < 6.0 => Some(o),
                _ => None,
            },
            balks: d.balk > if d.cause == Cause::LetIn { 0.5 } else { 2.0 },
            stays: d.cause == Cause::Crossing && v.speed < 0.3,
        }
    }

    fn drive(&mut self, world: &World) {
        let mut scratch = std::mem::take(&mut self.scratch);
        let focus = self.focus.truncate();
        let plans: Vec<Option<Motion>> = (0..self.vehicles.len())
            .map(|i| {
                let (v, d) = (&self.vehicles[i], &self.drivers[i]);
                // Drivers who stand, or are far away, think less often.
                let rests = d.still > 1.0 || v.front().truncate().distance(focus) > CLOSE;
                let away = v.front().truncate().distance(focus) > 80.0;
                let steady = away && d.motion.is_some_and(|m| m.accel > -1.0 && m.lead > 25.0);
                let phase = self.ticks + v.id.0 as u64;
                let idles = rests && !phase.is_multiple_of(3) || steady && !phase.is_multiple_of(2);
                match &d.motion {
                    Some(m) if idles && matches!(d.role, Role::Car) => Some(Motion {
                        room: m.room - v.speed * DT,
                        looked: None,
                        ..*m
                    }),
                    _ => self.plan(i, &mut scratch, world),
                }
            })
            .collect();
        self.scratch = scratch;
        for (i, p) in plans.iter().enumerate() {
            if let Some(p) = p {
                self.advance(i, p, world);
            }
        }
    }

    /// Decides one vehicle's acceleration from the state before the step.
    fn plan(&mut self, i: usize, scratch: &mut Scratch, world: &World) -> Option<Motion> {
        if matches!(self.drivers[i].role, Role::Train(_) | Role::Idle { .. }) {
            return None;
        }
        self.rejoin(i);
        self.extend(i);
        let mut goal = self.goal(i, world);
        if matches!(self.drivers[i].role, Role::Car) {
            self.weave(i);
        }
        let d = &self.drivers[i];
        if let Some(road) = d.course.limit(d.x).1 {
            goal.pace *= self.flow_pace(road);
        }
        if matches!(self.drivers[i].role, Role::Call(_)) {
            goal.stop = self.answer(i);
        }
        let care = self.shoulder_care(i);
        goal.top = care.top;
        if let Some(stop) = care.stop {
            goal.stop = Some(goal.stop.map_or(stop, |s| s.min(stop)));
        }
        let answer = self.meet_shoulder(i);
        goal.hold = answer.hold;
        if answer.hurry {
            goal.pace *= 1.25;
        }
        if let Some(stop) = self.leaves_bend(i) {
            goal.stop = Some(goal.stop.map_or(stop, |s| s.min(stop)));
        }
        let rush = self.vehicles[i].activity == Activity::Responding;
        if rush {
            self.squeeze_by(i, scratch);
        } else if self.vehicles[i].activity != Activity::Disabled {
            self.pass(i, scratch);
        }
        let yields = self.give_way(i);
        let d = &mut self.drivers[i];
        match yields {
            Some(way) if d.passing.is_none() => {
                d.wanted_aside = way.aside;
                d.yields = true;
            }
            None if d.yields => {
                d.yields = false;
                if d.passing.is_none() {
                    d.wanted_aside = d.base;
                }
            }
            _ => {}
        }
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let speed = v.speed;
        let t = &self.weather.adapt(&d.temper);
        let grip = self.weather.grip();
        let gate = d.gate.as_ref();
        let near = gate.map_or(0.0, |g| g.exit - d.x + v.length() + 6.0);
        // The queue before the next intersection, or beyond that one, may soon
        // reach back into this one.
        let enters = gate.filter(|g| {
            let ahead = g.enter - d.x;
            ahead > 0.0 && ahead < BLOCK && ahead < speed * 4.0 + 12.0 && !g.hub.merge
        });
        let next = enters
            .and_then(|g| d.course.gate(g.exit + 1.0, BLOCK))
            .map(|n| (n.enter - d.x, self.holds(&n), n.exit - n.enter));
        let far = match (enters, next) {
            (Some(_), Some(n)) => near.max(n.0 + n.2),
            (Some(_), None) => near + 25.0,
            _ if near < 90.0 => near,
            _ => 0.0,
        };
        let mut look = (speed * 4.0 + 16.0).max(far);
        if grip < 5.0 {
            look = look.max(speed * (speed / (2.0 * t.brake) + t.headway) + 16.0);
        }
        look = look.min(160.0);
        let half = v.sections[0].width / 2.0 + 0.25;
        let mut sweep = Sweep {
            x: d.x,
            aside: (d.aside, d.wanted_aside),
            swing: if d.passing.is_some() || d.returns {
                SWING
            } else {
                drift(speed)
            },
            half,
            look,
            speed,
            length: v.length(),
            me: Owner::Vehicle(i as u32),
        };
        self.work.tests += scratch.sweep(&self.space, &d.course, &sweep);
        // See whether there is room beyond a grade crossing.
        let past = |a: &Ahead, k: u32| {
            let end = self.rail.crossing_end(k, v.front().truncate(), v.heading());
            end.max(a.gap + 6.0) + v.length()
        };
        let far = scratch.found.iter().find_map(|a| match a.owner {
            Owner::Gate(k) if a.gap > 0.0 => {
                let end = self.line_after(i, a.gap).and_then(|l| l.2);
                Some(past(a, k).max(end.map_or(0.0, |e| e + v.length())) + 6.0)
            }
            _ => None,
        });
        if let Some(far) = far.filter(|f| *f > look) {
            sweep.look = far;
            self.work.tests += scratch.sweep(&self.space, &d.course, &sweep);
        }

        let (limit, _) = d.course.limit(d.x);
        let mut wanted = limit * t.pace * self.weather.pace() * goal.pace;
        if let Some(top) = goal.top {
            wanted = top.min(limit);
        }
        // Slow down in time for curves.
        let side = t.lateral * (grip / 7.5).min(1.0);
        for (ahead, radius) in d.course.bends(d.x, look) {
            let slow = (side * radius).sqrt().max(2.0);
            let now = (slow * slow + 2.0 * t.brake * 0.6 * (ahead - 2.0).max(0.0)).sqrt();
            wanted = wanted.min(now);
        }
        if v.kind.small() {
            wanted = wanted.min(if v.kind == Kind::Bicycle { 5.6 } else { 5.0 } * t.pace);
        }
        let mut accel = t.cruise(speed, wanted);
        let mut room = f64::INFINITY;
        let mut stop_at = goal.stop;
        let mut why = Cause::Duty;
        let mut cause = Cause::Road;
        let mut looked = None;
        let mut lets_in = false;
        let mut lead_gap = f64::INFINITY;
        let mut hit = None;
        let mut last = None;
        for a in &scratch.found {
            if matches!(a.owner, Owner::Gate(_)) || self.wedged(i, a) {
                continue;
            }
            lead_gap = lead_gap.min(a.gap);
            let mut gap = a.gap;
            let mut lead = a.speed;
            if lead < -0.5 {
                // Someone comes head on.
                gap = (gap / 2.0 - 1.0).max(0.0);
                lead = 0.0;
            }
            // Whoever comes around an obstacle needs room to pull back in.
            if let Owner::Vehicle(j) = a.owner
                && a.facing < -0.7
                && d.passing.is_none()
                && let (o, body) = (&self.drivers[j as usize], &self.vehicles[j as usize])
                && (o.passing.is_some() || o.returns)
            {
                // `pass` waits until the lane is free 3 m behind, too.
                let clear = o.passing.map_or(o.x, |end| end + body.length() + 3.0);
                let over = clear.max(o.x) + (o.aside - o.base).abs() / SWING + 2.0;
                gap = gap.min(a.gap - (over - o.x).max(0.0)).max(0.0);
                lead = lead.min(0.0);
            }
            // Leave room to pull out around a bus at a stop.
            if v.kind == Kind::Bus && d.passing.is_none() && self.stands(i, a.owner) {
                gap = (gap - 6.0 * v.sections.len() as f64 + 3.0).max(0.0);
            }
            let behind = t.follow(speed, wanted, gap, lead);
            if behind < accel {
                accel = behind;
                cause = Cause::Behind(a.owner);
            }
            let most = a.gap + lead.max(0.0) * DT;
            if most < room {
                room = most;
                hit = Some((a.owner, a.speed));
            }
        }
        if let (Some(next), Some(p)) = (&self.player_enters, &self.player)
            && let Some(a) = scratch.test(next, p.position.z, DVec2::ZERO, Owner::Player, &sweep)
            && a.gap > 0.5
            && speed * speed / (2.0 * a.gap) < 4.0
        {
            let waits = t.follow(speed, wanted, a.gap, 0.0);
            if waits < accel {
                accel = waits;
                cause = Cause::Courtesy;
            }
        }
        if let Some((curb, across)) = d.course.join(d.x - 0.5, JOIN)
            && !rush
            && self.time >= d.pushes
            && !self.may_join(
                &Joiner {
                    owner: Owner::Vehicle(i as u32),
                    course: &d.course,
                    x: d.x,
                    speed,
                    front: v.front(),
                    half: v.sections[0].rect().half,
                    bold: d.still > 40.0,
                },
                across,
                &mut scratch.close,
            )
        {
            let s = (curb - d.x).max(0.0);
            if stop_at.is_none_or(|o| s < o) {
                stop_at = Some(s);
                why = Cause::Joining;
            }
        }
        if speed > 3.0
            && let Some((other, gap, pace)) = self.converge(i, &mut scratch.close)
        {
            let behind = t.follow(speed, wanted, gap.max(1.5), pace).max(-4.5);
            if behind < accel {
                accel = behind;
                cause = Cause::Behind(other);
            }
        }
        // The lane squeezes into the one beside.
        if let Some(line) = d.course.squeeze(d.x, 45.0) {
            let at = line.project(v.front().truncate(), 0.0..line.len()).0;
            if let (Some(n), _) = self.neighbors(i, line, at)
                && n.front > 0.0
                && (n.speed > 0.5 || speed > 3.0)
            {
                let behind = t.fall_back(speed, n.gap, n.speed, line.len() - at);
                if behind < accel {
                    accel = behind;
                    cause = Cause::Courtesy;
                }
            }
        }
        // Whoever looks away does not see the brake lights ahead, except those
        // of the player, who could not have helped the crash.
        let ahead = matches!(cause, Cause::Behind(o) if o != Owner::Player);
        if self.time < d.glance && ahead {
            accel = accel.max(0.0);
        }
        if let Some(Way { stop, .. }) = yields {
            let creeps = (d.aside - d.wanted_aside).abs() > 0.25 && lead_gap > 4.0;
            let slow = match (stop, creeps) {
                (true, false) if speed < 0.1 => 0.0,
                (true, false) => -1.8,
                (true, true) => t.cruise(speed, 2.0).max(-1.8),
                (false, _) => t.cruise(speed, wanted * 0.65),
            };
            if slow < accel {
                accel = slow;
                cause = Cause::Courtesy;
            }
        }
        // Fall back behind a player who drives off while being passed.
        if d.passing.is_some()
            && let Some(p) = self.player.as_ref().filter(|p| p.speed > 0.5)
        {
            let (front, axis) = (v.front().truncate(), v.heading());
            let r = p.position.truncate() - front;
            let beside = r.dot(axis) > -2.0
                && r.dot(axis) < p.length() + 4.0
                && axis.perp_dot(r).abs() < 6.0
                && axis.dot(p.velocity) > 0.7 * p.speed;
            if beside && accel > -3.0 {
                accel = -3.0;
                cause = Cause::Behind(Owner::Player);
            }
        }
        if let Some(hold) = goal.hold.filter(|h| *h < accel) {
            accel = hold;
            cause = Cause::Courtesy;
        }
        // Let a bus back in.
        if matches!(d.role, Role::Car) && speed > 0.5 {
            let (front, axis) = (v.front().truncate(), v.heading());
            for m in self.merging.iter().filter(|m| t.courtesy < m.share) {
                let r = m.front - front;
                let left = if m.toward == Turning::Left { -1.0 } else { 1.0 };
                let (gap, side) = (r.dot(axis) - m.length, left * axis.perp_dot(r));
                let near = gap > 2.0 && gap < 45.0 && side > 1.0 && side < 6.0;
                let brake = speed * speed / (2.0 * gap.max(0.1));
                if near && m.axis.dot(axis) > 0.7 && brake < 2.2 {
                    let yields = t.follow(speed, wanted, gap, m.speed);
                    if yields < accel {
                        accel = yields;
                        cause = Cause::Courtesy;
                    }
                }
            }
        }
        if let Some(g) = gate {
            let claims = self.claims.get(&g.hub.ix).map_or(&[][..], |c| c);
            let me = claims
                .iter()
                .find(|c| c.owner == Owner::Vehicle(i as u32) && c.arm == g.arm);
            if let Some(me) = me {
                // Smaller gaps will do after a long wait.
                let mut eager = *t;
                eager.margin *= 1.0 - ((d.still - 20.0) / 60.0).clamp(0.0, 0.7);
                let seen = self.seen(me.owner, g);
                let mut decision = decide(g, me, claims, seen, &eager, self.time);
                // Whoever is stuck inside, or on the tracks when a train
                // comes, gets out as soon as there is room, also in front of a
                // player who stands and waits for that.
                let cut = |c: &Claim| {
                    c.owner == Owner::Player
                        && (c.speed > 0.3 || c.ahead < OVER)
                        && !clear(&g.hub, me, std::slice::from_ref(c), 1.0)
                };
                let cuts = claims.iter().any(cut);
                if self.time < d.pushes && !cuts || self.rail.endangers(v) {
                    decision = Decision::Go;
                } else if cuts && me.ahead < 0.0 && speed < 1.0 && !obstructs(&g.hub, me, claims) {
                    decision = Decision::Stop(0.0);
                }
                if self.time < d.escapes && !cuts && clear(&g.hub, me, claims, 1.0) {
                    decision = Decision::Go;
                }
                let shown = seen.map(|a| a.0);
                if rush && me.ahead > 0.0 {
                    let open = shown.map_or(rank(g, None) >= Rank::Major, |a| a.go());
                    decision = Decision::Go;
                    if !open {
                        // Look both ways before going through.
                        let slow = (36.0 + 2.0 * me.ahead).sqrt();
                        accel = accel.min(t.cruise(speed, slow));
                        if me.ahead < 30.0 && !clear(&g.hub, me, claims, 1.0) {
                            decision = Decision::Stop(me.ahead - 0.3);
                        }
                    }
                }
                let siren = claims.iter().any(|c| {
                    c.responding
                        && c.owner != me.owner
                        && c.arm != me.arm
                        && c.ahead < 50.0
                        && c.ahead > -c.span
                });
                if yields.is_some_and(|y| y.push)
                    && (0.0..8.0).contains(&me.ahead)
                    && clear(&g.hub, me, claims, 1.0)
                {
                    decision = Decision::Go;
                }
                if siren && !rush && me.ahead > 0.3 && speed * speed / (2.0 * me.ahead) < 3.5 {
                    decision = Decision::Stop(me.ahead - 0.3);
                }
                // Drivers go around whoever is stuck beside their way.
                let through = g.exit - d.x + v.length();
                if d.still > 4.0
                    && !siren
                    && me.ahead > 0.0
                    && me.rank >= Rank::Major
                    && seen.is_none_or(|a| a.0.go())
                    && stalled(&g.hub, me, claims)
                    && scratch.found.iter().all(|a| a.gap > through)
                {
                    decision = Decision::Go;
                }
                if d.favor < 5.0
                    && t.courtesy < YIELDS
                    && matches!(decision, Decision::Go)
                    && speed < 1.0
                    && (0.0..8.0).contains(&me.ahead)
                    && me.rank >= Rank::Major
                    && pleads(&g.hub, me, claims, self.time)
                {
                    lets_in = true;
                }
                for (gap, lead, left) in ahead_of_merge(&g.hub, me, claims) {
                    let behind = t.fall_back(speed, gap, lead, left);
                    if behind < accel {
                        accel = behind;
                        cause = Cause::Courtesy;
                    }
                }
                let mut held = Cause::Junction(g.hub.ix, me.rank);
                let mut target = match decision {
                    Decision::Go => None,
                    Decision::Stop(s) if s <= me.ahead => Some((s - d.setback).max(0.0)),
                    Decision::Stop(s) => Some(s),
                };
                // Keep the intersection clear when traffic stands beyond.
                // Whoever stands at the line may be a few inches closer.
                let line = if speed < 1.0 { 0.0 } else { 0.3 };
                let wait = if me.ahead > line {
                    Some((me.ahead - 0.3 - d.setback).max(0.01))
                } else {
                    waiting_point(g, me)
                        .filter(|_| me.rank == Rank::Left)
                        .map(|p| me.ahead + p)
                };
                let heeds = !t.careless && !g.hub.merge && !rush;
                if let Some(wait) = wait.filter(|w| *w > 0.0 && heeds) {
                    let beyond = g.exit - d.x + v.length() + 1.0;
                    let mut full = None;
                    // After a cycle or so, a crawling queue is good enough.
                    let bold = d.still > 60.0;
                    // A bus may stop with the rear still in the intersection.
                    let stop = match &d.role {
                        Role::Bus(run) => run.stop_ahead(d.x),
                        _ => None,
                    };
                    // Whoever is still on the way takes some of the room.
                    let mut taken = 0.0;
                    for a in &scratch.found {
                        if a.gap <= wait || matches!(a.owner, Owner::Gate(_)) {
                            continue;
                        }
                        // Everyone keeps the next intersection clear, too.
                        let end = next.map_or(a.gap, |n| a.gap.min(n.0));
                        if next.is_some_and(|n| n.1 && a.gap > n.0 || a.gap > n.0 + n.2) {
                            break;
                        }
                        if stop.is_some_and(|s| s < a.gap) {
                            break;
                        }
                        if self.dawdles(a) && !(bold && a.speed > 0.8) {
                            full = (end - taken < beyond).then_some(a.owner);
                            break;
                        }
                        let short = self.moves_up(a).is_some_and(|m| end + m - taken < beyond);
                        if short && !bold && speed * speed / (2.0 * wait) < 3.0 {
                            full = Some(a.owner);
                            break;
                        }
                        if a.facing > 0.7 {
                            taken += a.depth + 2.0;
                        }
                    }
                    let held_up = next.is_some_and(|(line, holds, _)| {
                        holds && taken > 0.0 && line - taken < beyond
                    });
                    if (full.is_some() || held_up) && target.is_none_or(|t| wait < t) {
                        target = Some(wait);
                        held = Cause::Full(g.hub.ix);
                        last = full;
                    }
                }
                // Wait for oncoming traffic before a turn into the lanes there.
                let leaves = me.ahead < 1.5 && speed > 0.1 && v.acceleration > 0.0;
                if target.is_none() && (0.3..30.0).contains(&me.ahead) && !leaves && d.still < 60.0
                {
                    for (from, to) in d.course.against(d.x, g.exit + 10.0) {
                        let hold = (from + v.steered() - d.x).min(me.ahead) - 0.3;
                        if hold <= 0.0 {
                            continue;
                        }
                        if let Some(other) = self.meets(i, from, to, &mut scratch.close) {
                            target = Some(hold);
                            held = Cause::Full(g.hub.ix);
                            last = Some(other);
                            break;
                        }
                    }
                }
                if lets_in && target.is_none() {
                    target = Some(me.ahead - 0.3);
                    held = Cause::LetIn;
                }
                if let Some(d) = target {
                    if stop_at.is_none_or(|o| d < o) {
                        why = held;
                    }
                    stop_at = Some(stop_at.map_or(d, |s: f64| s.min(d)));
                }
            }
        }
        for a in &scratch.found {
            let Owner::Gate(k) = a.owner else { continue };
            if a.gap <= 0.0 {
                continue;
            }
            let c = self.crossing(k);
            let mut hold =
                (c.active || c.gates > 0.05) && speed * speed / (2.0 * a.gap.max(0.1)) < 4.5;
            // Everyone else waits for room on the far side.
            let mut beyond = past(a, k) + 2.0;
            let after = self.line_after(i, a.gap);
            let goes = after.is_none_or(|l| l.1);
            let line = goes && matches!(why, Cause::Junction(..));
            hold |= stop_at.is_some_and(|s| s > a.gap && s < beyond) && !line;
            // Without room before the stop line, more tracks past the line
            // belong to the same crossing.
            if let Some((line, _, Some(end))) = after
                && line < beyond - 1.0
            {
                beyond = beyond.max(end + v.length() + 2.0);
            }
            // Whoever is on the way to a stop line takes some of the room.
            if let Some((line, false, _)) = after
                && line < beyond + 25.0
            {
                let ahead = scratch.found.iter().filter(|o| {
                    let vehicle = matches!(o.owner, Owner::Vehicle(_) | Owner::Player);
                    vehicle && o.facing > 0.7 && o.gap > a.gap && o.gap < line
                });
                hold |= line - ahead.map(|o| o.depth + 2.5).sum::<f64>() < beyond - 1.0;
            }
            hold |= (scratch.found.iter()).any(|o| o.gap > a.gap && self.may_stand(o) < beyond);
            // Buses always stop to look and listen.
            if matches!(v.kind, Kind::Bus | Kind::OtherBus | Kind::SchoolBus) && d.looked != Some(k)
            {
                if a.gap < 5.0 && d.still > 2.0 {
                    looked = Some(k);
                } else {
                    hold = true;
                }
            }
            if hold {
                let s = (a.gap - 2.0).max(0.0);
                if stop_at.is_none_or(|o| s < o) {
                    why = Cause::Crossing;
                }
                stop_at = Some(stop_at.map_or(s, |o: f64| o.min(s)));
            }
        }
        // A turn may cross tracks where no gate stands.
        let line = gate.map_or(0.0, |g| g.enter - d.x);
        let over = gate.and_then(|g| {
            let mut tracks = g.hub.moves[g.mv? as usize].tracks.iter();
            tracks.find(|t| line + t.1 > -1.0)
        });
        if let Some(&(k, start, end)) = over {
            let to = (line + start).max(0.0);
            // Whoever crept a little past the stop line stays there.
            let s = if line > -3.0 { line - 0.3 } else { to }.clamp(0.0, to);
            let c = self.crossing(k);
            let shut = (c.active || c.gates > 0.05) && speed * speed / (2.0 * s.max(0.1)) < 4.5;
            let room = line + end + v.length();
            let full = (scratch.found.iter()).any(|o| o.gap > to && self.may_stand(o) < room);
            let leaves = self.time < d.escapes;
            if (shut && !leaves || full) && stop_at.is_none_or(|o| s < o) {
                why = Cause::Crossing;
                stop_at = Some(s);
            }
        }
        if self.time < d.waits || self.time < d.makes_room && self.beside_player(i) {
            stop_at = Some(0.0);
            why = Cause::Courtesy;
        }
        if d.trouble.is_some() {
            let stop = match d.refuge.filter(|r| self.time > r.from) {
                None => Some(0.0),
                Some(Refuge { spot: None, .. }) => None,
                Some(Refuge {
                    spot: Some((x, side)),
                    ..
                }) => {
                    if (d.aside - side).abs() > 0.2 {
                        accel = accel.min(t.cruise(speed, 4.0));
                    }
                    let there = x.is_none_or(|x| x - d.x < 0.5);
                    let beside = (d.aside - side).abs() < 0.2;
                    (beside || !there).then(|| x.map_or(0.0, |x| (x - d.x).max(0.0)))
                }
            };
            if let Some(s) = stop
                && stop_at.is_none_or(|o| s < o)
            {
                stop_at = Some(s);
                why = Cause::Duty;
            }
        }
        let children = match d.halt {
            Some((x, _)) => Some((x - d.x).max(0.0)),
            None if !rush => self.school_stop(i),
            None => None,
        };
        if let Some(s) = children
            && stop_at.is_none_or(|o| s < o)
        {
            stop_at = Some(s);
            why = Cause::Duty;
        }
        // The lane ends ahead.
        let end = d.course.end() - d.x - 0.5;
        if end < look {
            if stop_at.is_none_or(|o| end < o) {
                why = Cause::LaneEnd;
            }
            stop_at = Some(stop_at.map_or(end, |s: f64| s.min(end)));
        }
        if let Some(s) = stop_at {
            let stop = t.stop(speed, wanted, s);
            if stop < accel {
                accel = stop;
                cause = why;
            }
            // On ice, a vehicle slides past the place.
            if grip > 4.0 || speed < 1.5 {
                room = room.min(s.max(0.0) + 0.3);
            }
        }
        // Whoever stops before then anyway, e.g., at a red light, does not wait
        // for people on foot.
        if let Some((who, gap)) = self.cuts_off(i, &mut scratch.close)
            && stop_at.is_none_or(|s| gap < s)
        {
            let waits = t.follow(speed, wanted, gap, 0.0);
            if waits < accel {
                accel = waits;
                cause = Cause::Behind(who);
            }
        }
        Some(Motion {
            accel: accel.clamp(-grip, t.accel),
            room,
            lead: lead_gap,
            looked,
            cause,
            hit,
            beyond: last,
        })
    }

    /// Whether whoever comes to an intersection probably has to stop.
    fn holds(&self, gate: &Gate) -> bool {
        match self.aspect(gate) {
            Some((a, _)) => !a.go(),
            None => rank(gate, None) < Rank::Major && !gate.hub.merge,
        }
    }

    /// Meters to the first stop line past a grade crossing, whether the driver
    /// may go on over that line without a stop, and the meters to the end of
    /// any tracks which the way through the intersection crosses.
    fn line_after(&self, i: usize, crossing: f64) -> Option<(f64, bool, Option<f64>)> {
        let d = &self.drivers[i];
        let first = d.gate.clone().filter(|g| g.enter - d.x > crossing);
        let g = first.or_else(|| {
            let from = d.gate.as_ref().map_or(d.x, |g| (g.exit + 0.1).max(d.x));
            d.course.gate(from, BLOCK)
        })?;
        if g.hub.merge {
            return None;
        }
        let aspect = self.aspect(&g).map(|a| a.0);
        let goes = match rank(&g, aspect) {
            Rank::Held => false,
            Rank::Protected | Rank::Major => aspect.is_none_or(|a| a.go()),
            _ => {
                let claims = self.claims.get(&g.hub.ix).map_or(&[][..], |c| c);
                let me = Owner::Vehicle(i as u32);
                let me = claims.iter().find(|c| c.owner == me && c.arm == g.arm);
                me.is_some_and(|me| clear(&g.hub, me, claims, d.temper.margin + 4.0))
            }
        };
        let line = g.enter - d.x;
        let stop = line - d.setback;
        let tracks = g.mv.map(|m| &g.hub.moves[m as usize].tracks);
        let end = tracks.and_then(|t| t.iter().map(|t| line + t.2).reduce(f64::max));
        Some((stop, goes, end))
    }

    /// Meters to where someone ahead comes to a stand when braking now.
    fn may_stand(&self, a: &Ahead) -> f64 {
        match a.owner {
            _ if self.dawdles(a) => a.gap,
            Owner::Vehicle(_) | Owner::Player if a.facing > -0.5 => {
                a.gap + a.speed.max(0.0).powi(2) / 5.0
            }
            _ => f64::INFINITY,
        }
    }

    /// Whether something ahead may keep the space it takes for a while.
    fn dawdles(&self, a: &Ahead) -> bool {
        match a.owner {
            // Oncoming traffic beside the path does not count.
            Owner::Vehicle(_) if a.facing < -0.5 => false,
            Owner::Vehicle(j) => a.speed < 4.0 && self.vehicles[j as usize].acceleration < 0.3,
            Owner::Walker(_) | Owner::Gate(_) => false,
            _ => a.speed < 1.5,
        }
    }

    /// Meters which a bus still drives before standing at the next stop.
    fn moves_up(&self, a: &Ahead) -> Option<f64> {
        let Owner::Vehicle(j) = a.owner else {
            return None;
        };
        let d = &self.drivers[j as usize];
        let Role::Bus(run) = &d.role else { return None };
        run.stop_ahead(d.x).filter(|_| a.facing > 0.7)
    }

    /// Whoever keeps vehicle `i` from entering an intersection.
    fn barring<'a>(&'a self, i: usize, g: &'a Gate) -> impl Iterator<Item = &'a Claim> {
        let claims = self.claims.get(&g.hub.ix).map_or(&[][..], |c| c);
        let me = claims
            .iter()
            .find(|c| c.owner == Owner::Vehicle(i as u32) && c.arm == g.arm);
        claims.iter().filter(move |c| {
            let one = std::slice::from_ref(*c);
            me.is_some_and(|m| !vacated(&g.hub, m, one) || !clear(&g.hub, m, one, 2.0))
        })
    }

    /// Why a vehicle stands or slows, for debugging.
    pub fn explain(&self, id: VehicleId) -> Option<String> {
        let i = self.vehicles.iter().position(|v| v.id == id)?;
        let d = &self.drivers[i];
        let duty = match &d.role {
            Role::Bus(r) => match r.strip {
                Some(_) => format!("{:?} on the shoulder, beside {:?}", r.phase, r.beside),
                None => format!("{:?}", r.phase),
            },
            Role::Train(r) => format!("{:?}", r.phase),
            Role::Car if let Some((_, m)) = d.manner => format!("{m:?}"),
            Role::Car => {
                let way = d.course.lane(d.x).map(|(s, l, left)| {
                    let next = match &s.next {
                        Next::Hub(j, a) => {
                            let hub = self.streets.hubs.get(j);
                            let moves: Vec<_> = hub
                                .iter()
                                .flat_map(|h| {
                                    h.moves.iter().filter(|m| m.from == *a).map(|m| {
                                        let l: Vec<_> =
                                            m.links.iter().map(|l| (l.from, l.to)).collect();
                                        (m.to, m.turn, h.arms[m.to as usize].class, l)
                                    })
                                })
                                .collect();
                            format!("{j:?} merge {:?} arm {a}: {moves:?}", hub.map(|h| h.merge))
                        }
                        n => format!("{n:?}"),
                    };
                    let from: Vec<u8> = s.onward.iter().map(|l| l.from).collect();
                    format!(
                        "lane {l} of {}, {left:.0} m, {next} from {from:?}",
                        s.lanes.len()
                    )
                });
                format!("trapped {} {way:?}", d.trapped)
            }
            Role::Idle { .. } => "idle".to_string(),
            Role::Call(c) => format!("{c:?}"),
        };
        let cause = match d.cause {
            Cause::Behind(Owner::Vehicle(j)) => {
                let who = self.vehicles.get(j as usize).map(|v| {
                    let phase = match &self.drivers[j as usize].role {
                        Role::Bus(r) => format!(" {:?}", r.phase),
                        _ => String::new(),
                    };
                    format!("{:?} {} {:?}{phase}", v.kind, v.id.0, v.activity)
                });
                format!("behind {}", who.unwrap_or_default())
            }
            c => format!("{c:?}"),
        };
        let blockers = d.gate.as_ref().map(|g| {
            let id = |o: Owner| match o {
                // Whoever left has claims until the next step.
                Owner::Vehicle(j) => match self.vehicles.get(j as usize) {
                    Some(v) => format!("{}", v.id.0),
                    None => "someone gone".to_string(),
                },
                o => format!("{o:?}"),
            };
            let bars = self.barring(i, g);
            let bars = bars.map(|c| {
                let root = c
                    .root
                    .map_or(String::new(), |o| format!(" behind {}", id(o)));
                format!("{} at {:.0} {:?}{root}", id(c.owner), c.ahead, c.rank)
            });
            bars.collect::<Vec<_>>().join(", ")
        });
        let way = d.gate.as_ref().map(|g| {
            let to = g.mv.map(|m| g.hub.moves[m as usize].to);
            let at = g.enter - d.x;
            format!(
                "{:?} from {:?} to {to:?} in {at:.1} m, {:?}",
                g.hub.ix, g.arm, g.turn
            )
        });
        let cause = match blockers.filter(|_| matches!(d.cause, Cause::Junction(..))) {
            Some(b) => format!("{cause} for [{b}], {}", way.unwrap_or_default()),
            None => format!("{cause}, {}", way.unwrap_or_default()),
        };
        Some(format!(
            "{duty}, {cause}, lead {:.1} m, aside {:.1} of {:.1}, passing {:?}",
            d.lead,
            d.aside,
            d.wanted_aside,
            d.passing.map(|p| p - d.x)
        ))
    }

    /// Whether two drivers stand side by side where lanes join, and this one
    /// squeezes past first, or the player's bus waits beside the way.
    fn wedged(&self, i: usize, a: &Ahead) -> bool {
        /// Meters.
        const SQUEEZE: f64 = 0.5;
        const PLAYER_ROOM: f64 = 0.2;
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let half = v.sections[0].width / 2.0;
        let overlap = a.left.min(d.aside + half) - a.right.max(d.aside - half);
        let j = match a.owner {
            Owner::Vehicle(j) => j,
            Owner::Player => {
                return a.facing < -0.7
                    && a.gap < 4.0
                    && overlap < -PLAYER_ROOM
                    && self.player_waits > 1.0;
            }
            _ => return false,
        };
        let o = &self.drivers[j as usize];
        // Nose to tail, a small gap is no jam.
        let near = if a.facing < 0.9 { 3.0 } else { 0.5 };
        let turn = (self.ticks / 100).is_multiple_of(2);
        // Opposite lanes which overlap a little: they squeeze past each other.
        let brushes = a.facing < -0.7 && overlap < SQUEEZE;
        a.gap < near
            && o.still > 4.0
            && (brushes
                || turn == (i < j as usize)
                    && (o.cause == Cause::Behind(Owner::Vehicle(i as u32))
                        || d.cause == Cause::Touching))
    }

    /// Whether the driver of something in the way has no plan to move soon.
    fn stands(&self, i: usize, owner: Owner) -> bool {
        match owner {
            Owner::Vehicle(j) => {
                let j = j as usize;
                let responding = self.vehicles[i].activity == Activity::Responding;
                if self.vehicles[j].kind.small() && !self.vehicles[i].kind.small()
                    || responding && self.vehicles[j].speed < 4.0
                {
                    return true;
                }
                let busy = matches!(
                    self.vehicles[j].activity,
                    Activity::Driving | Activity::Responding
                );
                // Two drivers who wait for each other.
                let stuck = i < j
                    && self.drivers[i].still > 6.0
                    && self.drivers[j].cause == Cause::Behind(Owner::Vehicle(i as u32));
                !busy || stuck
            }
            Owner::Player => self
                .player
                .as_ref()
                .is_some_and(|p| p.doors_open || p.hazard),
            Owner::Fixed => true,
            _ => false,
        }
    }

    /// Steers around something which stands in the way.
    fn pass(&mut self, i: usize, scratch: &mut Scratch) {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let length = v.length();
        let half = v.sections[0].width / 2.0 + 0.25;
        let me = Owner::Vehicle(i as u32);
        let mut sweep = Sweep {
            x: d.x,
            aside: (d.base, d.base),
            swing: SWING,
            half,
            look: 14.0,
            speed: 0.0,
            length,
            me,
        };
        // Others who come close push a vehicle back in, and then the way around
        // may no longer be wide enough.
        let held = d.still > 2.0 && d.lead < 3.0 && matches!(d.cause, Cause::Behind(_));
        let beside = |end: f64| d.x - length < end;
        if let Some(end) = d.passing.filter(|&end| !(held && beside(end))) {
            if beside(end) {
                return;
            }
            // Stay out for the next obstacle in line.
            self.work.tests += scratch.sweep(&self.space, &d.course, &sweep);
            let next = scratch
                .found
                .iter()
                .find(|a| !matches!(a.owner, Owner::Gate(_)) && a.left + half < 4.0)
                .filter(|a| self.stands(i, a.owner))
                .copied();
            let d = &mut self.drivers[i];
            match next {
                Some(a) => {
                    d.passing = Some(d.x + a.gap + a.depth + 1.0);
                    d.wanted_aside = a.left + half + 0.6;
                }
                None => {
                    // A rider may still be beside.
                    let (p, t) = d.course.at(d.x - length / 2.0);
                    let lane = Rect {
                        center: p.truncate() + t.perp() * d.base,
                        axis: t,
                        half: DVec2::new(length / 2.0 + 3.0, half),
                    };
                    if (d.aside - d.base).abs() > 1.0
                        && self.space.blocked(&lane, p.z, 0.0, Some(me))
                    {
                        d.passing = Some(d.x + 3.0);
                    } else {
                        d.passing = None;
                        d.returns = true;
                        d.wanted_aside = d.base;
                    }
                }
            }
            return;
        }
        // Riders of bikes and scooters are passed on the move.
        let rider = match d.cause {
            Cause::Behind(Owner::Vehicle(j)) => {
                d.lead < 22.0
                    && !v.kind.small()
                    && self
                        .vehicles
                        .get(j as usize)
                        .is_some_and(|o| o.kind.small())
            }
            _ => false,
        };
        // A bus keeps to the route, and goes around closed lanes.
        let works = d.cause == Cause::Behind(Owner::Fixed)
            && matches!(d.role, Role::Bus(_))
            && d.lead < 38.0;
        let near = if matches!(d.role, Role::Bus(_)) {
            14.0
        } else {
            9.0
        };
        if !rider && !works && (d.still < 1.5 || d.lead > near)
            || !(self.ticks + i as u64).is_multiple_of(5)
        {
            return;
        }
        if rider || works {
            sweep.look = if works { 40.0 } else { 24.0 };
        }
        if v.doors > 0.0 || !matches!(v.activity, Activity::Driving | Activity::Responding) {
            return;
        }
        sweep.aside = (d.aside, d.wanted_aside);
        self.work.tests += scratch.sweep(&self.space, &d.course, &sweep);
        let Some(first) = scratch
            .found
            .iter()
            .find(|a| !matches!(a.owner, Owner::Gate(_)))
            .copied()
        else {
            return;
        };
        let ride = if rider { 25.0 } else { 0.0 };
        let end = d.x + first.gap + first.depth + ride;
        let crosses = d
            .gate
            .as_ref()
            .is_some_and(|g| g.control != Control::None && g.enter < end + 4.0 && g.exit > d.x)
            && d.still < 8.0;
        // A bus lines up for a stop.
        if let Role::Bus(run) = &d.role
            && run.stops_within(&d.course, d.x, first.gap + first.depth + length)
        {
            return;
        }
        // A bus which boards starts again soon, and may keep a bus beside from
        // coming back out of the lane of oncoming traffic.
        if let (Role::Bus(_), Owner::Vehicle(j)) = (&d.role, first.owner)
            && matches!(self.drivers[j as usize].role, Role::Bus(_))
            && self.vehicles[j as usize].activity == Activity::Boarding
            && d.still < 45.0
            && let Some(road) = d.course.limit(d.x).1
            && let Some(street) = self.streets.street(road)
            && street.lanes.len() < 2
        {
            return;
        }
        // Buses which wait for trips from the same stop form one line.
        if let Owner::Vehicle(j) = first.owner
            && let Some(stop) = self.awaits(i)
            && self.awaits(j as usize) == Some(stop)
        {
            return;
        }
        // Where opposing lanes overlap, both keep farther right.
        let oncoming = matches!(first.owner, Owner::Vehicle(_) | Owner::Player)
            && first.facing < -0.7
            && d.still > 2.0;
        if !oncoming && (crosses || !self.stands(i, first.owner)) {
            return;
        }
        let reach = if oncoming {
            first.gap + first.depth + 2.0
        } else {
            first.gap + first.depth + length + 6.0 + ride
        };
        // On the move, stay within a straight stretch.
        if rider && d.course.lane(d.x).is_none_or(|l| l.2 < reach) {
            return;
        }
        // From a standstill, going around takes some seven seconds.
        sweep.look = reach + (7.0 * d.course.limit(d.x).0).max(60.0);
        let still = d.still;
        for aside in [first.left + half + 0.6, first.right - half - 0.4] {
            let d = &self.drivers[i];
            // Drivers keep more room to the player's bus, see [`Scratch::sweep`].
            let close = oncoming && first.owner != Owner::Player;
            let aside = if close { aside + 0.5 } else { aside };
            // After a while, drivers take a wide way around.
            let widest = if still > 30.0 { 5.6 } else { 4.4 };
            if !(-1.8..widest).contains(&aside) || oncoming && aside > d.aside {
                continue;
            }
            sweep.aside = (aside, aside);
            let d = &self.drivers[i];
            self.work.tests += scratch.sweep(&self.space, &d.course, &sweep);
            // An oncoming driver who stopped for someone else goes on soon.
            // When nobody moves for long, the way around may be all there is.
            let meets = |a: &Ahead| {
                let drives = |j: u32| self.vehicles[j as usize].activity == Activity::Driving;
                a.facing < -0.7 && still < 45.0 && matches!(a.owner, Owner::Vehicle(j) if drives(j))
            };
            let blocked = scratch.found.iter().any(|a| {
                a.owner != first.owner && (a.gap < reach || a.speed < -1.0 || !oncoming && meets(a))
            });
            // Someone may come up from behind in the next lane.
            let (p, t) = d.course.at(d.x - length / 2.0 - 8.0);
            let edge = half.copysign(aside - d.aside);
            let (from, to) = (d.aside + edge, aside + edge);
            let beside = Rect {
                center: p.truncate() + t.perp() * (from + to) / 2.0,
                axis: t,
                half: DVec2::new(length / 2.0 + 12.0, (to - from).abs() / 2.0),
            };
            if blocked || self.space.blocked(&beside, p.z, 0.0, Some(me)) {
                continue;
            }
            let d = &mut self.drivers[i];
            d.passing = Some(end + 1.0);
            d.wanted_aside = aside;
            return;
        }
    }

    /// Finds a way past everyone for a vehicle with lights and siren.
    fn squeeze_by(&mut self, i: usize, scratch: &mut Scratch) {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        if !(self.ticks + i as u64).is_multiple_of(3) {
            return;
        }
        let length = v.length();
        let mut best = (f64::INFINITY, d.base);
        for k in 0..12 {
            // From the usual place outward, first to the left.  Others pull
            // over to the right.
            let aside = d.base
                + if k < 10 {
                    0.8 * k as f64
                } else {
                    -0.7 * (k - 9) as f64
                };
            let sweep = Sweep {
                x: d.x,
                aside: (d.aside, aside),
                swing: SWING,
                half: v.sections[0].width / 2.0 + 0.2,
                look: 60.0,
                speed: v.speed,
                length,
                me: Owner::Vehicle(i as u32),
            };
            self.work.tests += scratch.sweep(&self.space, &d.course, &sweep);
            let slow = (v.speed * 0.7).max(4.0);
            let first = scratch.found.iter().find(|a| {
                let gate = matches!(a.owner, Owner::Gate(_) | Owner::Walker(_));
                // Oncoming traffic stops, too, but takes a while.
                !gate && a.speed < slow && (a.facing > -0.7 || a.gap < 30.0)
            });
            let gap = first.map_or(60.0, |a| a.gap);
            let cost = (60.0 - gap) + 0.8 * (aside - d.base).abs() + 0.5 * (aside - d.aside).abs();
            if cost < best.0 {
                best = (cost, aside);
            }
        }
        let d = &mut self.drivers[i];
        d.wanted_aside = best.1;
        d.passing = (best.1 != d.base).then_some(d.x + 20.0);
    }

    /// Lets go of the horn, or uses the horn.
    fn use_horn(&mut self, i: usize) {
        let time = self.time;
        let honks = self.honks(i);
        let short = self.vehicles[i].acceleration > -2.0;
        let (v, d) = (&mut self.vehicles[i], &mut self.drivers[i]);
        v.horn = time - d.honked < if short { 0.45 } else { 1.0 };
        if honks {
            d.honked = time;
            v.horn = true;
            self.events.push(Event::Horn { vehicle: v.id });
        }
    }

    fn extend(&mut self, i: usize) {
        let d = &mut self.drivers[i];
        d.course.trim(d.x - 45.0);
        d.course.prepare(&mut self.streets, d.x);
        for _ in 0..12 {
            if d.course.end() > d.x + 170.0 {
                break;
            }
            let choice = Choice {
                roll: d.rng.random(),
                bus: matches!(d.role, Role::Bus(_)),
                crowds: &self.flow.crowds,
                shut: &self.flow.shut,
                kind: self.vehicles[i].kind,
            };
            match d.course.extend(&mut self.streets, &choice) {
                Extension::Added => {}
                Extension::End => {
                    if matches!(d.role, Role::Car) && d.course.end() - d.x < 6.0 {
                        d.leaving = true;
                    }
                    break;
                }
            }
        }
    }

    /// Whether the driver of vehicle `i` and someone else block each other.
    fn deadlocked(&self, i: usize) -> bool {
        let d = &self.drivers[i];
        match d.cause {
            Cause::Behind(Owner::Vehicle(j)) => {
                let other = self.drivers.get(j as usize);
                d.lead < 3.5
                    && other.is_some_and(|o| o.cause == Cause::Behind(Owner::Vehicle(i as u32)))
            }
            Cause::Behind(Owner::Player) => d.lead < 3.5 && self.blocks_player(i),
            Cause::Touching => true,
            _ => false,
        }
    }

    /// Meters to where a bus waits while the player comes the other way around
    /// a bend which is too tight for both.
    fn leaves_bend(&self, i: usize) -> Option<f64> {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let (course, p) = (self.player_course.as_ref()?, self.player.as_ref()?);
        let apart = p.position.distance(v.front());
        if v.kind != Kind::Bus || apart > 90.0 || self.player_waits > 4.0 {
            return None;
        }
        let (bend, _) = d.course.bends(d.x, 45.0).find(|b| b.1 < TIGHT)?;
        let stop = bend - 5.0;
        // Too late to leave the bend to the player.
        if stop < v.speed * v.speed / 5.0 {
            return None;
        }
        let (at, way) = d.course.at(d.x + bend);
        let clears = -p.length() - 4.0;
        let comes = (0..).map(|k| clears + 3.0 * k as f64);
        let mut comes = comes.take_while(|s| *s < 45.0);
        let meets = comes.any(|s| {
            let (q, t) = course.at(self.player_x + s);
            q.distance(at) < 5.5 && t.dot(way) < -0.5
        });
        meets.then_some(stop)
    }

    /// Whether vehicle `i` stands in the way of the player's waiting vehicle,
    /// e.g., in a turn which needs all of a narrow street.
    fn blocks_player(&self, i: usize) -> bool {
        let Some(p) = self.player.as_ref() else {
            return false;
        };
        let Some(s) = p.sections.first() else {
            return false;
        };
        if p.speed > 0.5 || p.doors_open {
            return false;
        }
        let v = &self.vehicles[i];
        s.axis.dot(v.heading()) < 0.3
            || self.player_waits_for() == Some(i)
            || v.sections.iter().any(|b| {
                let b = b.rect();
                let r = b.center - p.position.truncate();
                let (along, side) = (r.dot(s.axis), s.axis.perp_dot(r).abs());
                (-1.0..14.0).contains(&(along + b.reach(s.axis)))
                    && side < s.half.y + b.reach(s.axis.perp()) + 0.6
            })
    }

    /// Whether the player's bus is close to the front of vehicle `i`.
    fn beside_player(&self, i: usize) -> bool {
        const NEAR: f64 = 7.0;
        let front = self.vehicles[i].front();
        self.player.as_ref().is_some_and(|p| {
            let level = (p.position.z - front.z).abs() < crate::space::LEVEL;
            level
                && p.sections
                    .iter()
                    .any(|s| s.contains(front.truncate(), NEAR))
        })
    }

    /// Whoever stands behind a vehicle which has to back up does so first.
    fn ask_for_room(&mut self, i: usize) {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let wants = d.still > 3.0 && self.deadlocked(i) || self.time - d.asked < 1.0;
        if !wants || !(self.ticks + i as u64).is_multiple_of(5) {
            return;
        }
        let rear = v.sections.last().expect("every vehicle has a section");
        let (tail, axis) = (rear.rect(), v.heading());
        let tail = tail.center - tail.axis * tail.half.x;
        let time = self.time;
        for (o, d) in self.vehicles.iter().zip(&mut self.drivers) {
            let r = tail - o.front().truncate();
            let (gap, side) = (r.dot(axis), axis.perp_dot(r));
            if (-0.5..4.5).contains(&gap) && side.abs() < 1.5 && o.heading().dot(axis) > 0.7 {
                d.asked = time;
            }
        }
    }

    /// Backs up a little, so that someone else gets through.  Returns whether
    /// the vehicle still does.
    fn back_up(&mut self, i: usize, world: &World) -> bool {
        let d = &self.drivers[i];
        let patience = match self.vehicles[i].kind {
            _ if d.cause == Cause::Behind(Owner::Player) => 3.0,
            Kind::Bus | Kind::OtherBus | Kind::Semi => 40.0,
            _ => 12.0,
        };
        let pinned = self.vehicles[i].activity == Activity::Responding
            && d.still > 2.0
            && d.lead < 3.0
            && matches!(d.cause, Cause::Behind(_) | Cause::Touching);
        let asked = self.time - d.asked < 1.0 && d.still > 1.0 || pinned;
        let player = d.cause == Cause::Behind(Owner::Player);
        if d.backing <= 0.0
            && (asked || d.still > patience && self.deadlocked(i))
            && self.drivers[i].rng.random_bool(0.03)
        {
            let d = &mut self.drivers[i];
            d.backing = 3.5;
            if player {
                d.makes_room = self.time + 35.0;
            }
        }
        self.ask_for_room(i);
        let (v, d) = (&mut self.vehicles[i], &mut self.drivers[i]);
        if d.backing <= 0.0 {
            return false;
        }
        let step = 0.9 * DT;
        let last = v.sections.last().expect("every vehicle has a section");
        let body = last.rect();
        let behind = Rect {
            center: body.center - body.axis * (body.half.x + 0.6),
            axis: body.axis,
            half: DVec2::new(0.5, body.half.y),
        };
        let me = Some(Owner::Vehicle(i as u32));
        let z = last.pose.position.z;
        d.backing -= step;
        if d.x < step || self.space.blocked(&behind, z, 0.0, me) {
            d.backing = 0.0;
        }
        if d.backing <= 0.0 {
            let rush = v.activity == Activity::Responding;
            d.waits = self.time + if rush { 0.0 } else { 8.0 };
            return false;
        }
        let deep = |v: &Vehicle| {
            let rects = v.sections.iter().map(|s| (s.rect(), s.pose.position.z));
            let hits =
                rects.filter_map(|(r, z)| self.space.deepest(&r, z, Owner::Vehicle(i as u32)));
            hits.map(|h| h.0).fold(0.0, f64::max)
        };
        let before = deep(v);
        let old: Vec<Pose> = v.sections.iter().map(|s| s.pose).collect();
        let (p, t) = d.course.at(d.x - step - v.steered());
        place(v, p + (t.perp() * d.aside).extend(0.0), self.focus, world);
        if deep(v) > before + 0.02 {
            for (s, old) in v.sections.iter_mut().zip(old) {
                s.pose = old;
            }
            d.backing = 0.0;
            return false;
        }
        d.x -= step;
        v.speed = 0.0;
        let dark = self.weather.dark();
        v.show(d, dark, self.time);
        true
    }

    /// Moves one vehicle, and poses its sections.
    fn advance(&mut self, i: usize, m: &Motion, world: &World) {
        let time = self.time;
        // Whoever serves a stop or lays over is in no jam.
        let serves = self.serves(i);
        let d = &mut self.drivers[i];
        if serves || (d.x - d.spot.0).abs() > 6.0 {
            d.spot = (d.x, time);
        }
        self.use_horn(i);
        if self.back_up(i, world) {
            return;
        }
        if let Some((other, pace)) = m.hit
            && self.vehicles[i].speed * DT > m.room
            && self.vehicles[i].speed - pace.max(0.0) > 1.5
            && matches!(other, Owner::Vehicle(_) | Owner::Player | Owner::Fixed)
        {
            let speed = self.vehicles[i].speed - pace.max(0.0);
            // A driver who watches a dry road stops in time.
            let blind = self.time < self.drivers[i].glance + 1.5;
            if blind || self.weather.grip() < 4.0 && self.slides(i) {
                self.crash(i, other, speed);
            }
        }
        let grip = self.weather.grip();
        let dark = self.weather.dark();
        let (v, d) = (&mut self.vehicles[i], &mut self.drivers[i]);
        let before = v.speed;
        // Comfortable changes, except when something is close.
        let jerk = if m.accel < -3.0 { 12.0 } else { 2.5 };
        let accel = v.acceleration + (m.accel - v.acceleration).clamp(-jerk * DT * 2.0, jerk * DT);
        let accel = if m.accel < -2.0 {
            accel.min(m.accel)
        } else {
            accel
        };
        v.speed = (before + accel.max(-grip) * DT).max(0.0);
        let mut dx = (before + v.speed) / 2.0 * DT;
        if dx > m.room {
            dx = m.room.max(0.0);
            v.speed = v.speed.min(dx / DT);
        }
        if v.speed < 0.02 && accel <= 0.0 {
            v.speed = 0.0;
        }
        v.acceleration = (v.speed - before) / DT;
        d.motion = Some(*m);
        d.lead = m.lead;
        d.looked = m.looked.or(d.looked);
        d.cause = m.cause;
        d.beyond = m.beyond;
        d.x += dx;
        v.odometer += dx;
        if v.kind.small()
            && let Some((street, lane, _)) = d.course.lane(d.x)
            && lane + 1 == street.lanes.len()
        {
            d.base = street.ride;
        }
        // Whoever has just scraped along another keeps the distance for a while.
        if d.passing.is_none() && !d.yields && v.speed > 0.8 && d.squeeze <= 0.0 {
            d.wanted_aside = d.base;
        }
        let error = d.wanted_aside - d.aside;
        let time = self.time;
        let slide = if d.passing.is_some() || d.returns {
            // Close behind the obstacle, the driver works the wheel hard.
            let hard = d.passing.is_some() && m.lead < 5.0;
            (SWING * v.speed).clamp(if hard { 0.4 } else { 0.0 }, 1.8)
        } else {
            drift(v.speed) * v.speed
        } * DT;
        let side = (error * DT * 1.6).clamp(-slide, slide);
        // Nobody moves over into the player, who may not see it coming.
        let crowds = self.player.as_ref().is_some_and(|p| {
            let left = v.heading().perp() * side.signum();
            p.sections.iter().any(|o| {
                v.sections.iter().any(|s| {
                    let mut r = s.rect();
                    r.half += DVec2::splat(0.45);
                    (o.center - r.center).dot(left) > 0.5
                        && (p.position.z - s.pose.position.z).abs() < 3.0
                        && r.overlap(o) > 0.0
                })
            })
        });
        // Whoever has moved aside waits for room before moving back.
        let me = Owner::Vehicle(i as u32);
        let beside = |s: &Section| {
            let r = s.rect();
            let strip = Rect {
                center: r.center + r.axis.perp() * (r.half.y + 0.1) * side.signum(),
                half: DVec2::new(r.half.x, 0.1),
                ..r
            };
            self.space.blocked(&strip, s.pose.position.z, 0.0, Some(me))
        };
        let back = d.passing.is_none() && side.abs() > 1e-4 && (d.aside - d.base) * side < 0.0;
        if !crowds && !(back && v.sections.iter().any(beside)) {
            d.aside += side;
        }
        d.returns &= d.passing.is_none() && d.aside - d.base > 0.3;
        let stood = d.still + DT;
        // Assumed: sixty hours of driving hold one long look away, so that an
        // operator seldom meets a crash.
        let odds = DT / 216_000.0 * self.config.mistakes;
        if d.temper.careless && v.speed > 4.0 && d.rng.random::<f64>() < odds {
            d.glance = self.time + d.rng.random_range(1.5..3.5);
        }
        d.still = if v.speed < 0.1 { stood } else { 0.0 };
        let free = match m.cause {
            Cause::Junction(_, rank) => rank > Rank::RightOnRed,
            Cause::Full(_) | Cause::LetIn => true,
            _ => false,
        };
        if m.cause == Cause::LetIn {
            d.favor += DT;
        } else if v.speed > 2.0 {
            d.favor = 0.0;
        }
        // Drivers who block each other inside an intersection take turns.
        let inside = d.gate.as_ref().is_some_and(|g| g.enter - d.x < -1.0);
        if inside && d.still > 12.0 && self.ticks / 40 % 8 == v.id.0 as u64 % 8 {
            d.pushes = time + 4.0;
        }
        d.balk = if free && v.speed < 0.1 {
            d.balk + DT
        } else {
            0.0
        };
        if d.still > 1.0 && !(self.ticks + v.id.0 as u64).is_multiple_of(16) {
            v.show(d, dark, time);
            return;
        }
        let at = |x: f64| {
            let (p, t) = d.course.at(x);
            (p + (t.perp() * d.aside).extend(0.0), t)
        };
        let (_, course) = at(d.x);
        let (axle, _) = at(d.x - v.steered());
        let old: Vec<Pose> = v.sections.iter().map(|s| s.pose).collect();
        let from = v.front().truncate();
        let depth = |v: &Vehicle| {
            v.sections
                .iter()
                .filter_map(|s| self.space.deepest(&s.rect(), s.pose.position.z, me))
                .max_by(|a, b| a.0.total_cmp(&b.0))
        };
        d.squeeze = (d.squeeze - DT).max(0.0);
        let touching = depth(v).map_or(0.0, |t| t.0);
        place(v, axle, self.focus, world);
        // The rear cuts corners, so the path ahead does not show everything.
        for _ in 0..2 {
            if !swing_out(v, course, &self.space, me) {
                break;
            }
        }
        // Where lanes come close, drivers on the move steer apart and go on,
        // but not so sharply that the vehicle ends up askew.
        let step = (0.07 * dx).min(0.05);
        let bump = |v: &Vehicle, d: &Driver| {
            depth(v).filter(|t| t.0 > 0.02 + (d.squeeze * 0.02).min(0.2) && t.0 > touching - 1e-4)
        };
        // At walking pace, everyone stops for the player instead.
        let least = |other: Owner| if other == Owner::Player { 3.0 } else { 0.5 };
        let mut hit = bump(v, d);
        let was = d.aside;
        for k in 1..=3 {
            let Some((_, center, _)) = hit.filter(|h| v.speed > least(h.2)) else {
                break;
            };
            let away = (v.front().truncate() - center).dot(v.heading().perp());
            d.aside = (was + (step * k as f64).copysign(away)).clamp(-2.0, 4.8);
            for (s, old) in v.sections.iter_mut().zip(&old) {
                s.pose = *old;
            }
            let (p, t) = d.course.at(d.x - v.steered());
            place(v, p + (t.perp() * d.aside).extend(0.0), self.focus, world);
            hit = bump(v, d);
            if hit.is_none() {
                d.wanted_aside = d.aside;
                d.squeeze = d.squeeze.max(0.5);
            }
        }
        // Of two who drive side by side, whoever is ahead goes on, and the
        // other falls back.
        let beside = hit.and_then(|(_, _, other)| {
            let o = self.space.bodies.iter().find(|b| b.owner == other)?;
            let (way, nose) = (v.heading(), o.rect.center + o.rect.axis * o.rect.half.x);
            let pace = o.velocity.dot(way);
            let ahead = (from - nose).dot(way) > 0.0;
            // To stop short in front of the bus would be worse than to pass.
            let leaves = ahead && v.speed > pace && way.dot(o.rect.axis) > 0.7;
            (v.speed.min(pace) > 3.0 && (other != Owner::Player || leaves)).then_some((ahead, pace))
        });
        if beside.is_some_and(|b| b.0) {
            d.squeeze += 2.0 * DT;
        } else if let Some((deep, center, _)) = hit {
            d.squeeze += 2.0 * DT;
            d.cause = Cause::Touching;
            if v.speed > 3.0 && (deep < 0.3 || beside.is_some()) {
                // Scrapes along, and brakes.
                v.acceleration = -5.0;
                v.speed -= 5.0 * DT;
                if let Some((_, pace)) = beside.filter(|_| deep >= 0.3) {
                    v.speed = v.speed.min(pace);
                }
                d.wanted_aside = d.aside;
            } else {
                d.aside = was;
                for (s, old) in v.sections.iter_mut().zip(old) {
                    s.pose = old;
                }
                d.x -= dx;
                v.odometer -= dx;
                v.speed = 0.0;
                v.acceleration = 0.0;
                d.still = stood;
                let away = (v.front().truncate() - center).dot(v.heading().perp());
                let side = 0.05f64.copysign(away);
                d.wanted_aside = (d.wanted_aside + side).clamp(-2.0, 4.8);
                d.aside = (d.aside + side).clamp(-2.0, 4.8);
            }
        }
        v.show(d, dark, time);
    }

    /// Takes vehicles which can never move again away, at best out of the
    /// player's sight.
    fn break_jams(&mut self) {
        if !self.ticks.is_multiple_of(20) {
            return;
        }
        let mut worst: Option<(f64, usize)> = None;
        for i in 0..self.vehicles.len() {
            if self.stay(i) < 40.0 || self.drivers[i].leaving {
                continue;
            }
            // Whoever misses two greens at the head of a queue has no way
            // through, e.g., where another queue stands across.
            let first = match self.drivers[i].cause {
                Cause::Junction(..) => true,
                Cause::Full(_) => !matches!(
                    self.drivers[i].beyond,
                    Some(Owner::Vehicle(j)) if self.serves(j as usize)
                ),
                _ => false,
            };
            let lost = first && self.stay(i) > 200.0;
            let Some(k) = self.culprit(i).or(lost.then_some(i)) else {
                continue;
            };
            let over = self.stay(k) - self.jam_limit(k);
            if over > 0.0 && !self.drivers[k].leaving && worst.is_none_or(|w| over > w.0) {
                worst = Some((over, k));
            }
        }
        let Some((_, k)) = worst else { return };
        self.take_away(k);
    }

    /// Seconds which a vehicle in a jam may stand before being taken away:
    /// longer in the player's sight.
    pub(crate) fn jam_limit(&self, k: usize) -> f64 {
        let seen = self.player.as_ref().is_some_and(|p| {
            p.sections.first().is_some_and(|s| {
                let r = self.vehicles[k].front().truncate() - p.position.truncate();
                r.length() < if r.dot(s.axis) > 0.0 { 90.0 } else { 40.0 }
            })
        });
        if seen { 90.0 } else { 40.0 }
    }

    /// Whether a vehicle in the way of a train may go: crews and wrecks stay,
    /// and nobody sees a parked car vanish.  `stay` has no time for a parked
    /// car, which therefore goes at once.
    pub(crate) fn may_tow(&self, k: usize) -> bool {
        const SEEN: f64 = 95.0;
        let away = (self.vehicles[k].front() - self.focus).truncate().length();
        match self.drivers[k].role {
            Role::Car | Role::Bus(_) => true,
            Role::Idle { until, .. } => until.is_finite() && away > SEEN,
            _ => false,
        }
    }

    /// Takes away a vehicle which has no way out of a jam.
    pub(crate) fn take_away(&mut self, k: usize) {
        self.work.jams += 1;
        let v = &self.vehicles[k];
        let (at, id) = (v.front().truncate(), v.id);
        let (away, ahead) = self
            .player
            .as_ref()
            .and_then(|p| {
                let r = at - p.position.truncate();
                Some((r.length(), r.dot(p.sections.first()?.axis) > 0.0))
            })
            .unwrap_or((f64::INFINITY, false));
        tracing::debug!(
            "took {:?} {} away after {:.0} s, {away:.0} m {} the player, at {:.5?}: {}",
            v.kind,
            id.0,
            self.stay(k),
            if ahead { "ahead of" } else { "behind" },
            rtd_core::geo::unproject(at),
            self.explain(id).unwrap_or_default().trim(),
        );
        if matches!(self.drivers[k].role, Role::Bus(_)) {
            self.vanish(k);
        } else {
            self.drivers[k].leaving = true;
        }
    }

    /// Whether a vehicle stands at a stop or lays over.
    fn serves(&self, i: usize) -> bool {
        let activity = self.vehicles.get(i).map(|v| v.activity);
        matches!(activity, Some(Activity::Boarding | Activity::Layover))
    }

    /// Seconds since a vehicle last went anywhere, or served a stop.
    pub(crate) fn stay(&self, i: usize) -> f64 {
        if self.vehicles[i].speed > 1.0 {
            0.0
        } else {
            self.time - self.drivers[i].spot.1
        }
    }

    /// Follows the queue in which a vehicle stands to a vehicle which has no
    /// way out, if any.
    fn culprit(&self, i: usize) -> Option<usize> {
        let mut chain = vec![i];
        loop {
            let k = *chain.last()?;
            let (d, stay) = (&self.drivers[k], self.stay(k));
            if matches!(d.role, Role::Train(_) | Role::Idle { .. }) || stay < 20.0 {
                return None;
            }
            let behind = match d.cause {
                Cause::Touching | Cause::LaneEnd => return Some(k),
                Cause::Courtesy if stay > 60.0 => return Some(k),
                Cause::Behind(Owner::Walker(_) | Owner::Fixed) if stay > 120.0 => return Some(k),
                Cause::Behind(o) => Some(o),
                Cause::Full(_) => d.beyond,
                Cause::Junction(..) => d.gate.as_ref().and_then(|g| {
                    let mut all = self.barring(k, g).map(|c| c.owner);
                    all.find(|o| match o {
                        Owner::Vehicle(j) => self.stay(*j as usize) > 20.0,
                        _ => true,
                    })
                }),
                _ => None,
            }?;
            let j = match behind {
                Owner::Vehicle(j) => j as usize,
                Owner::Player => {
                    if self.blocks_player(k) {
                        return Some(k);
                    }
                    self.player_waits_for()?
                }
                _ => return None,
            };
            if let Some(at) = chain.iter().position(|c| *c == j) {
                // They wait for each other in a circle.
                let bus = |c: usize| matches!(self.drivers[c].role, Role::Bus(_));
                let gap = |c: usize| self.vehicles[c].front().distance(self.focus);
                return chain[at..]
                    .iter()
                    .copied()
                    .max_by(|&a, &b| bus(b).cmp(&bus(a)).then(gap(a).total_cmp(&gap(b))));
            }
            let o = self.vehicles.get(j)?;
            let waits = matches!(o.activity, Activity::Parked | Activity::Disabled);
            if waits && self.stay(j) > 60.0 {
                let bus = matches!(d.role, Role::Bus(_));
                return (!bus || stay > 180.0).then_some(k);
            }
            chain.push(j);
        }
    }

    /// The vehicle ahead for which the player's bus stands still, if any.
    fn player_waits_for(&self) -> Option<usize> {
        let p = self.player.as_ref()?;
        let lead = self.lead().filter(|l| l.distance < 14.0)?;
        if p.speed > 0.5 || p.doors_open {
            return None;
        }
        self.vehicles
            .iter()
            .position(|v| Some(v.id) == lead.vehicle)
    }

    fn retire(&mut self) {
        for (v, d) in self.vehicles.iter_mut().zip(&self.drivers) {
            if matches!(d.role, Role::Idle { .. }) {
                let step = if d.leaving { -DT } else { DT };
                v.presence = (v.presence + step / 1.5).min(1.0);
            }
        }
        self.break_jams();
        let mut i = 0;
        while i < self.vehicles.len() {
            if self.vehicles[i].presence <= 0.0 && self.drivers[i].leaving {
                self.vehicles.swap_remove(i);
                self.drivers.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }
}

impl Vehicle {
    fn shine(&mut self, dark: bool) {
        self.lights.head = dark || self.kind == Kind::Motorcycle || self.kind == Kind::Bus;
        self.lights.interior = dark && matches!(self.kind, Kind::Bus | Kind::OtherBus);
    }

    /// Sets lights and signals, and fades in or out.
    fn show(&mut self, d: &mut Driver, dark: bool, time: f64) {
        self.shine(dark);
        self.lights.brake =
            self.acceleration < -0.6 || self.speed < 0.1 && self.activity == Activity::Driving;
        // Waiting at an intersection's line starts the driver's turn.
        match &d.gate {
            Some(g) => {
                let ahead = g.enter - d.x;
                if d.waiting.is_some_and(|w| w.0 != g.hub.ix) {
                    d.waiting = None;
                }
                if d.waiting.is_none()
                    && ahead > -0.5
                    && ahead < 3.5 + d.setback
                    && self.speed < 0.3
                {
                    d.waiting = Some((g.hub.ix, time));
                }
                let soon = ahead < 15.0 + self.speed * 3.5;
                d.signal = match g.turn {
                    Turn::Left | Turn::UTurn if soon => Turning::Left,
                    Turn::Right if soon => Turning::Right,
                    _ => Turning::Straight,
                };
            }
            None => {
                d.waiting = None;
                d.signal = Turning::Straight;
            }
        }
        let changes = d.trapped || time - d.changed < 3.0;
        if d.signal == Turning::Straight && changes && !d.temper.careless {
            d.signal = d.veer;
        }
        if d.passing.is_some() && d.wanted_aside - d.aside > 0.6 {
            d.signal = Turning::Left;
        }
        if let Role::Bus(run) = &d.role
            && let Some(side) = run.signal(d.x)
        {
            d.signal = side;
        }
        if let Role::Bus(run) = &d.role {
            self.lights.hazard = run.strip.is_some() && !run.leaves || d.trouble.is_some();
        }
        self.lights.turning = d.signal;
        self.presence = if d.leaving {
            self.presence - DT / 1.5
        } else {
            (self.presence + DT / 1.5).min(1.0)
        };
    }
}

/// A slow vehicle which signals to change lanes, e.g., to leave a stop.
struct Merging {
    toward: Turning,
    front: DVec2,
    axis: DVec2,
    length: f64,
    speed: f64,
    /// Share of drivers who let the vehicle in.
    share: f64,
}

/// One step's decision.
#[derive(Clone, Copy)]
struct Motion {
    accel: f64,
    /// Most meters to move in this step.
    room: f64,
    lead: f64,
    looked: Option<u32>,
    cause: Cause,
    /// Who limits `room`, and their speed.
    hit: Option<(Owner, f64)>,
    beyond: Option<Owner>,
}

/// Meters of radius below which buses cannot pass each other in a bend.
const TIGHT: f64 = 18.0;

/// Meters beyond an intersection within which a queue may reach back.
const BLOCK: f64 = 90.0;

/// Meters before a street without a sign or a signal at which drivers look for
/// room.
const JOIN: f64 = 40.0;

/// Someone about to enter a street without a sign or a signal.
struct Joiner<'a> {
    owner: Owner,
    course: &'a Course,
    x: f64,
    speed: f64,
    front: DVec3,
    half: DVec2,
    /// Has waited long enough to accept a small gap.
    bold: bool,
}

/// What holds a vehicle back the most.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Cause {
    #[default]
    Road,
    Behind(Owner),
    Crossing,
    Duty,
    Junction(JunctionIx, Rank),
    /// Traffic stands beyond the intersection.
    Full(JunctionIx),
    LaneEnd,
    /// Lets a bus in.
    Courtesy,
    /// Lets someone in from a side street.
    LetIn,
    /// Waits to enter a street without a sign or a signal.
    Joining,
    Touching,
}

/// What a vehicle's job asks for, apart from traffic.
#[derive(Clone, Copy)]
pub(crate) struct Goal {
    /// Stop this many meters ahead.
    pub stop: Option<f64>,
    /// Multiplies the usual speed.
    pub pace: f64,
    /// Most meters per second, whatever traffic does.
    pub top: Option<f64>,
    /// Most acceleration, to let a bus on the shoulder go first.
    pub hold: Option<f64>,
}

impl Default for Goal {
    fn default() -> Self {
        Self {
            stop: None,
            pace: 1.0,
            top: None,
            hold: None,
        }
    }
}

pub(crate) fn entries(
    hub: &Hub,
    streets: &mut Streets,
) -> Vec<Option<Arc<crate::streets::Street>>> {
    hub.arms
        .iter()
        .map(|a| streets.street(a.entry?.road))
        .collect()
}

pub(crate) fn hash(key: impl Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = rustc_hash::FxHasher::default();
    key.hash(&mut h);
    let x = h.finish();
    (x ^ (x >> 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// Turns sections which scrape against something away, as a careful driver
/// steers.  Returns whether any had to turn.
fn swing_out(v: &mut Vehicle, course: DVec2, space: &Space, me: Owner) -> bool {
    // Farther from the way ahead, the vehicle would stand across the lane.
    const MOST: f64 = 0.3;
    let (mut turned, mut ahead) = (false, course);
    let mut front = v.front();
    for s in &mut v.sections {
        s.pose.position = front.with_z(s.pose.position.z);
        let axis = DVec2::from_angle(s.pose.heading);
        if let Some((deep, center, _)) = space.deepest(&s.rect(), front.z, me)
            && deep > 0.0
        {
            let middle = front.truncate() - axis * (s.length / 2.0);
            // The front of the section stays where the driver steers.
            let behind = (center - middle).dot(axis) < s.length * 0.3;
            if behind && deep < 0.4 {
                let away = (middle - center).dot(axis.perp()).signum();
                let turn = (deep + 0.02).min(0.12) / (s.length * 0.6);
                // Turning the axis left moves the rear right.
                let heading = s.pose.heading - away * turn;
                let off = |heading: f64| angle(ahead, DVec2::from_angle(heading)).abs();
                if off(heading) < off(s.pose.heading).max(MOST) {
                    s.pose.heading = heading;
                    turned = true;
                }
            }
        }
        let axis = DVec2::from_angle(s.pose.heading);
        front -= (axis * s.length).extend(0.0);
        ahead = axis;
    }
    turned
}

/// Meters from the player within which wheels stand on the drawn ground.
const DETAIL: f64 = 220.0;

/// The drawn ground lies less than this far below the map's street, in meters.
const FALL: f64 = 3.0;

/// How far behind the front the axle which follows sits, as a share of a
/// section's length.
pub(crate) const AXLE: f64 = 0.78;

/// Moves the point of [`Vehicle::steered`] to `at`, and lets the rest of the
/// vehicle follow.
pub(crate) fn place(v: &mut Vehicle, at: DVec3, focus: DVec3, world: &World) {
    let close = at.distance_squared(focus) < DETAIL * DETAIL;
    let settle = |p: DVec3| {
        // Below a hole in a deck lies another street.
        if close
            && let Some(hit) = world.ground_within(p.truncate(), p.z, 1.5)
            && hit.z > p.z - FALL
        {
            return p.with_z(hit.z);
        }
        p
    };
    let (mut front, mut nose) = (at, v.steered());
    for s in &mut v.sections {
        let axle = s.length * AXLE;
        let old = s.pose.position.truncate() - DVec2::from_angle(s.pose.heading) * axle;
        let axis = (front.truncate() - old).normalize_or(DVec2::from_angle(s.pose.heading));
        front += (axis * std::mem::take(&mut nose)).extend(0.0);
        let rear = (front.truncate() - axis * axle).extend(s.pose.position.z);
        let (f, r) = (settle(front), settle(rear.with_z(front.z)));
        s.pose = Pose {
            position: f,
            heading: axis.to_angle(),
            pitch: ((f.z - r.z) / axle).clamp(-0.2, 0.2).atan(),
        };
        front = (front.truncate() - axis * s.length).extend(front.z);
    }
}
