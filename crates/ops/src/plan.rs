//! The operator's assignment: what the train card says to do.

use std::collections::{BTreeMap, BTreeSet};

use rtd_core::network::{BlockIx, Mode, Network, TripIx};
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::{Powertrain, VehicleClass, VehicleSpec};
use serde::{Deserialize, Serialize};

/// Center of the downtown core, near 16th and California, and the radius the
/// game treats as downtown.  RTD publishes no exact boundary.
const DOWNTOWN: (f64, f64) = (39.7465, -104.9925);
const DOWNTOWN_RADIUS: f64 = 1300.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceClass {
    Local,
    Regional,
    Airport,
    /// The 16th Street FreeRide and other fare-free routes.
    Free,
    LightRail,
    CommuterRail,
}

/// Whether a bus may leave ahead of schedule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FreeRunning {
    #[default]
    No,
    Yes,
    /// RTD marks free running time on train cards, which are not public.
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placement {
    NearSide,
    FarSide,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StopPlan {
    pub id: String,
    pub name: String,
    pub gate: Option<String>,
    /// Meters along the trip's path to the sign, or to a train's stopping
    /// mark.
    pub dist: f64,
    pub arrival: ServiceTime,
    pub departure: ServiceTime,
    pub timepoint: bool,
    pub pickup: bool,
    pub drop_off: bool,
    pub placement: Placement,
    /// Federal rules or RTD require an announcement.
    pub announce: bool,
    /// Public names of the other routes which serve the stop or its station.
    pub connections: Vec<String>,
    pub downtown: bool,
    pub free_running: FreeRunning,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TripPlan {
    pub id: String,
    pub trip: Option<TripIx>,
    /// Public name, e.g., `15L`.
    pub route: String,
    pub headsign: String,
    pub mode: Mode,
    pub class: ServiceClass,
    /// The path the vehicle follows, and the meters along the path.
    pub path: Vec<[f32; 3]>,
    pub path_dist: Vec<f32>,
    pub stops: Vec<StopPlan>,
}

impl TripPlan {
    pub fn start(&self) -> ServiceTime {
        self.stops[0].departure
    }

    pub fn end(&self) -> ServiceTime {
        self.stops[self.stops.len() - 1].arrival
    }

    pub fn is_rail(&self) -> bool {
        self.mode != Mode::Bus
    }

    /// The scheduled time at a distance along the path, between stops.
    pub fn scheduled_at(&self, dist: f64) -> f64 {
        let next = self.stops.partition_point(|s| s.dist <= dist);
        if next == 0 {
            return f64::from(self.start().0);
        }
        let from = &self.stops[next - 1];
        let Some(to) = self.stops.get(next) else {
            return f64::from(self.end().0);
        };
        let (t0, t1) = (f64::from(from.departure.0), f64::from(to.arrival.0));
        let span = (to.dist - from.dist).max(1.0);
        t0 + (t1 - t0) * ((dist - from.dist) / span).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Start {
    PullOut {
        division: String,
        at: ServiceTime,
    },
    /// Takes over a vehicle in service.
    /// `stop` indexes the stops of the piece's first trip.
    Relief {
        place: String,
        at: ServiceTime,
        stop: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    PullIn {
        division: String,
        at: ServiceTime,
    },
    /// `stop` indexes the stops of the piece's last trip.
    Relief {
        place: String,
        at: ServiceTime,
        stop: usize,
    },
}

/// Work on one vehicle without a break between.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Piece {
    pub block: String,
    pub vehicle: Vehicle,
    pub start: Start,
    pub trips: Vec<TripPlan>,
    pub end: End,
}

impl Piece {
    pub fn starts_at(&self) -> ServiceTime {
        match self.start {
            Start::PullOut { at, .. } | Start::Relief { at, .. } => at,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vehicle {
    /// Fleet number, e.g., `6501`.
    pub number: String,
    pub class: VehicleClass,
    pub length: f32,
    pub combustion: bool,
    pub bike_rack: bool,
    /// Cars in a train, or 1 for a bus.
    pub cars: u8,
    /// Whether each of `VehicleState::doors` is on the right side.
    pub doors_right: Vec<bool>,
    /// The automatic announcements and next-stop sign work.
    pub announcements: bool,
}

impl Vehicle {
    pub fn new(number: impl Into<String>, spec: &VehicleSpec) -> Self {
        Self {
            number: number.into(),
            class: spec.class,
            length: spec.length,
            combustion: matches!(
                spec.powertrain,
                Powertrain::Diesel { .. } | Powertrain::DieselHybrid { .. }
            ),
            bike_rack: matches!(
                spec.class,
                VehicleClass::TransitBus | VehicleClass::ShuttleBus | VehicleClass::Cutaway
            ),
            cars: 1,
            doors_right: spec.doors.iter().map(|d| d.right_side).collect(),
            announcements: true,
        }
    }

    pub fn is_rail(&self) -> bool {
        matches!(
            self.class,
            VehicleClass::LightRail | VehicleClass::CommuterRail
        )
    }
}

/// A shift.  A straight run has one piece, and a split run has two.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Assignment {
    pub run: String,
    pub employee: String,
    pub pieces: Vec<Piece>,
    /// Hours off before the shift.
    pub rest_before: Option<f32>,
}

/// Builds trip plans from the schedule.
pub struct Planner<'a> {
    net: &'a Network,
    routes_at: BTreeMap<u32, BTreeSet<u32>>,
}

impl<'a> Planner<'a> {
    pub fn new(net: &'a Network) -> Self {
        let mut routes_at: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        for pattern in &net.patterns {
            for s in &pattern.stops {
                let place = net.stops[s.stop.ix()].parent.unwrap_or(s.stop);
                routes_at
                    .entry(place.0)
                    .or_default()
                    .insert(pattern.route.0);
            }
        }
        Self { net, routes_at }
    }

    pub fn trip(&self, ix: TripIx) -> TripPlan {
        let net = self.net;
        let trip = &net.trips[ix.ix()];
        let pattern = &net.patterns[trip.pattern.ix()];
        let route = &net.routes[pattern.route.ix()];
        let shape = &net.shapes[pattern.shape.ix()];
        let timing = &net.timings[trip.timing.ix()].0;
        let class = service_class(route.mode, &route.short_name);
        let center = rtd_core::geo::project(DOWNTOWN.0, DOWNTOWN.1);
        let mut stops: Vec<StopPlan> = pattern
            .stops
            .iter()
            .zip(timing)
            .map(|(s, &(arrival, departure))| {
                let stop = &net.stops[s.stop.ix()];
                let place = stop.parent.unwrap_or(s.stop);
                let [x, y, _] = stop.pos.map(f64::from);
                let downtown = center.distance(glam::DVec2::new(x, y)) < DOWNTOWN_RADIUS;
                let connections: Vec<String> = self.routes_at[&place.0]
                    .iter()
                    .filter(|&&r| r != pattern.route.0)
                    .map(|&r| net.routes[r as usize].short_name.clone())
                    .collect();
                StopPlan {
                    id: stop.id.clone(),
                    name: stop.name.clone(),
                    gate: stop.gate.clone(),
                    dist: f64::from(s.dist),
                    arrival: trip.start + arrival,
                    departure: trip.start + departure,
                    timepoint: s.timepoint,
                    pickup: s.pickup,
                    drop_off: s.drop_off,
                    placement: Placement::Unknown,
                    announce: downtown
                        || !connections.is_empty()
                        || s.timepoint
                        || route.mode != Mode::Bus,
                    connections,
                    downtown,
                    free_running: FreeRunning::No,
                }
            })
            .collect();
        if class == ServiceClass::Local {
            mark_possible_free_running(&mut stops);
        }
        TripPlan {
            id: trip.id.clone(),
            trip: Some(ix),
            route: route.short_name.clone(),
            headsign: pattern.headsign.clone(),
            mode: route.mode,
            class,
            path: shape.path.clone(),
            path_dist: shape.dist.clone(),
            stops,
        }
    }

    pub fn block(&self, block: BlockIx, vehicle: Vehicle, start: Start, end: End) -> Piece {
        let block = &self.net.blocks[block.ix()];
        Piece {
            block: block.label.clone(),
            vehicle,
            start,
            trips: block.trips.iter().map(|&t| self.trip(t)).collect(),
            end,
        }
    }
}

/// Most local routes run free from the last timepoint before downtown, which
/// the operator still honors.
fn mark_possible_free_running(stops: &mut [StopPlan]) {
    let Some(entry) = stops.iter().position(|s| s.downtown) else {
        return;
    };
    if entry == 0 || !stops[..entry].iter().any(|s| s.timepoint) {
        return;
    }
    for stop in stops[entry..].iter_mut().take_while(|s| s.downtown) {
        stop.free_running = FreeRunning::Unknown;
    }
}

/// Inferred from RTD's route names.
fn service_class(mode: Mode, route: &str) -> ServiceClass {
    const REGIONAL: [&str; 9] = ["BOLT", "CV", "EV", "FF", "GS", "LD", "LX", "NB", "PD"];
    match mode {
        Mode::LightRail => ServiceClass::LightRail,
        Mode::CommuterRail => ServiceClass::CommuterRail,
        Mode::Bus => match route {
            "AB1" | "AB2" | "AB3" | "AT" | "ATA" => ServiceClass::Airport,
            "FreeRide" | "MetroRide" => ServiceClass::Free,
            r if REGIONAL.iter().any(|p| r.starts_with(p)) => ServiceClass::Regional,
            _ => ServiceClass::Local,
        },
    }
}
