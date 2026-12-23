//! Where a vehicle should be at a given time.

use glam::{DVec2, DVec3};
use rtd_core::network::*;
use rtd_core::time::ServiceTime;

use crate::curated::GarageIx;
use crate::day::{Vehicle, VehicleIx};
use crate::{Schedule, Timeline};

/// Road distance over straight-line distance, for estimated deadheads.
const DETOUR: f64 = 1.35;
/// Average deadhead speed in m/s.
const DEADHEAD_SPEED: f64 = 11.0;
/// Average speed in m/s when changing gates or tracks.
const REPOSITION_SPEED: f64 = 4.0;
/// Seconds at the first stop before the first trip, after an estimated
/// pull-out.
const READY: i32 = 300;
/// Seconds at the last stop to let everyone off.
const UNLOAD: i32 = 60;
/// Stops closer than this share one layover position.
const SAME_PLACE: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegKind {
    /// Garage to the first stop; the path and time are estimates.
    PullOut,
    /// Position in [`Vehicle::trips`].
    Trip(u16),
    /// Standing at the last stop of the trip, unloading.
    Unload(u16),
    /// Moving from the end of one trip to the start of the next; the path is an
    /// estimate.  Holds the next trip.
    Deadhead(u16),
    /// Standing at the first stop of the trip, waiting to leave.
    Layover(u16),
    /// Last stop to the garage; the path and time are estimates.
    PullIn,
}

#[derive(Clone, Copy, Debug)]
pub struct Leg {
    pub kind: LegKind,
    pub start: ServiceTime,
    pub end: ServiceTime,
    /// Ends of the straight line for a pull-out, pull-in, or deadhead.
    pub from: DVec3,
    pub to: DVec3,
}

/// Scheduled position of a vehicle.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub vehicle: VehicleIx,
    pub leg: LegKind,
    /// Front of the vehicle.  On a trip, the point lies on the shape's path;
    /// otherwise on a straight line, which ignores roads.
    pub pos: DVec3,
    /// Radians counterclockwise from east.
    pub heading: f64,
    /// m/s
    pub speed: f64,
    /// Meters along the trip's shape; 0 when not on a trip.
    pub dist: f64,
    /// Position in [`Pattern::stops`] of the stop being served or approached.
    pub next_stop: u16,
    pub at_stop: bool,
}

pub(crate) fn legs(
    schedule: &Schedule,
    trips: &[TripIx],
    shift: i32,
    garage: Option<GarageIx>,
) -> Vec<Leg> {
    let net = &schedule.net;
    let end_pos = |t: TripIx, last: bool| {
        let pattern = &net.patterns[net.trips[t.ix()].pattern.ix()];
        let shape = &net.shapes[pattern.shape.ix()];
        let i = if last { pattern.stops.len() - 1 } else { 0 };
        along(shape, pattern.stops[i].dist as f64).0
    };
    let garage = garage.map(|g| schedule.curated.garages[g.0 as usize].pos);
    let travel = |a: DVec3, b: DVec3| {
        (a.truncate().distance(b.truncate()) * DETOUR / DEADHEAD_SPEED).ceil() as i32
    };
    let standing = |kind, start, end, at| Leg {
        kind,
        start: ServiceTime(start),
        end: ServiceTime(end),
        from: at,
        to: at,
    };
    let mut out = Vec::with_capacity(trips.len() * 3 + 3);

    let first = Timeline::new(net, trips[0], shift).start().0;
    let at = end_pos(trips[0], false);
    // A garage's elevation is unknown, so use the stop's.
    if let Some(g) = garage.map(|g| g.with_z(at.z)) {
        let leave = first - READY - travel(g, at);
        out.push(Leg {
            to: at,
            ..standing(LegKind::PullOut, leave, first - READY, g)
        });
    }
    out.push(standing(LegKind::Layover(0), first - READY, first, at));

    for (i, &t) in trips.iter().enumerate() {
        let line = Timeline::new(net, t, shift);
        let (start, end) = (line.start().0, line.end().0);
        let stop = end_pos(t, true);
        out.push(Leg {
            to: stop,
            ..standing(LegKind::Trip(i as u16), start, end, end_pos(t, false))
        });
        let ix = i as u16;
        let Some(&next) = trips.get(i + 1) else {
            out.push(standing(LegKind::Unload(ix), end, end + UNLOAD, stop));
            if let Some(g) = garage.map(|g| g.with_z(stop.z)) {
                let arrive = end + UNLOAD + travel(stop, g);
                out.push(Leg {
                    to: g,
                    ..standing(LegKind::PullIn, end + UNLOAD, arrive, stop)
                });
            }
            break;
        };
        let leave = Timeline::new(net, next, shift).start().0;
        let gate = end_pos(next, false);
        let gap = leave - end;
        let distance = stop.truncate().distance(gate.truncate());
        if gap <= 0 {
            continue;
        }
        if distance < SAME_PLACE {
            out.push(standing(LegKind::Layover(ix + 1), end, leave, gate));
            continue;
        }
        let speed = if distance < 400.0 {
            REPOSITION_SPEED
        } else {
            DEADHEAD_SPEED
        };
        let unload = UNLOAD.min(gap / 4);
        let moving = ((distance * DETOUR / speed).ceil() as i32).min(gap - unload);
        let ready = end + unload + moving;
        out.push(standing(LegKind::Unload(ix), end, end + unload, stop));
        out.push(Leg {
            to: gate,
            ..standing(LegKind::Deadhead(ix + 1), end + unload, ready, stop)
        });
        if ready < leave {
            out.push(standing(LegKind::Layover(ix + 1), ready, leave, gate));
        }
    }
    out
}

/// Point and heading at a distance along a shape.
pub fn along(shape: &Shape, dist: f64) -> (DVec3, f64) {
    let p = |i: usize| DVec3::from(shape.path[i].map(f64::from));
    let i = shape
        .dist
        .partition_point(|&d| d as f64 <= dist)
        .clamp(1, shape.dist.len() - 1);
    let (a, b) = (p(i - 1), p(i));
    let (d0, d1) = (shape.dist[i - 1] as f64, shape.dist[i] as f64);
    let f = if d1 > d0 {
        ((dist - d0) / (d1 - d0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = b - a;
    (a + d * f, d.y.atan2(d.x))
}

/// Distance covered and speed `t` seconds into a stop-to-stop run of `length`
/// meters and `time` seconds, speeding up and slowing down at `accel`.
fn stop_to_stop(length: f64, time: f64, accel: f64, t: f64) -> (f64, f64) {
    if time <= 0.0 || length <= 0.0 {
        return (length, 0.0);
    }
    // Hurried schedules need a stronger acceleration to cover the length.
    let a = accel.max(4.0 * length / (time * time));
    let root = ((a * time).powi(2) - 4.0 * a * length).max(0.0).sqrt();
    let cruise = (a * time - root) / 2.0;
    let ramp = cruise / a;
    if t < ramp {
        (a * t * t / 2.0, a * t)
    } else if t < time - ramp {
        (cruise * (t - ramp / 2.0), cruise)
    } else {
        let left = (time - t).max(0.0);
        (length - a * left * left / 2.0, a * left)
    }
}

/// `(acceleration, dwell)`: the feed gives most stops no dwell, so vehicles
/// arrive slightly ahead of the scheduled time.
fn habits(mode: Mode) -> (f64, f64) {
    match mode {
        Mode::Bus => (0.9, 8.0),
        Mode::LightRail => (1.0, 20.0),
        Mode::CommuterRail => (0.9, 35.0),
    }
}

struct Progress {
    dist: f64,
    speed: f64,
    stop: usize,
    at_stop: bool,
}

fn progress(line: &Timeline, mode: Mode, t: f64) -> Progress {
    let n = line.pattern.stops.len();
    // First stop with a departure after `t`.
    let i = line.stops_departed(t).min(n - 1);
    let to = line.pattern.stops[i].dist as f64;
    let waiting = Progress {
        dist: to,
        speed: 0.0,
        stop: i,
        at_stop: true,
    };
    if i == 0 {
        return waiting;
    }
    let from = line.pattern.stops[i - 1].dist as f64;
    let left = line.departure(i - 1).0 as f64;
    let (accel, dwell) = habits(mode);
    let mut arrive = line.arrival(i).0 as f64;
    if line.arrival(i) == line.departure(i) {
        arrive -= dwell.min((arrive - left) * 0.25);
    }
    if t >= arrive {
        return waiting;
    }
    let (covered, speed) = stop_to_stop(to - from, arrive - left, accel, t - left);
    Progress {
        dist: from + covered,
        speed,
        stop: i,
        at_stop: false,
    }
}

pub(crate) fn place(
    schedule: &Schedule,
    vehicle: &Vehicle,
    ix: VehicleIx,
    t: f64,
) -> Option<Placement> {
    let i = vehicle.legs.partition_point(|l| l.end.0 as f64 <= t);
    let leg = vehicle.legs.get(i).filter(|l| l.start.0 as f64 <= t)?;
    let net = &schedule.net;
    let still = |heading| Placement {
        vehicle: ix,
        leg: leg.kind,
        pos: leg.from,
        heading,
        speed: 0.0,
        dist: 0.0,
        next_stop: 0,
        at_stop: true,
    };
    let line = |i: u16| Timeline::new(net, vehicle.trips[i as usize], vehicle.shift);
    let shape = |l: &Timeline| &net.shapes[l.pattern.shape.ix()];
    Some(match leg.kind {
        LegKind::Trip(i) => {
            let line = line(i);
            let p = progress(&line, vehicle.mode, t);
            let (pos, heading) = along(shape(&line), p.dist);
            Placement {
                pos,
                heading,
                speed: p.speed,
                dist: p.dist,
                next_stop: p.stop as u16,
                at_stop: p.at_stop,
                ..still(0.0)
            }
        }
        LegKind::Unload(i) => {
            let line = line(i);
            let stop = line.pattern.stops.len() - 1;
            let dist = line.pattern.stops[stop].dist as f64;
            Placement {
                dist,
                next_stop: stop as u16,
                ..still(along(shape(&line), dist).1)
            }
        }
        LegKind::Layover(i) => {
            let line = line(i);
            let dist = line.pattern.stops[0].dist as f64;
            Placement {
                dist,
                ..still(along(shape(&line), dist).1)
            }
        }
        LegKind::PullOut | LegKind::PullIn | LegKind::Deadhead(_) => {
            let d = leg.to - leg.from;
            let time = (leg.end - leg.start) as f64;
            let f = ((t - leg.start.0 as f64) / time).clamp(0.0, 1.0);
            Placement {
                pos: leg.from + d * f,
                speed: d.length() / time,
                at_stop: false,
                ..still(d.y.atan2(d.x))
            }
        }
    })
}

/// Seconds per time slice of the index.
const SLICE: i32 = 600;

/// For each slice of the day, the box every moving vehicle stays inside.
pub(crate) struct Index {
    first: i32,
    slices: Vec<Vec<Entry>>,
}

struct Entry {
    vehicle: VehicleIx,
    min: [f32; 2],
    max: [f32; 2],
}

impl Index {
    pub fn build(schedule: &Schedule, vehicles: &[Vehicle]) -> Self {
        let slice = |t: i32| t.div_euclid(SLICE);
        let first = vehicles.iter().map(|v| slice(v.pull_out().0)).min();
        let last = vehicles.iter().map(|v| slice(v.pull_in().0)).max();
        let (Some(first), Some(last)) = (first, last) else {
            return Self {
                first: 0,
                slices: vec![],
            };
        };
        let mut slices: Vec<Vec<Entry>> = Vec::new();
        slices.resize_with((last - first + 1) as usize, Vec::new);
        for (v, vehicle) in vehicles.iter().enumerate() {
            for s in slice(vehicle.pull_out().0)..=slice(vehicle.pull_in().0) {
                let (min, max) = extent(schedule, vehicle, s * SLICE, (s + 1) * SLICE);
                slices[(s - first) as usize].push(Entry {
                    vehicle: VehicleIx(v as u32),
                    min: (min - 1.0).as_vec2().to_array(),
                    max: (max + 1.0).as_vec2().to_array(),
                });
            }
        }
        Self { first, slices }
    }

    pub fn candidates(
        &self,
        center: DVec2,
        radius: f64,
        t: f64,
    ) -> impl Iterator<Item = VehicleIx> + '_ {
        let i = (t / SLICE as f64).floor() as i32 - self.first;
        let entries = usize::try_from(i).ok().and_then(|i| self.slices.get(i));
        let (min, max) = (
            (center - radius).as_vec2().to_array(),
            (center + radius).as_vec2().to_array(),
        );
        entries
            .into_iter()
            .flatten()
            .filter(move |e| (0..2).all(|a| e.min[a] <= max[a] && e.max[a] >= min[a]))
            .map(|e| e.vehicle)
    }
}

/// Bounds of everywhere the vehicle goes between two times.
fn extent(schedule: &Schedule, vehicle: &Vehicle, from: i32, to: i32) -> (DVec2, DVec2) {
    let net = &schedule.net;
    let (mut min, mut max) = (DVec2::MAX, DVec2::MIN);
    let mut add = |p: DVec2| {
        min = min.min(p);
        max = max.max(p);
    };
    for leg in &vehicle.legs {
        if leg.end.0 < from || leg.start.0 > to {
            continue;
        }
        let LegKind::Trip(i) = leg.kind else {
            add(leg.from.truncate());
            add(leg.to.truncate());
            continue;
        };
        let line = Timeline::new(net, vehicle.trips[i as usize], vehicle.shift);
        let shape = &net.shapes[line.pattern.shape.ix()];
        let d0 = progress(&line, vehicle.mode, from as f64).dist;
        let d1 = progress(&line, vehicle.mode, to as f64).dist;
        add(along(shape, d0).0.truncate());
        add(along(shape, d1).0.truncate());
        let i0 = shape.dist.partition_point(|&d| (d as f64) < d0);
        let i1 = shape.dist.partition_point(|&d| (d as f64) < d1);
        for p in &shape.path[i0..i1] {
            add(DVec2::new(p[0] as f64, p[1] as f64));
        }
    }
    (min, max)
}
