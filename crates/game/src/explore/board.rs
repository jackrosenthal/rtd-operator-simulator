//! The next departures from the stop below the drone.

use glam::DVec2;
use rtd_core::network::RouteIx;
use rtd_core::time::ServiceTime;
use rtd_schedule::Call;

use super::places::Corner;
use crate::view::departures;
use crate::view::outdoors::Outdoors;

/// Meters from which a station, and a stop, count as below the drone.
const STATION: f64 = 260.0;
const STOP: f64 = 130.0;
const ROWS: usize = 8;
/// Seconds ahead of time that the list reaches, and behind schedule after which
/// a trip is lost.
const AHEAD: i32 = 2 * 3600;
const LOST: i32 = 2400;

pub struct Row {
    pub route: RouteIx,
    pub headsign: String,
    pub gate: Option<String>,
    /// Seconds until the vehicle leaves.
    pub wait: f64,
    /// Seconds behind schedule.
    pub late: f64,
}

pub struct Board {
    pub name: String,
    pub rows: Vec<Row>,
}

/// The place whose departures belong to a view of `at`.  A station comes before
/// the stops on the streets around.
fn place(corners: &[Corner], at: DVec2) -> Option<&Corner> {
    let reach = |c: &Corner| if c.station { STATION } else { STOP };
    let near = corners.iter().filter(|c| c.at.distance(at) < reach(c));
    near.min_by(|a, b| {
        let gap = |c: &Corner| c.at.distance(at);
        (b.station.cmp(&a.station)).then(gap(a).total_cmp(&gap(b)))
    })
}

impl Board {
    pub fn new(corners: &[Corner], at: DVec2, out: &Outdoors<'_>) -> Option<Self> {
        let place = place(corners, at)?;
        let now = out.time as i32;
        let (from, to) = (ServiceTime(now - LOST), ServiceTime(now + AHEAD));
        let mut calls: Vec<(f64, f64, Call)> = Vec::new();
        for &stop in &place.stops {
            calls.extend(out.day.departures(stop, from, to).iter().filter_map(|c| {
                let late = departures::late(out, c)?.max(0.0);
                let wait = f64::from(c.departure.0) + late - out.time;
                (wait > 0.0).then_some((wait, late, *c))
            }));
        }
        calls.sort_by(|a, b| a.0.total_cmp(&b.0));
        let rows = calls.iter().take(ROWS).map(|(wait, late, c)| {
            let pattern = out.day.pattern_of(c);
            let stop = pattern.stops[c.seq as usize].stop;
            Row {
                route: pattern.route,
                headsign: pattern.headsign.clone(),
                gate: out.schedule.net.stops[stop.ix()].gate.clone(),
                wait: *wait,
                late: *late,
            }
        });
        Some(Self {
            name: place.name.clone(),
            rows: rows.collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_station_comes_before_closer_stops() {
        let corner = |name: &str, station, x| {
            let mut c = Corner::named(name, DVec2::new(x, 0.0));
            c.station = station;
            c
        };
        let all = [
            corner("Stop", false, 20.0),
            corner("Station", true, 200.0),
            corner("Far", false, 180.0),
        ];
        let at = |x: f64| place(&all, DVec2::new(x, 0.0)).map(|c| c.name.as_str());
        assert_eq!(at(0.0), Some("Station"));
        assert_eq!(at(-90.0), Some("Stop"));
        assert_eq!(at(-200.0), None);
    }
}
