//! Writes the compact evidence files in `assets/service`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;
use rayon::prelude::*;

use super::feed::DayType;
use super::garages::{Blocks, Garages, Homes, mode};
use super::runs::{Matched, Passing, Run, at_stop};

/// Riders which the feed counts as 100%, by fleet number.  RTD publishes the
/// percentage rounded down, so only one capacity explains the values seen.
const CAPACITY: [(std::ops::RangeInclusive<u32>, u32); 10] = [
    (1501..=1554, 88),
    (1651..=1686, 106),
    (3001..=3025, 45),
    (3601..=3742, 88),
    (6001..=6299, 80),
    (6301..=6415, 81),
    (6501..=6580, 81),
    (6581..=6697, 79),
    (9301..=9398, 117),
    (9401..=9406, 115),
];

fn riders(label: &str, percent: u8) -> Option<i32> {
    let number = label.parse().ok()?;
    let capacity = CAPACITY.iter().find(|c| c.0.contains(&number))?.1;
    Some((u32::from(percent) * capacity).div_ceil(100) as i32)
}

/// Usual time between two reports of a vehicle.
const REPORT_SECONDS: f64 = 300.0;

/// Fewest samples behind a published statistic.
const MIN_SAMPLES: usize = 30;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Band(u8);

impl Band {
    fn of(seconds: i32) -> Self {
        Band(match seconds / 3600 {
            ..6 => 0,
            6..9 => 1,
            9..15 => 2,
            15..19 => 3,
            19..22 => 4,
            _ => 5,
        })
    }

    fn name(self) -> &'static str {
        ["early", "am", "midday", "pm", "evening", "night"][self.0 as usize]
    }
}

pub struct Report<'a> {
    pub labels: &'a [String],
    pub matched: &'a Matched,
    pub garages: &'a Garages,
    pub homes: &'a Homes,
    pub blocks: &'a Blocks,
    pub types: &'a HashMap<u32, String>,
}

pub fn quantile(sorted: &[i32], q: f64) -> i32 {
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

pub fn share(part: usize, whole: usize) -> f64 {
    part as f64 / whole.max(1) as f64
}

pub fn delays(samples: &mut [i32]) -> String {
    samples.sort();
    let quantiles: Vec<String> = [0.1, 0.25, 0.5, 0.75, 0.9]
        .iter()
        .map(|q| quantile(samples, *q).to_string())
        .collect();
    quantiles.join(", ")
}

/// Delays when leaving timepoints, and counts outside RTD's on-time window.
#[derive(Default)]
pub struct Delays {
    pub all: Vec<i32>,
    start: Vec<i32>,
    early: usize,
    late: usize,
}

impl Delays {
    pub fn add(&mut self, p: &Passing) {
        let Some(d) = p.depart.or(p.arrive) else {
            return;
        };
        self.all.push(d);
        if p.index == 0 {
            self.start.push(d);
        }
        self.early += usize::from(p.early);
        self.late += usize::from(p.late);
    }

    pub fn shares(&self) -> (f64, f64) {
        (
            share(self.early, self.all.len()),
            share(self.late, self.all.len()),
        )
    }
}

fn shares(counts: impl Iterator<Item = (String, f64)>) -> String {
    let mut counts: Vec<_> = counts.collect();
    let total: f64 = counts.iter().map(|c| c.1).sum();
    counts.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let parts: Vec<String> = counts
        .iter()
        .map(|(k, n)| (k, n / total))
        .filter(|(_, s)| *s >= 0.005)
        .map(|(k, s)| format!("{k} = {s:.2}"))
        .collect();
    format!("{{ {} }}", parts.join(", "))
}

impl<'a> Report<'a> {
    pub fn write(&self, out: &Path) -> Result<()> {
        std::fs::create_dir_all(out)?;
        type Writer<'a> = fn(&Report<'a>) -> String;
        let files: [(&str, Writer); 7] = [
            ("block_garages.toml", Self::block_garages),
            ("observed_fleet.toml", Self::observed_fleet),
            ("punctuality.toml", Self::punctuality),
            ("punctuality_stops.csv", Self::punctuality_stops),
            ("segment_speeds.csv", Self::segment_speeds),
            ("occupancy.csv", Self::occupancy),
            ("observed_trips.toml", |r| {
                super::trips::observed_trips(r.matched, r.header())
            }),
        ];
        files.par_iter().try_for_each(|(name, text)| {
            let text = text(self);
            tracing::info!(bytes = text.len(), "{name}");
            Ok(std::fs::write(out.join(name), text)?)
        })
    }

    fn buses(&self) -> impl Iterator<Item = &'a Run> {
        self.matched
            .runs
            .iter()
            .filter(|r| self.types.contains_key(&r.vehicle))
    }

    fn header(&self) -> String {
        let runs = &self.matched.runs;
        let first = runs.iter().map(|r| r.date).min().unwrap_or(0);
        let last = runs.iter().map(|r| r.date).max().unwrap_or(0);
        let runboard = mode(runs.iter().map(|r| r.runboard)).map_or(0, |m| m.0);
        format!(
            "# Written by `rtd-data observations summarize`; do not edit.\n\
             # docs/research/observed-service.md gives the method and limits.\n\n\
             runboard = {runboard}\nfirst_day = {first}\nlast_day = {last}\n"
        )
    }

    fn block_garages(&self) -> String {
        let id = |g: usize| self.garages.ids[g].clone();
        let mut scheduled: BTreeMap<(&str, DayType), BTreeSet<&str>> = BTreeMap::new();
        for s in &self.matched.scheduled {
            scheduled
                .entry((&s.block, s.day_type))
                .or_default()
                .insert(&s.route);
        }
        // Block-days by garage, for each route.
        let mut routes: BTreeMap<(&str, DayType), BTreeMap<usize, f64>> = BTreeMap::new();
        for ((_, day), e) in self.blocks {
            let trips: usize = e.routes.values().sum();
            for (route, n) in &e.routes {
                for (g, days) in &e.garages {
                    *routes
                        .entry((route, *day))
                        .or_default()
                        .entry(*g)
                        .or_default() += days * share(*n, trips);
                }
            }
        }
        // Blocks assigned to each garage, for each route.
        let mut assigned: BTreeMap<(&str, DayType), BTreeMap<String, usize>> = BTreeMap::new();
        for ((_, day), e) in self.blocks {
            let Some((garage, ..)) = e.garage() else {
                continue;
            };
            for route in e.routes.keys() {
                let garages = assigned.entry((route, *day)).or_default();
                *garages.entry(id(garage)).or_default() += 1;
            }
        }
        let mut text = self.header();
        text += "\n# `garages` is the share of each route's service by garage, substitutes included.\n\
                 # `blocks` counts the route's blocks by their usual garage.\nroute = [\n";
        for ((route, day), garages) in &routes {
            let shares = shares(garages.iter().map(|(g, n)| (id(*g), *n)));
            let blocks: Vec<String> = assigned
                .get(&(*route, *day))
                .into_iter()
                .flatten()
                .map(|(g, n)| format!("{g} = {n}"))
                .collect();
            let (day, blocks) = (day.name(), blocks.join(", "));
            writeln!(text, "  {{ route = \"{route}\", day = \"{day}\", garages = {shares}, blocks = {{ {blocks} }} }},").unwrap();
        }
        text += "]\n\n# `days` counts the days with evidence, and `share` is the part of the evidence\n\
                 # which names the garage.  A block with zero days takes the main garage of its\n\
                 # routes.\nblock = [\n";
        for ((block, day), names) in &scheduled {
            let evidence = self.blocks.get(&(block.to_string(), *day));
            let (garage, share, confidence, days) = match evidence.and_then(|e| e.garage()) {
                Some((g, share, c)) => (g, share, c, evidence.unwrap().days),
                None => {
                    let mut total: BTreeMap<usize, f64> = BTreeMap::new();
                    for r in names {
                        for (g, n) in routes.get(&(*r, *day)).into_iter().flatten() {
                            *total.entry(*g).or_default() += n;
                        }
                    }
                    let sum: f64 = total.values().sum();
                    let Some((g, n)) = total.iter().max_by(|a, b| a.1.total_cmp(b.1)) else {
                        continue;
                    };
                    let confidence = if n / sum > 0.95 {
                        "inferred"
                    } else {
                        "assumed"
                    };
                    (*g, n / sum, confidence, 0)
                }
            };
            writeln!(
                text,
                "  {{ block = \"{block}\", day = \"{}\", garage = \"{}\", confidence = \"{confidence}\", days = {days}, share = {share:.2} }},",
                day.name(),
                id(garage)
            )
            .unwrap();
        }
        text + "]\n"
    }

    fn observed_fleet(&self) -> String {
        let mut routes: BTreeMap<(&str, DayType), BTreeMap<&str, usize>> = BTreeMap::new();
        for r in self.buses() {
            let types = routes.entry((&r.route, r.day_type)).or_default();
            *types.entry(&self.types[&r.vehicle]).or_default() += 1;
        }
        let mut text = self.header();
        text += "\n# Share of observed trips by vehicle type.  Ids name files in assets/vehicles.\nroute = [\n";
        for ((route, day), types) in &routes {
            let trips: usize = types.values().sum();
            let shares = shares(types.iter().map(|(t, n)| (t.to_string(), *n as f64)));
            let day = day.name();
            writeln!(text, "  {{ route = \"{route}\", day = \"{day}\", trips = {trips}, vehicles = {shares} }},").unwrap();
        }
        text += "]\n\n# Share of days by vehicle type.\nblock = [\n";
        for ((block, day), e) in self.blocks.iter().filter(|b| !b.1.types.is_empty()) {
            let shares = shares(e.types.iter().map(|(t, n)| (t.clone(), *n)));
            let (day, days) = (day.name(), e.observed_days);
            writeln!(
                text,
                "  {{ block = \"{block}\", day = \"{day}\", days = {days}, vehicles = {shares} }},"
            )
            .unwrap();
        }
        text + "]\n"
    }

    fn punctuality(&self) -> String {
        type Key<'a> = (&'a str, u8, DayType, Band);
        let mut samples: BTreeMap<Key, Delays> = BTreeMap::new();
        let mut totals: BTreeMap<bool, Delays> = BTreeMap::new();
        // Change in delay from one timepoint to the next.
        let mut steps: BTreeMap<bool, Vec<(f64, f64)>> = BTreeMap::new();
        for r in &self.matched.runs {
            let mut previous = None;
            for p in r.passings.iter().filter(|p| p.timepoint) {
                let Some(d) = p.depart.or(p.arrive) else {
                    continue;
                };
                let key = (&*r.route, r.direction, r.day_type, Band::of(p.schedule));
                samples.entry(key).or_default().add(p);
                totals.entry(!r.rail).or_default().add(p);
                if let Some(x) = previous {
                    steps
                        .entry(!r.rail)
                        .or_default()
                        .push((f64::from(x), f64::from(d)));
                }
                previous = Some(d);
            }
        }
        let mut text = self.header();
        text += "\n# Delay is actual minus scheduled seconds when leaving a timepoint, or when\n\
                 # reaching the last stop.  `delay` and `start` hold the 10th, 25th, 50th, 75th,\n\
                 # and 90th percentiles; `start` covers only the first stop.  `early` and `late`\n\
                 # are the shares leaving over 1 minute early, and arriving over 5 minutes late.\n\
                 # Bands: early (before 6), am (6-9), midday (9-15), pm (15-19), evening (19-22),\n\
                 # and night, by scheduled time.\n";
        for (bus, steps) in &steps {
            let n = steps.len() as f64;
            let (mx, my) = steps
                .iter()
                .fold((0.0, 0.0), |a, s| (a.0 + s.0 / n, a.1 + s.1 / n));
            let (sxy, sxx) = steps.iter().fold((0.0, 0.0), |a, s| {
                (a.0 + (s.0 - mx) * (s.1 - my), a.1 + (s.0 - mx).powi(2))
            });
            let slope = sxy / sxx;
            let mut residuals: Vec<i32> = steps
                .iter()
                .map(|s| (s.1 - my - slope * (s.0 - mx)).round() as i32)
                .collect();
            let quantiles = delays(&mut residuals);
            writeln!(
                text,
                "\n# Delay at a timepoint = offset + carry * delay at the timepoint before + noise.\n\
                 [step.{}]\ncarry = {slope:.3}\noffset = {:.1}\nnoise = [{quantiles}]",
                if *bus { "bus" } else { "rail" },
                my - slope * mx
            )
            .unwrap();
        }
        for (bus, mut d) in totals {
            let (early, late) = d.shares();
            let name = if bus { "bus" } else { "rail" };
            let (n, quantiles) = (d.all.len(), delays(&mut d.all));
            writeln!(text, "\n[total.{name}]\nn = {n}\ndelay = [{quantiles}]\nearly = {early:.4}\nlate = {late:.4}").unwrap();
        }
        text += &self.accuracy();
        text += "\n[delays]\nroute = [\n";
        for ((route, direction, day, band), d) in &mut samples {
            if d.all.len() < MIN_SAMPLES {
                continue;
            }
            let (early, late) = d.shares();
            let quantiles = delays(&mut d.all);
            let start = if d.start.len() < MIN_SAMPLES {
                String::new()
            } else {
                format!(", start = [{}]", delays(&mut d.start))
            };
            writeln!(
                text,
                "  {{ route = \"{route}\", direction = {direction}, day = \"{}\", band = \"{}\", n = {}, delay = [{quantiles}]{start}, early = {early:.3}, late = {late:.3} }},",
                day.name(),
                band.name(),
                d.all.len(),
            )
            .unwrap();
        }
        text + "]\n"
    }

    /// Tests the interpolated delays, for buses and for trains.
    ///
    /// Report times do not depend on the schedule, so the reports which happen to
    /// fall 1 minute before or 5 minutes after a scheduled time are a fair sample
    /// of whether vehicles had left, or had arrived, by then.
    fn accuracy(&self) -> String {
        #[derive(Default)]
        struct Sample {
            n: usize,
            seen: usize,
            estimated: usize,
        }
        let mut text = String::new();
        for bus in [true, false] {
            let (mut early, mut late) = (Sample::default(), Sample::default());
            // Trips often appear only once under way, so the first stop needs a
            // rate: reports beyond the stop in one minute, per trip and minute.
            let (mut trips, mut gone, mut estimated) = (0, 0, 0);
            let mut errors: BTreeMap<bool, Vec<i32>> = BTreeMap::new();
            for r in &self.matched.runs {
                if r.rail == bus {
                    continue;
                }
                for w in r.located.windows(3) {
                    let (a, b, c) = (w[0], w[1], w[2]);
                    let gap = c.time - a.time;
                    if a.waiting || c.dist <= a.dist || gap > 720 {
                        continue;
                    }
                    let t = (b.dist - a.dist) / (c.dist - a.dist);
                    let guess = a.delay as f32 + (c.delay - a.delay) as f32 * t;
                    errors
                        .entry(gap > 420)
                        .or_default()
                        .push(guess as i32 - b.delay);
                }
                if let Some(d) = r
                    .passings
                    .first()
                    .filter(|p| p.index == 0)
                    .and_then(|p| p.depart)
                {
                    trips += 1;
                    estimated += usize::from(d < -60);
                    gone += r
                        .located
                        .iter()
                        .filter(|l| !l.waiting && (l.time - (r.start - 60)).abs() <= 30)
                        .count();
                }
                for p in r.passings.iter().filter(|p| p.timepoint && p.index > 0) {
                    let (Some(arrive), Some(depart)) = (p.arrive, p.depart) else {
                        continue;
                    };
                    let dist = r.stops[p.index as usize].dist;
                    let near =
                        |time: i32| r.located.iter().find(move |l| (l.time - time).abs() <= 30);
                    if let Some(l) = near(p.schedule - 60) {
                        early.n += 1;
                        early.seen += usize::from(l.dist > dist + at_stop(r.rail));
                        early.estimated += usize::from(depart < -60);
                    }
                    if let Some(l) = near(p.schedule + 300) {
                        late.n += 1;
                        late.seen += usize::from(l.dist < dist - at_stop(r.rail));
                        late.estimated += usize::from(arrive > 300);
                    }
                }
            }
            let name = if bus { "bus" } else { "rail" };
            writeln!(text, "\n[accuracy.{name}]").unwrap();
            let seen = share(gone, trips) * REPORT_SECONDS / 60.0;
            let estimated = share(estimated, trips);
            writeln!(
                text,
                "started_early = {{ n = {trips}, seen = {seen:.4}, estimated = {estimated:.4} }}"
            )
            .unwrap();
            for (name, s) in [("left_early", early), ("arrived_late", late)] {
                let (seen, estimated) = (share(s.seen, s.n), share(s.estimated, s.n));
                writeln!(
                    text,
                    "{name} = {{ n = {}, seen = {seen:.4}, estimated = {estimated:.4} }}",
                    s.n
                )
                .unwrap();
            }
            for (wide, mut e) in errors {
                let name = if wide {
                    "error_over_7_min"
                } else {
                    "error_under_7_min"
                };
                writeln!(
                    text,
                    "{name} = {{ n = {}, quantiles = [{}] }}",
                    e.len(),
                    delays(&mut e)
                )
                .unwrap();
            }
        }
        text
    }

    fn punctuality_stops(&self) -> String {
        type Key<'a> = (&'a str, u8, u32, DayType, Band);
        let mut samples: BTreeMap<Key, Delays> = BTreeMap::new();
        for r in &self.matched.runs {
            for p in r.passings.iter().filter(|p| p.timepoint) {
                let key = (
                    &*r.route,
                    r.direction,
                    p.stop,
                    r.day_type,
                    Band::of(p.schedule),
                );
                samples.entry(key).or_default().add(p);
            }
        }
        let mut text = String::from("route,direction,stop,day,band,n,p10,p50,p90,early,late\n");
        for ((route, direction, stop, day, band), s) in &mut samples {
            if s.all.len() < MIN_SAMPLES {
                continue;
            }
            let (early, late) = s.shares();
            let s = &mut s.all;
            s.sort();
            let (a, b, c) = (quantile(s, 0.1), quantile(s, 0.5), quantile(s, 0.9));
            let (day, band, n) = (day.name(), band.name(), s.len());
            writeln!(
                text,
                "{route},{direction},{stop},{day},{band},{n},{a},{b},{c},{early:.2},{late:.2}"
            )
            .unwrap();
        }
        text
    }

    /// Running time between stops, dwell included.  Each pair of reports gives
    /// one ratio of actual to scheduled time, credited to the stops between.
    fn segment_speeds(&self) -> String {
        #[derive(Default)]
        struct Segment {
            weight: f64,
            ratio: f64,
            scheduled: f64,
            meters: f64,
            n: usize,
        }
        let mut segments: BTreeMap<(u32, u32, DayType, Band), Segment> = BTreeMap::new();
        for r in &self.matched.runs {
            for w in r.located.windows(2) {
                let (a, b) = (w[0], w[1]);
                let scheduled = (b.time - b.delay) - (a.time - a.delay);
                if a.waiting || scheduled < 60 || b.time - a.time > 720 {
                    continue;
                }
                let ratio = f64::from(b.time - a.time) / f64::from(scheduled);
                let first = r.stops.partition_point(|s| s.dist <= a.dist).max(1) - 1;
                for s in r.stops[first..].windows(2) {
                    if s[0].dist >= b.dist {
                        break;
                    }
                    let meters = f64::from(s[1].dist - s[0].dist);
                    let overlap = f64::from(b.dist.min(s[1].dist) - a.dist.max(s[0].dist));
                    if meters < 1.0 || overlap <= 0.0 {
                        continue;
                    }
                    let key = (s[0].stop, s[1].stop, r.day_type, Band::of(s[0].depart));
                    let e = segments.entry(key).or_default();
                    let weight = overlap / meters;
                    e.weight += weight;
                    e.ratio += weight * ratio;
                    e.scheduled += weight * f64::from(s[1].arrive - s[0].depart);
                    e.meters = meters;
                    e.n += 1;
                }
            }
        }
        let mut text = String::from("from_stop,to_stop,day,band,meters,scheduled_s,observed_s,n\n");
        for ((from, to, day, band), s) in segments.iter().filter(|s| s.1.n >= MIN_SAMPLES) {
            let scheduled = s.scheduled / s.weight;
            let observed = scheduled * s.ratio / s.weight;
            let (day, band, meters, n) = (day.name(), band.name(), s.meters, s.n);
            writeln!(
                text,
                "{from},{to},{day},{band},{meters:.0},{scheduled:.0},{observed:.0},{n}"
            )
            .unwrap();
        }
        text
    }

    fn occupancy(&self) -> String {
        type Key<'a> = (&'a str, u8, u32, DayType, Band);
        let mut samples: BTreeMap<Key, Vec<i32>> = BTreeMap::new();
        for r in &self.matched.runs {
            let label = &self.labels[r.vehicle as usize];
            for l in r.located.iter().filter(|l| !l.waiting) {
                let Some(riders) = l.occupancy.and_then(|p| riders(label, p)) else {
                    continue;
                };
                let band = Band::of(l.time);
                // Stop 0 stands for the whole route.
                for stop in [0, r.stops[l.next as usize].stop] {
                    let key = (&*r.route, r.direction, stop, r.day_type, band);
                    samples.entry(key).or_default().push(riders);
                }
            }
        }
        let mut text = String::from("route,direction,stop,day,band,n,mean,p50,p90\n");
        for ((route, direction, stop, day, band), s) in &mut samples {
            if s.len() < MIN_SAMPLES {
                continue;
            }
            s.sort();
            let mean = f64::from(s.iter().sum::<i32>()) / s.len() as f64;
            let stop = if *stop == 0 {
                String::new()
            } else {
                stop.to_string()
            };
            let (day, band, n) = (day.name(), band.name(), s.len());
            let (a, b) = (quantile(s, 0.5), quantile(s, 0.9));
            writeln!(
                text,
                "{route},{direction},{stop},{day},{band},{n},{mean:.1},{a},{b}"
            )
            .unwrap();
        }
        text
    }

    /// Evidence for the garage of each bus.  `yard_days` counts the days seen in
    /// the garage's yard, `block_days` the days on the garage's blocks, and
    /// `other_days` both kinds of day for other garages.
    pub fn vehicle_garages(&self) -> String {
        let date = |day: i64| {
            let time = jiff::Timestamp::from_second(day * 86400).unwrap();
            time.strftime("%Y-%m-%d").to_string()
        };
        let mut text = String::from(
            "vehicle,type,garage,share,yard_days,block_days,other_days,first_day,last_day,first_garage\n",
        );
        for (v, kind) in self.types {
            let votes = self.homes.votes(*v);
            let (Some(first), Some(last)) = (
                votes.iter().map(|d| d.0).min(),
                votes.iter().map(|d| d.0).max(),
            ) else {
                continue;
            };
            let (garage, share) = self.homes.on(*v, last).unwrap();
            let (first_garage, _) = self.homes.on(*v, first).unwrap();
            let days = |yard: bool| {
                votes
                    .iter()
                    .filter(|d| d.1 == garage && (d.2 == 1.0) == yard)
                    .count()
            };
            let (yard, block) = (days(true), days(false));
            let id = |g: usize| &self.garages.ids[g];
            writeln!(
                text,
                "{},{kind},{},{share:.2},{yard},{block},{},{},{},{}",
                self.labels[*v as usize],
                id(garage),
                votes.len() - yard - block,
                date(first),
                date(last),
                id(first_garage)
            )
            .unwrap();
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riders_invert_the_rounded_percentage() {
        for (fleet, capacity) in &CAPACITY {
            // Above 100, two rider counts can share a percentage.
            for n in (1..=60).filter(|_| *capacity <= 100) {
                let percent = (n * 100 / capacity) as u8;
                assert_eq!(riders(&fleet.start().to_string(), percent), Some(n as i32));
            }
        }
    }
}
