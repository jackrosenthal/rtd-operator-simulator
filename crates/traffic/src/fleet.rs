//! RTD's buses on their schedules.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use glam::{DVec2, DVec3, I64Vec2};
use rand::{Rng, RngExt, SeedableRng};
use rand_distr::StandardNormal;
use rand_pcg::Pcg32;
use rtd_core::curbs::{Bay, measured};
use rtd_core::network::{Mode, Network, ShapeIx, Stop, StopIx};
use rtd_core::time::ServiceTime;
use rtd_core::world::{RoadClass, RoadGraph};
use rtd_schedule::{Day, DayType, LegKind, Placement, Schedule, VehicleIx};
use rtd_world::surface::Ground;
use rtd_world::{Driver as Router, RoadPath, World};
use rustc_hash::FxHashMap;

use crate::course::{Course, Place, Track};
use crate::drive::Temper;
use crate::geom::{Line, Rect};
use crate::others::Visitor;
use crate::space::{Body, Owner};
use crate::streets::Streets;
use crate::traffic::{AXLE, Cause, Driver, Goal, PlayerKind, Role, Traffic, hash, place};
use crate::vehicle::*;

/// Buses appear and disappear this far from the player, in meters.
const ENTER: f64 = 700.0;
const LEAVE: f64 = 800.0;
/// Buses to and from garages follow a planned way for about this long.
const FAR: f64 = 1500.0;
/// Seconds of driving after which a way is no use.  Without a limit, the search
/// for a way which does not exist covers the whole district.
pub(crate) const LONGEST: f64 = 300.0;

/// Meters from the middle of a bus which its driver wants free on either side
/// to go past something which stands.
pub const ELBOW_ROOM: f64 = 1.55;

/// Where a layover would block a traffic lane, a bus which has to wait longer
/// than these seconds drives off, and comes back just before the trip.
const LONG: f64 = 480.0;
/// Seconds before a trip when its bus comes back.
const DUE: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Drives to the stop at a position in the pattern.
    Toward(usize),
    /// Stands at a stop until a time.
    Serving(usize, f64),
    /// Lets everyone off at the last stop until a time.
    Unloading(f64),
    /// Drives to the first stop of the next trip.
    Repositioning,
    /// Waits for the trip to start.
    Layover,
    PullIn,
}

/// Position of RTD's schedule in [`Traffic::fleets`], and of the other
/// operators'.
pub(crate) const RTD: usize = 0;
pub(crate) const OTHERS: usize = 1;

/// A bus at work.
pub struct Run {
    /// [`RTD`] or [`OTHERS`].
    pub fleet: usize,
    pub vehicle: VehicleIx,
    pub trip: usize,
    pub phase: Phase,
    pub track: Arc<Track>,
    /// The stop which the driver has decided to serve.
    skip: Option<usize>,
    /// Course meters of the stop which the bus last served.
    left: f64,
    /// Course meters of the stop which the driver heads for.
    next: f64,
    /// Where to stand for the stop at a distance.
    curb: Option<(f64, f64)>,
    /// Stop served or approached, and seconds behind schedule.
    next_stop: usize,
    late: f64,
    /// Position in [`Track::strips`] of the shoulder in use, and whether the
    /// bus wants to get back into the lane.
    pub strip: Option<usize>,
    pub leaves: bool,
    /// Mean speed of the traffic beside the shoulder.
    pub beside: Option<f64>,
}

impl Run {
    /// Signals into and out of stops.
    pub fn signal(&self, x: f64) -> Option<Turning> {
        match self.phase {
            Phase::Toward(_) if x - self.left < 18.0 && x >= self.left - 2.0 => Some(Turning::Left),
            Phase::Toward(_) if self.next > x && self.next - x < 45.0 => Some(Turning::Right),
            _ if self.leaves => Some(Turning::Left),
            _ => None,
        }
    }
}

impl Run {
    /// Whether the bus is about to stop for riders or a layover within some
    /// meters, instead of driving on.
    pub fn stops_within(&self, course: &Course, x: f64, reach: f64) -> bool {
        match self.phase {
            Phase::Toward(k) => self.skip == Some(k) && self.next - x < reach,
            Phase::Repositioning => course.end() - x < reach,
            _ => true,
        }
    }

    /// Meters to the next stop, where the bus is about to stop there.
    pub fn stop_ahead(&self, x: f64) -> Option<f64> {
        let stops = matches!(self.phase, Phase::Toward(k) if self.skip == Some(k));
        stops.then_some(self.next - x)
    }
}

/// Steps between ordering a track and using the track.  Fixed, so that the
/// speed of the machine does not change what happens.
const SURVEY: u64 = 40;

/// Lays out the tracks of whole shapes on another thread.
struct Surveyor {
    orders: Sender<ShapeIx>,
    finished: Receiver<(ShapeIx, Arc<Track>)>,
    /// The step when each ordered track is due.
    due: FxHashMap<ShapeIx, u64>,
    /// Finished, but not due yet.
    early: FxHashMap<ShapeIx, Arc<Track>>,
}

impl Surveyor {
    fn new(schedule: Arc<Schedule>, graph: Arc<RoadGraph>) -> Self {
        let (orders, inbox) = channel::<ShapeIx>();
        let (out, finished) = channel();
        std::thread::spawn(move || {
            for shape in inbox {
                let track = survey(&schedule.net, shape, &graph);
                if out.send((shape, track)).is_err() {
                    return;
                }
            }
        });
        Self {
            orders,
            finished,
            due: FxHashMap::default(),
            early: FxHashMap::default(),
        }
    }
}

fn survey(net: &Network, shape: ShapeIx, graph: &RoadGraph) -> Arc<Track> {
    let path = RoadPath::from_shape(graph, &net.shapes[shape.ix()]);
    Arc::new(Track::new(graph, &path))
}

pub struct Fleet {
    pub day: Arc<Day>,
    seed: u64,
    surveyor: Option<Surveyor>,
    tracks: FxHashMap<ShapeIx, Arc<Track>>,
    /// Ways between trips and to garages, by their ends in 10 m steps.
    routes: FxHashMap<(I64Vec2, I64Vec2), Option<Arc<Track>>>,
    /// Delay at the start and the end of each trip.
    delays: FxHashMap<(VehicleIx, u16), (f64, f64)>,
    /// Difference between the simulated and the modeled delay when a vehicle
    /// left the simulated area, and when.
    drift: FxHashMap<VehicleIx, (f64, f64)>,
    /// Until when each vehicle is too far away to matter.
    asleep: Vec<f64>,
    /// Vehicles simulated now.
    pub active: FxHashMap<VehicleIx, VehicleId>,
}

impl Fleet {
    pub fn new(seed: u64, day: Arc<Day>) -> Self {
        Self {
            asleep: vec![f64::NEG_INFINITY; day.vehicles.len()],
            day,
            seed,
            surveyor: None,
            tracks: FxHashMap::default(),
            routes: FxHashMap::default(),
            delays: FxHashMap::default(),
            drift: FxHashMap::default(),
            active: FxHashMap::default(),
        }
    }

    pub fn clear(&mut self) {
        self.active.clear();
        self.asleep.fill(f64::NEG_INFINITY);
    }

    pub fn track(&mut self, net: &Network, shape: ShapeIx, streets: &mut Streets) -> Arc<Track> {
        self.fetch(shape);
        self.tracks
            .entry(shape)
            .or_insert_with(|| survey(net, shape, &streets.graph))
            .clone()
    }

    /// Whether the track of a shape is known.  When unknown, orders the track,
    /// which a later step then finds.
    fn surveyed(
        &mut self,
        schedule: &Arc<Schedule>,
        shape: ShapeIx,
        graph: &Arc<RoadGraph>,
        step: u64,
    ) -> bool {
        if self.tracks.contains_key(&shape) {
            return true;
        }
        let surveyor = self
            .surveyor
            .get_or_insert_with(|| Surveyor::new(schedule.clone(), graph.clone()));
        let Some(&due) = surveyor.due.get(&shape) else {
            surveyor.due.insert(shape, step + SURVEY);
            return surveyor.orders.send(shape).is_err();
        };
        if step < due {
            return false;
        }
        self.fetch(shape);
        true
    }

    /// Takes an ordered track from the surveyor, and waits for the track if
    /// need be.
    fn fetch(&mut self, shape: ShapeIx) {
        let Some(surveyor) = &mut self.surveyor else {
            return;
        };
        if surveyor.due.remove(&shape).is_none() {
            return;
        }
        let track = loop {
            if let Some(t) = surveyor.early.remove(&shape) {
                break t;
            }
            let Ok((s, track)) = surveyor.finished.recv() else {
                return;
            };
            surveyor.early.insert(s, track);
        };
        self.tracks.insert(shape, track);
    }

    /// Seconds behind schedule at the start and the end of a trip, drawn from
    /// observed delays.  A late block tends to stay late.
    fn trip_delay(&mut self, day: &Day, v: VehicleIx, trip: usize) -> (f64, f64) {
        if let Some(d) = self.delays.get(&(v, trip as u16)) {
            return *d;
        }
        // The trips before come first, for the ones after to find.
        if let Some(before) = trip.checked_sub(1) {
            self.trip_delay(day, v, before);
        }
        let d = self.model(day, v, trip);
        self.delays.insert((v, trip as u16), d);
        d
    }

    fn model(&self, day: &Day, v: VehicleIx, trip: usize) -> (f64, f64) {
        if let Some(d) = self.delays.get(&(v, trip as u16)) {
            return *d;
        }
        let line = day.timeline(v, trip);
        let vehicle = day.vehicle(v);
        // Each trip shares some of the luck of the ones before.
        let luck = |k: usize| -> f64 {
            let key = (self.seed, vehicle.block.0, vehicle.shift, k as u32);
            Pcg32::seed_from_u64(hash(key)).sample(StandardNormal)
        };
        let first = trip.saturating_sub(4);
        let z = (first + 1..=trip).fold(luck(first), |z, k| 0.6 * z + 0.8 * luck(k));
        let day_type = day.day_type.unwrap_or(DayType::Weekday);
        let time = ServiceTime(line.start().0 - vehicle.shift);
        let (route, direction) = (line.pattern.route, line.pattern.direction);
        let schedule = &day.schedule;
        let ready = schedule
            .typical_start(route, direction, day_type, time)
            .map_or(8.0 + 12.0 * z.max(0.0), |d| percentile(&d.percentiles, z))
            .max(8.0);
        let start = if trip == 0 {
            ready
        } else {
            let before = self.model(day, v, trip - 1).1;
            let rest = (line.start() - day.timeline(v, trip - 1).end()) as f64;
            // Dispatch steps in when a block falls behind: more than 5 minutes
            // carried over would make far more late starts than observed.
            (before - (rest - 60.0).max(0.0)).min(300.0).max(ready)
        };
        let observed = schedule.typical_delay(route, direction, day_type, time);
        // The observed delays are averages over the whole trip.
        let typical = percentile(&observed.percentiles, z);
        let length = (line.end() - line.start()) as f64;
        let end = (2.0 * typical - start).min(1.7 * typical.max(0.0));
        let end = end.max(start - 0.1 * length).max(-30.0);
        (start, end)
    }

    /// Seconds behind schedule that a trip is likely to be when due at `t`.
    pub fn forecast(&self, day: &Day, v: VehicleIx, trip: usize, t: f64) -> f64 {
        let (a, b) = self.model(day, v, trip);
        let line = day.timeline(v, trip);
        let (start, end) = (f64::from(line.start().0), f64::from(line.end().0));
        a + (b - a) * (t - start) / (end - start).max(1.0) + self.drifted(v, t)
    }

    fn drifted(&self, v: VehicleIx, t: f64) -> f64 {
        let drift = self.drift.get(&v);
        drift.map_or(0.0, |(at, d)| d * (-(t - at).abs() / 900.0).exp())
    }

    pub fn delay(&mut self, day: &Day, v: VehicleIx, t: f64) -> f64 {
        let legs = day.vehicle(v).legs();
        let i = legs
            .partition_point(|l| (l.end.0 as f64) <= t)
            .min(legs.len() - 1);
        let leg = &legs[i];
        let into = (t - leg.start.0 as f64).max(0.0);
        let modeled = match leg.kind {
            LegKind::Trip(k) => {
                let (a, b) = self.trip_delay(day, v, k as usize);
                a + (b - a) * into / ((leg.end - leg.start) as f64).max(1.0)
            }
            LegKind::PullOut => 0.0,
            LegKind::Layover(k) | LegKind::Deadhead(k) => {
                let (start, _) = self.trip_delay(day, v, k as usize);
                let before = k
                    .checked_sub(1)
                    .map_or(0.0, |k| self.trip_delay(day, v, k as usize).1);
                (before - into).max(start)
            }
            LegKind::Unload(k) => self.trip_delay(day, v, k as usize).1,
            LegKind::PullIn => {
                let k = day.vehicle(v).trips.len() - 1;
                self.trip_delay(day, v, k).1
            }
        };
        modeled + self.drifted(v, t)
    }

    /// Where a vehicle outside the simulated area is.
    pub fn ghost(&mut self, day: &Day, v: VehicleIx, t: f64) -> Option<(Placement, f64)> {
        let late = self.delay(day, v, t);
        Some((day.place(v, t - late)?, late))
    }

    pub fn left(&mut self, day: &Day, v: VehicleIx, t: f64, late: f64) {
        self.active.remove(&v);
        self.drift.remove(&v);
        let modeled = self.delay(day, v, t);
        self.drift.insert(v, (t, late - modeled));
    }
}

/// About how high the ground is at a place: as high as the nearest stop.
pub(crate) fn height(net: &Network, p: DVec2) -> f64 {
    let away = |s: &Stop| DVec2::new(s.pos[0] as f64, s.pos[1] as f64).distance_squared(p);
    net.stops
        .iter()
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .map_or(0.0, |s| s.pos[2] as f64)
}

/// A bus with the front at a distance along a track, at the angle of a bay
/// when the bus stands in one.
fn laid(day: &Day, v: VehicleIx, track: &Track, x: f64, aside: f64, stands: bool) -> Vec<Section> {
    let (p, t) = track.line.at(x);
    let mut p = p + (t.perp() * aside).extend(0.0);
    let mut body = sections(day, v, p, t.to_angle());
    match slant(track, x) {
        Some(bay) if stands => {
            for s in &mut body {
                s.pose.position = p;
                s.pose.heading = bay.along.to_angle();
                p -= (bay.along * s.length).extend(0.0);
            }
        }
        _ => lay(&mut body, track, x, aside),
    }
    body
}

/// Lays a vehicle along a track, with the front at a distance.
fn lay(body: &mut [Section], track: &Track, mut x: f64, aside: f64) {
    let at = |x: f64| {
        let (p, t) = track.line.at(x);
        p + (t.perp() * aside).extend(0.0)
    };
    for s in body {
        let (p, q) = (at(x), at(x - s.length * AXLE));
        s.pose.position = p;
        s.pose.heading = (p - q).truncate().to_angle();
        x -= s.length;
    }
}

/// Reads the 10th, 25th, 50th, 75th, and 90th percentiles at `z` standard
/// deviations from the median.
fn percentile(p: &[f32; 5], z: f64) -> f64 {
    const Z: [f64; 5] = [-1.2816, -0.6745, 0.0, 0.6745, 1.2816];
    let i = Z[1..4].partition_point(|&k| k < z);
    let (a, b) = (p[i] as f64, p[i + 1] as f64);
    a + (b - a) * (z.clamp(-2.0, 2.2) - Z[i]) / (Z[i + 1] - Z[i])
}

/// How far the corners reach to the left of the middle of a vehicle whose
/// front follows the line.  The rear cuts bends, and a trailer more so.
fn reach_inside(
    line: &Line,
    sections: &[f64],
    range: std::ops::Range<f64>,
    corners: &[DVec2],
) -> Option<f64> {
    const STEP: f64 = 1.0;
    let length: f64 = sections.iter().sum();
    let start = (range.start - length).max(0.0);
    let (p, t) = line.at(start);
    let mut axles = Vec::with_capacity(sections.len());
    let mut hitch = p.truncate();
    for l in sections {
        axles.push(hitch - t * *l * AXLE);
        hitch -= t * *l;
    }
    let mut most: Option<f64> = None;
    let steps = ((range.end - start) / STEP) as usize;
    for k in 0..=steps {
        let mut front = line.at(start + k as f64 * STEP).0.truncate();
        for (l, axle) in sections.iter().zip(&mut axles) {
            let axis = (front - *axle).normalize_or(t);
            *axle = front - axis * *l * AXLE;
            for c in corners {
                let to = *c - front;
                if (-*l..=0.0).contains(&to.dot(axis)) {
                    let left = axis.perp_dot(to);
                    if left.abs() < 6.0 {
                        most = Some(most.map_or(left, |m| m.max(left)));
                    }
                }
            }
            front -= axis * *l;
        }
    }
    most
}

/// Outline of an equipment type: length, joint, width, and height.
pub(crate) fn sections(day: &Day, v: VehicleIx, front: DVec3, heading: f64) -> Vec<Section> {
    let e = &day.vehicle(v).equipment;
    let spec = e.spec.map(|s| &day.schedule.curated.specs[s.0 as usize]);
    let traits = Kind::Bus.traits();
    let (length, width, height, joint) =
        spec.map_or((traits.length, traits.width, traits.height, None), |s| {
            (
                s.length as f64,
                s.width as f64,
                s.height as f64,
                s.articulation.map(f64::from),
            )
        });
    let parts = match joint {
        Some(j) => vec![j, length - j],
        None => vec![length],
    };
    chain(&parts, width, height, front, heading)
}

/// Sections in a straight line behind a point.
pub(crate) fn chain(
    lengths: &[f64],
    width: f64,
    height: f64,
    front: DVec3,
    heading: f64,
) -> Vec<Section> {
    let back = DVec2::from_angle(heading);
    let mut at = front;
    lengths
        .iter()
        .map(|&length| {
            let pose = Pose {
                position: at,
                heading,
                pitch: 0.0,
            };
            at -= (back * length).extend(0.0);
            Section {
                pose,
                previous: pose,
                length,
                width,
                height,
            }
        })
        .collect()
}

impl Traffic {
    /// Whether the player drives the vehicle now.
    pub(crate) fn players(&self, v: VehicleIx) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| p.kind != PlayerKind::Observer && p.trip.is_some_and(|t| t.0 == v))
    }

    pub(crate) fn manage_fleet(&mut self, world: &World) {
        for f in [RTD, OTHERS] {
            self.manage_buses(f, world);
        }
    }

    fn manage_buses(&mut self, f: usize, world: &World) {
        let day = self.fleets[f].day.clone();
        // Look at a tenth of the vehicles in each step.
        let (part, parts) = if self.opening() {
            (0, 1)
        } else {
            ((self.time / crate::DT).round() as i64 as u32 % 10, 10)
        };
        for v in (part..day.vehicles.len() as u32).step_by(parts as usize) {
            let v = VehicleIx(v);
            let vehicle = day.vehicle(v);
            if vehicle.mode != Mode::Bus
                || self.time < self.fleets[f].asleep[v.ix()]
                || self.fleets[f].active.contains_key(&v)
                || f == RTD && self.players(v)
                || (vehicle.pull_out().0 as f64) > self.time
                || (vehicle.pull_in().0 as f64) < self.time - 1800.0
            {
                continue;
            }
            let Some((ghost, late)) = self.fleets[f].ghost(&day, v, self.time) else {
                continue;
            };
            // Neither the bus nor the player covers the distance sooner.
            let away = ghost.pos.truncate().distance(self.focus.truncate()) - ENTER;
            self.fleets[f].asleep[v.ix()] = self.time + (away - 500.0).max(0.0) / 60.0;
            self.enter(f, world, &ghost, late);
        }
        let center = self.focus.truncate();
        for i in 0..self.vehicles.len() {
            let Role::Bus(run) = &self.drivers[i].role else {
                continue;
            };
            if run.fleet != f {
                continue;
            }
            let (v, late) = (run.vehicle, run.late);
            let players = f == RTD && self.players(v);
            let far = self.vehicles[i].front().truncate().distance(center) > LEAVE;
            if (far || players) && !self.drivers[i].leaving {
                self.drivers[i].leaving = true;
                if players {
                    self.vehicles[i].presence = 0.0;
                }
                self.fleets[f].left(&day, v, self.time, late);
            }
        }
    }

    /// Whether the track of a trip is known.  Orders that and the next trip's
    /// tracks, so that neither holds up a step.
    fn surveyed(&mut self, f: usize, vehicle: &rtd_schedule::Vehicle, trip: u16) -> bool {
        if self.opening() {
            return true;
        }
        let (graph, step) = (&self.streets.graph, self.ticks);
        let day = self.fleets[f].day.clone();
        let net = &day.schedule.net;
        let mut known = |k: usize| {
            vehicle.trips.get(k).is_none_or(|t| {
                let shape = net.patterns[net.trips[t.ix()].pattern.ix()].shape;
                self.fleets[f].surveyed(&day.schedule, shape, graph, step)
            })
        };
        let ready = known(trip.into());
        known(usize::from(trip) + 1);
        ready
    }

    fn enter(&mut self, f: usize, world: &World, ghost: &Placement, late: f64) {
        let day = self.fleets[f].day.clone();
        let net = &day.schedule.net;
        let center = self.focus.truncate();
        let far = |p: DVec3| p.truncate().distance(center) > ENTER;
        let v = ghost.vehicle;
        let vehicle = day.vehicle(v);
        let shape = |trip: u16| {
            let t = &net.trips[vehicle.trips[trip as usize].ix()];
            net.patterns[t.pattern.ix()].shape
        };
        if let LegKind::Layover(k) = ghost.leg
            && !self.surveyed(f, vehicle, k)
        {
            return;
        }
        let (trip, track, mut x, phase) = match ghost.leg {
            LegKind::Trip(k) => {
                if far(ghost.pos) || !self.surveyed(f, vehicle, k) {
                    return;
                }
                let track = self.fleets[f].track(net, shape(k), &mut self.streets);
                let next = ghost.next_stop as usize;
                let phase = if ghost.at_stop {
                    Phase::Serving(next, self.time + 4.0)
                } else {
                    Phase::Toward(next)
                };
                (k as usize, track, ghost.dist, phase)
            }
            LegKind::Unload(k) => {
                if far(ghost.pos) || !self.surveyed(f, vehicle, k) {
                    return;
                }
                let track = self.fleets[f].track(net, shape(k), &mut self.streets);
                (
                    k as usize,
                    track,
                    ghost.dist,
                    Phase::Unloading(self.time + 30.0),
                )
            }
            LegKind::Layover(k)
                if !self.lays_over_in_lane(f, vehicle, k)
                    && (self.opening() || ghost.pos.truncate().distance(center) > 300.0) =>
            {
                if far(ghost.pos) || !self.surveyed(f, vehicle, k) {
                    return;
                }
                let track = self.fleets[f].track(net, shape(k), &mut self.streets);
                (k as usize, track, ghost.dist, Phase::Layover)
            }
            LegKind::PullOut | LegKind::Deadhead(_) | LegKind::Layover(_) => {
                // Drives in from the street when nearly due.
                let legs = vehicle.legs();
                let time = self.time - late;
                let i = legs.partition_point(|l| l.end.0 as f64 <= time);
                let Some(leg) = legs.get(i) else { return };
                if far(leg.to) {
                    return;
                }
                let k = match leg.kind {
                    LegKind::Deadhead(k) | LegKind::Layover(k) => k,
                    _ => 0,
                };
                if !self.surveyed(f, vehicle, k) {
                    return;
                }
                let in_lane = self.lays_over_in_lane(f, vehicle, k);
                let due = if in_lane {
                    day.timeline(v, k.into()).start().0 as f64 - self.time - 20.0
                } else {
                    leg.end.0 as f64 - time
                };
                if due > DUE && (in_lane || !self.opening()) {
                    return;
                }
                let from = if let LegKind::Layover(_) = leg.kind {
                    let track = self.fleets[f].track(net, shape(k), &mut self.streets);
                    let (p, t) = track.line.at(1.0);
                    p - (t * 2.0 * FAR).extend(0.0)
                } else {
                    leg.from
                };
                let Some(track) = self.approach(f, world, from, None, shape(k)) else {
                    return;
                };
                let mut x = (track.line.len() - due * 7.0).max(1.0);
                while !self.opening()
                    && x > 1.0
                    && track.line.at(x).0.truncate().distance(center) < 300.0
                {
                    x = (x - 40.0).max(1.0);
                }
                (k as usize, track, x, Phase::Repositioning)
            }
            LegKind::PullIn => return,
        };
        let stands = !matches!(phase, Phase::Toward(_) | Phase::Repositioning);
        if stands {
            track.prepare(&mut self.streets, x, x);
            x = track.stand(x);
        }
        // Wait in line behind whatever stands at the place.
        for back in 0..6 {
            let aside = if stands {
                self.berth(&track, x, world)
            } else {
                0.0
            };
            let body = laid(&day, v, &track, x, aside, stands);
            // The gate is taken.
            if back > 0 && matches!(phase, Phase::Layover) && self.bars_gate(f, v, trip, &body) {
                return;
            }
            let p = body[0].pose.position;
            let hit = body.iter().any(|s| {
                // Leave room to pull out.
                let mut long = s.rect();
                long.half.x += 5.0;
                self.space
                    .blocked(&s.rect(), p.z, if self.opening() { 1.0 } else { 4.0 }, None)
                    || self
                        .vehicles
                        .iter()
                        .any(|o| o.sections.iter().any(|b| b.rect().overlap(&long) > -0.5))
            });
            if !hit {
                self.put(f, world, v, trip, track, x, aside, phase, body, late);
                return;
            }
            let standing = matches!(phase, Phase::Layover);
            if !self.opening() && !standing || standing && self.beside_lane(&track, x) {
                return;
            }
            // Not with the tail in the street.
            x -= 8.0;
            if x < body.iter().map(|s| s.length).sum() {
                return;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn put(
        &mut self,
        f: usize,
        world: &World,
        v: VehicleIx,
        trip: usize,
        track: Arc<Track>,
        x: f64,
        aside: f64,
        phase: Phase,
        body: Vec<Section>,
        late: f64,
    ) {
        let day = self.fleets[f].day.clone();
        let vehicle = day.vehicle(v);
        let mut rng = self.rng((1 + f as u8, vehicle.block.0, vehicle.shift));
        let kind = if f == RTD { Kind::Bus } else { Kind::OtherBus };
        let mut course = Course::default();
        let whole = track.line.len();
        course.push(Place::Track(track.clone()), 0.0, whole);
        let id = self.fresh_id();
        let front = body[0].pose.position;
        let mut out = Vehicle {
            id,
            kind,
            look: rng.next_u32(),
            sections: body,
            speed: if matches!(phase, Phase::Toward(_) | Phase::Repositioning) {
                6.0
            } else {
                0.0
            },
            acceleration: 0.0,
            odometer: 0.0,
            lights: Lights::default(),
            doors: 0.0,
            activity: Activity::Driving,
            horn: false,
            presence: if self.opening() { 1.0 } else { 0.0 },
            service: (f == RTD).then(|| Service {
                vehicle: v,
                trip,
                on_trip: matches!(phase, Phase::Toward(_) | Phase::Serving(..)),
                spec: vehicle.equipment.spec,
                fleet_numbers: vehicle.equipment.fleet_numbers.clone(),
                next_stop: 0,
                dist: 0.0,
                late,
            }),
            visitor: (f == OTHERS).then(|| Visitor::new(&day.schedule.net, vehicle.trips[trip])),
        };
        place(&mut out, front, self.focus, world);
        for s in &mut out.sections {
            s.previous = s.pose;
        }
        let traits = Kind::Bus.traits();
        for s in &out.sections {
            self.space.add(Body {
                rect: s.rect(),
                z: s.pose.position.z,
                velocity: out.velocity(),
                owner: Owner::Vehicle(self.vehicles.len() as u32),
            });
        }
        self.fleets[f].active.insert(v, id);
        self.vehicles.push(out);
        let temper = Temper {
            pace: rng.random_range(0.94..1.03),
            headway: rng.random_range(1.8..2.6),
            standoff: 2.5,
            accel: traits.accel,
            brake: 1.5,
            lateral: traits.lateral,
            margin: rng.random_range(2.0..3.2),
            careless: false,
            react: 0.8,
            courtesy: 0.0,
        };
        let role = Role::Bus(Box::new(Run {
            fleet: f,
            vehicle: v,
            trip,
            phase,
            track,
            skip: None,
            left: f64::NEG_INFINITY,
            next: f64::NEG_INFINITY,
            curb: None,
            next_stop: 0,
            late,
            strip: None,
            leaves: false,
            beside: None,
        }));
        self.drivers
            .push(Driver::new(course, x, aside, temper, rng, role));
    }

    /// Meters left of a track where a bus stands at the curb, usually
    /// negative.
    fn curb(&mut self, track: &Track, x: f64) -> f64 {
        let Some(street) = track.limit(x).1.and_then(|r| self.streets.street(r)) else {
            return 0.0;
        };
        if street.class == RoadClass::Busway {
            return 0.0;
        }
        let p = track.line.at(x).0.truncate();
        let last = &street.lanes[street.lanes.len() - 1];
        let (lane, edge) = match &street.parking {
            Some(l) => (l, 0.3),
            None => (&last.line, 0.0),
        };
        let (at, left) = lane.project(p, 0.0..lane.len());
        if at <= 0.0 || at >= lane.len() {
            return 0.0;
        }
        (edge - left).clamp(-5.0, 0.0)
    }

    /// The same, with bays.
    fn berth(&mut self, track: &Track, x: f64, world: &World) -> f64 {
        if let Some(bay) = slant(track, x) {
            let (p, t) = track.line.at(x);
            let across = t.perp();
            return (bay.front - p.truncate()).perp_dot(bay.along) / across.perp_dot(bay.along);
        }
        let street = track.limit(x).1.and_then(|r| self.streets.street(r));
        if street.is_some_and(|s| s.class == RoadClass::Busway) {
            -bay(track, x, world)
        } else {
            self.curb(track, x)
        }
    }

    /// Whether a bus which waits for a trip to start blocks a traffic lane.
    fn lays_over_in_lane(&mut self, f: usize, vehicle: &rtd_schedule::Vehicle, trip: u16) -> bool {
        let day = self.fleets[f].day.clone();
        let net = &day.schedule.net;
        let pattern = &net.patterns[net.trips[vehicle.trips[trip as usize].ix()].pattern.ix()];
        let track = self.fleets[f].track(net, pattern.shape, &mut self.streets);
        let x = pattern.stops[0].dist as f64;
        let street = track.limit(x).1.and_then(|r| self.streets.street(r));
        !matches!(
            street.map(|s| s.class),
            None | Some(RoadClass::Busway | RoadClass::Service | RoadClass::ParkingAisle)
        ) && self.curb(&track, x) > -1.5
    }

    /// Whether buses which stand at a place on a track leave the lane open.
    fn beside_lane(&mut self, track: &Track, x: f64) -> bool {
        let street = track.limit(x).1.and_then(|r| self.streets.street(r));
        street.is_some_and(|s| s.parking.is_some())
    }

    /// Whether a bus which waits in line for a trip bars the way to or from the
    /// gate of another.
    fn bars_gate(&self, f: usize, v: VehicleIx, trip: usize, body: &[Section]) -> bool {
        /// Meters around the front of a bus at a gate.
        const ROOM: f64 = 10.0;
        let day = &self.fleets[f].day;
        let net = &day.schedule.net;
        let own = day.timeline(v, trip).pattern.stops[0].stop;
        let front = body[0].pose.position;
        net.stops.iter().enumerate().any(|(i, s)| {
            let at = DVec3::from(s.pos.map(f64::from));
            let near = i != own.ix() && at.distance(front) < 40.0;
            near && {
                let bay = measured().bays.iter().find(|b| b.stop_id == s.id);
                let gate = Rect {
                    center: bay.map_or(at.truncate(), |b| b.front),
                    axis: DVec2::X,
                    half: DVec2::splat(ROOM),
                };
                body.iter().any(|s| s.rect().overlap(&gate) > 0.0)
            }
        })
    }

    /// Whether another bus stands where a trip starts, and the place behind
    /// must stay open.  Drivers then lay over elsewhere, and come back.
    fn gate_taken(&mut self, f: usize, i: usize, v: VehicleIx, trip: usize, world: &World) -> bool {
        let day = self.fleets[f].day.clone();
        let net = &day.schedule.net;
        let pattern = &net.patterns[net.trips[day.vehicle(v).trips[trip].ix()].pattern.ix()];
        let track = self.fleets[f].track(net, pattern.shape, &mut self.streets);
        let x = pattern.stops[0].dist as f64;
        if !self.beside_lane(&track, x) {
            let length: f64 = self.vehicles[i].sections.iter().map(|s| s.length).sum();
            let behind = (x - length - 2.5).max(0.0);
            let aside = self.berth(&track, behind, world);
            let body = laid(&day, v, &track, behind, aside, true);
            if !self.bars_gate(f, v, trip, &body) {
                return false;
            }
        }
        let gate = track.line.at(x).0;
        self.vehicles.iter().enumerate().any(|(k, v)| {
            let away = v.front() - gate;
            k != i
                && matches!(v.activity, Activity::Layover | Activity::Boarding)
                && away.truncate().length() < 12.0
                && away.z.abs() < 4.0
        })
    }

    /// A way over the streets to the start of a shape.
    fn approach(
        &mut self,
        f: usize,
        world: &World,
        from: DVec3,
        heading: Option<f64>,
        shape: ShapeIx,
    ) -> Option<Arc<Track>> {
        let day = self.fleets[f].day.clone();
        let net = &day.schedule.net;
        let track = self.fleets[f].track(net, shape, &mut self.streets);
        let to = track.line.at(1.0).0;
        let from = if from.z == 0.0 {
            from.with_z(to.z)
        } else {
            from
        };
        // Of a long way in from a garage, only the end matters.
        let away = from.truncate() - to.truncate();
        if heading.is_none() && away.length() > FAR {
            return [FAR, FAR * 0.8, FAR * 1.2, FAR * 0.6].iter().find_map(|r| {
                let near = to.truncate() + away.normalize() * r;
                let near = near.extend(height(&self.day.schedule.net, near));
                self.route(world, near, None, to)
            });
        }
        self.route(world, from, heading, to)
    }

    fn route(
        &mut self,
        world: &World,
        from: DVec3,
        heading: Option<f64>,
        to: DVec3,
    ) -> Option<Arc<Track>> {
        let near = |p: DVec3| (p.truncate() / 10.0).round().as_i64vec2();
        let key = (near(from), near(to));
        if let Some(t) = self.fleets[RTD].routes.get(&key) {
            return t.clone();
        }
        let track = world
            .route_from(from, heading, to, LONGEST, Router::Bus)
            .and_then(|r| {
                let path = world.route_path(&r, Router::Bus);
                (path.length() > 5.0).then(|| Arc::new(Track::new(&self.streets.graph, &path)))
            });
        self.fleets[RTD].routes.insert(key, track.clone());
        track
    }

    /// Puts a bus on another track, and lets the bus drift onto the line.
    /// Fails when the track lies elsewhere.
    fn board(&mut self, i: usize, track: Arc<Track>, reach: f64) -> bool {
        let (v, d) = (&self.vehicles[i], &mut self.drivers[i]);
        let whole = track.line.len();
        let (x, left) = track
            .line
            .project(v.front().truncate(), 0.0..reach.min(whole));
        let along = track.line.at(x).1.dot(v.heading());
        if left.abs() > 6.0 || along < 0.5 {
            return false;
        }
        let mut course = Course::default();
        course.push(Place::Track(track.clone()), 0.0, whole);
        d.course = course;
        d.x = x;
        d.aside = left;
        d.wanted_aside = 0.0;
        d.passing = None;
        d.gate = None;
        if let Role::Bus(run) = &mut d.role {
            run.track = track;
            run.skip = None;
            run.left = f64::NEG_INFINITY;
            run.next = f64::NEG_INFINITY;
        }
        true
    }

    /// Hands a bus back to the schedule, out of sight.
    pub(crate) fn vanish(&mut self, i: usize) {
        let Role::Bus(run) = &self.drivers[i].role else {
            return;
        };
        let (f, v, late) = (run.fleet, run.vehicle, run.late);
        let day = self.fleets[f].day.clone();
        self.drivers[i].leaving = true;
        self.fleets[f].left(&day, v, self.time, late);
    }

    /// Leaves the last stop of a trip for whatever comes next.
    fn turn_around(&mut self, i: usize, world: &World) {
        let Role::Bus(run) = &mut self.drivers[i].role else {
            return;
        };
        let f = run.fleet;
        let day = self.fleets[f].day.clone();
        let run_vehicle = run.vehicle;
        let vehicle = day.vehicle(run_vehicle);
        run.trip += 1;
        let trip = run.trip;
        let front = self.vehicles[i].front();
        let heading = Some(self.vehicles[i].sections[0].pose.heading);
        let phase;
        let next = vehicle.trips.get(trip).filter(|_| {
            let rest = day.timeline(run_vehicle, trip).start().0 as f64 - self.time;
            let free = rest < DUE || !self.gate_taken(f, i, run_vehicle, trip, world);
            free && (rest < LONG || !self.lays_over_in_lane(f, vehicle, trip as u16))
        });
        let boarded = if let Some(t) = next {
            let net = &day.schedule.net;
            let shape = net.patterns[net.trips[t.ix()].pattern.ix()].shape;
            let track = self.fleets[f].track(net, shape, &mut self.streets);
            if self.board(i, track, 60.0) {
                phase = Phase::Toward(0);
                true
            } else {
                phase = Phase::Repositioning;
                let way = self.approach(f, world, front, heading, shape);
                way.is_some_and(|w| self.board(i, w, 60.0))
            }
        } else {
            // The current trip stays the last one.
            if let Role::Bus(run) = &mut self.drivers[i].role {
                run.trip -= 1;
            }
            self.pull_in(i, world);
            return;
        };
        if let Role::Bus(run) = &mut self.drivers[i].role {
            run.phase = phase;
        }
        if !boarded {
            self.vanish(i);
        }
    }

    /// Drives off toward the garage.
    fn pull_in(&mut self, i: usize, world: &World) {
        let Role::Bus(run) = &mut self.drivers[i].role else {
            return;
        };
        run.phase = Phase::PullIn;
        let (f, v) = (run.fleet, run.vehicle);
        let day = self.fleets[f].day.clone();
        let front = self.vehicles[i].front();
        let heading = Some(self.vehicles[i].sections[0].pose.heading);
        let legs = day.vehicle(v).legs();
        let home = legs.last().filter(|l| l.kind == LegKind::PullIn);
        let way = home.and_then(|l| {
            let to = if l.to.z == 0.0 {
                l.to.with_z(front.z)
            } else {
                l.to
            };
            let away = to.truncate() - front.truncate();
            [FAR, FAR * 1.2, FAR * 0.8, FAR * 0.6]
                .iter()
                .find_map(|&reach| {
                    let to = front.truncate() + away.clamp_length_max(reach);
                    let to = to.extend(height(&self.day.schedule.net, to));
                    self.route(world, front, heading, to)
                })
        });
        if !way.is_some_and(|w| self.board(i, w, 60.0)) {
            self.vanish(i);
        }
    }

    /// The fleet and stop where a bus waits, or goes to wait, for a trip to start.
    pub(crate) fn awaits(&self, i: usize) -> Option<(usize, StopIx)> {
        let Role::Bus(run) = &self.drivers[i].role else {
            return None;
        };
        let waits = matches!(
            run.phase,
            Phase::Repositioning | Phase::Toward(0) | Phase::Layover | Phase::Serving(0, _)
        );
        let day = &self.fleets[run.fleet].day;
        let line = waits.then(|| day.timeline(run.vehicle, run.trip))?;
        Some((run.fleet, line.pattern.stops[0].stop))
    }

    /// Whether a bus lays over long before a trip, while another waits behind.
    fn should_make_way(&mut self, i: usize) -> bool {
        let Role::Bus(run) = &self.drivers[i].role else {
            return false;
        };
        if run.phase != Phase::Layover {
            return false;
        }
        let day = &self.fleets[run.fleet].day;
        let rest = day.timeline(run.vehicle, run.trip).start().0 as f64 - self.time;
        if rest < DUE + 30.0 {
            return false;
        }
        let behind = Cause::Behind(Owner::Vehicle(i as u32));
        let waits = |d: &Driver| d.cause == behind && d.still > 10.0 && d.passing.is_none();
        let mut waiting = (0..self.drivers.len()).filter(|&k| waits(&self.drivers[k]));
        if waiting.clone().any(|k| self.goes_before(k, i)) {
            return true;
        }
        let waited_for = waiting.next().is_some();
        let (track, x) = (run.track.clone(), self.drivers[i].x);
        waited_for && self.beside_lane(&track, x)
    }

    /// Whether bus `k` has to leave before bus `i`, which waits for a trip.
    fn goes_before(&self, k: usize, i: usize) -> bool {
        let start = |i: usize| match &self.drivers[i].role {
            Role::Bus(run) => {
                let day = &self.fleets[run.fleet].day;
                Some(day.timeline(run.vehicle, run.trip).start())
            }
            _ => None,
        };
        start(k).is_some_and(|s| self.awaits(k) != self.awaits(i) || Some(s) < start(i))
    }

    /// Joins the shape of the next trip at the end of a deadhead.
    fn join_trip(&mut self, i: usize) {
        let Role::Bus(run) = &mut self.drivers[i].role else {
            return;
        };
        let f = run.fleet;
        let day = self.fleets[f].day.clone();
        let net = &day.schedule.net;
        let trip = day.vehicle(run.vehicle).trips[run.trip];
        let shape = net.patterns[net.trips[trip.ix()].pattern.ix()].shape;
        let track = self.fleets[f].track(net, shape, &mut self.streets);
        // The shape may start a few meters ahead: wait until there is room.
        let front = self.vehicles[i].front();
        let (x, _) = track.line.project(front.truncate(), 0.0..80.0);
        let (p, t) = track.line.at(x);
        let jump = (p - front).truncate().dot(t);
        let mut there = self.vehicles[i].sections[0].rect();
        there.center += t * jump;
        let me = Some(Owner::Vehicle(i as u32));
        if jump > 0.5 && self.space.blocked(&there, p.z, 0.5, me) {
            return;
        }
        if let Role::Bus(run) = &mut self.drivers[i].role {
            run.phase = Phase::Toward(0);
        }
        if !self.board(i, track, 80.0) {
            self.vanish(i);
        }
    }

    /// Advances the bus's duties, and tells where to stop.
    pub(crate) fn goal(&mut self, i: usize, world: &World) -> Goal {
        if self.should_make_way(i) {
            self.pull_in(i, world);
        }
        self.pull_over(i, world);
        let (goal, change) = self.duty(i);
        match change {
            Some(Change::LookAhead) => {
                if let Role::Bus(run) = &self.drivers[i].role {
                    let (f, v, next) = (run.fleet, run.vehicle, run.trip + 1);
                    let day = self.fleets[f].day.clone();
                    self.surveyed(f, day.vehicle(v), next as u16);
                }
            }
            Some(Change::TurnAround) => self.turn_around(i, world),
            Some(Change::JoinTrip) => self.join_trip(i),
            Some(Change::Vanish) => self.vanish(i),
            None => {}
        }
        goal
    }

    /// Meters to the left at which a bus between two trips passes the bays of
    /// a station, where others stand with the rear in the lane.  The paths of
    /// trips lead around the bays already.
    fn past_bays(&mut self, i: usize) -> f64 {
        const HALF: f64 = 1.3;
        const LENGTH: f64 = 12.2;
        const ROOM: f64 = 0.35;
        /// Meters which a bus may stand past the front of the bay.
        const PAST: f64 = 1.0;
        const AHEAD: f64 = 35.0;
        const MOST: f64 = 3.8;
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let Role::Bus(run) = &d.role else { return 0.0 };
        let (track, x) = (run.track.clone(), d.x);
        let (front, length) = (v.front().truncate(), v.length());
        let sections: Vec<f64> = v.sections.iter().map(|s| s.length).collect();
        let street = track.limit(x).1.and_then(|r| self.streets.street(r));
        if street.is_none_or(|s| s.class != RoadClass::Busway) {
            return 0.0;
        }
        let line = &track.line;
        // Others wait in front of the goal, but not beyond.
        let end = if run.next > x {
            run.next
        } else {
            f64::INFINITY
        };
        let (from, to) = (x - length - LENGTH, (x + AHEAD).min(end));
        let range = from.max(0.0)..to.min(line.len());
        let goal = self.awaits(i).map(|(f, stop)| {
            let net = &self.fleets[f].day.schedule.net;
            net.stops[stop.ix()].id.as_str()
        });
        let bays = measured().bays.iter().filter(|b| {
            b.front.distance(front) < AHEAD + LENGTH && goal != Some(b.stop_id.as_str())
        });
        let stands = |b: &Bay| {
            let mut others = self.vehicles.iter().enumerate();
            others.any(|(k, o)| {
                k != i && o.speed < 0.1 && o.front().truncate().distance(b.front) < 3.0
            })
        };
        let corners: Vec<DVec2> = bays
            .filter_map(|b| {
                let nose = b.front + b.along * PAST + b.along.perp() * HALF;
                let rear = nose - b.along * (PAST + LENGTH);
                let (at, left) = line.project(rear, range.clone());
                let (p, t) = line.at(at);
                let beside = (rear - p.truncate()).dot(t).abs() < 1.0 && left.abs() < 12.0;
                let blocks = t.perp_dot(b.along) < -0.06 || stands(b);
                (beside && t.dot(b.along) > 0.8 && blocks).then_some([rear, nose])
            })
            .flatten()
            .collect();
        if corners.is_empty() {
            return 0.0;
        }
        let inside = reach_inside(line, &sections, range, &corners);
        inside.map_or(0.0, |r| (r + HALF + ROOM).clamp(0.0, MOST))
    }

    /// Steers to the curb at a stop, and back out.
    fn pull_over(&mut self, i: usize, world: &World) {
        let d = &self.drivers[i];
        let Role::Bus(run) = &d.role else { return };
        let stands = !matches!(
            run.phase,
            Phase::Toward(_) | Phase::Repositioning | Phase::PullIn
        );
        if stands {
            return;
        }
        let near = run.next > d.x && run.next - d.x < 38.0;
        let stays_clear = !matches!(run.phase, Phase::Toward(_));
        let clear = if stays_clear { self.past_bays(i) } else { 0.0 };
        let run = match &self.drivers[i].role {
            Role::Bus(run) => run,
            _ => return,
        };
        let base = match (near, run.curb) {
            _ if clear > 0.0 => clear,
            (false, _) if stays_clear => 0.0,
            (false, _) => self.keep_to_shoulder(i),
            (true, Some((x, c))) if x == run.next => c,
            _ => {
                let (track, x) = (run.track.clone(), run.next);
                let c = self.berth(&track, x, world);
                if let Role::Bus(run) = &mut self.drivers[i].role {
                    run.curb = Some((x, c));
                }
                c
            }
        };
        let d = &mut self.drivers[i];
        if d.passing.is_none() && base != d.base {
            d.wanted_aside = base;
            d.base = base;
        }
    }

    /// Whether the player's bus has waited right behind for a while.
    fn holds_up_player(&self, i: usize) -> bool {
        let v = &self.vehicles[i];
        let Some(front) = self.player.as_ref().and_then(|p| p.sections.first()) else {
            return false;
        };
        let to = v.front().truncate() - (front.center + front.axis * front.half.x);
        let ahead = front.axis.dot(v.heading()) > 0.8
            && to.perp_dot(front.axis).abs() < 3.0
            && (0.0..v.length() + 25.0).contains(&to.dot(front.axis));
        // Beside a bay, the bus may stand in the lane which leads out.
        let bars = |c: &Course| {
            (1..=10).any(|k| {
                let (p, axis) = c.at(self.player_x + 3.0 * k as f64);
                let half = DVec2::new(1.5, ELBOW_ROOM);
                let center = p.truncate();
                let there = Rect { center, axis, half };
                v.sections.iter().any(|s| s.rect().overlap(&there) > 0.0)
            })
        };
        let ahead = ahead
            || front.axis.dot(v.heading()) > 0.8 && self.player_course.as_ref().is_some_and(bars);
        // On a bend, only the way ahead tells.
        let leads = self
            .lead()
            .is_some_and(|l| l.vehicle == Some(v.id) && l.distance < 25.0);
        self.player_waits > 25.0 && (ahead || leads)
    }

    /// Keeps a bus which serves a stop there until `time`.
    pub fn hold_connection(&mut self, bus: VehicleId, time: f64) {
        let Some(i) = self.vehicles.iter().position(|v| v.id == bus) else {
            return;
        };
        if let Role::Bus(run) = &mut self.drivers[i].role
            && let Phase::Serving(_, until) = &mut run.phase
        {
            *until = until.max(time);
        }
    }

    fn duty(&mut self, i: usize) -> (Goal, Option<Change>) {
        /// The longest wait at a timepoint, in seconds.  A bus which left a
        /// layover long before its time, to let the player out, goes on.
        const HOLD: f64 = 180.0;
        let time = self.time;
        // Lanes such as Union Station's have no room to pass.
        let early = self.holds_up_player(i);
        let (v, d) = (&mut self.vehicles[i], &mut self.drivers[i]);
        let free = Goal::default();
        let Role::Bus(run) = &mut d.role else {
            return (free, None);
        };
        if d.leaving {
            return (free, None);
        }
        let day = &self.fleets[run.fleet].day;
        let line = day.timeline(run.vehicle, run.trip);
        let stops = &line.pattern.stops;
        let stop_at = |k: usize| stops[k].dist as f64;
        let track = run.track.clone();
        let place = |k: usize| track.stand(stop_at(k));
        let mut pace = 1.0;
        let mut stop;
        let mut open = false;
        let mut change = None;
        v.activity = Activity::Driving;
        match run.phase {
            Phase::Toward(k) => {
                // The stop counts until the doors close.
                if v.doors <= 0.0 {
                    run.next_stop = k;
                }
                let gap = place(k) - d.x;
                run.late = time - line.scheduled(d.x);
                if run.late < -30.0 {
                    pace = 0.85;
                }
                let last = k + 1 == stops.len();
                if gap < 80.0 && run.skip != Some(k) {
                    // Most stops have nobody waiting on most trips.
                    let quiet = d.rng.random::<f64>() < 0.45;
                    if quiet && !stops[k].timepoint && !last && k > 0 {
                        run.phase = Phase::Toward(k + 1);
                        run.skip = None;
                        let goal = Goal { pace, ..free };
                        return (goal, None);
                    }
                    run.skip = Some(k);
                    run.next = place(k);
                }
                stop = Some(gap);
                // Riders also board from the second bus in line.
                let queued = d.still > 4.0 && gap < 30.0 && d.lead < 12.0 && d.passing.is_none();
                let queued = queued && (k > 0 || time > line.start().0 as f64 - 60.0);
                if gap < 1.0 && v.speed < 0.15 || gap < -2.0 || queued {
                    let dwell = if gap < -2.0 {
                        0.0
                    } else {
                        6.0 + d.rng.random::<f64>().powi(2) * 32.0
                    };
                    run.phase = if last {
                        Phase::Unloading(time + 20.0 + dwell)
                    } else if k == 0 {
                        Phase::Layover
                    } else {
                        Phase::Serving(k, time + dwell)
                    };
                }
            }
            Phase::Serving(k, until) => {
                run.next_stop = k;
                stop = Some(0.0);
                open = true;
                run.left = d.x;
                v.activity = Activity::Boarding;
                run.late = line.deviation(stop_at(k), time);
                let due = if stops[k].timepoint || k == 0 {
                    line.departure(k).0 as f64
                } else {
                    f64::MIN
                };
                if k + 1 == stops.len() {
                    run.phase = Phase::Unloading(time + 20.0);
                } else if time >= until && (time >= due || due - time > HOLD || early) {
                    run.phase = Phase::Toward(k + 1);
                    run.skip = None;
                }
            }
            Phase::Unloading(until) => {
                stop = Some(0.0);
                open = time < until - 2.0;
                v.activity = Activity::Boarding;
                if time >= until && v.doors <= 0.0 {
                    change = Some(Change::TurnAround);
                } else {
                    change = Some(Change::LookAhead);
                }
            }
            Phase::Repositioning => {
                let left = d.course.end() - d.x;
                stop = Some(left - 0.5);
                if left < 3.0 && v.speed < 1.0 {
                    change = Some(Change::JoinTrip);
                }
            }
            Phase::Layover => {
                let start = line.start().0 as f64;
                // Moves up when the line does.
                stop = Some(if time < start - 90.0 {
                    (place(0) - d.x).max(0.0)
                } else {
                    0.0
                });
                if v.speed < 0.1 {
                    v.activity = Activity::Layover;
                }
                run.next_stop = 0;
                run.late = (time - start).max(0.0);
                open = time > start - 90.0;
                if time >= start || early {
                    run.phase = Phase::Serving(0, time + 2.0);
                }
            }
            Phase::PullIn => {
                let left = d.course.end() - d.x;
                stop = Some(left - 0.5);
                if left < 3.0 {
                    change = Some(Change::Vanish);
                }
            }
        }
        if let Some(s) = &mut v.service {
            s.trip = run.trip;
            s.on_trip = matches!(run.phase, Phase::Toward(_) | Phase::Serving(..));
            if s.on_trip {
                s.dist = d.x;
            }
            s.next_stop = run.next_stop;
            s.late = run.late;
        } else if let Some(o) = &mut v.visitor {
            let trip = day.vehicle(run.vehicle).trips[run.trip];
            o.follow(&day.schedule.net, trip, run.next_stop);
        }
        let step = crate::DT / 2.0;
        let still = v.speed < 0.05;
        v.doors = (v.doors + if open && still { step } else { -step }).clamp(0.0, 1.0);
        if v.doors > 0.0 {
            stop = Some(0.0);
        }
        let goal = Goal { stop, pace, ..free };
        (goal, change)
    }
}

/// What a bus does after its current course.
enum Change {
    /// Lays out the next trip before the bus needs the way.
    LookAhead,
    TurnAround,
    JoinTrip,
    Vanish,
}

/// The measured bay of a stop on a track.  The track follows the front axle, so
/// the track has turned out of the bay where the front of the bus stands.
fn slant(track: &Track, x: f64) -> Option<&'static Bay> {
    let p = track.line.at(x).0.truncate();
    let mut bays = measured().bays.iter();
    bays.find(|b| b.mark().distance(p) < 2.5)
}

/// Meters to the right of a busway's lane where a bus stands at the curb.
fn bay(track: &Track, x: f64, world: &World) -> f64 {
    const HALF: f64 = 1.3;
    const STEP: f64 = 0.1;
    let gap = |back: f64| {
        let (p, t) = track.line.at(x - back);
        let mut z = world.ground(p.truncate(), p.z)?.z;
        (0..45).map(|i| STEP * i as f64).find(|d| {
            let Some(hit) = world.ground(p.truncate() - t.perp() * (HALF + d), z) else {
                return false;
            };
            let up = hit.z - z;
            z = hit.z;
            let paved = matches!(
                hit.ground,
                Ground::Road(_) | Ground::Gutter | Ground::BusPad
            );
            !paved || up > 0.07
        })
    };
    // The curb must lie straight for the length of the bus.
    let nearest = [1.0, 5.0, 9.0].into_iter().filter_map(gap);
    nearest
        .reduce(f64::min)
        .map_or(0.0, |g| (g - 0.3).clamp(0.0, 4.2))
}

#[cfg(test)]
mod tests {
    use rtd_core::pack;
    use rtd_schedule::Schedule;

    use super::*;

    /// Simulated delays follow the observed ones, and carry over.
    #[test]
    fn delays_resemble_observed_ones() {
        let dir = pack::data_dir();
        if !dir.join("pack/network.bin").exists() {
            return;
        }
        let schedule = Arc::new(Schedule::load(&dir).unwrap());
        let day = schedule.day("2026-10-14".parse().unwrap());
        let day = Arc::new(day);
        let mut fleet = Fleet::new(1, day.clone());
        let mut late = Vec::new();
        for (i, v) in day.vehicles.iter().enumerate() {
            for k in 0..v.trips.len() {
                let ix = VehicleIx(i as u32);
                let route = day.timeline(ix, k).pattern.route;
                if schedule.net.routes[route.ix()].short_name != "15" {
                    continue;
                }
                let (a, b) = fleet.trip_delay(&day, ix, k);
                late.push((a + b) / 2.0);
            }
        }
        late.sort_unstable_by(f64::total_cmp);
        let on_time = late.iter().filter(|l| **l < 300.0).count() as f64 / late.len() as f64;
        println!("{} trips, median {:.0} s", late.len(), late[late.len() / 2]);
        assert!((0.4..0.65).contains(&on_time), "{on_time}");
    }
}
