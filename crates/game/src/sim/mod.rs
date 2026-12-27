//! One shift: the vehicle, the streets, the riders, the rules, and the rest
//! of the fleet, advanced in fixed steps.

mod ambulance;
pub mod autopilot;
pub mod cab;
pub mod cabin;
pub mod cost;
pub mod course;
pub mod duty;
pub mod enforcer;
pub mod foot;
mod impact;
pub mod leg;
pub mod pilot;
pub mod printer;
mod roadside;
pub mod shoulder;
pub mod street;
pub mod surface;
mod trouble;
pub mod turns;
pub mod written;
pub mod yard;
pub mod yield_light;

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use self::cost::{Costs, Part};
use self::turns::Step;

use anyhow::{Context, Result};
use glam::{DQuat, DVec2, DVec3};
use jiff::civil::Weekday;
use rtd_core::geo::TileId;
use rtd_core::ridership::Ridership;
use rtd_core::vehicle::{self, Controls, Gear, VehicleClass, VehicleSpec, VehicleState};
use rtd_core::world::{EdgeIx, LaneKind, RoadClass};
use rtd_core::{files, pack};
use rtd_ops::dispatch::{Message, Topic};
use rtd_ops::fares::FareEvent;
use rtd_ops::incidents::Incident;
use rtd_ops::input::{
    Action, Cabin, Collision, Crossing, Event, Glance, Observation, PlatformSide, RailAspect,
    RailScene, Ride, RiderEvent, RiderEventKind, RoadSurface, Room, StopScene, Struck,
    Surroundings, Traction,
};
use rtd_ops::output::{Notice, NoticeKind, Phase};
use rtd_ops::plan::{Planner, TripPlan};
use rtd_ops::storm::RoadState;
use rtd_ops::{Operations, Setup, StartAt};
use rtd_passengers as people;
use rtd_passengers::PassUpVerdict;
use rtd_passengers::{EventKind, Motion, VehicleId, VehicleInput};
use rtd_physics::collision::{Collider, Obstacles, Segment};
use rtd_physics::{Bus, Comfort, DT, RoadCondition, Train};
use rtd_schedule::curated::{RailPlatform, Side};
use rtd_schedule::directions::{Restroom, Routing, RoutingKind, WrittenTurn};
use rtd_schedule::{Day, Schedule, VehicleIx};
use rtd_traffic::Prop;
use rtd_world::surface::halls::indoors;
use rtd_world::surface::{Ground, Level};
use rtd_world::{Focus, Obstacle, ObstacleKind, TileEvent, Turn, World};

use crate::data::Catalog;
use crate::job::{Begin, Job};
use crate::sim::ambulance::Ambulance;
use crate::sim::autopilot::Autopilot;
use crate::sim::enforcer::Enforcer;
use crate::sim::foot::{Foot, Porter, Tip};
use crate::sim::leg::{Leg, LegKind, Line};
use crate::sim::pilot::{Bay, STRAIGHT};
use crate::sim::printer::Printer;
use crate::sim::shoulder::Shoulders;
use crate::sim::street::{Here, Street};
use crate::sim::surface::{Floor, Grip, Lift, Pad, Rails};
use crate::sim::yard::Yard;
use crate::weather;

/// Physics steps per tick of riders, operations, and other vehicles.
const TICK: u64 = 12;
pub const TICK_DT: f64 = DT * TICK as f64;
/// The player's vehicle, as riders know it.
pub const PLAYER: VehicleId = VehicleId(0);
/// Seconds past the scheduled time to wait for connecting vehicles.  One in
/// sight takes no longer to come in, and at a busy station the next one is
/// always in sight.
const CONNECTION: f64 = 90.0;
/// Tiles within this distance must load before the vehicle appears.
const SOLID: f64 = 150.0;
/// Meters between an express lane and the lane beside, up to which only paint
/// separates them, as on US 36.
const PAINTED: f64 = 2.5;
/// Reporting time before pull-out.
const REPORT_EARLY: f64 = 17.0 * 60.0;
/// Meters between the tires and the curb when the game sets a bus down.
const TIRE_GAP: f64 = 0.06;
/// Time at the first stop before departure, when the player skips ahead.  A
/// coach needs more, to load a line of customers' bags.
fn ready_early(spec: &VehicleSpec) -> f64 {
    if spec.luggage_doors.is_empty() {
        120.0
    } else {
        360.0
    }
}

/// Impact in m/s up to which a contact that others cause has no consequences.
const SCRAPE: f64 = 4.0;
/// Seconds after a contact that others cause in which the ride is not the
/// operator's doing.
const JOLT: f64 = 3.0;

pub fn is_rail(class: VehicleClass) -> bool {
    matches!(class, VehicleClass::LightRail | VehicleClass::CommuterRail)
}

pub enum Player {
    Bus(Box<Bus>),
    Train(Box<Train>),
}

impl Player {
    /// One state per bus or rail car, front first.
    pub fn states(&self) -> &[VehicleState] {
        match self {
            Self::Bus(b) => std::slice::from_ref(b.state()),
            Self::Train(t) => t.states(),
        }
    }

    pub fn lead(&self) -> &VehicleState {
        &self.states()[0]
    }

    pub fn speed(&self) -> f64 {
        f64::from(self.lead().speed)
    }

    pub fn length(&self, spec: &VehicleSpec) -> f64 {
        match self {
            Self::Bus(_) => f64::from(spec.length),
            Self::Train(t) => t.length(),
        }
    }

    /// Rigid parts to draw: sections of a bus, or cars of a train.
    pub fn poses(&self) -> Vec<(DVec3, DQuat)> {
        match self {
            Self::Bus(b) => (0..b.section_count()).map(|i| b.section_pose(i)).collect(),
            Self::Train(t) => t
                .states()
                .iter()
                .map(|s| (s.position, s.orientation))
                .collect(),
        }
    }
}

/// Multipliers from the settings.
#[derive(Clone, Copy, Debug)]
pub struct Realism {
    pub incidents: f32,
    pub ridership: f32,
    pub traffic: f32,
}

/// Meters from the course to what ends the room at one side.
#[derive(Clone, Copy, Debug)]
pub struct Ends {
    pub curb: f64,
    /// A wall, a pole, or a tree.
    pub solid: f64,
}

impl Ends {
    pub const OPEN: Self = Self {
        curb: f64::INFINITY,
        solid: f64::INFINITY,
    };

    pub fn nearest(self) -> f64 {
        self.curb.min(self.solid)
    }

    fn min(self, other: Self) -> Self {
        Self {
            curb: self.curb.min(other.curb),
            solid: self.solid.min(other.solid),
        }
    }
}

/// Words spoken near the operator.
#[derive(Clone, Debug)]
pub struct Said {
    pub time: f64,
    pub rider: people::RiderId,
    pub speech: people::Speech,
}

/// A place to appear, once the ground has loaded.
struct Arriving {
    /// Position of the front along the leg.
    dist: f64,
    since: std::time::Instant,
}

/// How far the player's vehicle is in the day's work.
#[derive(Clone, Copy)]
pub struct Progress {
    pub vehicle: VehicleIx,
    /// The current trip in the vehicle's trips, or the next one.
    pub trip: usize,
    /// Meters along the trip; negative before the start.
    pub dist: f64,
}

pub struct Sim {
    pub schedule: Arc<Schedule>,
    pub ridership: Option<Arc<Ridership>>,
    pub day: Arc<Day>,
    dir: PathBuf,
    pub job: Job,
    pub vehicle: VehicleIx,
    /// The first trip of the shift, in the vehicle's trips.
    first_trip: usize,
    pub spec: VehicleSpec,
    pub weather: weather::Day,

    pub time: f64,
    /// Motions which threw standing riders off balance.
    pub harsh: u32,
    /// When someone else last bumped into the vehicle.
    jolted: f64,
    ambulance: Option<Ambulance>,
    steps: u64,
    pub costs: Costs,
    /// The cars from front to rear.
    pub cabins: Vec<cabin::Cabin>,
    pub world: Option<World>,
    pub player: Player,
    /// Poses one step earlier.
    before: Vec<(DVec3, DQuat)>,
    pub controls: Controls,
    pub engine_on: bool,
    pub yield_light: yield_light::YieldLight,
    pub shoulders: Shoulders,
    /// The bus shoulder which the bus is on or beside.
    pub shoulder: Option<shoulder::Beside>,
    pub leg: Leg,
    /// The player's lane in the garage, when the lanes are known.
    pub yard: Option<Yard>,
    /// Every turn of the leg, in order.
    pub turns: Vec<Step>,
    /// Front of the vehicle along the leg.
    pub dist: f64,
    /// Meters left of the leg.
    pub aside: f64,
    pub ops: Operations,
    pub riders: people::World,
    /// The trip whose riders exist.
    riding: Option<usize>,
    pub street: Option<Street>,
    pub autopilot: Option<Box<Autopilot>>,
    /// The player gets on or off as a rider, so the computer waits.
    pub holds_doors: bool,
    pub foot: Option<Foot>,
    pub tips: Vec<Tip>,
    /// The reflectors which the operator set out.
    pub warnings: Vec<Prop>,
    /// Fleet number of each car.
    pub numbers: Vec<u32>,
    /// Loads bags for a player who would rather not.
    pub porter: Porter,
    pub automatic_bags: bool,
    pub printer: Printer,
    /// Prints tickets for a player who would rather not.
    pub automatic_tickets: bool,

    collider: Collider,
    obstacles: Obstacles,
    /// Cars near the bus which stand in the scenery alone.
    pub parked: Vec<Segment>,
    solids_at: f64,
    last_hit: f64,
    peak: Motion,
    events: Vec<Event>,
    pub around: Surroundings,
    /// The vehicle in the way.
    pub ahead: Option<street::Ahead>,
    turning: Option<f64>,
    /// Where the rear wheels are around a right turn, and how close they came
    /// to the curb.
    hook: Option<(f64, f32)>,
    /// Exit of the roundabout around which the bus drives.
    circling: Option<f64>,
    /// The next stop, and how many wait there while stopping is possible.
    awaited: Option<(usize, u16)>,
    lift: Lift,
    grip: Grip,
    leaves: f32,
    /// The state requires chains on this road.
    chain_law: bool,
    pub chains: bool,
    pub enforcer: Enforcer,
    /// A lesson pretends that a customer needs the bridge plate.
    pub plate_lesson: bool,
    arriving: Option<Arriving>,
    /// The curb of the training lot.
    pub pad: Option<Pad>,
    /// Where the game set the vehicle down.
    placed: DVec3,

    /// For the player, oldest first.  The screen takes the notices.
    pub notices: Vec<Notice>,
    pub said: Vec<Said>,
    /// What riders did in the last tick.
    pub heard: Vec<people::Event>,
    /// Whom the vehicle left at a stop in the last tick.
    pub left: Vec<people::PassUp>,
    /// The trip and the stop which the automatic voice named last.
    pub called: Option<(usize, usize)>,
}

impl Sim {
    pub fn new(
        catalog: &Catalog,
        world: Option<World>,
        job: Job,
        realism: Realism,
        autopilot: bool,
    ) -> Result<Self> {
        let schedule = catalog.schedule.clone();
        let day = Arc::new(schedule.day(job.date));
        let vehicle = day
            .find(job.block, job.block_date)
            .context("the block does not run on this date")?;
        let piece = day
            .pieces(vehicle)
            .into_iter()
            .find(|p| p.trips.contains(&job.trip))
            .context("the block has no such trip")?;
        let equipment = &day.vehicle(vehicle).equipment;
        let spec = job
            .spec
            .or(equipment.spec)
            .map(|s| schedule.curated.specs[s.0 as usize].clone())
            .context("the vehicle type is unknown")?;

        let mut assignment = Planner::new(&day)
            .assignment(vehicle, &piece, "21070")
            .context("the block has no work")?;
        let numbers = if job.numbers.is_empty() {
            equipment.fleet_numbers.clone()
        } else {
            job.numbers.clone()
        };
        let car = &mut assignment.pieces[0].vehicle;
        let number = numbers.first().map_or_else(String::new, u32::to_string);
        *car = rtd_ops::plan::Vehicle {
            cars: car.cars,
            ..rtd_ops::plan::Vehicle::new(number, &spec)
        };
        let cars = usize::from(assignment.pieces[0].vehicle.cars);
        let report = f64::from(assignment.pieces[0].starts_at().0) - REPORT_EARLY;
        let mut rates = rtd_ops::incidents::Rates::default();
        for r in [
            &mut rates.detour,
            &mut rates.connection,
            &mut rates.headway,
            &mut rates.equipment,
            &mut rates.no_relief,
            &mut rates.defect,
        ] {
            *r *= f64::from(realism.incidents);
        }
        let weather = weather::Day::new(job.weather, job.date, job.seed);
        let start = match job.begin {
            Begin::Report => StartAt::Report,
            Begin::FirstStop | Begin::Free | Begin::Lot => StartAt::Trip {
                trip: job.trip - piece.trips.start,
                stop: job.stop,
            },
        };
        let ops = Operations::new(
            Setup {
                assignment,
                date: job.date,
                seed: job.seed,
                rates,
                storm: weather.storm(),
            },
            start,
        )?;
        let riders = people::World::new(
            people::Settings {
                seed: job.seed,
                rates: people::Rates {
                    demand: realism.ridership,
                    incidents: realism.incidents,
                    ..people::Rates::default()
                },
                automatic_operator: autopilot,
                automatic_tickets: false,
            },
            people::Characters::load()?,
        );

        let shoulders = Shoulders::new(world.as_ref().map(|w| &*w.roads));
        let time = match job.begin {
            Begin::Report => report,
            Begin::FirstStop | Begin::Free | Begin::Lot => ops.time() - ready_early(&spec),
        };
        let first_trip = piece.trips.start;
        let trip = match ops.phase() {
            Phase::Layover { trip } | Phase::InService { trip } => trip,
            _ => 0,
        };
        let first = day.timeline(vehicle, first_trip + trip);
        let pattern =
            schedule.net.trips[day.vehicle(vehicle).trips[first_trip + trip].ix()].pattern;
        let dist = f64::from(first.pattern.stops[job.stop.min(first.pattern.stops.len() - 1)].dist);
        let line = leg::trip(&schedule, world.as_ref(), pattern);
        let player = if is_rail(spec.class) {
            Player::Train(Box::new(Train::new(&spec, cars.max(1), dist)))
        } else {
            Player::Bus(Box::new(Bus::new(&spec)))
        };
        let yard = day.vehicle(vehicle).garage.and_then(|g| {
            let garage = &schedule.curated.garages[g.0 as usize];
            Yard::new(&garage.id, &spec, *numbers.first()?)
        });
        let cabins = cabin::cabins(&spec, &numbers, player.states().len());
        let controls = cab::at_rest(&spec);
        let density = f64::from(realism.traffic);
        let alone = job.begin == Begin::Lot;
        let street = world
            .as_ref()
            .map(|w| Street::new(w, day.clone(), job.seed, density, alone));
        let printer = Printer::new(job.seed, job.begin != Begin::Report);
        let mut sim = Self {
            ridership: catalog.ridership.clone(),
            dir: catalog.dir.clone(),
            schedule,
            day,
            job,
            vehicle,
            first_trip,
            spec,
            weather,
            time,
            harsh: 0,
            jolted: f64::NEG_INFINITY,
            ambulance: None,
            steps: 0,
            costs: Costs::default(),
            cabins,
            world,
            player,
            before: Vec::new(),
            controls,
            engine_on: true,
            yield_light: Default::default(),
            shoulders,
            shoulder: None,
            leg: Leg {
                kind: LegKind::Trip(trip),
                line,
            },
            yard,
            turns: Vec::new(),
            dist,
            aside: 0.0,
            ops,
            riders,
            riding: None,
            street,
            autopilot: autopilot.then(Box::default),
            holds_doors: false,
            foot: None,
            tips: Vec::new(),
            warnings: Vec::new(),
            numbers,
            porter: Porter::default(),
            automatic_bags: false,
            printer,
            automatic_tickets: false,
            collider: Collider::new(),
            obstacles: Obstacles::default(),
            parked: Vec::new(),
            solids_at: f64::NEG_INFINITY,
            last_hit: f64::NEG_INFINITY,
            peak: Motion::default(),
            events: Vec::new(),
            around: Surroundings::default(),
            ahead: None,
            turning: None,
            hook: None,
            circling: None,
            awaited: None,
            lift: Lift::default(),
            grip: Grip::default(),
            leaves: 0.0,
            chain_law: false,
            chains: false,
            enforcer: Enforcer::default(),
            plate_lesson: false,
            arriving: None,
            pad: None,
            placed: DVec3::ZERO,
            notices: Vec::new(),
            said: Vec::new(),
            heard: Vec::new(),
            left: Vec::new(),
            called: None,
        };
        sim.brief();
        if sim.in_lot() {
            sim.pad = Some(crate::training::lot::curb());
        }
        if sim.job.stop > 0 {
            sim.appear(dist);
        } else {
            sim.relocate();
        }
        Ok(sim)
    }

    /// Gives the streets back, to play again without loading them.
    pub fn into_world(self) -> Option<World> {
        self.world
    }

    /// Nobody rides, and nobody keeps a record.
    pub fn free(&self) -> bool {
        matches!(self.job.begin, Begin::Free | Begin::Lot)
    }

    /// Whether a lesson runs in the lot, or on the empty line of a train.
    pub fn practicing(&self) -> bool {
        self.job.begin == Begin::Lot
    }

    pub fn in_lot(&self) -> bool {
        self.practicing() && !self.rail()
    }

    /// Puts the vehicle anywhere, at rest, with a straight line ahead.
    pub fn put(&mut self, at: DVec2, heading: f64) {
        let z = self
            .world
            .as_ref()
            .and_then(|w| crate::training::lot::height(w, at))
            .unwrap_or(self.placed.z);
        self.leg = Leg {
            kind: self.leg.kind,
            line: leg::straight(at.extend(z), heading),
        };
        self.turns.clear();
        self.appear(0.0);
        self.land(false);
    }

    pub fn rail(&self) -> bool {
        is_rail(self.spec.class)
    }

    fn pattern_of(&self, trip: usize) -> rtd_core::network::PatternIx {
        let ix = self.day.vehicle(self.vehicle).trips[self.first_trip + trip];
        self.schedule.net.trips[ix.ix()].pattern
    }

    /// GTFS id.
    pub fn trip_id(&self, trip: usize) -> String {
        let ix = self.day.vehicle(self.vehicle).trips[self.first_trip + trip];
        self.schedule.net.trips[ix.ix()].id.clone()
    }

    pub fn progress(&self) -> Progress {
        let on_trip = matches!(self.leg.kind, LegKind::Trip(_));
        Progress {
            vehicle: self.vehicle,
            trip: self.trip().map_or(usize::MAX, |t| self.first_trip + t),
            dist: if on_trip { self.dist } else { f64::MIN },
        }
    }

    /// The trip under way or next, as the schedule has it.
    pub fn trip(&self) -> Option<usize> {
        match self.ops.phase() {
            Phase::Layover { trip } | Phase::InService { trip } => Some(trip),
            Phase::Report | Phase::PreTrip | Phase::PullOut | Phase::TakeOver => Some(0),
            Phase::HandOver => Some(self.ops.trip_count() - 1),
            _ => None,
        }
    }

    pub fn trip_plan(&self) -> Option<&TripPlan> {
        Some(self.ops.trip_plan(self.trip()?))
    }

    pub fn garage_id(&self) -> Option<&str> {
        let g = self.day.vehicle(self.vehicle).garage?;
        Some(&self.schedule.curated.garages[g.0 as usize].id)
    }

    pub fn garage(&self) -> Option<DVec3> {
        let g = self.day.vehicle(self.vehicle).garage?;
        let p = self.schedule.curated.garages[g.0 as usize].pos;
        let z = self
            .world
            .as_ref()
            .and_then(|w| w.horizon_height(p.truncate()))
            .unwrap_or(p.z);
        Some(p.truncate().extend(z))
    }

    pub fn road(&self) -> RoadCondition {
        match self.leg.line {
            Line::Road(_) => self.grip.condition(),
            Line::Rail(_) => self.weather.road(self.time),
        }
    }

    // ---------------------------------------------------- Movement ----

    fn first_stop(&self, trip: usize) -> f64 {
        self.ops.trip_plan(trip).stops[0].dist
    }

    /// Selects the leg for the current phase, and whether the vehicle must
    /// jump there because no road connects.
    fn choose_leg(&self) -> LegKind {
        let front = self.player.lead().position;
        match self.ops.phase() {
            Phase::Report | Phase::PreTrip | Phase::PullOut if !self.rail() => LegKind::PullOut,
            Phase::Layover { trip } if !self.rail() => {
                let near = |line: &Line| {
                    let (p, h) = line.at(self.first_stop(trip));
                    let ahead = self.player.lead().orientation * DVec3::X;
                    let same_way = ahead.truncate().dot(DVec2::from_angle(h)) > 0.5;
                    p.distance(front) < 30.0 && same_way
                };
                match self.leg.kind {
                    LegKind::Trip(t) if t == trip => LegKind::Trip(trip),
                    LegKind::Deadhead(t) if t == trip => {
                        let left = self.leg.line.length() - self.dist;
                        if left < 12.0 {
                            LegKind::Trip(trip)
                        } else {
                            LegKind::Deadhead(trip)
                        }
                    }
                    _ => {
                        let pattern = self.pattern_of(trip);
                        let line = leg::trip(&self.schedule, self.world.as_ref(), pattern);
                        if near(&line) {
                            LegKind::Trip(trip)
                        } else {
                            LegKind::Deadhead(trip)
                        }
                    }
                }
            }
            Phase::Layover { trip } | Phase::InService { trip } => LegKind::Trip(trip),
            Phase::TakeOver | Phase::Report | Phase::PreTrip | Phase::PullOut => LegKind::Trip(0),
            Phase::PullIn | Phase::PostTrip if !self.rail() => LegKind::PullIn,
            _ => self.leg.kind,
        }
    }

    fn follow_phase(&mut self) {
        // Riders who still get off keep the old trip alive.
        let kind = self.choose_leg();
        if kind == self.leg.kind {
            return;
        }
        let emptying = matches!(self.leg.kind, LegKind::Trip(_))
            && !matches!(self.ops.phase(), Phase::InService { .. })
            && self.riding.is_some()
            && (self.holds_doors || self.riders.aboard(PLAYER).next().is_some());
        if emptying {
            return;
        }
        let front = self.player.lead().position;
        let ahead = self.player.lead().orientation * DVec3::X;
        let heading = Some(ahead.y.atan2(ahead.x));
        let out = match kind {
            LegKind::PullOut => self.routings(&self.schedule, RoutingKind::PullOut),
            _ => Vec::new(),
        };
        let home = self.routings(&self.schedule, RoutingKind::PullIn);
        let line = match kind {
            LegKind::Trip(t) => Some(leg::trip(
                &self.schedule,
                self.world.as_ref(),
                self.pattern_of(t),
            )),
            LegKind::PullOut | LegKind::Deadhead(_) => {
                let t = if let LegKind::Deadhead(t) = kind {
                    t
                } else {
                    0
                };
                let (to, facing) = self.first_place(t);
                let inside = |y: &&Yard| y.garage.within(front.truncate());
                let yard = self.yard.as_ref().filter(inside);
                self.world.as_ref().and_then(|w| match yard {
                    Some(y) => {
                        let ahead = f64::from(self.spec.length) + 1.0;
                        leg::out_of(w, y, ahead, to, facing, &out)
                    }
                    None => leg::between(w, front, heading, to, Some(facing), &out),
                })
            }
            LegKind::PullIn => self.world.as_ref().and_then(|w| {
                let yard = self.yard.as_ref();
                let lane = yard.and_then(|y| leg::into(w, front, heading, y, &home));
                lane.or_else(|| leg::between(w, front, heading, self.garage()?, None, &home))
            }),
        };
        self.end_riding();
        match (line, kind) {
            (Some(line), _) => {
                self.set_leg(kind, line);
                if self.rail() {
                    // The next trip leaves from the other end of the train.
                    if let LegKind::Trip(t) = kind {
                        self.appear(self.first_stop(t));
                    }
                } else {
                    let start = match kind {
                        LegKind::Trip(t) => self.first_stop(t),
                        _ => 0.0,
                    };
                    let reach = 0.0..self.leg.line.length().min(start + 400.0);
                    self.project(reach);
                }
            }
            (None, LegKind::Deadhead(_) | LegKind::PullOut) => {
                let t = if let LegKind::Deadhead(t) = kind {
                    t
                } else {
                    0
                };
                let line = leg::trip(&self.schedule, self.world.as_ref(), self.pattern_of(t));
                self.set_leg(LegKind::Trip(t), line);
                self.appear(self.first_stop(t));
            }
            // Without a route, the pull-in ends where the trip did.
            (None, _) => self.leg.kind = kind,
        }
    }

    fn set_leg(&mut self, kind: LegKind, line: Line) {
        self.leg = Leg { kind, line };
        self.brief();
    }

    /// The written ways between the garage and the shift's first or last stop.
    fn routings<'a>(&self, schedule: &'a Schedule, kind: RoutingKind) -> Vec<&'a Routing> {
        let trip = match kind {
            RoutingKind::PullOut => 0,
            RoutingKind::PullIn => self.ops.trip_count() - 1,
        };
        let route = &self.ops.trip_plan(trip).route;
        let garage = self.garage_id().unwrap_or_default();
        let directions = &schedule.curated.directions;
        directions.routings(garage, kind, route)
    }

    /// Where the operator may take a break before `trip`.
    pub fn restroom(&self, trip: usize) -> Option<&Restroom> {
        let plan = self.ops.trip_plan(trip);
        let directions = &self.schedule.curated.directions;
        directions.restroom(&plan.route, &plan.stops.first()?.name)
    }

    /// Reads the written directions and notices for the leg.
    fn brief(&mut self) {
        let schedule = self.schedule.clone();
        let directions = &schedule.curated.directions;
        let trip = match self.leg.kind {
            LegKind::Trip(t) => Some(t),
            LegKind::PullOut | LegKind::Deadhead(_) | LegKind::PullIn => None,
        };
        let written: Vec<&[WrittenTurn]> = match (trip, self.leg.kind) {
            (Some(t), _) => {
                let patterns = directions.patterns(&self.ops.trip_plan(t).route);
                patterns.iter().map(|p| &p.turns[..]).collect()
            }
            (None, LegKind::PullOut) => {
                let r = self.routings(&schedule, RoutingKind::PullOut);
                r.iter().map(|r| &r.turns[..]).collect()
            }
            (None, LegKind::PullIn) => {
                let r = self.routings(&schedule, RoutingKind::PullIn);
                r.iter().map(|r| &r.turns[..]).collect()
            }
            _ => Vec::new(),
        };
        let Line::Road(course) = &mut self.leg.line else {
            self.turns.clear();
            return;
        };
        let roads = self.world.as_ref().map(|w| &*w.roads);
        self.turns = turns::along(course, roads, written.into_iter());
        for n in directions.notices.iter().filter(|n| n.kind == "railroad") {
            if let Some([at, _]) = n.span() {
                course.stop_before(at);
            }
        }
        let Some(t) = trip else { return };
        for n in directions.notices(&self.ops.trip_plan(t).route) {
            if let (Some(mph), Some(ends)) = (n.limit_mph, n.span()) {
                let [a, b] = ends.map(|p| course.path.project(p, 0.0..course.length()));
                if a.1.abs().max(b.1.abs()) < 40.0 {
                    course.restrict(a.0.min(b.0), a.0.max(b.0), mph * 0.447_04);
                }
            }
        }
    }

    /// Where a trip's first stop is, and which way the bus faces there.
    fn first_place(&self, trip: usize) -> (DVec3, f64) {
        let net = &self.schedule.net;
        let p = &net.patterns[self.pattern_of(trip).ix()];
        let shape = &net.shapes[p.shape.ix()];
        let s = p.stops[0].dist;
        let end = shape.path.len() - 1;
        let i = shape.dist.partition_point(|&d| d <= s).clamp(1, end);
        let at = |i: usize| DVec3::from(shape.path[i].map(f64::from));
        let (from, along) = (at(i - 1), at(i) - at(i - 1));
        let share = (s - shape.dist[i - 1]) / (shape.dist[i] - shape.dist[i - 1]).max(0.01);
        let place = from + along * f64::from(share.clamp(0.0, 1.0));
        (place, along.y.atan2(along.x))
    }

    /// Puts the vehicle where the current phase begins.
    fn relocate(&mut self) {
        let garage = self.garage();
        match self.ops.phase() {
            Phase::Report | Phase::PreTrip | Phase::PullOut if !self.rail() => {
                let (to, facing) = self.first_place(0);
                let out = self.routings(&self.schedule, RoutingKind::PullOut);
                // Meters from the start of the line to the front.
                let ahead = f64::from(self.spec.length) + 1.0;
                let world = self.world.as_ref();
                let lane = world
                    .zip(self.yard.as_ref())
                    .and_then(|(w, y)| leg::out_of(w, y, ahead, to, facing, &out));
                let line = lane.or_else(|| {
                    let (w, g) = world.zip(garage)?;
                    leg::between(w, g, None, to, Some(facing), &out)
                });
                if let Some(line) = line {
                    self.set_leg(LegKind::PullOut, line);
                    self.appear(ahead);
                    return;
                }
                self.appear(self.first_stop(0));
            }
            Phase::PostTrip => {
                if self.leg.kind == LegKind::PullIn {
                    self.appear(self.leg.line.length() - 2.0);
                }
            }
            _ => {
                let Some(trip) = self.trip() else { return };
                if self.leg.kind != LegKind::Trip(trip) {
                    let line =
                        leg::trip(&self.schedule, self.world.as_ref(), self.pattern_of(trip));
                    self.set_leg(LegKind::Trip(trip), line);
                }
                self.appear(self.first_stop(trip));
            }
        }
    }

    fn appear(&mut self, dist: f64) {
        self.dist = dist;
        self.arriving = Some(Arriving {
            dist,
            since: std::time::Instant::now(),
        });
        // Something to look at while the ground loads.
        let (p, h) = self.berth();
        self.set_down(p, h);
    }

    /// Where the vehicle appears: on the line, or beside the curb of a stop,
    /// with the front closer than the rear.
    fn berth(&self) -> (DVec3, f64) {
        let (p, h) = self.leg.line.at(self.dist);
        if self.in_lot() {
            let ground = self
                .world
                .as_ref()
                .and_then(|w| w.ground(p.truncate(), p.z));
            return (ground.map_or(p, |g| p.with_z(g.z)), h);
        }
        let at_stop = matches!(self.leg.kind, LegKind::Trip(t)
            if self.ops.trip_plan(t).stops.iter().any(|s| (s.dist - self.dist).abs() < 5.0));
        if self.rail() || !at_stop {
            return (p, h);
        }
        let (p, h) = self.on_axles().unwrap_or((p, h));
        let right = self.bay(self.dist).right;
        let right = if right == 0.0 { 0.0 } else { right + 0.14 };
        let out = DVec2::from_angle(h - FRAC_PI_2);
        let (mut p, h) = (p + (out * right).extend(0.0), h - 0.035);
        // A curb which bends would touch a tire.
        for _ in 0..10 {
            let short = TIRE_GAP - self.tire_gap(p, h);
            if short <= 0.0 {
                break;
            }
            p -= (out * short.max(0.05)).extend(0.0);
        }
        (p, h)
    }

    /// Front and heading of a bus with both ends of the wheelbase on the way,
    /// which may turn out of a bay ahead of the front axle.
    fn on_axles(&self) -> Option<(DVec3, f64)> {
        let axles = &self.spec.axles;
        let ahead = f64::from(axles.iter().find(|a| a.steered)?.offset);
        let behind = f64::from(axles.iter().find(|a| !a.steered)?.offset);
        let [a, b] = [ahead, behind].map(|d| self.leg.line.at(self.dist - d).0);
        let along = (a - b).truncate();
        if along.length() < 0.8 * (behind - ahead) {
            return None;
        }
        let z = self.leg.line.at(self.dist).0.z;
        let p = a.truncate() + along.normalize() * ahead;
        Some((p.extend(z), along.to_angle()))
    }

    /// The least room between the tires and the curb at the right, with the
    /// front at `p`.
    fn tire_gap(&self, p: DVec3, h: f64) -> f64 {
        let Some(world) = &self.world else {
            return f64::INFINITY;
        };
        let (along, out) = (DVec2::from_angle(h), DVec2::from_angle(h - FRAC_PI_2));
        let half = f64::from(self.spec.width) / 2.0;
        self.spec
            .axles
            .iter()
            .filter_map(|a| {
                let at = out * half - along * f64::from(a.offset);
                curb(world, p + at.extend(0.0), out, 1.0)
            })
            .fold(f64::INFINITY, f64::min)
    }

    fn feel_road(&mut self, z: f64) {
        if let (Line::Rail(_), Some(w)) = (&self.leg.line, &self.world) {
            let p = self.player.lead().position.truncate();
            self.leaves = surface::leaves(w, p, self.job.date);
        }
        if let (Line::Road(c), Some(w)) = (&self.leg.line, &self.world) {
            self.lift = Lift::new(w, c, self.dist, z, &self.lift);
            let conditions = self.weather.conditions(self.time);
            self.grip = Grip::new(w, c, self.dist, z, &conditions);
        }
    }

    fn set_down(&mut self, p: DVec3, heading: f64) {
        self.placed = p;
        self.enforcer = Enforcer::default();
        self.lift = Lift::default();
        self.feel_road(p.z);
        let floor = floor(
            self.world.as_ref(),
            &self.leg.line,
            self.dist,
            &self.grip,
            &self.lift,
            self.pad.as_ref(),
        );
        match (&mut self.player, &self.leg.line) {
            (Player::Bus(b), _) => b.place(p, heading, 0.0, Gear::Neutral, &floor),
            (Player::Train(t), Line::Rail(track)) => {
                let rails = Rails {
                    path: &track.path,
                    condition: self.weather.road(self.time),
                    leaves: 0.0,
                };
                t.place(self.dist, 0.0, &rails);
            }
            _ => {}
        }
        self.controls = cab::at_rest(&self.spec);
        self.foot = None;
        self.porter = Porter::default();
        self.turning = None;
        self.circling = None;
        self.before = self.player.poses();
        if let Some(a) = &mut self.autopilot {
            a.reset();
        }
    }

    /// Whether the vehicle stands on loaded ground.
    pub fn settled(&self) -> bool {
        self.arriving.is_none()
    }

    /// Streams the world around the vehicle and the camera.  Returns the
    /// tiles to draw or drop.
    pub fn stream(&mut self, camera: Option<DVec2>, radius: f64) -> Vec<TileEvent> {
        let here = self.focus_point();
        let Some(world) = &mut self.world else {
            self.land(true);
            return Vec::new();
        };
        let mut focuses = vec![Focus { pos: here, radius }];
        if let Some(c) = camera
            && c.distance(here) > 50.0
        {
            focuses.push(Focus { pos: c, radius });
        }
        let events = world.update(&focuses);
        self.land(false);
        events
    }

    /// Like [`Sim::stream`], but waits for every tile.
    pub fn stream_all(&mut self, radius: f64) -> Vec<TileEvent> {
        let here = self.focus_point();
        let events = self
            .world
            .as_mut()
            .map_or_else(Vec::new, |w| w.finish(&[Focus { pos: here, radius }]));
        self.land(true);
        events
    }

    fn focus_point(&self) -> DVec2 {
        match &self.arriving {
            Some(a) => self.leg.line.at(a.dist).0.truncate(),
            None => self.player.lead().position.truncate(),
        }
    }

    fn land(&mut self, now: bool) {
        let Some(a) = &self.arriving else { return };
        let dist = a.dist;
        let (p, _) = self.leg.line.at(dist);
        let ready = now
            || a.since.elapsed().as_secs() > 20
            || self.world.as_ref().is_none_or(|w| {
                [(-1, -1), (-1, 1), (1, -1), (1, 1)].iter().all(|&(x, y)| {
                    let corner = p.truncate() + DVec2::new(f64::from(x), f64::from(y)) * SOLID;
                    let id = TileId::containing(corner);
                    w.tile(id).is_some() || !files::exists(&pack::tile_path(&self.dir, id))
                })
            });
        if ready {
            self.arriving = None;
            self.dist = dist;
            let (p, h) = self.berth();
            self.set_down(p, h);
        }
    }

    fn project(&mut self, within: std::ops::Range<f64>) {
        if let Line::Road(course) = &self.leg.line {
            let front = self.player.lead().position.truncate();
            (self.dist, self.aside) = course.path.project(front, within);
        }
    }

    /// Advances by one physics step.
    pub fn step(&mut self) {
        if self.arriving.is_some() {
            return;
        }
        self.steps += 1;
        self.time += DT;
        self.before = self.player.poses();
        let mut mark = Instant::now();
        let mut autopilot = self.autopilot.take();
        if let Some(a) = &mut autopilot {
            a.drive(self);
        }
        self.autopilot = autopilot;
        self.costs.charge(Part::Autopilot, &mut mark);

        let condition = self.weather.road(self.time);
        match (&mut self.player, &self.leg.line) {
            (Player::Bus(bus), line) => {
                bus.set_engine_running(self.engine_on);
                let floor = floor(
                    self.world.as_ref(),
                    line,
                    self.dist,
                    &self.grip,
                    &self.lift,
                    self.pad.as_ref(),
                );
                bus.step(&self.controls, &floor);
                self.yield_light.step(bus.state());
            }
            (Player::Train(train), Line::Rail(track)) => {
                let rails = Rails {
                    path: &track.path,
                    condition,
                    leaves: self.leaves,
                };
                if self.enforcer.penalty {
                    let braking = Controls {
                        master: -1.0,
                        ..self.controls.clone()
                    };
                    train.step(&braking, &rails);
                } else {
                    train.step(&self.controls, &rails);
                }
                self.dist = train.distance();
            }
            _ => {}
        }
        self.costs.charge(Part::Vehicle, &mut mark);
        self.collide();
        self.costs.charge(Part::Contacts, &mut mark);
        if !self.rail() {
            self.project(self.dist - 20.0..self.dist + 40.0);
        }
        let comfort = self.comfort();
        let keep = |peak: &mut f32, now: f64| {
            if now.abs() > f64::from(peak.abs()) {
                *peak = now as f32;
            }
        };
        keep(&mut self.peak.longitudinal, comfort.longitudinal);
        keep(&mut self.peak.lateral, comfort.lateral);
        self.peak.jerk = self.peak.jerk.max(comfort.longitudinal_jerk.abs() as f32);
        self.harsh += u32::from(comfort.harsh.is_some() && self.time > self.jolted + JOLT);
        if let Player::Bus(b) = &self.player
            && b.telemetry().curb_strike > 0.6
            && let Some(wheel) = self.beside_curb()
            && !self.cramped()
        {
            tracing::trace!(?wheel, room = ?self.room(self.dist), "at the curb");
            self.hit(Event::CurbStruck);
        }
        self.costs.charge(Part::Vehicle, &mut mark);
        if self.steps.is_multiple_of(TICK) {
            self.tick();
        }
    }

    /// The wheel on or next to raised ground, rather than on a crease of the
    /// pavement: meters behind the front and to the left of the middle.
    fn beside_curb(&self) -> Option<(f32, f64)> {
        let world = self.world.as_ref()?;
        let state = self.player.lead();
        let half = f64::from(self.spec.width) / 2.0 + 0.1;
        self.spec.axles.iter().find_map(|a| {
            let at = |side: f64| {
                let p = state.position
                    + state.orientation * DVec3::new(-f64::from(a.offset), side, 0.0);
                let h = world.ground(p.truncate(), p.z)?;
                raised(h.ground).then_some((a.offset, side))
            };
            at(-half).or_else(|| at(half))
        })
    }

    /// Whether the map leaves too little room between the curbs for the space
    /// which the vehicle sweeps in a turn, so that nobody could stay clear.
    fn cramped(&self) -> bool {
        let Line::Road(course) = &self.leg.line else {
            return false;
        };
        let axle = |steered: bool| self.spec.axles.iter().find(|a| a.steered == steered);
        let (Some(front), Some(rear)) = (axle(true), axle(false)) else {
            return false;
        };
        let base = f64::from(rear.offset - front.offset);
        let along = (-9..=2).map(|i| self.dist + 2.0 * f64::from(i));
        let (mut left, mut right, mut bend) = (f64::INFINITY, f64::INFINITY, 0.0f64);
        for at in along {
            let room = self.room(at);
            (left, right) = (left.min(room.0), right.min(room.1));
            bend = bend.max(course.curvature(at).abs());
        }
        left + right < f64::from(self.spec.width) + base * base * bend + 1.0
    }

    /// Reports a contact, at most once a second.
    fn hit(&mut self, event: Event) {
        if self.time - self.last_hit > 1.0 {
            self.last_hit = self.time;
            tracing::debug!(
                dist = self.dist,
                aside = self.aside,
                speed = self.speed(),
                "{event:?}"
            );
            self.events.push(event);
        }
    }

    fn collide(&mut self) {
        let (Player::Bus(bus), Some(street)) = (&mut self.player, &mut self.street) else {
            return;
        };
        // On the shoulder, a bus has no right of way.
        let yields = self.shoulder.is_some_and(|s| s.on);
        let hit = street.collide(bus, &mut self.collider, &self.obstacles, self.time, yields);
        let Some(hit) = hit.filter(|h| !h.again) else {
            return;
        };
        if hit.speed > 0.3 {
            if tracing::enabled!(tracing::Level::DEBUG) {
                let near = street
                    .traffic
                    .vehicles()
                    .iter()
                    .filter(|v| v.front().truncate().distance(hit.point) < v.length() + 1.0)
                    .map(|v| (v.id.0, v.speed, v.activity, street.traffic.explain(v.id)))
                    .collect::<Vec<_>>();
                let at = hit.point.extend(bus.state().position.z) - bus.state().position;
                let at = bus.state().orientation.inverse() * at;
                let mut still = Vec::new();
                if let Some(w) = &self.world {
                    w.obstacles_near(hit.point, 1.0, |o| {
                        let ground = w.ground(o.a, o.z.0).map(|g| g.ground);
                        still.push((o.kind, o.a, o.radius, ground));
                    });
                }
                tracing::debug!(?hit, ?at, ?near, ?still, "contact");
            }
            // Whoever is pushed into the next vehicle could not help it.
            let pushed = self.time < self.jolted + JOLT;
            let preventable = hit.preventable && !pushed;
            let state = bus.state();
            let to = hit.point.extend(state.position.z) - state.position;
            let ahead = (state.orientation.inverse() * to).x > -0.5;
            let other = hit.vehicle.and_then(|id| street.traffic.vehicle(id));
            let forward = (state.orientation * DVec3::X).truncate();
            let with = match other {
                Some(v) if ahead && v.heading().dot(forward) > 0.7 => Struck::VehicleAhead,
                Some(_) => Struck::Vehicle,
                None => Struck::Object,
            };
            let what = other.map_or("something at the roadside", |v| street::name(v.kind));
            if !preventable {
                self.jolted = self.time;
            }
            // A shift should not end over a scrape which someone else caused.
            if !preventable && hit.speed < SCRAPE {
                self.notices.push(Notice {
                    time: self.time,
                    kind: NoticeKind::Info,
                    text: format!("Scraped by {what}.  Not your fault: carry on."),
                });
                return;
            }
            self.hit(Event::Collision(Collision {
                with,
                impact_speed: hit.speed as f32,
                preventable,
                what: what.into(),
                injury: hit.speed > 8.0,
            }));
        }
    }

    // -------------------------------------------------------- Ticks ----

    fn tick(&mut self) {
        let mut mark = Instant::now();
        let front = self.player.lead().position;
        self.feel_road(front.z);
        self.costs.charge(Part::World, &mut mark);
        self.step_street();
        self.costs.charge(Part::Traffic, &mut mark);
        self.enforce();
        self.find_obstacles(front.truncate());
        self.costs.charge(Part::World, &mut mark);
        if self.free() {
            if self.practicing() && self.rail() {
                // Nobody rides, but the bridge plate needs to know the ramps.
                self.step_riders();
                self.step_foot();
                self.around.rail = Some(self.rail_scene());
                self.around.crossing = self.rail_crossing();
            }
            self.heard.clear();
            self.events.clear();
            self.peak = Motion::default();
            return;
        }
        self.follow_phase();
        self.step_riders();
        self.await_ambulance();
        self.step_foot();
        if self.automatic_bags || self.autopilot.is_some() {
            let mut porter = self.porter;
            porter.step(self);
            self.porter = porter;
        }
        self.step_printer();
        self.costs.charge(Part::Riders, &mut mark);
        self.observe();
        self.costs.charge(Part::World, &mut mark);
        self.step_ops();
        self.costs.charge(Part::Rules, &mut mark);
        let mut autopilot = self.autopilot.take();
        if let Some(a) = &mut autopilot {
            a.decide(self);
        }
        self.autopilot = autopilot;
        self.costs.charge(Part::Autopilot, &mut mark);
        let old = self.time - 12.0;
        self.said.retain(|s| s.time > old);
        self.peak = Motion::default();
    }

    fn step_street(&mut self) {
        let standing = self.standing_at();
        let (Some(street), Some(world)) = (&mut self.street, &self.world) else {
            return;
        };
        let trip = match self.ops.phase() {
            Phase::Layover { trip } | Phase::InService { trip } => trip,
            Phase::Report | Phase::PreTrip | Phase::PullOut | Phase::TakeOver => 0,
            _ => self.ops.trip_count() - 1,
        };
        let on_trip = matches!(self.leg.kind, LegKind::Trip(_));
        let mut player = rtd_traffic::Player::new(
            &self.spec,
            self.player.states(),
            self.controls.blinker,
            Some((self.vehicle, self.first_trip + trip)),
            on_trip.then_some(self.dist),
        );
        if let Line::Road(c) = &self.leg.line
            && !on_trip
            && !c.path.legs.is_empty()
        {
            player.way = Some((c.path.clone(), self.dist));
        }
        player.horn = self.controls.horn;
        player.yield_light = self.yield_light.on(self.controls.blinker);
        let here = Here {
            time: self.time,
            dist: self.dist,
            speed: self.player.speed(),
            length: self.player.length(&self.spec),
            width: f64::from(self.spec.width),
            standees: self.riders.aboard(PLAYER).any(|r| r.standing.is_some()),
        };
        street.step(
            world,
            &street::sky(&self.weather, self.time),
            &player,
            &self.leg,
            here,
            &mut self.events,
        );
        let (time, events) = (self.time, &mut self.events);
        street.meet(&self.day, &mut self.riders, standing, time, events);
        let front = player.position.truncate();
        if player.horn
            && let Some(c) = self.riders.cabin(PLAYER)
            && let Some(at) = c.berthed.or(self.ops.tracker().and_then(|t| t.next_stop()))
            && let Some(stop) = c.plan.stops.get(at).map(|s| s.stop)
        {
            let events = &mut self.events;
            street.call(&self.day, &mut self.riders, (at, stop), front, time, events);
        }
    }

    fn find_obstacles(&mut self, front: DVec2) {
        /// A long barrier may stand on the way far from the piece beside the
        /// bus.
        const AROUND: i32 = 20;
        let Some(world) = &self.world else { return };
        let length = f64::from(self.spec.length);
        let base = length * 0.6;
        let half = f64::from(self.spec.width) / 2.0;
        let way: Vec<(DVec2, f64)> = match &self.leg.line {
            Line::Road(c) => (-AROUND - length as i32..=AROUND)
                .map(|i| {
                    let s = self.dist + f64::from(i);
                    (c.at(s).0.truncate(), half + c.cut(s, base))
                })
                .collect(),
            Line::Rail(_) => return,
        };
        let mut found = Vec::new();
        let middle = front - (self.player.lead().orientation * DVec3::X).truncate() * length / 2.0;
        world.obstacles_near(middle, length / 2.0 + f64::from(AROUND), |o| {
            if o.kind != ObstacleKind::Furniture {
                found.push(*o);
            }
        });
        roadside::open_way(&mut found, &way, surface::CLEAR - half);
        let segments: Vec<_> = found
            .iter()
            .filter(|o| o.distance(middle) <= length / 2.0 + 6.0 && !misplaced(world, o))
            .map(|o| Segment {
                a: o.a,
                b: o.b,
                radius: o.radius,
                z: o.z,
            })
            .chain(self.parked.iter().copied())
            .collect();
        if !(segments.is_empty() && self.obstacles.segments().is_empty()) {
            self.obstacles = Obstacles::new(segments);
        }
    }

    /// Doors of the shops around, for people on the sidewalks.
    pub fn set_doors(&mut self, doors: impl Iterator<Item = rtd_traffic::Door>) {
        if let Some(street) = &mut self.street {
            street.traffic.set_doors(doors);
        }
    }

    pub fn environment(&self) -> people::Environment {
        let sky = self.weather.sky(self.time);
        let weekday = match self.job.date.weekday() {
            Weekday::Monday => 0,
            Weekday::Tuesday => 1,
            Weekday::Wednesday => 2,
            Weekday::Thursday => 3,
            Weekday::Friday => 4,
            Weekday::Saturday => 5,
            Weekday::Sunday => 6,
        };
        let date = self.job.date;
        let hour = (self.time / 3600.0).rem_euclid(24.0);
        let mut env = people::Environment {
            weekday,
            temperature: self.weather.temperature(self.time),
            wind: sky.wind.length(),
            precipitation: sky.rain * 12.0 + sky.snow * 4.0,
            snowing: sky.snow > 0.05,
            dark: !(6.5..18.5).contains(&hour),
            fresh_snow: sky.snow_cover * 15.0,
            ..people::Environment::default()
        };
        env.set_season(date.month() as u8, date.day() as u8);
        env.school_day &= !self.day.holiday;
        env
    }

    fn end_riding(&mut self) {
        if self.riding.take().is_some() {
            self.riders.end_trip(PLAYER);
        }
    }

    fn begin_riding(&mut self, trip: usize) {
        /// Meters from a train to the edge of the platform.
        const EDGE: f64 = 0.1;
        let ix = self.day.vehicle(self.vehicle).trips[self.first_trip + trip];
        let mut plan = people::TripPlan::from_network(
            &self.schedule.net,
            self.ridership.as_deref(),
            ix,
            |_| None,
        );
        let signs = self.ops.trip_plan(trip).stops.iter();
        for (stop, sign) in plan.stops.iter_mut().zip(signs) {
            stop.bays_closed = sign.bays_closed;
        }
        if self.rail() {
            for (i, stop) in plan.stops.iter_mut().enumerate() {
                let (p, heading) = self.leg.line.at(stop.dist.into());
                stop.platform_left = self.platform(i).is_some_and(|p| p.doors == Side::Left);
                let side = if stop.platform_left { 1.0 } else { -1.0 };
                let out = f64::from(self.spec.width) / 2.0 + EDGE;
                let edge = p.truncate() + DVec2::from_angle(heading).perp() * side * out;
                stop.pos = edge.extend(stop.pos.z);
            }
        }
        let cars = self.cabins.iter().map(|c| c.interior.clone()).collect();
        // Riders due at the stops behind the vehicle are already on board.
        let from = plan
            .stops
            .iter()
            .position(|s| f64::from(s.dist) > self.dist - 15.0)
            .unwrap_or(0);
        let env = self.environment();
        self.riders
            .begin_trip(PLAYER, plan, cars, self.time, &env, from);
        self.riding = Some(trip);
    }

    /// Height of the ground under the platform of a lift that is out, in body
    /// axes.  A platform across the edge of a curb rests on the curb, but not
    /// on a wall.
    fn lift_ground(&self) -> f32 {
        let lead = self.player.lead();
        let cabin = self.riders.cabin(PLAYER).filter(|_| lead.ramp > 0.0);
        let Some((cabin, door)) = cabin.and_then(|c| Some((c, c.lift_door()?))) else {
            return 0.0;
        };
        let sill = cabin.cars[0].doors[door].sill.as_dvec3();
        let heights = [0.2, 0.75, 1.3].map(|out| {
            let foot = DVec3::new(sill.x, sill.y + out * sill.y.signum(), 0.0);
            let ground = self.on_ground(lead.position + lead.orientation * foot);
            (lead.orientation.inverse() * (ground - lead.position)).z
        });
        heights.into_iter().fold(-0.3, f64::max).min(0.4) as f32
    }

    /// Tells the riders about the walls and columns near the next stops.
    fn show_solids(&mut self) {
        /// Meters around a stop, and along the road ahead.
        const AROUND: f64 = 45.0;
        const AHEAD: f64 = 400.0;
        const EVERY: f64 = 2.0;
        /// Meters from the track to a rider at the edge of a high block, and
        /// how far the ends of a ramp may lie from there.
        const LANDING: f64 = 2.3;
        const NEAR: f64 = 2.5;
        if self.time - self.solids_at < EVERY {
            return;
        }
        self.solids_at = self.time;
        let (Some(world), Some(cabin)) = (&self.world, self.riders.cabin(PLAYER)) else {
            return;
        };
        let mut found: Vec<people::Solid> = Vec::new();
        let near = -AROUND..AHEAD;
        let ahead = |s: &people::TripStop| near.contains(&(f64::from(s.dist) - self.dist));
        let door = self.spec.doors.first().map_or(0.0, |d| d.offset);
        let mut ramps: Vec<(usize, Vec<DVec3>)> = Vec::new();
        for (i, s) in cabin.plan.stops.iter().enumerate().filter(|s| ahead(s.1)) {
            if self.rail() {
                let (p, heading) = self.leg.line.at((s.dist - door).into());
                let side = if s.platform_left { LANDING } else { -LANDING };
                let at = p.truncate() + DVec2::from_angle(heading).perp() * side;
                let away = |w: &&[DVec3]| w.last().map_or(NEAR, |q| q.truncate().distance(at));
                let ways = world.ramps_near(at, NEAR);
                let way = ways.min_by(|a, b| away(a).total_cmp(&away(b)));
                ramps.extend(way.map(|w| (i, w.to_vec())));
            }
            world.obstacles_near(s.pos.truncate(), AROUND, |o| {
                // Riders wait in shelters and on benches.
                if o.kind == ObstacleKind::Furniture || misplaced(world, o) {
                    return;
                }
                let solid = people::Solid {
                    a: o.a,
                    b: o.b,
                    radius: o.radius,
                    z: o.z,
                };
                if !found.contains(&solid) {
                    found.push(solid);
                }
            });
        }
        for (stop, way) in ramps {
            self.riders.set_ramp(PLAYER, stop, &way);
        }
        self.riders.set_solids(found);
    }

    /// The automatic voice names the next stop.
    fn call_stop(&mut self) {
        /// Meters, and seconds at the current speed, before a stop.
        const STOP: f64 = 300.0;
        const SECONDS: f64 = 20.0;
        /// Meters before a light rail station, about where the platform begins.
        const STATION: f64 = 120.0;
        let (Some(t), Some(trip)) = (self.ops.tracker(), self.trip()) else {
            return;
        };
        let Some(next) = t.next_stop().filter(|&n| n > 0) else {
            return;
        };
        if !self.ops.announcements_work() || self.called == Some((trip, next)) {
            return;
        }
        let stops = &t.trip.stops;
        let left = stops[next].dist - self.dist;
        let near = match self.spec.class {
            VehicleClass::LightRail => left < STATION,
            VehicleClass::CommuterRail => true,
            _ => left < STOP.max(self.player.speed() * SECONDS),
        };
        if near && left > 20.0 && self.dist > stops[next - 1].dist + 35.0 {
            self.called = Some((trip, next));
            self.name_stop(next);
        }
    }

    /// Riders hear which stop comes next.
    fn name_stop(&mut self, stop: usize) {
        let stop = stop as u16;
        self.riders
            .act(PLAYER, people::OperatorAction::AnnounceStop { stop });
    }

    fn step_riders(&mut self) {
        if let LegKind::Trip(trip) = self.leg.kind
            && self.riding != Some(trip)
            && matches!(
                self.ops.phase(),
                Phase::Layover { .. } | Phase::InService { .. } | Phase::TakeOver
            )
        {
            self.begin_riding(trip);
        }
        self.call_stop();
        self.show_solids();
        let env = self.environment();
        let states = self.player.states();
        let input = VehicleInput {
            id: PLAYER,
            dist: self.dist as f32,
            cars: states,
            motion: self.peak,
            cabin_temperature: 20.0,
            lift_ground: self.lift_ground(),
        };
        let input = self.riding.map(|_| input);
        self.riders
            .step(TICK_DT as f32, self.time, &env, input.as_slice());
        let mass: f32 = self.riders.aboard(PLAYER).map(|r| r.person.body.mass).sum();
        match &mut self.player {
            Player::Bus(b) => b.set_load(f64::from(mass)),
            Player::Train(t) => {
                let cars = t.states().len();
                for c in 0..cars {
                    t.set_load(c, f64::from(mass) / cars as f64);
                }
            }
        }
        self.heard = self.riders.drain_events().collect();
        for e in &self.heard {
            if let EventKind::Spoke(s) = &e.kind {
                self.said.push(Said {
                    time: e.time,
                    rider: e.rider,
                    speech: s.clone(),
                });
            }
            if let Some(kind) = self.for_ops(e) {
                self.events.push(Event::Rider(RiderEvent {
                    rider: e.rider.0,
                    kind,
                }));
            }
            if let Some(helped) = self.high_block_help(e) {
                self.events.push(Event::Rider(RiderEvent {
                    rider: e.rider.0,
                    kind: RiderEventKind::HighBlock { helped },
                }));
            }
        }
        self.left = self.riders.drain_pass_ups().map(|(_, p)| p).collect();
        for p in self.left.iter().filter(|p| p.served) {
            let customers = p.riders - p.protected;
            if customers > 0 {
                let room = match p.verdict() {
                    PassUpVerdict::Justified => Room::Full,
                    PassUpVerdict::AskFirst => Room::BehindStandees,
                    PassUpVerdict::MustServe | PassUpVerdict::Unjustified => Room::Free,
                };
                self.events.push(Event::Rider(RiderEvent {
                    rider: 0,
                    kind: RiderEventKind::LeftAtStop { customers, room },
                }));
            }
        }
    }

    /// Whether a customer who avoids steps got the operator's help at a high
    /// block.
    fn high_block_help(&self, e: &people::Event) -> Option<bool> {
        use people::{Fault, LeftBehind};
        let rider = self.riders.rider(e.rider)?;
        let cabin = self.riders.cabin(PLAYER)?;
        if !rider.person.avoids_steps() || e.vehicle != Some(PLAYER) {
            return None;
        }
        let block = |stop| {
            let mut stops = cabin.plan.stops.iter();
            stops.any(|s| s.stop == stop && !s.high_block.is_empty())
        };
        match e.kind {
            EventKind::Boarded { .. } | EventKind::Alighted { .. } => {
                cabin.plate().is_some().then_some(true)
            }
            EventKind::LeftBehind {
                stop,
                reason: LeftBehind::NoRamp,
            }
            | EventKind::MissedStop {
                stop,
                fault: Fault::Operator,
            } => block(stop).then_some(false),
            _ => None,
        }
    }

    /// What the rules make of a rider's deed.
    fn for_ops(&self, e: &people::Event) -> Option<RiderEventKind> {
        use people::{Fault, Injury, LeftBehind, Question};
        let person = || self.riders.rider(e.rider).map(|r| &r.person);
        let fare = |f: FareEvent| {
            if self.airport_ride(e.rider) {
                RiderEventKind::AirportFare(f)
            } else {
                RiderEventKind::Fare(f)
            }
        };
        Some(match &e.kind {
            EventKind::Boarded { .. } if person().is_some_and(|p| p.wheeled()) => {
                RiderEventKind::MobilityAidBoarded
            }
            EventKind::Boarded { .. } => RiderEventKind::Boarded,
            EventKind::Alighted { .. } => RiderEventKind::Alighted,
            EventKind::StopRequest => RiderEventKind::StopRequest,
            EventKind::TapAttempt { valid, .. } => fare(FareEvent::Tapped { accepted: *valid }),
            // An upgrade costs less than the ticket.
            EventKind::CashInserted { cents, .. }
                if person().is_some_and(|p| p.fare.credit > 0) =>
            {
                fare(FareEvent::Deposited {
                    cents: u32::from(*cents),
                })
            }
            EventKind::CashInserted { cents, product, .. } => fare(FareEvent::Cash {
                inserted: u32::from(*cents),
                discount: matches!(
                    product,
                    people::FareProduct::ThreeHourDiscount | people::FareProduct::DayDiscount
                ),
            }),
            EventKind::TicketInserted { .. } => fare(FareEvent::Deposited { cents: 0 }),
            EventKind::PassShown { .. } => fare(FareEvent::PassShown {
                valid: person().is_some_and(|p| p.fare.valid),
            }),
            EventKind::FareMissing { .. } => fare(FareEvent::Unpaid),
            &EventKind::BagStowRequested { bags, .. } => RiderEventKind::BagStowRequested { bags },
            EventKind::BagSetDown { .. } => RiderEventKind::BagSetDown,
            &EventKind::BagStowed { seat, .. } => RiderEventKind::BagStowed { seat },
            EventKind::BagRefused => RiderEventKind::BagRefused,
            &EventKind::BagRetrievalRequested { bags, .. } => {
                RiderEventKind::BagRetrievalRequested { bags }
            }
            &EventKind::BagSetOut { claimed, .. } => RiderEventKind::BagSetOut { claimed },
            EventKind::BagRetrieved { .. } => RiderEventKind::BagRetrieved,
            EventKind::BagLeftOutside { .. } => RiderEventKind::BagLeftOutside,
            // The rule about the parking brake protects people in front of the bus.
            EventKind::BikeLoaded | EventKind::BikeUnloaded if self.spec.bikes_inside => {
                return None;
            }
            EventKind::BikeLoaded | EventKind::BikeUnloaded => RiderEventKind::BikeHandled,
            EventKind::BagForgotten { .. } => RiderEventKind::BagForgotten,
            &EventKind::TipOffered {
                cents,
                extra_effort,
            } => RiderEventKind::TipOffered {
                cents,
                extra_effort,
            },
            EventKind::LeftBehind {
                reason: LeftBehind::NoRamp | LeftBehind::NoSecurement,
                ..
            } => RiderEventKind::MobilityAidNotBoarded,
            EventKind::MissedStop {
                fault: Fault::Operator,
                ..
            } => RiderEventKind::MissedStop,
            EventKind::Fell { injury } => RiderEventKind::Fell {
                needs_ambulance: *injury == Injury::NeedsAmbulance,
            },
            EventKind::MedicalEmergency => RiderEventKind::MedicalEmergency,
            EventKind::LeftForCare => RiderEventKind::LeftForCare,
            &EventKind::StrollerBoarded { folded, needed } => {
                RiderEventKind::StrollerBoarded { folded, needed }
            }
            EventKind::StrollerRefused => RiderEventKind::StrollerRefused,
            EventKind::AnimalUnruly => RiderEventKind::AnimalUnruly,
            EventKind::Disturbance { level, .. } if *level > 0.6 => {
                RiderEventKind::Disturbance { violent: false }
            }
            EventKind::Complaint { topic, severity } if *severity > 0.5 => {
                RiderEventKind::Comment {
                    text: complaint(*topic).into(),
                    favorable: false,
                }
            }
            EventKind::Commendation { topic } => RiderEventKind::Comment {
                text: praise(*topic).into(),
                favorable: true,
            },
            EventKind::Spoke(s) if s.question == Some(Question::LetMeOffHere) => {
                RiderEventKind::NightStopRequest {
                    alone: self.riders.rides_alone(e.rider),
                }
            }
            _ => return None,
        })
    }

    /// The stop where the vehicle stands.
    pub fn standing_at(&self) -> Option<rtd_core::network::StopIx> {
        let c = self.riders.cabin(PLAYER)?;
        Some(c.plan.stops.get(c.berthed?)?.stop)
    }

    /// Rides which begin or end at Denver Airport cost more.
    fn airport_ride(&self, rider: people::RiderId) -> bool {
        let Some((r, c)) = self.riders.rider(rider).zip(self.riders.cabin(PLAYER)) else {
            return false;
        };
        let airport = |i: usize| {
            c.plan.stops.get(i).is_some_and(|s| {
                let name = &self.schedule.net.stops[s.stop.ix()].name;
                name.contains("Denver Airport")
            })
        };
        airport(usize::from(r.journey.destination)) || airport(usize::from(r.journey.origin))
    }

    /// Whether somebody stands in the aisle.
    pub fn standees(&self) -> bool {
        self.riders.aboard(PLAYER).any(|r| r.standing.is_some())
    }

    /// Customers who must sit before the vehicle moves.
    pub fn unseated(&self) -> usize {
        self.riders
            .aboard(PLAYER)
            .filter(|r| {
                r.person.needs_priority_seat()
                    && r.seat.is_none()
                    && r.standing.is_none()
                    && r.securement.is_none()
            })
            .count()
    }

    fn step_ops(&mut self) {
        let cabin = self.riders.cabin(PLAYER);
        let load = cabin.map_or(0, |c| c.load);
        let unseated = self.unseated();
        let cabin = Cabin {
            aboard: load as u16,
            full: self.riders.fullness(PLAYER) == Some(people::Fullness::Full),
            vulnerable_unseated: unseated as u16,
            standees: self.standees(),
            stop_requested: cabin.is_some_and(|c| c.stop_requested),
            seat_belt: None,
            in_seat: self.foot.is_none() && !self.porter.busy(),
            phone_in_use: false,
        };
        let ride = if self.time < self.jolted + JOLT {
            Ride::default()
        } else {
            Ride {
                longitudinal: self.peak.longitudinal,
                lateral: self.peak.lateral,
                jerk: self.peak.jerk,
            }
        };
        let events = std::mem::take(&mut self.events);
        let new = self.ops.step(&Observation {
            time: self.time,
            controls: &self.controls,
            vehicle: self.player.lead(),
            ride,
            around: &self.around,
            cabin: &cabin,
            events: &events,
        });
        for n in &new {
            if let NoticeKind::Violation(i) = n.kind {
                let finding = &self.ops.ledger.findings[i];
                tracing::debug!(?finding, controls = ?self.controls, "violation");
            }
            if let NoticeKind::Incident(Incident::Road { state, .. }) = &n.kind {
                self.chain_law = match state {
                    RoadState::ChainLaw => true,
                    RoadState::Open => false,
                    _ => self.chain_law,
                };
            }
        }
        for n in &new {
            if let NoticeKind::Incident(i) = &n.kind {
                self.heed(i);
            }
        }
        self.notices.extend(new);
    }

    /// What stands around the vehicle.
    fn observe(&mut self) {
        let state = self.player.lead();
        let front = state.position;
        let sky = self.weather.sky(self.time);
        let mut around = Surroundings {
            speed_limit: self.leg.line.limit(self.dist),
            surface: match self.road() {
                RoadCondition::Dry => RoadSurface::Dry,
                RoadCondition::Wet => RoadSurface::Wet,
                RoadCondition::Snow => RoadSurface::PackedSnow,
                RoadCondition::Ice => RoadSurface::Ice,
            },
            chain_law: self.chain_law,
            traction: if self.chains {
                Traction::Chains
            } else {
                Traction::Tires
            },
            air_temperature: Some(self.weather.temperature(self.time)),
            full_daylight: Some(
                (8.0..16.5).contains(&(self.time / 3600.0).rem_euclid(24.0))
                    && sky.visibility > 2000.0,
            ),
            ..Surroundings::default()
        };
        let place = &mut around.place;
        let berthed = match (&self.leg.line, &self.yard) {
            (Line::Road(c), Some(y)) => c.yard().map(|[from, to]| match self.leg.kind {
                LegKind::PullIn => {
                    let there = self.dist > to - 4.0 && self.dist > from;
                    let lane = y.garage.parks(front.truncate());
                    let braked = self.controls.parking_brake && lane;
                    let back = self.ops.phase() == Phase::PostTrip;
                    (there || braked) && self.speed().abs() < 0.3
                        || back && y.garage.within(front.truncate())
                }
                _ => self.dist < to,
            }),
            _ => None,
        };
        let near = || {
            self.garage().is_some_and(|g| {
                let out = matches!(self.ops.phase(), Phase::Report | Phase::PreTrip);
                let reach = if self.leg.kind == LegKind::PullIn {
                    120.0
                } else {
                    60.0
                };
                let on_leg = matches!(self.leg.kind, LegKind::PullOut) && self.dist < 60.0
                    || matches!(self.leg.kind, LegKind::PullIn)
                        && self.leg.line.length() - self.dist < 60.0;
                on_leg || (g.truncate().distance(front.truncate()) < reach && (out || on_leg))
            })
        };
        place.division = berthed.unwrap_or_else(near);
        if self.rail() && matches!(self.ops.phase(), Phase::Report | Phase::PreTrip) {
            place.division = true;
        }

        if matches!(self.leg.kind, LegKind::PullOut | LegKind::Deadhead(_))
            && self.aside.abs() < 30.0
        {
            around.to_first_stop = Some((self.leg.line.length() - self.dist) as f32);
        }
        let mut entered = None;
        if let (Line::Road(course), Some(world)) = (&self.leg.line, &self.world) {
            if let Some(e) = course.path.leg_at(self.dist).and_then(|l| l.edge) {
                let edge = &world.roads.edges[e as usize];
                place.freeway = matches!(edge.class, RoadClass::Motorway);
                place.station = course.in_station(self.dist);
                if edge.lanes.iter().any(|l| l.kind == LaneKind::Express) {
                    let ahead = state.orientation * DVec3::X;
                    let heading = ahead.y.atan2(ahead.x);
                    let same = |i: EdgeIx, _| i.ix() == e as usize;
                    let hit = world.nearest_lane(front, Some(heading), 1.0, same);
                    if let Some(hit) = hit
                        && edge.lanes[hit.lane].kind == LaneKind::Express
                    {
                        let half = f64::from(edge.lanes[hit.lane].width) / 2.0;
                        let right = DVec3::new(heading.sin(), -heading.cos(), 0.0);
                        let line = front + right * (half + hit.offset);
                        let general = |_, k| k == LaneKind::Drive;
                        let beside = world
                            .nearest_lane(line, Some(heading), PAINTED, general)
                            .is_some_and(|l| (l.heading - heading).cos() > 0.9);
                        place.express_lane = true;
                        place.barrier_separated = !beside;
                    }
                }
            }
            let near = course.controls_ahead(self.dist - 60.0, 240.0);
            place.in_intersection = near
                .iter()
                .any(|c| c.junction.is_some() && c.dist < self.dist && self.dist < c.exit);
            around.crossing = course
                .crossing_ahead(self.dist, 8.0)
                .filter(|c| c.dist - self.dist < 200.0)
                .map(|c| Crossing {
                    id: c.node,
                    distance: (c.dist - self.dist) as f32,
                    warning_active: self
                        .street
                        .as_ref()
                        .is_some_and(|s| s.crossing_active(course.at(c.end).0)),
                    stop_exempt: c.exempt,
                    gated: c.gated,
                    quiet_zone: None,
                });
            entered = near
                .iter()
                .find(|c| {
                    matches!(course.turn(c), Turn::Left | Turn::Right)
                        && c.dist < self.dist
                        && self.dist < course.turned(c)
                })
                .map(|c| (course.turned(c), c.turn == Turn::Left));
        }
        if let Line::Road(course) = &self.leg.line {
            if self.circling.is_some_and(|exit| self.dist >= exit) {
                self.events.push(Event::RoundaboutExited);
            }
            self.circling = course
                .roundabouts
                .iter()
                .find(|r| (r.0..r.1).contains(&self.dist))
                .map(|r| r.1);
        }
        match (self.turning, entered) {
            (None, Some((end, left))) => {
                self.turning = Some(end);
                let made = end + f64::from(self.rear_wheels());
                self.hook = (!left).then_some((made, f32::INFINITY));
                self.events.push(Event::TurnBegan {
                    left,
                    fast_road: around.speed_limit.is_some_and(|l| l > 18.0),
                });
            }
            (Some(end), _) if self.dist > end || self.dist < end - 80.0 => {
                self.turning = None;
                self.events.push(Event::TurnEnded);
            }
            _ => {}
        }
        if let Some((made, gap)) = self.hook {
            let now = self.curb_beside(self.rear_wheels(), 5.0);
            let rear_gap = now.map_or(gap, |g| g.min(gap));
            self.hook = (self.dist < made).then_some((made, rear_gap));
            if self.hook.is_none() && rear_gap.is_finite() {
                self.events.push(Event::RightTurnMade { rear_gap });
            }
        }

        if self.rail() {
            around.crossing = self.rail_crossing();
        }

        self.shoulder = self.street.as_ref().and_then(|street| {
            let ahead = state.orientation * DVec3::X;
            let (heading, width) = (ahead.y.atan2(ahead.x), self.spec.width.into());
            let traffic = street.traffic.vehicles();
            let mut beside = self.shoulders.beside(front, heading, width, traffic)?;
            // A ramp which the route takes crosses the shoulder.
            if let Line::Road(course) = &self.leg.line {
                beside.on &= self
                    .shoulders
                    .right(beside.strip, course, self.dist)
                    .is_some();
            }
            Some(beside)
        });
        around.place.bus_shoulder = self.shoulder.is_some_and(|s| s.on);
        if let (Line::Road(course), Some(street)) = (&self.leg.line, &self.street) {
            // Swinging wide for a right turn puts the front into the next lane.
            // On the right, only what stands at the front corner is in the way,
            // since the bus returns from the curb.
            let (dist, aside) = (self.dist, self.aside);
            let fade = if aside > 0.0 { 12.0 } else { 4.0 };
            let on = self.shoulder.filter(|s| s.on).map(|s| s.strip);
            let reach = Street::sight(self.player.speed());
            self.ahead = street.lead(course, dist, reach, |at| {
                let over = on.and_then(|s| self.shoulders.right(s, course, at));
                over.map_or_else(
                    || aside * (1.0 - (at - dist) / fade).clamp(0.0, 1.0),
                    |right| -right,
                )
            });
            around.lead = self
                .ahead
                .map(|a| a.lead)
                .filter(|l| l.id < street::ON_FOOT);
            let adjacent = self.shoulder.filter(|s| s.on).map(|s| s.traffic);
            let adjacent = adjacent.unwrap_or_else(|| street.traffic.adjacent_speed());
            around.adjacent_traffic_speed = adjacent.map(|v| v as f32);
            around.hazard = street.traffic.hazard() || street.sudden;
        }
        if let (LegKind::Trip(_), Some(t)) = (self.leg.kind, self.ops.tracker())
            && let Some(i) = t.next_stop()
        {
            let stop = &t.trip.stops[i];
            let left = stop.dist - self.dist;
            if left < 250.0
                && let Some(plan) = self.riders.cabin(PLAYER).map(|c| &c.plan)
                && let Some(s) = plan.stops.get(i)
            {
                let mut scene = StopScene {
                    stop: i,
                    ..StopScene::default()
                };
                if let (Line::Road(course), Some(street)) = (&self.leg.line, &self.street) {
                    scene.obstructed = street.stop_taken(course, self.dist, stop.dist);
                    scene.bus_ahead = street.bus_ahead(course, self.dist, stop.dist);
                    let schedule = &self.day.schedule;
                    let transfer_point = stop.timepoint || schedule.place_of(s.stop) != s.stop;
                    let arrived = t.records[i].arrived.unwrap_or(self.time);
                    let patience = arrived.max(f64::from(stop.departure.0)) + CONNECTION;
                    let route = &t.trip.route;
                    around.connection_in_sight = Some(
                        transfer_point
                            && self.time < patience
                            && street.connects(
                                &self.day,
                                s.stop,
                                route,
                                front.truncate(),
                                self.time,
                            ),
                    );
                }
                for r in self.riders.waiting(s.stop) {
                    // Whoever waits for another route waves the bus on.
                    let ours = r.journey.route == t.trip.route;
                    if r.journey.vehicle != Some(PLAYER) || r.arriving() || !ours {
                        continue;
                    }
                    scene.waiting += 1;
                    scene.mobility_aid_waiting |= r.person.wheeled();
                    scene.visually_impaired_waiting |=
                        matches!(r.person.vision, people::Vision::Blind { .. });
                }
                // Nobody can stop for a customer who comes at the last moment,
                // or while the bus waits for a light beyond the stop.
                let v = f64::from(state.speed);
                if left < -6.0 || v * 1.5 + v * v / 2.6 > left.max(0.1) {
                    let seen = self.awaited.filter(|a| a.0 == i).map_or(0, |a| a.1);
                    scene.waiting = scene.waiting.min(seen);
                } else {
                    self.awaited = Some((i, scene.waiting));
                }
                around.next_stop = Some(scene);
            }
            // The player answers only for a bus which the player parked.
            let parked = (state.position - self.placed).length() > 2.0;
            if state.speed.abs() < 2.0 && left.abs() < 40.0 && !self.rail() && parked {
                (around.curb_gap, around.rear_curb_gap) = self.curb_gaps();
            }
            if self.rail() {
                around.rail = Some(RailScene {
                    berth_offset: Some(left as f32),
                    platform: (left.abs() < 10.0).then(|| self.platform_side(i)),
                    ..self.rail_scene()
                });
            }
        } else if self.rail() {
            around.rail = Some(self.rail_scene());
        }
        self.around = around;
    }

    /// Steps train control.  Light rail trains have none.
    fn enforce(&mut self) {
        if self.spec.class != VehicleClass::CommuterRail {
            return;
        }
        let Line::Rail(track) = &self.leg.line else {
            return;
        };
        let mut allowed = track.speed_ahead(self.dist, enforcer::CURVE);
        let signal = self.street.as_ref().and_then(Street::block_signal);
        if let Some(s) = signal.filter(|s| s.aspect == RailAspect::Stop) {
            let gap = f64::from(s.distance).max(0.0);
            allowed = allowed.min((2.0 * enforcer::CURVE * gap).sqrt());
        }
        let speed = self.speed().abs();
        self.enforcer.step(speed, allowed, &self.controls);
    }

    /// The grade crossing ahead of the train.
    fn rail_crossing(&self) -> Option<Crossing> {
        /// Meters between a crossing of the map and the point in the list.
        const SAME: f64 = 60.0;
        let (ahead, c) = self.street.as_ref()?.traffic.crossing_ahead()?;
        let at = c.position.truncate();
        let quiet = &self.schedule.curated.quiet_crossings;
        Some(Crossing {
            id: ahead.crossing,
            distance: ahead.distance as f32,
            warning_active: c.active || c.gates > 0.05,
            stop_exempt: true,
            gated: c.gated,
            quiet_zone: quiet.iter().any(|q| q.distance(at) < SAME).then_some(true),
        })
    }

    fn rail_scene(&self) -> RailScene {
        let Line::Rail(track) = &self.leg.line else {
            return RailScene::default();
        };
        RailScene {
            track: track.kind(self.dist),
            on_curve: track.curves(self.dist),
            signal: self.street.as_ref().and_then(Street::block_signal),
            train_control_active: (self.spec.class == VehicleClass::CommuterRail).then_some(true),
            train_control_warning: self.enforcer.warning().is_some(),
            penalty_braking: self.enforcer.penalty,
            ..RailScene::default()
        }
    }

    /// From the front door and from the drive wheels to the curb.
    fn curb_gaps(&self) -> (Option<f32>, Option<f32>) {
        let door = self.spec.doors.first().map_or(1.0, |d| d.offset);
        let rear = self.curb_beside(self.rear_wheels(), 3.0);
        (self.curb_beside(door, 3.0), rear)
    }

    /// The wheels which cut corners, in meters behind the front.
    fn rear_wheels(&self) -> f32 {
        let spec = &self.spec;
        let rear = spec.axles.iter().rfind(|a| a.driven);
        rear.map_or(spec.length * 0.7, |a| a.offset)
    }

    /// From the right side of the vehicle to the curb, `offset` meters behind
    /// the front.
    fn curb_beside(&self, offset: f32, reach: f64) -> Option<f32> {
        let state = self.player.lead();
        let world = self.world.as_ref()?;
        let half = f64::from(self.spec.width) / 2.0;
        let (at, turn) = self.section_at((state.position, state.orientation), 0, -offset);
        let from = at + turn * DVec3::new(-f64::from(offset), -half, 0.0);
        let out = (turn * DVec3::NEG_Y).truncate();
        let ramp = |g: Ground| matches!(g, Ground::CurbRamp | Ground::Tactile);
        let ends = |g: Ground| raised(g) || ramp(g);
        street_edge(world, from, out, reach, ends).map(|d| d as f32)
    }

    /// Meters from the course to the curbs at the left and the right.
    pub fn room(&self, dist: f64) -> (f64, f64) {
        self.room_within(dist, 4.0)
    }

    /// The same, for curbs and objects up to `reach` meters away.
    pub fn room_within(&self, dist: f64, reach: f64) -> (f64, f64) {
        let [left, right] = self.sides(dist, reach);
        (left.nearest(), right.nearest())
    }

    /// What ends the room at the left and the right of the course, up to
    /// `reach` meters away.
    pub fn sides(&self, dist: f64, reach: f64) -> [Ends; 2] {
        let (Line::Road(course), Some(world)) = (&self.leg.line, &self.world) else {
            return [Ends::OPEN; 2];
        };
        let (p, h) = course.at(dist);
        let p = p + DVec3::Z * self.lift.at(dist);
        let quarter = FRAC_PI_2;
        let side = |a: f64| {
            let out = DVec2::from_angle(h + a);
            // The strip along the course is always pavement.
            let edge = p + (out * surface::CLEAR).extend(0.0);
            let curb = curb(world, edge, out, reach - surface::CLEAR)
                .map_or(f64::INFINITY, |d| surface::CLEAR + d);
            let mut room = f64::INFINITY;
            world.obstacles_near(p.truncate(), reach, |o| {
                let high = o.z.0 > p.z + 3.2 || o.z.1 < p.z + 0.3;
                if o.kind == ObstacleKind::Furniture || high || misplaced(world, o) {
                    return;
                }
                let d = o.b - o.a;
                let f = (p.truncate() - o.a).dot(d) / d.length_squared().max(1e-9);
                let to = o.a + d * f.clamp(0.0, 1.0) - p.truncate();
                if to.dot(out) > 0.0 && to.perp_dot(out).abs() < 1.5 {
                    room = room.min(to.dot(out) - o.radius);
                }
            });
            // The bus passes objects which the map puts into the lane.
            let solid = room.max(surface::CLEAR + course.cut(dist, 7.5) * 0.5);
            Ends { curb, solid }
        };
        [side(quarter), side(-quarter)]
    }

    /// Where the bus stands beside the curb, with a way in that clears the
    /// curb before the stop.
    pub fn bay(&self, stop_dist: f64) -> Bay {
        let (Line::Road(course), Some(world)) = (&self.leg.line, &self.world) else {
            return Bay::curb(stop_dist, 0.0);
        };
        let half = f64::from(self.spec.width) / 2.0;
        let steered = self.spec.axles.iter().find(|a| a.steered);
        let last = stop_dist - STRAIGHT - steered.map_or(0.0, |a| f64::from(a.offset));
        // The curb must lie straight for the length of the bus.
        let gap = |back: f64| {
            let at = stop_dist - back;
            let (mut p, mut h) = course.at(at);
            if at > last {
                // The course may bend out again before the stop.
                let (q, straight) = course.at(last);
                h = straight;
                p = (q.truncate() + DVec2::from_angle(h) * (at - last)).extend(p.z);
            }
            let out = DVec2::from_angle(h - FRAC_PI_2);
            let side = p + (out * half).extend(0.0);
            curb(world, side, out, 5.0)
        };
        let nearest = [1.0, 3.0, 5.0, 7.0, 9.0]
            .into_iter()
            .filter_map(gap)
            .reduce(f64::min);
        let right = nearest.map_or(0.0, |g| (g - 0.12).clamp(-0.6, 4.8));
        let mut bay = Bay::curb(stop_dist, right);
        if self.spec.articulation.is_some() {
            // The joint swings toward the curb while the front pulls away.
            bay.leave = 36.0;
        }
        let turned = course.swings.iter().map(|w| f64::from(w.end));
        if let Some(end) = turned.filter(|&end| end < stop_dist).reduce(f64::max) {
            // The rear wheels are still coming around before, and those behind a
            // joint a little longer.
            let behind = self.spec.articulation.map_or(0.0, |_| 6.0);
            let free = (stop_dist - end - behind).max(0.0);
            bay.length = bay.length.min(0.4 * free);
            bay.enter = bay.enter.min(free - bay.length).max(1.0);
        }
        if right > 0.4 {
            let before: Vec<(f64, f64)> = (0..7)
                .map(|i| 11.0 + 3.5 * f64::from(i))
                .filter_map(|back| Some((stop_dist - back, gap(back)?)))
                .collect();
            let clears = |b: &Bay| before.iter().all(|&(at, g)| b.offset(at).0 < g - 0.1);
            while !clears(&bay) && bay.right > 0.2 {
                if bay.enter > 14.0 {
                    bay.enter -= 3.0;
                } else {
                    bay.right -= 0.2;
                }
            }
        }
        bay
    }

    fn platform(&self, stop: usize) -> Option<&RailPlatform> {
        let stop = &self.trip_plan()?.stops[stop];
        let ahead = DVec2::from_angle(self.leg.line.at(stop.dist).1);
        let fit = |p: &RailPlatform| p.travel.direction().dot(ahead);
        let all = self.schedule.curated.rail_platforms.get(&stop.id)?;
        all.iter().max_by(|a, b| fit(a).total_cmp(&fit(b)))
    }

    pub fn platform_side(&self, stop: usize) -> PlatformSide {
        match self.platform(stop).map(|p| (p.doors, p.also)) {
            Some((_, Some(_))) => PlatformSide::Both,
            Some((Side::Left, _)) => PlatformSide::Left,
            _ => PlatformSide::Right,
        }
    }

    // ------------------------------------------------- The operator ----

    pub fn act(&mut self, action: Action) {
        if action == Action::Send(Message::PriorityRequest(Topic::Medical)) {
            let hurt: Vec<people::RiderId> = self
                .riders
                .aboard(PLAYER)
                .filter(|r| r.hurt())
                .map(|r| r.id)
                .collect();
            for rider in hurt {
                self.talk(people::OperatorAction::CallForHelp { rider });
            }
        }
        self.print_for(&action);
        let new = self.ops.act(action.clone());
        if new.iter().all(|n| n.kind != NoticeKind::Refused) {
            match action {
                Action::SetReflectors(true) => self.warnings = self.reflectors(),
                Action::SetReflectors(false) => self.warnings.clear(),
                Action::TradeBus(number) => self.change_bus(&number),
                Action::AnnounceStop(stop) => self.name_stop(stop),
                _ => {}
            }
        }
        self.notices.extend(new);
    }

    /// The coach swings chains under the drive wheels at the push of a rocker.
    pub fn automatic_chains(&self) -> bool {
        self.spec.id == "mci-d4500ct-3600"
    }

    /// Puts chains on the drive wheels, or takes them off.  Without automatic
    /// chains, that takes a quarter of an hour, and the bus has to stand.
    /// Returns why not.
    pub fn switch_chains(&mut self) -> Option<&'static str> {
        if self.rail() {
            return Some("Trains have no chains.");
        }
        if !self.automatic_chains() {
            if self.speed().abs() > 0.1 {
                return Some("Stop first to handle the chains.");
            }
            self.time += 900.0;
        }
        self.chains = !self.chains;
        if let Player::Bus(b) = &mut self.player {
            b.set_chains(self.chains);
        }
        None
    }

    pub fn talk(&mut self, action: people::OperatorAction) {
        use people::OperatorAction as A;
        match action {
            A::AskAboutAnimal { rider } => self.act(Action::AskAboutAnimal(rider.0)),
            A::ControlAnimal { .. } => self.act(Action::ControlAnimal),
            _ => {}
        }
        self.riders.act(PLAYER, action);
    }

    pub fn glance(&mut self, glance: Glance) {
        self.events.push(Event::Glance(glance));
    }

    /// A turn of the head, which sees the mirror, and near rails, the tracks.
    pub fn look_aside(&mut self, left: bool) {
        let (mirror, side) = if left {
            (Glance::LeftMirror, Glance::Left)
        } else {
            (Glance::RightMirror, Glance::Right)
        };
        self.glance(mirror);
        if self
            .around
            .crossing
            .is_some_and(|c| (0.0..40.0).contains(&c.distance))
        {
            self.glance(side);
        }
    }

    /// Whether the bus stands ready to leave, so that no layover remains to
    /// skip.
    fn ready(&self) -> bool {
        matches!(self.ops.phase(), Phase::Layover { trip } if self.leg.kind == LegKind::Trip(trip)
            && self.time >= f64::from(self.ops.trip_plan(trip).start().0) - ready_early(&self.spec))
    }

    /// What `skip` leaves out, as a command.
    pub fn skips(&self) -> &'static str {
        match self.ops.phase() {
            Phase::Layover { .. } if self.ready() => "Skip this trip",
            Phase::Layover { .. } => "Skip the layover",
            Phase::InService { .. } => "Skip the rest of this trip",
            _ => "Skip this part",
        }
    }

    /// Whether `skip` leaves out stops with customers.
    pub fn skips_stops(&self) -> bool {
        self.ready() || matches!(self.ops.phase(), Phase::InService { .. })
    }

    /// Jumps past the current phase, or past the trip once the layover ends.
    pub fn skip(&mut self) {
        let before = self.ops.phase();
        if before == Phase::Complete {
            return;
        }
        self.act(if self.ready() {
            Action::SkipTrip
        } else {
            Action::SkipPhase
        });
        self.end_riding();
        match self.ops.phase() {
            Phase::Layover { trip } | Phase::InService { trip } => {
                let start = f64::from(self.ops.trip_plan(trip).start().0);
                self.time = self.time.max(start - ready_early(&self.spec));
            }
            Phase::PostTrip | Phase::PullIn => {
                let trips = self.ops.trip_count();
                let end = f64::from(self.ops.trip_plan(trips - 1).end().0);
                self.time = self.time.max(end);
                self.follow_phase();
            }
            _ => {}
        }
        if self.ops.phase() != Phase::Complete && self.ops.phase() != Phase::PullIn {
            self.relocate();
        }
    }

    /// Moves the vehicle along the current leg.
    pub fn jump(&mut self, dist: f64) {
        /// Meters past the first stop at which the trip is under way.
        const LEFT: f64 = 100.0;
        self.end_riding();
        self.plate_lesson = false;
        let dist = dist.clamp(0.0, self.leg.line.length());
        if let LegKind::Trip(t) = self.leg.kind
            && !self.practicing()
            && dist > self.ops.trip_plan(t).stops[0].dist + LEFT
        {
            self.ops.resume(dist, self.time);
        }
        self.appear(dist);
        self.land(false);
    }

    /// Goes on along the trip, to shortly before a stop farther ahead, with
    /// everybody on board.  At a stop, passes the time until departure instead.
    /// With `passes`, stops on the way may pass by.  Returns whether anything
    /// was left to skip.
    pub fn skip_ahead(&mut self, passes: bool) -> bool {
        /// Seconds left before departure.
        const LEFT: f64 = 10.0;
        // Meters before the stop, and at least that many to gain.
        let before = match self.spec.class {
            VehicleClass::CommuterRail => 900.0,
            VehicleClass::LightRail => 450.0,
            _ => 260.0,
        };
        let gains = 80.0;
        let LegKind::Trip(trip) = self.leg.kind else {
            return false;
        };
        let cabin = self.riders.cabin(PLAYER);
        let (berthed, due) = cabin.map_or((None, 0), |c| (c.berthed, c.next_stop));
        let plan = self.ops.trip_plan(trip);
        if let Some(b) = berthed {
            let leaves = f64::from(plan.stops[b].departure.0) - LEFT;
            let waits = leaves > self.time;
            self.time = self.time.max(leaves);
            return waits;
        }
        let far = |s: &rtd_ops::plan::StopPlan| s.dist > self.dist + before + gains;
        let stop = plan.stops.iter().position(far);
        let Some(stop) = stop.filter(|s| passes || *s == due) else {
            return false;
        };
        let to = plan.stops[stop].dist - before;
        let planned = plan.scheduled_at(to) - plan.scheduled_at(self.dist);
        self.time += planned.max((to - self.dist) / 30.0);
        // Riders whose stop passes by meanwhile got off there.
        if stop > due {
            self.end_riding();
        }
        self.ops.resume(to, self.time);
        self.appear(to);
        true
    }

    pub fn complete(&self) -> bool {
        self.ops.phase() == Phase::Complete
    }

    /// Meters per second.
    pub fn speed(&self) -> f64 {
        self.player.speed()
    }

    /// Whether the front stands in a tunnel or in a hall.
    pub fn roofed(&self) -> bool {
        let p = self.player.lead().position;
        let hit = self
            .world
            .as_ref()
            .and_then(|w| w.ground(p.truncate(), p.z));
        hit.is_some_and(|h| h.level == Level::Tunnel) || indoors(p.truncate())
    }

    /// Poses between the last two steps.
    pub fn poses(&self, f: f64) -> Vec<(DVec3, DQuat)> {
        self.player
            .poses()
            .iter()
            .zip(&self.before)
            .map(|(now, before)| (before.0.lerp(now.0, f), before.1.slerp(now.1, f)))
            .collect()
    }

    /// Position between the last two ticks, `f` of the way between the last two
    /// physics steps.
    pub fn tick_fraction(&self, f: f64) -> f64 {
        ((self.steps % TICK) as f64 + f) / TICK as f64
    }

    pub fn comfort(&self) -> Comfort {
        match &self.player {
            Player::Bus(b) => *b.comfort(),
            Player::Train(t) => *t.comfort(0),
        }
    }

    /// Pose of the section of `car` which holds `x`.  `front` is the pose of the
    /// car's front section.
    pub fn section_at(&self, front: (DVec3, DQuat), car: usize, x: f32) -> (DVec3, DQuat) {
        let bend = self
            .player
            .states()
            .get(car)
            .map_or(0.0, |s| s.articulation);
        vehicle::section_at(front, self.spec.articulation, bend, x)
    }

    /// World position of a rider on board or on the ground.
    pub fn rider_position(&self, rider: &people::Rider) -> DVec3 {
        match rider.place {
            people::Place::Ground { pos, .. } => pos,
            people::Place::Aboard { car, pos, .. } => {
                let states = self.player.states();
                let car = usize::from(car).min(states.len() - 1);
                let front = (states[car].position, states[car].orientation);
                let (at, turn) = self.section_at(front, car, pos.x);
                at + turn * pos.as_dvec3()
            }
        }
    }

    /// The vehicle is in an intersection where the route turns.
    pub fn turning(&self) -> bool {
        self.turning.is_some()
    }
}

fn floor<'a>(
    world: Option<&'a World>,
    line: &'a Line,
    dist: f64,
    grip: &'a Grip,
    lift: &'a Lift,
    pad: Option<&'a Pad>,
) -> Floor<'a> {
    Floor {
        world,
        grip,
        course: match line {
            Line::Road(c) if pad.is_none() => Some(c),
            _ => None,
        },
        pad,
        dist,
        lift,
    }
}

fn raised(g: Ground) -> bool {
    matches!(
        g,
        Ground::CurbFace | Ground::CurbTop | Ground::Sidewalk | Ground::Platform
    )
}

/// Whether the map puts a pole or a tree on the pavement, or closer to the
/// curb than streets are built.
fn misplaced(world: &World, o: &Obstacle) -> bool {
    /// Meters from the curb face to the middle of a pole or trunk.
    const APART: f64 = 0.45;
    let paved = |p: DVec2| {
        world
            .ground(p, o.z.0)
            .is_some_and(|g| matches!(g.ground, Ground::Road(_) | Ground::Gutter | Ground::BusPad))
    };
    matches!(o.kind, ObstacleKind::Pole | ObstacleKind::Tree)
        && (paved(o.a)
            || (0..8).any(|i| paved(o.a + DVec2::from_angle(f64::from(i) * FRAC_PI_4) * APART)))
}

/// Meters from `from` in direction `out` to the curb face, with a curb within
/// `reach`.  Lawn, a gravel strip, or flush paving where people walk ends the
/// room for a bus sooner.
fn curb(world: &World, from: DVec3, out: DVec2, reach: f64) -> Option<f64> {
    street_edge(world, from, out, reach, raised)
}

/// The same, up to ground for which `ends` is true.
fn street_edge(
    world: &World,
    from: DVec3,
    out: DVec2,
    reach: f64,
    ends: impl Fn(Ground) -> bool,
) -> Option<f64> {
    let soft = |g: Ground| matches!(g, Ground::Land(_) | Ground::Shoulder);
    let curb = |g: Ground| ends(g) || g == Ground::Paving;
    let start = world.ground(from.truncate(), from.z)?;
    let mut z = start.z;
    let mut edge = soft(start.ground).then_some(0.0);
    if curb(start.ground) {
        return Some(0.0);
    }
    let steps = (reach / 0.05) as usize;
    (1..=steps).map(|i| i as f64 * 0.05).find_map(|d| {
        let hit = world.ground(from.truncate() + out * d, z)?;
        let step = hit.z - z;
        z = hit.z;
        if soft(hit.ground) {
            edge.get_or_insert(d);
        }
        (curb(hit.ground) || step > 0.07).then(|| edge.unwrap_or(d))
    })
}

fn complaint(topic: people::Topic) -> &'static str {
    use people::Topic::*;
    match topic {
        Lateness => "The bus was late again, and I missed what I was going to.",
        PassedUp => "The operator drove right past me at the stop.",
        Driving => "The ride was so rough that people nearly fell.",
        Courtesy => "The operator was rude to me.",
        Access => "I needed the ramp, and did not get the help I am entitled to.",
        Fare => "The operator argued with me over the fare.",
        MissedStop => "I asked for my stop, and the operator kept going.",
        Crowding => "The bus was packed, and people were left behind.",
        OtherRiders => "Someone on board made everyone uncomfortable.",
        Temperature => "The bus was freezing, or boiling; I could not tell anymore.",
        Helpfulness => "I asked for help, and got no answer.",
        SmoothRide => "The ride was rough.",
    }
}

fn praise(topic: people::Topic) -> &'static str {
    use people::Topic::*;
    match topic {
        Helpfulness | Access => "The operator took the time to help me.  Thank you!",
        SmoothRide | Driving => "Smoothest ride I have had in years.",
        Courtesy => "The operator was kind to everyone who boarded.",
        _ => "Good service today.",
    }
}

/// Whether a notice deserves the player's eye during driving.
pub fn worth_showing(kind: &NoticeKind) -> bool {
    !matches!(
        kind,
        NoticeKind::Arrived { .. } | NoticeKind::Departed { .. } | NoticeKind::Sent
    )
}
