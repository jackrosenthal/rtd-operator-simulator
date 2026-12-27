use std::ops::Range;
use std::sync::Arc;

use glam::DVec3;
use jiff::civil::Date;
use rtd_core::network::*;
use rtd_core::time::ServiceTime;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::calendar::{self, DayType};
use crate::curated::{GarageIx, SpecIx};
use crate::fleet::{self, Equipment};
use crate::motion::{self, Placement};
use crate::{Schedule, Timeline, seeded};

/// Index into [`Day::vehicles`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VehicleIx(pub u32);

impl VehicleIx {
    pub fn ix(self) -> usize {
        self.0 as usize
    }
}

/// Everything scheduled on one service date, plus the previous date's blocks
/// which are still out after midnight.
///
/// Every time in the API is on the date's clock: seconds since the service day
/// began.  A trip left over from the previous day at 12:30 am is at 1800, and
/// the date's own trips after midnight are past 86400.
pub struct Day {
    pub schedule: Arc<Schedule>,
    pub date: Date,
    pub day_type: Option<DayType>,
    pub holiday: bool,
    pub vehicles: Vec<Vehicle>,
    pub(crate) index: motion::Index,
    pub(crate) calls: CallTable,
}

/// One vehicle, or one train, working a block on a service date.
#[derive(Clone, Debug)]
pub struct Vehicle {
    pub block: BlockIx,
    /// Service date of the block: the day's date, or the date before.
    pub date: Date,
    /// Add to a feed time to get a time on the day's clock.  Zero, except for
    /// a block from the previous date.
    pub shift: i32,
    pub mode: Mode,
    pub garage: Option<GarageIx>,
    pub equipment: Equipment,
    /// In order, without overlaps.
    pub trips: Vec<TripIx>,
    pub(crate) legs: Vec<motion::Leg>,
}

impl Vehicle {
    /// Leaves the garage, or arrives at the first stop when the garage is
    /// unknown.
    pub fn pull_out(&self) -> ServiceTime {
        self.legs[0].start
    }

    /// Reaches the garage, or leaves the last stop when the garage is unknown.
    pub fn pull_in(&self) -> ServiceTime {
        self.legs[self.legs.len() - 1].end
    }

    /// Working day in order: pull-out, trips, layovers, deadheads, pull-in.
    pub fn legs(&self) -> &[motion::Leg] {
        &self.legs
    }
}

/// A scheduled stop event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    pub arrival: ServiceTime,
    pub departure: ServiceTime,
    pub vehicle: VehicleIx,
    /// Position in [`Vehicle::trips`].
    pub trip: u16,
    /// Position in [`Pattern::stops`].
    pub seq: u16,
}

/// A bus which a garage keeps.
#[derive(Clone, Debug)]
pub struct Kept {
    pub number: u32,
    pub spec: SpecIx,
    /// The day's pull-outs, each with the pull-in.
    pub work: Vec<[ServiceTime; 2]>,
}

impl Kept {
    /// Whether the bus stands in the garage at `t`.
    pub fn home(&self, t: f64) -> bool {
        let out = |w: &[ServiceTime; 2]| (f64::from(w[0].0)..f64::from(w[1].0)).contains(&t);
        !self.work.iter().any(out)
    }
}

pub(crate) struct CallTable {
    /// Per stop, the range of `calls`; one longer than the stops.
    starts: Vec<u32>,
    /// By stop, and then by departure.
    calls: Vec<Call>,
}

impl CallTable {
    fn build(net: &Network, vehicles: &[Vehicle]) -> Self {
        let mut starts = vec![0u32; net.stops.len() + 1];
        let trips = || {
            vehicles.iter().enumerate().flat_map(|(v, vehicle)| {
                vehicle.trips.iter().enumerate().map(move |(i, &trip)| {
                    let line = Timeline::new(net, trip, vehicle.shift);
                    (VehicleIx(v as u32), i as u16, line)
                })
            })
        };
        for (_, _, line) in trips() {
            for s in &line.pattern.stops {
                starts[s.stop.ix() + 1] += 1;
            }
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let empty = Call {
            arrival: ServiceTime(0),
            departure: ServiceTime(0),
            vehicle: VehicleIx(0),
            trip: 0,
            seq: 0,
        };
        let mut calls = vec![empty; starts[net.stops.len()] as usize];
        let mut next = starts.clone();
        for (vehicle, trip, line) in trips() {
            for (seq, s) in line.pattern.stops.iter().enumerate() {
                let slot = &mut next[s.stop.ix()];
                calls[*slot as usize] = Call {
                    arrival: line.arrival(seq),
                    departure: line.departure(seq),
                    vehicle,
                    trip,
                    seq: seq as u16,
                };
                *slot += 1;
            }
        }
        for w in starts.windows(2) {
            calls[w[0] as usize..w[1] as usize].sort_by_key(|c| (c.departure, c.vehicle, c.trip));
        }
        Self { starts, calls }
    }

    pub(crate) fn at(&self, stop: StopIx) -> &[Call] {
        &self.calls[self.starts[stop.ix()] as usize..self.starts[stop.ix() + 1] as usize]
    }
}

impl Day {
    pub(crate) fn new(schedule: Arc<Schedule>, date: Date) -> Self {
        let net = &schedule.net;
        let mut vehicles = Vec::new();
        if let Ok(before) = date.yesterday() {
            let shift = -calendar::service_day_length(before);
            vehicles = working(&schedule, before, shift);
            vehicles.retain(|v| v.pull_in().0 > 0);
        }
        vehicles.extend(working(&schedule, date, 0));
        Self {
            day_type: calendar::day_type(net, date),
            holiday: calendar::is_holiday(net, date),
            index: motion::Index::build(&schedule, &vehicles),
            calls: CallTable::build(net, &vehicles),
            date,
            vehicles,
            schedule,
        }
    }

    pub fn vehicle(&self, v: VehicleIx) -> &Vehicle {
        &self.vehicles[v.ix()]
    }

    /// Fleet numbers of a type, best first for the work of `v`: the number which
    /// the schedule gives `v`, then vehicles which stay in the garage all day,
    /// and then those out on other work, each from the garage of `v` first.
    pub fn fleet(&self, v: VehicleIx, spec: SpecIx) -> Vec<u32> {
        let vehicle = self.vehicle(v);
        let curated = &self.schedule.curated;
        let given = vehicle.equipment.fleet_numbers.first();
        let given = given.filter(|_| vehicle.equipment.spec == Some(spec));
        let others = self.vehicles.iter();
        let out: FxHashSet<u32> = others
            .flat_map(|v| v.equipment.fleet_numbers.iter().copied())
            .collect();
        let home = vehicle
            .garage
            .and_then(|g| curated.rosters.get(&(g, spec)))
            .map_or(&[][..], Vec::as_slice);
        let day = calendar::ymd(self.date);
        let mut all = curated.kept(spec);
        all.sort_by_key(|n| {
            (
                Some(n) != given,
                out.contains(n),
                !home.contains(n),
                seeded::hash((*n, day)),
            )
        });
        all
    }

    /// The buses which a garage keeps, the next to leave after midnight first,
    /// and the spares last.
    pub fn kept(&self, garage: GarageIx) -> Vec<Kept> {
        let mut work: FxHashMap<u32, Vec<[ServiceTime; 2]>> = FxHashMap::default();
        for v in self.vehicles.iter().filter(|v| v.mode == Mode::Bus) {
            for &n in &v.equipment.fleet_numbers {
                let spans = work.entry(n).or_default();
                spans.push([v.pull_out(), v.pull_in()]);
            }
        }
        let rosters = self.schedule.curated.rosters.iter();
        let mut out: Vec<Kept> = rosters
            .filter(|((g, _), _)| *g == garage)
            .flat_map(|((_, spec), numbers)| numbers.iter().map(move |n| (*spec, *n)))
            .map(|(spec, number)| Kept {
                number,
                spec,
                work: work.remove(&number).unwrap_or_default(),
            })
            .collect();
        out.sort_by_key(|k| {
            let leaves = k.work.iter().map(|w| w[0].0).filter(|t| *t >= 0).min();
            (leaves.unwrap_or(i32::MAX), k.number)
        });
        out
    }

    /// The vehicle working a block, e.g., to follow a vehicle from one `Day`
    /// to the next at midnight.
    pub fn find(&self, block: BlockIx, date: Date) -> Option<VehicleIx> {
        self.vehicles
            .iter()
            .position(|v| v.block == block && v.date == date)
            .map(|i| VehicleIx(i as u32))
    }

    pub fn timeline(&self, v: VehicleIx, trip: usize) -> Timeline<'_> {
        let vehicle = self.vehicle(v);
        Timeline::new(&self.schedule.net, vehicle.trips[trip], vehicle.shift)
    }

    pub fn ids(&self) -> impl Iterator<Item = VehicleIx> + use<> {
        (0..self.vehicles.len() as u32).map(VehicleIx)
    }

    /// Vehicles between pull-out and pull-in at `t`.
    pub fn active(&self, t: f64) -> impl Iterator<Item = VehicleIx> + '_ {
        self.ids().filter(move |&v| {
            let v = self.vehicle(v);
            (v.pull_out().0 as f64..v.pull_in().0 as f64).contains(&t)
        })
    }

    /// Where the vehicle should be, or `None` before pull-out and after
    /// pull-in.
    pub fn place(&self, v: VehicleIx, t: f64) -> Option<Placement> {
        motion::place(&self.schedule, self.vehicle(v), v, t)
    }

    /// Replaces `out` with every scheduled vehicle within `radius` of
    /// `center` at `t`, ignoring height.
    pub fn near(&self, center: DVec3, radius: f64, t: f64, out: &mut Vec<Placement>) {
        out.clear();
        for v in self.index.candidates(center.truncate(), radius, t) {
            if let Some(p) = self.place(v, t)
                && p.pos.truncate().distance_squared(center.truncate()) <= radius * radius
            {
                out.push(p);
            }
        }
    }
}

/// Builds the vehicles for the blocks of one service date.
fn working(schedule: &Schedule, date: Date, shift: i32) -> Vec<Vehicle> {
    let net = &schedule.net;
    let on = calendar::services_on(net, date);
    let mut blocks: FxHashMap<BlockIx, Vec<TripIx>> = FxHashMap::default();
    for (i, t) in net.trips.iter().enumerate() {
        if on.contains(&t.service) {
            blocks.entry(t.block).or_default().push(TripIx(i as u32));
        }
    }
    let mut blocks: Vec<_> = blocks.into_iter().collect();
    blocks.sort_by(|a, b| {
        let key = |ix: BlockIx| (&net.blocks[ix.ix()].label, ix);
        key(a.0).cmp(&key(b.0))
    });
    let mut vehicles: Vec<_> = blocks
        .into_iter()
        .map(|(block, trips)| {
            let trips = without_overlaps(net, trips);
            let garage = schedule.curated.garage_for(net, block);
            Vehicle {
                block,
                date,
                shift,
                mode: net.routes[net.patterns[net.trips[trips[0].ix()].pattern.ix()]
                    .route
                    .ix()]
                .mode,
                legs: motion::legs(schedule, &trips, shift, garage),
                garage,
                equipment: Equipment::default(),
                trips,
            }
        })
        .collect();
    fleet::assign(schedule, date, &mut vehicles);
    vehicles
}

/// Runboards may overlap for a few days, which would send one vehicle on two
/// trips at once.  Keeps the trips of the runboard that starts later.
fn without_overlaps(net: &Network, mut trips: Vec<TripIx>) -> Vec<TripIx> {
    let span = |t: TripIx| -> Range<i32> {
        let line = Timeline::new(net, t, 0);
        line.start().0..line.end().0
    };
    let newness = |t: TripIx| net.services[net.trips[t.ix()].service.ix()].start_date;
    trips.sort_by_key(|&t| (net.trips[t.ix()].start, t));
    let mut out: Vec<TripIx> = Vec::with_capacity(trips.len());
    'trips: for t in trips {
        while let Some(&last) = out.last() {
            if span(last).end <= span(t).start {
                break;
            }
            if newness(last) >= newness(t) {
                continue 'trips;
            }
            out.pop();
        }
        out.push(t);
    }
    out
}
