//! Departure boards and connections.

use rtd_core::network::*;
use rtd_core::time::ServiceTime;

use crate::Day;
use crate::day::{Call, VehicleIx};

/// Longest walk between stops for a connection, in meters, except inside a
/// station.
const WALK: f64 = 250.0;
/// Walking speed over straight-line distance, in m/s.
const WALK_SPEED: f64 = 1.0;

/// A chance to change from one trip to another.
#[derive(Clone, Copy, Debug)]
pub struct Connection {
    /// Stop on the given trip where riders get off; position in
    /// [`Pattern::stops`].
    pub from_seq: u16,
    pub to: Call,
    /// Straight-line meters between the two stops.
    pub walk: f32,
    /// Seconds to spare after walking.
    pub slack: i32,
}

impl Day {
    pub fn trip_of(&self, call: &Call) -> TripIx {
        self.vehicle(call.vehicle).trips[call.trip as usize]
    }

    pub fn pattern_of(&self, call: &Call) -> &Pattern {
        let net = &self.schedule.net;
        &net.patterns[net.trips[self.trip_of(call).ix()].pattern.ix()]
    }

    pub fn route_of(&self, call: &Call) -> &Route {
        &self.schedule.net.routes[self.pattern_of(call).route.ix()]
    }

    /// Every call at one stop, by departure time.
    pub fn calls_at(&self, stop: StopIx) -> &[Call] {
        self.calls.at(stop)
    }

    /// Calls at one stop which depart in `from..to`.
    pub fn calls_between(&self, stop: StopIx, from: ServiceTime, to: ServiceTime) -> &[Call] {
        let all = self.calls.at(stop);
        let a = all.partition_point(|c| c.departure < from);
        let b = a + all[a..].partition_point(|c| c.departure < to);
        &all[a..b]
    }

    /// Trips to board at a stop, or anywhere in a station, in `from..to`.
    /// Leaves out trips which end there.
    pub fn departures(&self, place: StopIx, from: ServiceTime, to: ServiceTime) -> Vec<Call> {
        self.gather(place, from, to, |c, stops| {
            stops[c.seq as usize].pickup && (c.seq as usize) < stops.len() - 1
        })
    }

    /// Trips to leave at a stop, or anywhere in a station, in `from..to`.
    /// Leaves out trips which start there.
    pub fn arrivals(&self, place: StopIx, from: ServiceTime, to: ServiceTime) -> Vec<Call> {
        self.gather(place, from, to, |c, stops| {
            stops[c.seq as usize].drop_off && c.seq > 0
        })
    }

    fn gather(
        &self,
        place: StopIx,
        from: ServiceTime,
        to: ServiceTime,
        keep: impl Fn(&Call, &[PatternStop]) -> bool,
    ) -> Vec<Call> {
        let mut out: Vec<Call> = self
            .schedule
            .stops_in(place)
            .iter()
            .flat_map(|&s| self.calls_between(s, from, to))
            .filter(|c| keep(c, &self.pattern_of(c).stops))
            .copied()
            .collect();
        out.sort_by_key(|c| (c.departure, c.vehicle));
        out
    }

    /// Trips on other routes which riders of a trip can catch at each stop
    /// within `patience` seconds of reaching the other stop.  Gives the first
    /// departure per route and direction, in stop order.
    pub fn connections(&self, vehicle: VehicleIx, trip: usize, patience: i32) -> Vec<Connection> {
        let line = self.timeline(vehicle, trip);
        let mut out = Vec::new();
        let mut near = Vec::new();
        for (seq, stop) in line.pattern.stops.iter().enumerate().skip(1) {
            if !stop.drop_off {
                continue;
            }
            self.schedule.stops_near(stop.stop, WALK, &mut near);
            // Every gate and platform of the station, however far.
            for &gate in self.schedule.stops_in(self.schedule.place_of(stop.stop)) {
                if !near.iter().any(|n| n.0 == gate) {
                    near.push((gate, self.schedule.stop_distance(stop.stop, gate)));
                }
            }
            let first = out.len();
            for &(other, walk) in &near {
                let ready = line.arrival(seq) + (walk as f64 / WALK_SPEED) as i32;
                for to in self.calls_between(other, ready, ready + patience) {
                    let pattern = self.pattern_of(to);
                    let last = to.seq as usize + 1 == pattern.stops.len();
                    if to.vehicle == vehicle
                        || last
                        || !pattern.stops[to.seq as usize].pickup
                        || pattern.route == line.pattern.route
                    {
                        continue;
                    }
                    let found = Connection {
                        from_seq: seq as u16,
                        to: *to,
                        walk,
                        slack: to.departure - ready,
                    };
                    let same = out[first..].iter_mut().find(|c: &&mut Connection| {
                        let p = self.pattern_of(&c.to);
                        (p.route, p.direction) == (pattern.route, pattern.direction)
                    });
                    match same {
                        Some(c) if (c.to.departure, c.walk) <= (to.departure, walk) => {}
                        Some(c) => *c = found,
                        None => out.push(found),
                    }
                }
            }
            out[first..].sort_by_key(|c| c.to.departure);
        }
        out
    }
}
