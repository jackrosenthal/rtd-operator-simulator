//! Follows a vehicle along a trip: position, stops, and schedule deviation.

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::input::StopScene;
use crate::plan::TripPlan;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopStatus {
    #[default]
    Ahead,
    /// Doors have opened, and the vehicle has yet to leave.
    Serving,
    Served,
    /// Went by without opening the doors.
    Passed,
    /// Before the operator took over, or closed by a detour.
    Excluded,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StopRecord {
    pub status: StopStatus,
    pub arrived: Option<f64>,
    pub doors_opened: Option<f64>,
    /// When the wheels began to roll, or when the vehicle went by.
    pub departed: Option<f64>,
    /// Meters from the front of the vehicle to the sign, positive when short.
    pub short_of_sign: Option<f64>,
    pub curb_gap: Option<f32>,
    pub scene: Option<StopScene>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackEvent {
    /// Stopped at the stop.
    Arrived(usize),
    DoorsOpened(usize),
    Departed(usize),
    Passed(usize),
    LeftRoute,
    Rejoined,
}

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub time: f64,
    pub position: DVec2,
    /// Unit vector along the vehicle.
    pub heading: DVec2,
    pub speed: f64,
    pub doors_open: bool,
    /// Still on the way to the first stop, which can use the trip's path, or
    /// pass the stop itself.  Only stopping there counts.
    pub approaching: bool,
}

/// How far before and after the sign a vehicle still serves the stop.
const BUS_ZONE: (f64, f64) = (30.0, 15.0);
const RAIL_ZONE: (f64, f64) = (100.0, 60.0);
const OFF_ROUTE_DISTANCE: f64 = 35.0;
const OFF_ROUTE_DELAY: f64 = 6.0;
const OVERRUN: f64 = 40.0;
const REJOIN_DELAY: f64 = 3.0;
const STOPPED: f64 = 0.3;
/// Meters between two entries for one stop.
const SAME_STOP: f64 = 5.0;
/// Creeping less than this at a stop is not a departure.
const DEPARTURE_MOVE: f64 = 5.0;

#[derive(Clone, Debug)]
pub struct Tracker {
    pub trip: TripPlan,
    pub records: Vec<StopRecord>,
    dist: f64,
    /// Left the first stop, or joined the trip partway.
    begun: bool,
    /// Has been on the path.
    located: bool,
    off_route: bool,
    deviating_since: Option<f64>,
    aligned_since: Option<f64>,
    /// Where the vehicle last stood, and when the wheels began to roll.
    rest: Option<(f64, f64)>,
    last_time: Option<f64>,
}

impl Tracker {
    pub fn new(trip: TripPlan) -> Self {
        Self {
            records: vec![StopRecord::default(); trip.stops.len()],
            dist: trip.stops[0].dist,
            trip,
            begun: false,
            located: false,
            off_route: false,
            deviating_since: None,
            aligned_since: None,
            rest: None,
            last_time: None,
        }
    }

    /// Takes the trip over at a stop partway.
    pub fn join(trip: TripPlan, stop: usize) -> Self {
        let mut t = Self::new(trip);
        t.dist = t.trip.stops[stop].dist;
        t.begun = stop > 0;
        for r in &mut t.records[..stop] {
            r.status = StopStatus::Excluded;
        }
        t
    }

    /// Goes on from `dist` meters along the path, without the stops before.
    pub(crate) fn resume(&mut self, dist: f64) {
        for (r, s) in self.records.iter_mut().zip(&self.trip.stops) {
            if s.dist <= dist && matches!(r.status, StopStatus::Ahead | StopStatus::Serving) {
                r.status = StopStatus::Excluded;
            }
        }
        self.dist = dist;
        (self.begun, self.located, self.off_route) = (true, true, false);
        (self.deviating_since, self.aligned_since, self.rest) = (None, None, None);
    }

    /// Meters along the path.
    pub fn dist(&self) -> f64 {
        self.dist
    }

    pub fn begun(&self) -> bool {
        self.begun
    }

    pub fn off_route(&self) -> bool {
        self.off_route
    }

    /// The stop being served, or else the first stop ahead.
    pub fn next_stop(&self) -> Option<usize> {
        self.records
            .iter()
            .position(|r| matches!(r.status, StopStatus::Ahead | StopStatus::Serving))
    }

    pub fn serving(&self) -> Option<usize> {
        self.records
            .iter()
            .position(|r| r.status == StopStatus::Serving)
    }

    pub fn close_stops(&mut self, stops: &[usize]) {
        for &i in stops {
            if let Some(r) = self.records.get_mut(i)
                && r.status == StopStatus::Ahead
            {
                r.status = StopStatus::Excluded;
            }
        }
    }

    /// Seconds behind schedule; negative is early.
    pub fn deviation(&self, time: f64) -> f64 {
        if let Some(i) = self.next_stop() {
            let stop = &self.trip.stops[i];
            let (arr, dep) = (f64::from(stop.arrival.0), f64::from(stop.departure.0));
            if self.records[i].arrived.is_some() || !self.begun {
                return if time > dep {
                    time - dep
                } else {
                    (time - arr).min(0.0)
                };
            }
        }
        time - self.trip.scheduled_at(self.dist)
    }

    pub fn step(&mut self, m: Motion) -> Vec<TrackEvent> {
        let mut out = Vec::new();
        let dt = self.last_time.map_or(0.0, |t| m.time - t);
        self.last_time = Some(m.time);
        if m.approaching && !self.begun && m.speed.abs() >= STOPPED {
            return out;
        }
        self.locate(m, dt, &mut out);
        if m.speed.abs() < STOPPED {
            self.rest = Some((self.dist, m.time));
        }
        if self.off_route || !self.located {
            return out;
        }
        let (before, after) = if self.trip.is_rail() {
            RAIL_ZONE
        } else {
            BUS_ZONE
        };
        let stopped = m.speed.abs() < STOPPED;
        while let Some(i) = self.next_stop() {
            let offset = self.dist - self.trip.stops[i].dist;
            let near = offset >= -before
                && offset <= after
                // Between two close stops, the nearer one counts.
                && self.trip.stops.get(i + 1).is_none_or(|n| {
                    offset <= 0.0 || offset < n.dist - self.dist
                });
            let r = &mut self.records[i];
            if r.status == StopStatus::Serving {
                let (rest, rolled) = self.rest.unwrap_or((self.dist, m.time));
                // A bus which served the stop from behind another pulls forward
                // to the sign first.
                let forward = !self.trip.is_rail() && offset < 0.0;
                let moved = (self.dist - rest).abs() > DEPARTURE_MOVE;
                if !stopped && moved && !forward && !m.doors_open || offset > after {
                    r.status = StopStatus::Served;
                    r.departed = Some(rolled);
                    self.begun = true;
                    out.push(TrackEvent::Departed(i));
                    continue;
                }
                break;
            }
            if near && stopped {
                if r.arrived.is_none() {
                    r.arrived = Some(m.time);
                    out.push(TrackEvent::Arrived(i));
                }
                if m.doors_open {
                    r.status = StopStatus::Serving;
                    r.doors_opened = Some(m.time);
                    r.short_of_sign = Some(-offset);
                    out.push(TrackEvent::DoorsOpened(i));
                    // The schedule lists some terminals twice, as a stop and
                    // as the loop which begins the next trip.
                    let here = self.trip.stops[i].dist;
                    if self
                        .trip
                        .stops
                        .get(i + 1)
                        .is_some_and(|n| n.dist - here < SAME_STOP)
                    {
                        let r = &mut self.records[i];
                        r.status = StopStatus::Served;
                        r.departed = Some(m.time);
                        self.begun = true;
                        out.push(TrackEvent::Departed(i));
                        continue;
                    }
                }
                break;
            }
            // Beyond the zone, or closer to the following stop.
            if offset > after || offset > 0.0 && !near {
                r.status = StopStatus::Passed;
                r.departed = Some(m.time);
                self.begun = true;
                out.push(TrackEvent::Passed(i));
                continue;
            }
            break;
        }
        out
    }

    fn locate(&mut self, m: Motion, dt: f64, out: &mut Vec<TrackEvent>) {
        let expected = self.dist + m.speed * dt;
        let near = self.nearest(m, self.dist - 50.0, expected + 60.0, expected);
        if let Some((dist, cross)) = near
            && cross < OFF_ROUTE_DISTANCE
        {
            self.deviating_since = None;
            if !self.off_route {
                self.dist = dist;
                self.located = true;
                return;
            }
        }
        if !self.begun && near.is_none_or(|(_, c)| c >= OFF_ROUTE_DISTANCE) {
            // On the way to the first stop.  Joining well past the first stop
            // still starts the trip.
            self.rejoin(m, self.trip.stops[0].dist + 100.0, 10.0, out);
            return;
        }
        if self.off_route {
            self.rejoin(m, self.dist, REJOIN_DELAY, out);
            return;
        }
        let since = *self.deviating_since.get_or_insert(m.time);
        if m.time - since >= OFF_ROUTE_DELAY {
            self.off_route = true;
            out.push(TrackEvent::LeftRoute);
        }
    }

    fn rejoin(&mut self, m: Motion, from: f64, delay: f64, out: &mut Vec<TrackEvent>) {
        let hit = self
            .nearest(m, from, f64::INFINITY, from)
            .filter(|&(_, cross)| cross < 12.0 && m.speed > STOPPED);
        let Some((dist, _)) = hit else {
            self.aligned_since = None;
            return;
        };
        let since = *self.aligned_since.get_or_insert(m.time);
        if m.time - since >= delay {
            self.dist = dist;
            self.located = true;
            self.aligned_since = None;
            self.deviating_since = None;
            if self.off_route {
                self.off_route = false;
                out.push(TrackEvent::Rejoined);
            }
        }
    }

    /// The best `(distance along, distance from)` the path between two
    /// distances, among segments which run the vehicle's way.
    fn nearest(&self, m: Motion, from: f64, to: f64, expected: f64) -> Option<(f64, f64)> {
        let d = &self.trip.path_dist;
        let first = d
            .partition_point(|&d| f64::from(d) < from)
            .saturating_sub(1);
        let mut best: Option<(f64, f64, f64)> = None;
        for i in first..d.len().saturating_sub(1) {
            let start = f64::from(d[i]);
            if start > to {
                break;
            }
            let at = |i: usize| {
                let [x, y, _] = self.trip.path[i].map(f64::from);
                DVec2::new(x, y)
            };
            let (a, b) = (at(i), at(i + 1));
            let ab = b - a;
            let len2 = ab.length_squared().max(1e-6);
            if ab.dot(m.heading) < -0.2 * len2.sqrt() {
                continue;
            }
            // A vehicle may stop a little before or beyond the path.
            let slack = OVERRUN / len2.sqrt();
            let low = if i == 0 { -slack } else { 0.0 };
            let high = if i + 2 == d.len() { 1.0 + slack } else { 1.0 };
            let t = ((m.position - a).dot(ab) / len2).clamp(low, high);
            let cross = m.position.distance(a + ab * t);
            let along = start + (f64::from(d[i + 1]) - start) * t;
            // Prefers continuity where the path crosses or doubles back.
            let cost = cross + 0.1 * (along - expected).abs().min(200.0);
            if best.is_none_or(|(c, _, _)| cost < c) {
                best = Some((cost, along, cross));
            }
        }
        best.map(|(_, along, cross)| (along, cross))
    }
}
