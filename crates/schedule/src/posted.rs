//! Speed limits of trains as signs beside the tracks post them.  Displays,
//! train control, scoring, and the signs all read the same limits.

use std::f64::consts::PI;

use glam::{DVec2, DVec3};
use rtd_core::geo;
use rtd_core::network::*;
use rtd_core::world::{RailGraph, RailSpeedSign, Side};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::curated::SurveyedSign;
use crate::rail::nearest;
use crate::{Schedule, along};

/// Meters between places where a limit may change.
const CELL: f64 = 2.0;
const MPH: f64 = 0.44704;
/// Seconds at a limit below which speeding up is not worth a sign.
const HOLD: f64 = 8.0;
/// Length of a commuter rail car, in meters.
const CAR: f64 = 26.0;
/// Meters after a facing switch within which no sign clears both tracks.
const FORK: f64 = 40.0;
/// Meters by which a surveyed sign moves a change of the limit.
const MOVE: f64 = 200.0;
/// Where trains without a limit run at the line's top speed, in mph.
const TOP: (u8, u8) = (55, 79);

/// Limits every [`CELL`] along each directed edge, in mph.  0 means unknown.
type Ways = FxHashMap<u32, Vec<u8>>;

pub struct Posted {
    ways: Ways,
    pub signs: Vec<RailSpeedSign>,
}

/// Limits along a trip.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    /// Where each limit starts, in meters along the shape, and mph.
    pub steps: Vec<(f64, u8)>,
}

impl Limits {
    /// In m/s, for a train with the leading cab at `dist`.
    pub fn at(&self, dist: f64) -> f64 {
        let i = self.steps.partition_point(|s| s.0 <= dist);
        f64::from(self.steps[i.saturating_sub(1)].1) * MPH
    }

    fn new(cells: impl Iterator<Item = (f64, u8)>) -> Self {
        let mut steps: Vec<(f64, u8)> = Vec::new();
        for (d, mph) in cells {
            if steps.last().is_none_or(|s| s.1 != mph) {
                steps.push((d, mph));
            }
        }
        Self { steps }
    }
}

impl Schedule {
    /// The limits on the tracks of the one map which the schedule runs on.
    pub fn posted(&self, rails: &RailGraph) -> &Posted {
        self.posted.get_or_init(|| Posted::new(self, rails))
    }

    /// Limits along a rail pattern.  Without tracks, these come straight from
    /// the zones.
    pub fn limits(&self, pattern: PatternIx, rails: Option<&RailGraph>) -> Limits {
        let p = &self.net.patterns[pattern.ix()];
        let shape = &self.net.shapes[p.shape.ix()];
        let top = match self.net.routes[p.route.ix()].mode {
            Mode::CommuterRail => TOP.1,
            _ => TOP.0,
        };
        if let Some(rails) = rails {
            let ways = &self.posted(rails).ways;
            let limits = Limits::new(
                cells(rails, shape)
                    .into_iter()
                    .map(|c| (c.dist, ways[&c.way][c.at])),
            );
            if !limits.steps.is_empty() {
                return limits;
            }
        }
        let zones = self.speed_zones(pattern);
        let whole = shape.dist.last().copied().unwrap_or(0.0);
        Limits::new((0..=(f64::from(whole) / CELL) as usize).map(|i| {
            let d = i as f64 * CELL;
            let here = zones.iter().filter(|z| (z.start..=z.end).contains(&d));
            let slowest = here.map(|z| (z.speed / MPH).round() as u8).min();
            (d, slowest.unwrap_or(top))
        }))
    }
}

/// A piece of track on the way of a trip.
#[derive(Clone, Copy)]
struct Cell {
    /// Twice the edge, plus one where the trip runs forward.
    way: u32,
    at: usize,
    /// Meters along the shape.
    dist: f64,
}

fn length(points: &[[f32; 3]]) -> f64 {
    let xy = |p: [f32; 3]| DVec2::new(p[0].into(), p[1].into());
    points.windows(2).map(|w| xy(w[0]).distance(xy(w[1]))).sum()
}

fn cells(rails: &RailGraph, shape: &Shape) -> Vec<Cell> {
    let mut out = Vec::new();
    for (i, l) in shape.legs.iter().enumerate() {
        let Some(e) = l.edge else {
            continue;
        };
        let (start, end) = (f64::from(l.start), f64::from(l.end));
        let whole = length(&rails.edges[e as usize].points);
        // The first edge may start before the trip.
        let lead = if i == 0 {
            (whole - (end - start)).max(0.0)
        } else {
            0.0
        };
        let n = count(whole);
        for at in (lead / CELL) as usize..n {
            let dist = start + at as f64 * CELL - lead;
            if dist >= end {
                break;
            }
            out.push(Cell {
                way: e * 2 + u32::from(l.forward),
                at,
                dist: dist.max(start),
            });
        }
    }
    out
}

fn count(length: f64) -> usize {
    ((length / CELL).ceil() as usize).max(1)
}

struct Run<'a> {
    shape: &'a Shape,
    pattern: PatternIx,
    /// Length of the longest commuter train.
    train: Option<f64>,
    cells: Vec<Cell>,
}

impl Run<'_> {
    fn read(&self, ways: &Ways) -> Vec<u8> {
        self.cells.iter().map(|c| ways[&c.way][c.at]).collect()
    }

    /// Lowers limits, and returns whether any changed.
    fn lower(&self, ways: &mut Ways, limits: &[u8]) -> bool {
        let mut changed = false;
        for (c, &v) in self.cells.iter().zip(limits) {
            let old = &mut ways.get_mut(&c.way).expect("every way is listed")[c.at];
            if v > 0 && (*old == 0 || v < *old) {
                *old = v;
                changed = true;
            }
        }
        changed
    }

    fn forks(&self) -> impl Iterator<Item = (u32, u32, usize)> + '_ {
        let pairs = self.cells.windows(2).enumerate();
        pairs
            .filter(|(_, w)| w[0].way != w[1].way)
            .map(|(i, w)| (w[0].way, w[1].way, i + 1))
    }

    /// Meters along the shape, and whether the trip runs the way of the sign,
    /// where the trip passes one.
    fn pass(&self, sign: &SurveyedSign) -> Option<(f64, bool)> {
        let p = geo::project(sign.lat, sign.lon);
        let d = nearest(self.shape, p)?;
        let ahead = (self.point(d + 6.0) - self.point(d - 6.0)).truncate();
        let near = self.point(d).truncate().distance(p) < 5.5;
        near.then(|| (d, ahead.dot(sign.travel.direction()) > 0.0))
    }

    fn cell(&self, dist: f64) -> usize {
        let i = self.cells.partition_point(|c| c.dist < dist);
        i.min(self.cells.len() - 1)
    }

    fn point(&self, dist: f64) -> DVec3 {
        along(self.shape, dist).0
    }

    fn sign(&self, dist: f64, mph: u8, branch: Option<(Side, u8)>) -> RailSpeedSign {
        let ahead = self.point(dist + 6.0) - self.point(dist - 6.0);
        RailSpeedSign {
            pos: self.point(dist).as_vec3().to_array(),
            heading: ahead.y.atan2(ahead.x) as f32,
            mph,
            branch,
            commuter: self.train.is_some(),
            pole: false,
        }
    }
}

/// Stretches with one limit, as ranges of cells.
fn spans(limits: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..=limits.len() {
        if i == limits.len() || limits[i] != limits[start] {
            out.push((start, i));
            start = i;
        }
    }
    out
}

/// Limits next to each span.
fn beside(limits: &[u8], spans: &[(usize, usize)], i: usize) -> impl Iterator<Item = u8> {
    let before = i.checked_sub(1).map(|k| limits[spans[k].0]);
    let after = spans.get(i + 1).map(|s| limits[s.0]);
    before.into_iter().chain(after)
}

/// Extends the lower limit beside each gap.
fn fill(limits: &mut [u8], top: u8) {
    let spans = spans(limits);
    let known: Vec<Option<u8>> = (0..spans.len())
        .map(|i| {
            let gap = limits[spans[i].0] == 0;
            gap.then(|| beside(limits, &spans, i).min().unwrap_or(top))
        })
        .collect();
    for (&(a, b), v) in spans.iter().zip(known) {
        if let Some(v) = v {
            limits[a..b].fill(v);
        }
    }
}

/// Drops higher limits which a train would leave again at once.
fn smooth(limits: &mut [u8]) {
    loop {
        let spans = spans(limits);
        let brief = spans.iter().enumerate().find_map(|(i, &(a, b))| {
            let limit = limits[a];
            let short = (b - a) as f64 * CELL < HOLD * MPH * f64::from(limit);
            let lower = beside(limits, &spans, i).filter(|&v| v < limit).max();
            lower.filter(|_| short).map(|v| (a, b, v))
        });
        let Some((a, b, v)) = brief else {
            return;
        };
        limits[a..b].fill(v);
    }
}

impl Posted {
    fn new(schedule: &Schedule, rails: &RailGraph) -> Self {
        let net = &schedule.net;
        let mut ways = Ways::default();
        let mut seen = FxHashSet::default();
        let mut runs: Vec<Run> = Vec::new();
        for (i, p) in net.patterns.iter().enumerate() {
            let route = &net.routes[p.route.ix()];
            if route.mode == Mode::Bus || !seen.insert((p.shape, p.route)) {
                continue;
            }
            let shape = &net.shapes[p.shape.ix()];
            let cells = cells(rails, shape);
            for c in &cells {
                ways.entry(c.way).or_insert_with(|| {
                    let e = &rails.edges[(c.way / 2) as usize];
                    vec![0; count(length(&e.points))]
                });
            }
            let cars = schedule.curated.lines.get(&route.short_name);
            let train = CAR * f64::from(cars.map_or(1, |l| l.max));
            runs.push(Run {
                shape,
                pattern: PatternIx(i as u32),
                train: (route.mode == Mode::CommuterRail).then_some(train),
                cells,
            });
        }
        runs.retain(|r| !r.cells.is_empty());

        // Trips which start or turn within a zone miss that zone, so that every
        // trip takes the limits of the others on the same track.
        for r in &runs {
            let zones = schedule.speed_zones(r.pattern);
            let limit = |c: &Cell| {
                let d = c.dist + CELL / 2.0;
                let here = zones.iter().filter(|z| z.start <= d && d < z.end);
                here.map(|z| (z.speed / MPH).round() as u8).min()
            };
            let limits: Vec<u8> = r.cells.iter().map(|c| limit(c).unwrap_or(0)).collect();
            r.lower(&mut ways, &limits);
        }
        let filled: Vec<Vec<u8>> = runs
            .iter()
            .map(|r| {
                let mut limits = r.read(&ways);
                fill(&mut limits, if r.train.is_some() { TOP.1 } else { TOP.0 });
                limits
            })
            .collect();
        for (r, limits) in runs.iter().zip(&filled) {
            r.lower(&mut ways, limits);
        }
        settle(&runs, &mut ways, |_, limits| smooth(limits));

        // Train control holds a commuter train until the last car leaves a slow
        // zone, but on light rail only the leading cab counts (Rule 5.19.3).
        let mut cab: Ways = ways.iter().map(|(&w, v)| (w, vec![0; v.len()])).collect();
        for r in &runs {
            let limits = r.read(&ways);
            let back = (r.train.unwrap_or(0.0) / CELL).ceil() as usize;
            let held: Vec<u8> = (0..limits.len())
                .map(|i| limits[i.saturating_sub(back)..=i].iter().copied().min())
                .map(Option::unwrap_or_default)
                .collect();
            r.lower(&mut cab, &held);
        }

        let mut next: FxHashMap<u32, Vec<Fork>> = FxHashMap::default();
        for (k, r) in runs.iter().enumerate() {
            for (from, to, at) in r.forks() {
                let forks = next.entry(from).or_default();
                if forks.iter().all(|f| f.to != to) {
                    forks.push(Fork { to, run: k, at });
                }
            }
        }
        next.retain(|_, forks| forks.len() > 1);

        // No sign stands on a platform, or between tracks which part.
        let whole: Vec<Vec<(usize, usize)>> = runs
            .iter()
            .map(|r| {
                let stops = net.patterns[r.pattern.ix()].stops.iter().map(|s| {
                    let d = f64::from(s.dist);
                    let way = r.cells[r.cell(d)].way;
                    // In the street, the stop is the front of the platform, and
                    // elsewhere the middle.
                    if rails.edges[(way / 2) as usize].in_street {
                        (d - 125.0, d + 6.0)
                    } else {
                        (d - 65.0, d + 65.0)
                    }
                });
                let forks = r.forks().filter(|(from, ..)| next.contains_key(from));
                let forks = forks.map(|(.., at)| (r.cells[at].dist, r.cells[at].dist + FORK));
                let at = |d: f64| r.cells.partition_point(|c| c.dist < d);
                stops
                    .chain(forks)
                    .map(|(a, b)| (at(a), at(b)))
                    .filter(|(a, b)| a < b)
                    .collect()
            })
            .collect();
        settle(&runs, &mut cab, |k, limits| {
            for &(a, b) in &whole[k] {
                let low = limits[a..b].iter().copied().min().unwrap_or_default();
                limits[a..b].fill(low);
            }
            smooth(limits);
        });
        let surveyed: Vec<Vec<usize>> = runs
            .iter()
            .map(|r| {
                let known = schedule.curated.speed_signs.iter();
                known
                    .filter_map(|s| r.pass(s).filter(|p| p.1))
                    .map(|(d, _)| r.cell(d))
                    .collect()
            })
            .collect();
        for (r, places) in runs.iter().zip(&surveyed) {
            for &at in places {
                let mut limits = r.read(&cab);
                shift(&mut limits, at);
                for (c, v) in r.cells.iter().zip(limits) {
                    cab.get_mut(&c.way).expect("every way is listed")[c.at] = v;
                }
            }
        }
        let mut signs = signs(net, rails, &runs, &surveyed, &cab, &next);
        signs.extend(schedule.curated.speed_signs.iter().filter_map(|s| {
            let passes = || runs.iter().filter_map(move |r| Some((r, r.pass(s)?)));
            if passes().any(|(_, (_, along))| along) {
                return None;
            }
            let (r, (d, _)) = passes().next()?;
            let mut sign = r.sign(d, s.mph?, None);
            sign.heading += PI as f32;
            Some(sign)
        }));
        for s in schedule.curated.speed_signs.iter().filter(|s| s.pole) {
            let p = geo::project(s.lat, s.lon);
            for sign in &mut signs {
                let at = DVec3::from(sign.pos.map(f64::from)).truncate();
                let ahead = DVec2::from_angle(sign.heading.into());
                sign.pole |= at.distance(p) < 5.5 && ahead.dot(s.travel.direction()) > 0.0;
            }
        }
        Self { signs, ways: cab }
    }
}

/// A track which some trips take at a switch, and where one of them does.
struct Fork {
    to: u32,
    run: usize,
    at: usize,
}

/// Applies `change` to every trip until the limits on shared track agree.
fn settle(runs: &[Run], ways: &mut Ways, change: impl Fn(usize, &mut [u8])) {
    loop {
        let mut again = false;
        for (k, r) in runs.iter().enumerate() {
            let mut limits = r.read(ways);
            change(k, &mut limits);
            again |= r.lower(ways, &limits);
        }
        if !again {
            return;
        }
    }
}

/// Moves the closest change of the limit to `at`, if one is near.
fn shift(limits: &mut [u8], at: usize) {
    let near = (1..limits.len()).filter(|&i| limits[i] != limits[i - 1]);
    let Some(i) = near.min_by_key(|i| i.abs_diff(at)) else {
        return;
    };
    if i.abs_diff(at) as f64 * CELL > MOVE {
        return;
    }
    if i < at {
        let before = limits[i - 1];
        limits[i..at].fill(before);
    } else {
        let after = limits[i];
        limits[at..i].fill(after);
    }
}

fn signs(
    net: &Network,
    rails: &RailGraph,
    runs: &[Run],
    surveyed: &[Vec<usize>],
    ways: &Ways,
    next: &FxHashMap<u32, Vec<Fork>>,
) -> Vec<RailSpeedSign> {
    let mut out = Vec::new();
    let mut posted: FxHashSet<(u32, usize)> = FxHashSet::default();
    let sign = |r: &Run, i: usize, mph, branch| r.sign(r.cells[i].dist, mph, branch);
    for r in runs {
        let limits = r.read(ways);
        for i in 1..r.cells.len() {
            let (a, b) = (r.cells[i - 1], r.cells[i]);
            let forks = next.get(&a.way).filter(|_| a.way != b.way);
            let Some(forks) = forks else {
                if limits[i] != limits[i - 1] && posted.insert((b.way, b.at)) {
                    out.push(sign(r, i, limits[i], None));
                }
                continue;
            };
            let limit = |f: &Fork| ways[&f.to][0];
            if forks.iter().all(|f| limit(f) == limits[i - 1]) || !posted.insert((b.way, b.at)) {
                continue;
            }
            for f in forks {
                posted.insert((f.to, 0));
            }
            let mut forks: Vec<(f64, u8)> = forks
                .iter()
                .map(|f| (turn(&runs[f.run], f.at), limit(f)))
                .collect();
            forks.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
            let (ahead, mph) = forks[0];
            let branch = forks.iter().find(|f| f.1 != mph).map(|f| {
                let side = if f.0 > ahead { Side::Left } else { Side::Right };
                (side, f.1)
            });
            out.push(sign(r, i, mph, branch));
        }
    }
    for (r, places) in runs.iter().zip(surveyed) {
        let limits = r.read(ways);
        for &i in places {
            if posted.insert((r.cells[i].way, r.cells[i].at)) {
                out.push(sign(r, i, limits[i], None));
            }
        }
    }
    // Signs past platforms repeat the limit.
    for (r, places) in runs.iter().zip(surveyed) {
        const PAST: f64 = 66.0;
        const AHEAD: f64 = 150.0;
        const SURVEYED: f64 = 400.0;
        let stops = &net.patterns[r.pattern.ix()].stops;
        let limits = r.read(ways);
        for (k, stop) in stops[..stops.len() - 1].iter().enumerate() {
            let start = f64::from(stop.dist) + PAST;
            let i = r.cells.partition_point(|c| c.dist < start);
            let Some(cell) = r.cells.get(i) else {
                continue;
            };
            let known = |&k: &usize| {
                let past = r.cells[k].dist - f64::from(stop.dist);
                (0.0..SURVEYED).contains(&past)
            };
            if places.iter().any(known) {
                continue;
            }
            let street = rails.edges[(cell.way / 2) as usize].in_street;
            let mut near = r.cells[..i]
                .iter()
                .rev()
                .take_while(|c| c.dist > start - PAST);
            let mut ahead = r.cells[i..].iter().take_while(|c| c.dist < start + AHEAD);
            let seen = |c: &Cell| posted.contains(&(c.way, c.at));
            if (street && k > 0) || near.any(seen) || ahead.any(seen) {
                continue;
            }
            posted.insert((cell.way, cell.at));
            out.push(sign(r, i, limits[i], None));
        }
    }
    out
}

/// Radians by which a trip turns left at a switch.
fn turn(r: &Run, at: usize) -> f64 {
    let d = r.cells[at].dist;
    let [a, b, c] = [-15.0, 0.0, FORK].map(|x| r.point(d + x).truncate());
    let (before, after) = (b - a, c - b);
    let turn = after.y.atan2(after.x) - before.y.atan2(before.x);
    (turn + PI).rem_euclid(2.0 * PI) - PI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_takes_the_lower_limit_beside() {
        let mut limits = [0, 55, 0, 0, 35, 0];
        fill(&mut limits, 79);
        assert_eq!(limits, [55, 55, 35, 35, 35, 35]);
    }

    #[test]
    fn a_brief_rise_is_not_posted() {
        let mut limits = [vec![20; 100], vec![55; 60], vec![25; 100]].concat();
        smooth(&mut limits);
        assert_eq!(limits, [vec![20; 100], vec![25; 160]].concat());
    }

    #[test]
    fn a_change_moves_to_a_surveyed_sign() {
        let limits = [vec![35; 100], vec![25; 100]].concat();
        for at in [60, 140] {
            let mut moved = limits.clone();
            shift(&mut moved, at);
            assert_eq!(moved, [vec![35; at], vec![25; 200 - at]].concat());
        }
    }

    #[test]
    fn a_brief_drop_is_posted() {
        let limits = [vec![35; 200], vec![10; 5], vec![35; 200]].concat();
        let mut same = limits.clone();
        smooth(&mut same);
        assert_eq!(same, limits);
    }
}
