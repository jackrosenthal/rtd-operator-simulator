use rtd_core::network::{Mode, RouteIx};
use rtd_core::time::ServiceTime;
use rustc_hash::FxHashMap;
use serde::Deserialize;

use crate::observed::{Band, ByDay};
use crate::{DayType, Schedule};

/// Seconds behind schedule at timepoints; negative is early.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Delay {
    /// 10th, 25th, 50th, 75th, and 90th.
    pub percentiles: [f32; 5],
}

impl Delay {
    pub fn median(&self) -> f32 {
        self.percentiles[2]
    }
}

/// By direction and time of day.
type RouteDelays = [[Option<Delay>; Band::COUNT]; 2];

#[derive(Default)]
pub(crate) struct Punctuality {
    routes: ByDay<RouteDelays>,
    starts: ByDay<RouteDelays>,
    bus: Delay,
    rail: Delay,
}

#[derive(Deserialize)]
pub(crate) struct PunctualityFile {
    total: Totals,
    delays: Delays,
}

#[derive(Deserialize)]
struct Totals {
    bus: Total,
    rail: Total,
}

#[derive(Deserialize)]
struct Total {
    delay: Delay,
}

#[derive(Deserialize)]
struct Delays {
    route: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    route: String,
    direction: u8,
    day: DayType,
    band: Band,
    delay: Delay,
    start: Option<Delay>,
}

impl Punctuality {
    pub fn new(file: PunctualityFile) -> Self {
        let rows = &file.delays.route;
        Self {
            routes: table(rows, |r| Some(r.delay)),
            starts: table(rows, |r| r.start),
            bus: file.total.bus.delay,
            rail: file.total.rail.delay,
        }
    }
}

fn table(rows: &[Row], delay: impl Fn(&Row) -> Option<Delay>) -> ByDay<RouteDelays> {
    let mut routes: FxHashMap<(&str, DayType), RouteDelays> = FxHashMap::default();
    for r in rows {
        let delays = routes.entry((&r.route, r.day)).or_default();
        if let Some(direction) = delays.get_mut(r.direction as usize) {
            direction[r.band as usize] = delay(r);
        }
    }
    let mut out = ByDay::default();
    for ((route, day), delays) in routes {
        out.insert(route.to_owned(), day, delays);
    }
    out
}

fn nearest(
    table: &ByDay<RouteDelays>,
    route: &str,
    direction: u8,
    day: DayType,
    band: Band,
) -> Option<Delay> {
    let bands = table.get(route, day)?.get(direction as usize)?;
    (0..Band::COUNT)
        .filter(|&b| bands[b].is_some())
        .min_by_key(|b| b.abs_diff(band as usize))
        .and_then(|b| bands[b])
}

impl Schedule {
    /// Observed delay of a route.  `day` and `time` are those of the trip's
    /// service date, so a time after midnight is past 24:00.  Without samples at
    /// that time of day, gives the nearest time with samples, and then the
    /// average of all buses or trains.
    pub fn typical_delay(
        &self,
        route: RouteIx,
        direction: u8,
        day: DayType,
        time: ServiceTime,
    ) -> Delay {
        let route = &self.net.routes[route.ix()];
        let all = &self.curated.punctuality;
        nearest(&all.routes, &route.id, direction, day, Band::of(time)).unwrap_or(
            match route.mode {
                Mode::Bus => all.bus,
                Mode::LightRail | Mode::CommuterRail => all.rail,
            },
        )
    }

    /// Observed delay when leaving the first stop, if known.  Takes the same
    /// arguments as [`Self::typical_delay`].
    pub fn typical_start(
        &self,
        route: RouteIx,
        direction: u8,
        day: DayType,
        time: ServiceTime,
    ) -> Option<Delay> {
        let route = &self.net.routes[route.ix()].id;
        let starts = &self.curated.punctuality.starts;
        nearest(starts, route, direction, day, Band::of(time))
    }
}
