use std::f64::consts::PI;

use glam::{DVec2, DVec3};
use rtd_core::network::{Mode, Network, StopIx, TripIx};
use rtd_core::ridership::{Basis, Ridership};
use rtd_core::time::ServiceTime;
use serde::{Deserialize, Serialize};

use crate::demand;
use crate::outing::Outing;

/// One vehicle's trip as riders experience it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TripPlan {
    /// Public route name, e.g., `15`.
    pub route: String,
    pub headsign: String,
    pub mode: Mode,
    /// Seconds between trips.
    pub headway: f32,
    /// Where the stops' expected boardings and alightings come from.
    pub basis: Basis,
    pub fare_free: bool,
    #[serde(default)]
    pub outing: Option<Outing>,
    pub stops: Vec<TripStop>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TripStop {
    pub stop: StopIx,
    pub name: String,
    pub pos: DVec3,
    /// Direction of travel at the stop, in radians counterclockwise from east.
    pub heading: f64,
    /// Meters along the trip's path.
    pub dist: f32,
    pub arrival: ServiceTime,
    pub departure: ServiceTime,
    pub pickup: bool,
    pub drop_off: bool,
    /// A sign keeps luggage and bicycles out of the bays here.
    #[serde(default)]
    pub bays_closed: bool,
    /// Riders wait to the left of the vehicle, e.g., on a platform between two
    /// tracks.
    #[serde(default)]
    pub platform_left: bool,
    /// Way up the ramp to a train's front door, from the platform to where a
    /// rider waits for the door.  Empty without a high block.
    #[serde(default)]
    pub high_block: Vec<DVec3>,
    /// Averages over many days for the trip.
    pub boardings: f32,
    pub alightings: f32,
    /// Average riders on board when the vehicle leaves the stop.
    pub load: f32,
    pub amenities: Amenities,
    /// Other routes at the stop, by public name.
    pub connections: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Amenities {
    pub shelter: bool,
    pub bench: bool,
    pub lit: bool,
    pub departure_display: bool,
    pub platform: bool,
}

impl TripStop {
    /// `heading`, or the way back where riders wait on the left.
    pub(crate) fn heading_beside(&self) -> f64 {
        let back = if self.platform_left { PI } else { 0.0 };
        self.heading + back
    }
}

impl TripPlan {
    /// `amenities` answers for stops the caller knows about, e.g., from the
    /// world's props; other stops get none, and stations get all of them.
    pub fn from_network(
        net: &Network,
        ridership: Option<&Ridership>,
        trip: TripIx,
        amenities: impl Fn(StopIx) -> Option<Amenities>,
    ) -> Self {
        let t = &net.trips[trip.ix()];
        let pattern = &net.patterns[t.pattern.ix()];
        let route = &net.routes[pattern.route.ix()];
        let shape = &net.shapes[pattern.shape.ix()];
        let timing = &net.timings[t.timing.ix()].0;

        let mut serving: Vec<Vec<String>> = vec![Vec::new(); pattern.stops.len()];
        for p in &net.patterns {
            let name = &net.routes[p.route.ix()].short_name;
            if *name == route.short_name {
                continue;
            }
            for (i, s) in pattern.stops.iter().enumerate() {
                let here = net.stops[s.stop.ix()].parent.unwrap_or(s.stop);
                let meets = p
                    .stops
                    .iter()
                    .any(|o| net.stops[o.stop.ix()].parent.unwrap_or(o.stop) == here);
                if meets && !serving[i].contains(name) {
                    serving[i].push(name.clone());
                }
            }
        }

        let heading_at = |dist: f32| {
            let i = shape
                .dist
                .partition_point(|d| *d <= dist)
                .clamp(1, shape.path.len().max(2) - 1);
            match (shape.path.get(i - 1), shape.path.get(i)) {
                (Some(a), Some(b)) => f64::from(b[1] - a[1]).atan2(f64::from(b[0] - a[0])),
                _ => 0.0,
            }
        };

        let headway = demand::headway(net, trip);
        let outing = Outing::of(net, trip);
        let counts = ridership.and_then(|r| r.trip(net, trip));
        let (basis, riders) = match (outing, counts) {
            (Some(way), _) => (Basis::Modeled, way.riders(net, trip)),
            (None, Some(r)) if r.stops.len() == pattern.stops.len() => (r.basis, r.stops.clone()),
            _ => (Basis::Modeled, demand::model(net, trip, headway)),
        };

        let stops = pattern
            .stops
            .iter()
            .zip(timing)
            .zip(serving)
            .zip(riders)
            .map(|(((s, (arrive, depart)), connections), riders)| {
                let stop = &net.stops[s.stop.ix()];
                let station = stop.parent.is_some() || route.mode != Mode::Bus;
                TripStop {
                    stop: s.stop,
                    name: stop.name.clone(),
                    pos: DVec3::from(stop.pos.map(f64::from)),
                    heading: heading_at(s.dist),
                    dist: s.dist,
                    arrival: t.start + *arrive,
                    departure: t.start + *depart,
                    pickup: s.pickup,
                    drop_off: s.drop_off,
                    bays_closed: false,
                    platform_left: false,
                    high_block: Vec::new(),
                    boardings: riders.boardings,
                    alightings: riders.alightings,
                    load: riders.load,
                    amenities: amenities(s.stop).unwrap_or(Amenities {
                        shelter: station,
                        bench: station,
                        lit: station,
                        departure_display: station,
                        platform: station,
                    }),
                    connections,
                }
            })
            .collect();

        Self {
            route: route.short_name.clone(),
            headsign: pattern.headsign.clone(),
            mode: route.mode,
            headway,
            basis,
            fare_free: demand::fare_free(&route.short_name),
            outing,
            stops,
        }
    }

    /// Scheduled time of day, in seconds, at a distance along the path.
    pub fn scheduled_at(&self, dist: f32) -> f64 {
        let i = self.stops.partition_point(|s| s.dist <= dist);
        let (Some(b), Some(a)) = (self.stops.get(i), i.checked_sub(1).map(|j| &self.stops[j]))
        else {
            return self
                .stops
                .get(i.min(self.stops.len().saturating_sub(1)))
                .map_or(0.0, |s| f64::from(s.arrival.0));
        };
        let f = f64::from((dist - a.dist) / (b.dist - a.dist).max(1.0));
        f64::from(a.departure.0) + f * f64::from(b.arrival.0 - a.departure.0)
    }
}

/// Unit vectors along the direction of travel, and to its left.
pub(crate) fn axes(heading: f64) -> (DVec2, DVec2) {
    let (s, c) = heading.sin_cos();
    (DVec2::new(c, s), DVec2::new(-s, c))
}
