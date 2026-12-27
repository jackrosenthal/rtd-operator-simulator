//! What the screens in stations list.

use rtd_core::network::{Stop, StopIx};
use rtd_core::time::ServiceTime;
use rtd_procgen::boards::{Departure, STATIONS};
use rtd_schedule::Call;

use super::outdoors::Outdoors;

/// Seconds behind schedule after which no screen lists a trip.
const LOST: i32 = 2400;
/// Seconds ahead of time for which the screens know of delays.
const FORESEEN: i32 = 3600;
/// Seconds ahead of time that the screens reach.
const AHEAD: i32 = 3 * 3600;
/// Meters past the gate at which the player's vehicle has left.
const GONE: f64 = 15.0;

/// Trips which riders can still catch at the stations with screens, in the order in
/// which they leave.
pub fn next(out: &Outdoors<'_>) -> Vec<Departure> {
    let stops = &out.schedule.net.stops;
    let now = out.time as i32;
    let (from, to) = (ServiceTime(now - LOST), ServiceTime(now + AHEAD));
    let mut all = Vec::new();
    for name in STATIONS {
        let station = |s: &Stop| s.is_station && s.name == name;
        let Some(place) = stops.iter().position(station) else {
            continue;
        };
        let calls = out.day.departures(StopIx(place as u32), from, to);
        all.extend(calls.iter().filter_map(|c| {
            let pattern = out.day.pattern_of(c);
            let stop = &stops[pattern.stops[c.seq as usize].stop.ix()];
            Departure::new(
                name,
                out.day.route_of(c),
                &pattern.headsign,
                stop.gate.as_deref()?,
                f64::from(c.departure.0),
                late(out, c)?,
                out.time,
            )
        }));
    }
    all.sort_by_key(Departure::wait);
    all
}

/// Seconds behind schedule, unless the vehicle has left.
pub fn late(out: &Outdoors<'_>, c: &Call) -> Option<f64> {
    let due = f64::from(c.departure.0);
    if let Some(own) = out.own.filter(|o| o.vehicle == c.vehicle) {
        let stop = out.day.pattern_of(c).stops[c.seq as usize].dist;
        let trip = usize::from(c.trip);
        let left = own.trip > trip || own.trip == trip && own.dist > f64::from(stop) + GONE;
        return (!left).then_some((out.time - due).max(0.0));
    }
    let foreseen = due - out.time < f64::from(FORESEEN);
    let traffic = out.traffic.filter(|_| foreseen);
    Some(traffic.map_or(0.0, |t| t.forecast(c.vehicle, c.trip.into(), due)))
}
