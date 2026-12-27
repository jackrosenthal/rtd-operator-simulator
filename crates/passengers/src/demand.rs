//! Expected riders by stop when the ridership pack is absent.

use std::path::Path;
use std::sync::LazyLock;

use rtd_core::network::{Mode, Network, Service, TripIx};
use rtd_core::ridership::{Ridership, StopRidership};
use rtd_core::{files, pack};

/// Average boardings per day by route and kind of day.
const ROUTE_BOARDINGS: &str = include_str!("../../../assets/passengers/route_boardings.csv");

struct Daily {
    branches: Vec<&'static str>,
    day: &'static str,
    boardings: f32,
}

static DAILY: LazyLock<Vec<Daily>> = LazyLock::new(|| {
    ROUTE_BOARDINGS
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            let [_, branches, day, boardings, _] = f[..] else {
                return None;
            };
            Some(Daily {
                branches: branches.split(' ').collect(),
                day,
                boardings: boardings.parse().ok()?,
            })
        })
        .collect()
});

/// Share of a day's trips starting in each hour from 3:00, from RTD's 2019
/// survey, averaged with the mirrored return trips.
const HOUR_SHARE: [f32; 24] = [
    0.005, 0.015, 0.035, 0.065, 0.085, 0.075, 0.055, 0.050, 0.052, 0.055, 0.058, 0.066, 0.082,
    0.085, 0.077, 0.052, 0.035, 0.024, 0.017, 0.012, 0.007, 0.003, 0.002, 0.001,
];

/// Loads the pack for `net`.  Without a usable pack, riders come from the
/// model in this crate.
pub fn load(data_dir: &Path, net: &Network) -> Option<Ridership> {
    let path = data_dir.join("pack/ridership.bin");
    if !files::exists(&path) {
        tracing::warn!("no ridership pack; passenger demand is modeled, not counted");
        return None;
    }
    match pack::load::<Ridership>(&path) {
        Ok(r) if r.feed_version == net.feed_version && r.trips.len() == net.trips.len() => Some(r),
        Ok(r) => {
            tracing::warn!(
                "the ridership pack was built for feed {}; passenger demand is modeled, not counted",
                r.feed_version
            );
            None
        }
        Err(e) => {
            tracing::warn!("{e:#}; passenger demand is modeled, not counted");
            None
        }
    }
}

pub(crate) fn fare_free(route: &str) -> bool {
    matches!(route, "FreeRide" | "MetroRide")
}

/// Seconds between trips of the same route and direction around `trip`.
pub(crate) fn headway(net: &Network, trip: TripIx) -> f32 {
    let t = &net.trips[trip.ix()];
    let p = &net.patterns[t.pattern.ix()];
    let service = &net.services[t.service.ix()];
    let Some(first) = p.stops.first().map(|s| s.stop) else {
        return 3600.0;
    };
    // The feed holds this season's schedule and the next one.
    let same_days = |o: &Service| {
        o.start_date <= service.end_date
            && service.start_date <= o.end_date
            && o.weekdays
                .iter()
                .zip(service.weekdays)
                .any(|(a, b)| *a && b)
    };
    net.trips
        .iter()
        .filter_map(|o| {
            let q = &net.patterns[o.pattern.ix()];
            if q.route != p.route || q.direction != p.direction {
                return None;
            }
            let k = q.stops.iter().position(|s| s.stop == first)?;
            let gap = (o.start.0 + net.timings[o.timing.ix()].0[k].1 - t.start.0).abs();
            ((180..=7200).contains(&gap) && same_days(&net.services[o.service.ix()])).then_some(gap)
        })
        .min()
        .unwrap_or(3600) as f32
}

/// Spreads the route's daily boardings over the day, the hour's trips, and the
/// pattern's stops.
pub(crate) fn model(net: &Network, trip: TripIx, headway: f32) -> Vec<StopRidership> {
    let t = &net.trips[trip.ix()];
    let pattern = &net.patterns[t.pattern.ix()];
    let route = &net.routes[pattern.route.ix()];
    let days = net.services[t.service.ix()].weekdays;
    let kind = match days {
        [false, .., true] => "sunday",
        [false, _, _, _, _, true, _] => "saturday",
        _ => "weekday",
    };
    let daily = DAILY
        .iter()
        .find(|d| {
            let names = [route.id.as_str(), route.short_name.as_str()];
            d.day == kind && names.iter().any(|n| d.branches.contains(n))
        })
        .map_or(700.0, |d| d.boardings);
    let share = HOUR_SHARE[(t.start.0 / 3600 - 3).rem_euclid(24) as usize];
    let seats = if route.mode == Mode::Bus { 45.0 } else { 220.0 };
    let total = (daily / 2.0 * share * headway / 3600.0).min(seats * 1.6);

    let n = pattern.stops.len();
    let morning = t.start.0 < 12 * 3600;
    let weight = |i: usize| {
        let s = &pattern.stops[i];
        let stop = &net.stops[s.stop.ix()];
        let base = 1.0
            + if stop.parent.is_some() { 4.0 } else { 0.0 }
            + if s.timepoint { 1.5 } else { 0.0 };
        let downtown = (-(stop.pos[0].hypot(stop.pos[1])) / 2500.0).exp();
        (base, downtown)
    };
    spread(total, n, |i| {
        let s = &pattern.stops[i];
        let (base, downtown) = weight(i);
        let pull = if morning { 1.0 } else { 1.0 + 3.0 * downtown };
        let push = if morning { 1.0 + 3.0 * downtown } else { 1.0 };
        (
            if s.pickup { base * pull } else { 0.0 },
            if s.drop_off { base * push } else { 0.0 },
        )
    })
}

/// Distributes `total` boardings over `n` stops by `(boarding, alighting)`
/// weights, such that every rider travels toward the end of the trip.
pub fn spread(total: f32, n: usize, weights: impl Fn(usize) -> (f32, f32)) -> Vec<StopRidership> {
    let mut out = vec![StopRidership::default(); n];
    let on: Vec<f32> = (0..n)
        .map(|i| weights(i).0 * (1.0 - i as f32 / n as f32))
        .collect();
    let on_sum: f32 = on[..n.saturating_sub(1)].iter().sum();
    let mut load = 0.0;
    for i in 0..n {
        let ahead: f32 = (i..n).map(|j| weights(j).1).sum();
        let off = if i + 1 == n {
            load
        } else if ahead > 0.0 {
            // Riders stay on for several stops, so the first ones after a
            // boarding see few alightings.
            load * (weights(i).1 / ahead).min(1.0)
        } else {
            0.0
        };
        let board = if i + 1 == n || on_sum <= 0.0 {
            0.0
        } else {
            total * on[i] / on_sum
        };
        load += board - off;
        out[i] = StopRidership {
            boardings: board,
            alightings: off,
            load,
        };
    }
    out
}
