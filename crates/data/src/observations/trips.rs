//! Statistics of whole trips: whether they ran, how they bunched, and how they
//! recovered at layovers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

use super::feed::DayType;
use super::report::{Delays, quantile, share};
use super::runs::{Matched, Run, at_stop};

/// Shorter trips can fall between two reports.
const SURE_TO_BE_SEEN: i32 = 15 * 60;

/// Longer headways give operators room, so vehicles cannot bunch.
const FREQUENT: i32 = 15 * 60;

/// A longer break is time off, or a trip to the garage.
const LONGEST_LAYOVER: i32 = 60 * 60;

pub const MONTH_COLUMNS: &str =
    "month,mode,days,scheduled,seen,timepoints,early,late,on_time,median_delay_s";

/// Trips scheduled, trips seen, and unseen trips of blocks which were out.
#[derive(Clone, Copy, Default)]
struct Coverage {
    scheduled: usize,
    seen: usize,
    dropped: usize,
}

struct Service<'a> {
    matched: &'a Matched,
    seen: HashSet<(u32, u32)>,
    out: HashSet<(u32, &'a str)>,
    /// Days with a usable archive.
    days: HashSet<u32>,
}

impl<'a> Service<'a> {
    fn new(matched: &'a Matched) -> Self {
        let mut service = Self {
            seen: matched.runs.iter().map(|r| (r.date, r.trip)).collect(),
            out: matched.runs.iter().map(|r| (r.date, &*r.block)).collect(),
            days: matched.scheduled.iter().map(|s| s.date).collect(),
            matched,
        };
        let shares: BTreeMap<u32, f64> = service
            .coverage(|s| Some(s.date))
            .into_iter()
            .map(|(date, c)| (date, share(c.seen, c.scheduled)))
            .collect();
        let mut sorted: Vec<f64> = shares.values().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        service.days = shares
            .into_iter()
            .filter(|s| s.1 > median - 0.05)
            .map(|s| s.0)
            .collect();
        service
    }

    fn coverage<K: Ord>(
        &self,
        key: impl Fn(&'a super::runs::Scheduled) -> Option<K>,
    ) -> BTreeMap<K, Coverage> {
        let mut out: BTreeMap<K, Coverage> = BTreeMap::new();
        for s in &self.matched.scheduled {
            if s.end - s.start < SURE_TO_BE_SEEN || !self.days.contains(&s.date) {
                continue;
            }
            let Some(key) = key(s) else { continue };
            let c = out.entry(key).or_default();
            c.scheduled += 1;
            if self.seen.contains(&(s.date, s.trip)) {
                c.seen += 1;
            } else if self.out.contains(&(s.date, &*s.block)) {
                c.dropped += 1;
            }
        }
        out
    }
}

/// One line of `punctuality_months.csv` for each mode.
pub fn month(name: &str, matched: &Matched) -> String {
    let service = Service::new(matched);
    let rail: HashMap<&str, bool> = matched.runs.iter().map(|r| (&*r.route, r.rail)).collect();
    let coverage = service.coverage(|s| rail.get(&*s.route).copied());
    let mut text = String::new();
    for (is_rail, c) in coverage {
        let mut delays = Delays::default();
        for r in matched.runs.iter().filter(|r| r.rail == is_rail) {
            for p in r.passings.iter().filter(|p| p.timepoint) {
                delays.add(p);
            }
        }
        let (early, late) = delays.shares();
        delays.all.sort();
        writeln!(
            text,
            "{name},{},{},{},{},{},{early:.4},{late:.4},{:.4},{}",
            if is_rail { "rail" } else { "bus" },
            service.days.len(),
            c.scheduled,
            c.seen,
            delays.all.len(),
            1.0 - early - late,
            quantile(&delays.all, 0.5),
        )
        .unwrap();
    }
    text
}

#[derive(Default)]
struct Route {
    /// Pairs of successive vehicles on a short headway, and bunched ones.
    pairs: usize,
    bunched: usize,
    planned: Vec<i32>,
    layovers: Vec<i32>,
}

pub fn observed_trips(matched: &Matched, header: String) -> String {
    type Key<'a> = (&'a str, DayType);
    let service = Service::new(matched);
    let mut routes: BTreeMap<Key, Route> = BTreeMap::new();

    // Departures from each timepoint, as scheduled and actual times.
    let mut departures: HashMap<_, Vec<(i32, i32)>> = HashMap::new();
    let mut blocks: HashMap<_, Vec<&Run>> = HashMap::new();
    for r in &matched.runs {
        for p in r.passings.iter().filter(|p| p.timepoint) {
            if let Some(d) = p.depart {
                departures
                    .entry((&*r.route, r.direction, p.stop, r.date, r.day_type))
                    .or_default()
                    .push((p.schedule, p.schedule + d));
            }
        }
        blocks
            .entry((r.date, &*r.block, r.vehicle))
            .or_default()
            .push(r);
    }
    for ((route, .., day), mut times) in departures {
        times.sort();
        let stats = routes.entry((route, day)).or_default();
        for w in times.windows(2) {
            let headway = w[1].0 - w[0].0;
            if (1..=FREQUENT).contains(&headway) {
                stats.pairs += 1;
                stats.bunched += usize::from(w[1].1 - w[0].1 < headway / 4);
            }
        }
    }

    // Delay leaving on the next trip, by the time left for the layover.
    let mut recovery: BTreeMap<(bool, usize), Vec<i32>> = BTreeMap::new();
    const LEFT: [(i32, &str); 5] = [
        (0, "none"),
        (120, "under_2_min"),
        (300, "under_5_min"),
        (600, "under_10_min"),
        (i32::MAX, "more"),
    ];
    for runs in blocks.values_mut() {
        runs.sort_by_key(|r| r.start);
        for w in runs.windows(2) {
            let (a, b) = (w[0], w[1]);
            let planned = b.start - a.end;
            let arrive = a.passings.last().and_then(|p| {
                (usize::from(p.index) + 1 == a.stops.len())
                    .then_some(p.arrive)
                    .flatten()
            });
            let depart = b
                .passings
                .first()
                .filter(|p| p.index == 0)
                .and_then(|p| p.depart);
            let (Some(arrive), Some(depart)) = (arrive, depart) else {
                continue;
            };
            if !(0..=LONGEST_LAYOVER).contains(&planned) {
                continue;
            }
            let stats = routes.entry((&*b.route, b.day_type)).or_default();
            stats.planned.push(planned);
            stats.layovers.push(planned + depart - arrive);
            let left = planned - arrive;
            let bin = LEFT.iter().position(|l| left < l.0).unwrap_or(4);
            recovery.entry((b.rail, bin)).or_default().push(depart);
        }
    }

    let mut text = header;
    text += "\n# Shares cover trips of at least 15 minutes, on days with a complete archive.\n\
             # `seen` trips had a vehicle in the feed.  `dropped` trips did not, although the\n\
             # rest of the block did, so they probably did not run.  The remaining trips\n\
             # belong to blocks without a working tracker, or which did not run at all.\n";
    let total = |c: &Coverage| {
        let (seen, dropped) = (share(c.seen, c.scheduled), share(c.dropped, c.scheduled));
        format!(
            "trips = {}, seen = {seen:.3}, dropped = {dropped:.3}",
            c.scheduled
        )
    };
    let rail: HashMap<&str, bool> = matched.runs.iter().map(|r| (&*r.route, r.rail)).collect();
    let mode = |rail: bool| if rail { "rail" } else { "bus" };
    for (is_rail, c) in service.coverage(|s| rail.get(&*s.route).copied()) {
        writeln!(text, "{} = {{ {} }}", mode(is_rail), total(&c)).unwrap();
    }

    text += "\n# Seconds within reach of each stop passed, except the first and last: 40 m for\n\
             # buses, and 120 m for trains.  The time includes slowing and pulling away.\n";
    for (is_rail, timepoint) in [(false, false), (false, true), (true, false), (true, true)] {
        if let Some(seconds) = time_near_stops(matched, is_rail, timepoint) {
            let kind = if timepoint { "timepoint" } else { "stop" };
            writeln!(text, "near_{kind}_{} = {seconds:.1}", mode(is_rail)).unwrap();
        }
    }

    text += "\n# Delay leaving on a trip, by the time left between the actual arrival and the\n\
             # scheduled departure: 10th, 25th, 50th, 75th, and 90th percentiles, in seconds.\n";
    let mut last = None;
    for ((is_rail, bin), mut delays) in recovery {
        if last != Some(is_rail) {
            writeln!(text, "\n[recovery.{}]", mode(is_rail)).unwrap();
            last = Some(is_rail);
        }
        let quantiles = super::report::delays(&mut delays);
        let (name, n) = (LEFT[bin].1, delays.len());
        writeln!(text, "{name} = {{ n = {n}, delay = [{quantiles}] }}").unwrap();
    }

    text += "\n# `bunched` is the share of vehicles which left a timepoint less than a quarter of\n\
             # the scheduled headway after the vehicle before, for headways to 15 minutes.\n\
             # `layover` gives the median minutes, scheduled and actual.\n\
             [trips]\nroute = [\n";
    let coverage = service.coverage(|s| Some((&*s.route, s.day_type)));
    for ((route, day), c) in &coverage {
        write!(
            text,
            "  {{ route = \"{route}\", day = \"{}\", {}",
            day.name(),
            total(c)
        )
        .unwrap();
        if let Some(stats) = routes.get_mut(&(*route, *day)) {
            if stats.pairs >= 100 {
                write!(text, ", bunched = {:.3}", share(stats.bunched, stats.pairs)).unwrap();
            }
            if stats.layovers.len() >= 30 {
                stats.planned.sort();
                stats.layovers.sort();
                let minutes = |v: &[i32]| f64::from(quantile(v, 0.5)) / 60.0;
                let (planned, actual) = (minutes(&stats.planned), minutes(&stats.layovers));
                write!(text, ", layover = [{planned:.0}, {actual:.1}]").unwrap();
            }
        }
        text += " },\n";
    }
    text + "]\n"
}

/// Reports fall at random times, so the share which falls near stops, times the
/// interval between reports, gives the mean time spent there.
fn time_near_stops(matched: &Matched, rail: bool, timepoint: bool) -> Option<f64> {
    let (mut near, mut stops) = (0, 0);
    let (mut gaps, mut seconds) = (0, 0);
    for r in matched.runs.iter().filter(|r| r.rail == rail) {
        let (Some(a), Some(b)) = (r.located.first(), r.located.last()) else {
            continue;
        };
        let inner = &r.stops[1..r.stops.len().max(2) - 1];
        let passed = |s: &&super::feed::StopTime| {
            s.timepoint == timepoint && s.dist > a.dist && s.dist < b.dist
        };
        stops += inner.iter().filter(passed).count();
        for w in r.located.windows(2) {
            let gap = w[1].time - w[0].time;
            if gap <= 720 {
                gaps += 1;
                seconds += i64::from(gap);
            }
        }
        for l in &r.located[1..] {
            let nearest = inner
                .iter()
                .filter(|s| s.dist > a.dist && s.dist < b.dist)
                .min_by(|x, y| (x.dist - l.dist).abs().total_cmp(&(y.dist - l.dist).abs()));
            near += usize::from(nearest.is_some_and(|s| {
                s.timepoint == timepoint && (s.dist - l.dist).abs() < at_stop(rail)
            }));
        }
    }
    (stops > 0).then(|| near as f64 * seconds as f64 / f64::from(gaps) / stops as f64)
}
