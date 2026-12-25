//! The operator's assignment: what the train card says to do.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec2;
use rtd_core::network::{Mode, TripIx};
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::{Powertrain, VehicleClass, VehicleSpec};
use rtd_schedule::{Day, VehicleIx};
use serde::{Deserialize, Serialize};

/// Center of the downtown core, near 16th and California, and the radius the
/// game treats as downtown.  RTD publishes no exact boundary.
const DOWNTOWN: (f64, f64) = (39.7465, -104.9925);
const DOWNTOWN_RADIUS: f64 = 1300.0;

/// Corners of the area without night stops, counterclockwise: 11th and Speer,
/// 11th and Grant, Grant and 23rd (Park Avenue West), I-25 and 23rd, and I-25
/// and Speer.
const NIGHT_STOP_CORE: [(f64, f64); 5] = [
    (39.7337, -104.9941),
    (39.7339, -104.9836),
    (39.7478, -104.9836),
    (39.7675, -104.9952),
    (39.7553, -105.0123),
];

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
    /// A sticker on the stop's sign keeps luggage and bicycles out of the
    /// bays.
    #[serde(default)]
    pub bays_closed: bool,
    pub placement: Placement,
    /// Federal rules or RTD require an announcement.
    pub announce: bool,
    /// Public names of the other routes which serve the stop or its station.
    pub connections: Vec<String>,
    pub downtown: bool,
    /// Inside the area where customers get off only at stops, also at night.
    pub night_stop_core: bool,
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
    pub mountain: Option<MountainRoad>,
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

/// A steep road which snow makes difficult.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MountainRoad {
    /// For example, `Boulder Canyon`.
    pub name: String,
    /// The last stop before the road, and the first stop after.
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vehicle {
    /// Fleet number, e.g., `6501`.
    pub number: String,
    pub class: VehicleClass,
    pub length: f32,
    pub combustion: bool,
    /// On the front.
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
            bike_rack: !spec.bikes_inside
                && !matches!(
                    spec.class,
                    VehicleClass::LightRail | VehicleClass::CommuterRail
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

/// Builds assignments from a service day.
pub struct Planner<'a> {
    day: &'a Day,
    routes_at: BTreeMap<u32, BTreeSet<u32>>,
}

impl<'a> Planner<'a> {
    pub fn new(day: &'a Day) -> Self {
        let net = &day.schedule.net;
        let mut routes_at: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        for pattern in &net.patterns {
            for s in &pattern.stops {
                routes_at
                    .entry(day.schedule.place_of(s.stop).0)
                    .or_default()
                    .insert(pattern.route.0);
            }
        }
        Self { day, routes_at }
    }

    /// A shift on one piece of a vehicle's work.
    pub fn assignment(
        &self,
        vehicle: VehicleIx,
        piece: &rtd_schedule::Piece,
        employee: impl Into<String>,
    ) -> Option<Assignment> {
        let work = self.day.vehicle(vehicle);
        let net = &self.day.schedule.net;
        let curated = &self.day.schedule.curated;
        let spec = &curated.specs[work.equipment.spec?.0 as usize];
        let numbers = &work.equipment.fleet_numbers;
        let mut car = Vehicle::new(
            numbers
                .first()
                .map_or_else(String::new, ToString::to_string),
            spec,
        );
        car.cars = numbers.len().clamp(1, 255) as u8;
        let division = work.garage.map_or_else(
            || "the division".into(),
            |g| curated.garages[g.0 as usize].name.clone(),
        );
        let trips: Vec<TripPlan> = piece.trips.clone().map(|i| self.trip(vehicle, i)).collect();
        let (first, last) = (trips.first()?, trips.last()?);
        let end = last.stops.len() - 1;
        let (start, end) = (
            if piece.relieves {
                Start::Relief {
                    place: first.stops[0].name.clone(),
                    at: piece.start,
                    stop: 0,
                }
            } else {
                Start::PullOut {
                    division: division.clone(),
                    at: piece.start,
                }
            },
            if piece.relieved {
                End::Relief {
                    place: last.stops[end].name.clone(),
                    at: piece.end,
                    stop: end,
                }
            } else {
                End::PullIn {
                    division,
                    at: piece.end,
                }
            },
        );
        let block = net.blocks[work.block.ix()].label.clone();
        Some(Assignment {
            // RTD's run numbers are not public.
            run: block.clone(),
            employee: employee.into(),
            pieces: vec![Piece {
                block,
                vehicle: car,
                start,
                trips,
                end,
            }],
            rest_before: None,
        })
    }

    /// The vehicle's trip at a position in its day.
    pub fn trip(&self, vehicle: VehicleIx, index: usize) -> TripPlan {
        let net = &self.day.schedule.net;
        let ix = self.day.vehicle(vehicle).trips[index];
        let line = self.day.timeline(vehicle, index);
        let pattern = line.pattern;
        let route = &net.routes[pattern.route.ix()];
        let shape = &net.shapes[pattern.shape.ix()];
        let class = service_class(route.mode, &route.short_name);
        let center = rtd_core::geo::project(DOWNTOWN.0, DOWNTOWN.1);
        let core = NIGHT_STOP_CORE.map(|(lat, lon)| rtd_core::geo::project(lat, lon));
        let mut stops: Vec<StopPlan> = pattern
            .stops
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let stop = &net.stops[s.stop.ix()];
                let [x, y, _] = stop.pos.map(f64::from);
                let at = DVec2::new(x, y);
                let downtown = center.distance(at) < DOWNTOWN_RADIUS;
                let night_stop_core = (0..core.len()).all(|i| {
                    let next = core[(i + 1) % core.len()];
                    (next - core[i]).perp_dot(at - core[i]) >= 0.0
                });
                let connections: Vec<String> = self.routes_at
                    [&self.day.schedule.place_of(s.stop).0]
                    .iter()
                    .filter(|&&r| r != pattern.route.0)
                    .map(|&r| net.routes[r as usize].short_name.clone())
                    .collect();
                StopPlan {
                    id: stop.id.clone(),
                    name: stop.name.clone(),
                    gate: stop.gate.clone(),
                    dist: f64::from(s.dist),
                    arrival: line.arrival(i),
                    departure: line.departure(i),
                    timepoint: s.timepoint,
                    pickup: s.pickup,
                    drop_off: s.drop_off,
                    bays_closed: false,
                    placement: Placement::Unknown,
                    announce: downtown
                        || !connections.is_empty()
                        || s.timepoint
                        || route.mode != Mode::Bus,
                    connections,
                    downtown,
                    night_stop_core,
                    free_running: FreeRunning::No,
                }
            })
            .collect();
        if class == ServiceClass::Local {
            mark_possible_free_running(&mut stops);
        }
        let mountain = mountain_road(&route.short_name, &shape.path, &shape.dist, &stops);
        if let Some(m) = mountain.as_ref().filter(|m| m.name == BOULDER_CANYON) {
            // RTD names no stops in public, so every stop in the canyon counts.
            for stop in &mut stops[m.from + 1..m.to] {
                stop.bays_closed = true;
            }
        }
        TripPlan {
            id: net.trips[ix.ix()].id.clone(),
            trip: Some(ix),
            route: route.short_name.clone(),
            headsign: pattern.headsign.clone(),
            mode: route.mode,
            class,
            path: shape.path.clone(),
            path_dist: shape.dist.clone(),
            stops,
            mountain,
        }
    }
}

const BOULDER_CANYON: &str = "Boulder Canyon";
/// Grade which makes a road a mountain road.
const MOUNTAIN_GRADE: f64 = 0.025;
/// Climb, or descent, over the whole road, in meters.
const MOUNTAIN_CLIMB: f64 = 250.0;

/// Finds the stops around the longest steady climb or descent.
fn mountain_road(
    route: &str,
    path: &[[f32; 3]],
    dist: &[f32],
    stops: &[StopPlan],
) -> Option<MountainRoad> {
    let height = |stop: &StopPlan| {
        let i = dist.partition_point(|&p| f64::from(p) < stop.dist);
        f64::from(path[i.min(path.len() - 1)][2])
    };
    let heights: Vec<f64> = stops.iter().map(height).collect();
    let mut best = (0.0, 0, 0);
    for sign in [1.0, -1.0] {
        // A gentle stretch may interrupt the climb, but costs as much as the
        // climb falls short of the grade.
        let (mut sum, mut from) = (0.0, 0);
        for i in 1..stops.len() {
            let run = stops[i].dist - stops[i - 1].dist;
            sum += sign * (heights[i] - heights[i - 1]) - MOUNTAIN_GRADE * run;
            if sum <= 0.0 {
                (sum, from) = (0.0, i);
            } else if sum > best.0 {
                best = (sum, from, i);
            }
        }
    }
    let (_, from, to) = best;
    if (heights[to] - heights[from]).abs() < MOUNTAIN_CLIMB {
        return None;
    }
    let name = if route.starts_with("NB") {
        BOULDER_CANYON
    } else {
        "the mountain road"
    };
    Some(MountainRoad {
        name: name.into(),
        from,
        to,
    })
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
            // The bus routes on RTD's airport page.
            "104L" | "145X" | "169L" | "AB1" | "AB2" | "AB3" | "AL" | "AT" | "ATA" => {
                ServiceClass::Airport
            }
            "FreeRide" | "MetroRide" => ServiceClass::Free,
            r if REGIONAL.iter().any(|p| r.starts_with(p)) => ServiceClass::Regional,
            _ => ServiceClass::Local,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mountain_road_is_the_long_climb() {
        let stop = |dist: f64| StopPlan {
            id: String::new(),
            name: String::new(),
            gate: None,
            dist,
            arrival: ServiceTime(0),
            departure: ServiceTime(0),
            timepoint: false,
            pickup: true,
            drop_off: true,
            bays_closed: false,
            placement: Placement::Unknown,
            announce: false,
            connections: Vec::new(),
            downtown: false,
            night_stop_core: false,
            free_running: FreeRunning::No,
        };
        let stops: Vec<StopPlan> = [0.0, 1000.0, 6000.0, 11000.0, 12000.0].map(stop).into();
        let dist: Vec<f32> = (0..=120).map(|i| 100.0 * i as f32).collect();
        let path = |grade: f32| -> Vec<[f32; 3]> {
            dist.iter()
                .map(|&d| [d, 0.0, grade * (d.clamp(1000.0, 11000.0) - 1000.0)])
                .collect()
        };
        let road = |grade| mountain_road("NB", &path(grade), &dist, &stops);
        assert_eq!(road(0.045).map(|m| (m.from, m.to)), Some((1, 3)));
        assert_eq!(road(-0.045).map(|m| (m.from, m.to)), Some((1, 3)));
        assert_eq!(road(0.01), None);
    }
}
