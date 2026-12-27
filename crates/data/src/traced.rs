//! Lays streets as traced from aerial photos.  See `docs/TRACING.md` for the files.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use glam::DVec2;
use rtd_core::geo::project;
use rtd_core::world::*;
use rtd_world::surface::ribbon::{normals, smooth, street as is_street, travel};
use tracing::warn;

use crate::busways;
use crate::geom;
use crate::measured::move_node;
use crate::roads::{Edge, Roads};

#[path = "join.rs"]
mod join;

const FITS: &str = include_str!(concat!(env!("OUT_DIR"), "/traces.txt"));

/// All traces, from the program or from a folder.
pub fn text(folder: Option<&Path>) -> Result<Cow<'static, str>> {
    let Some(folder) = folder else {
        return Ok(FITS.into());
    };
    let mut all = String::new();
    for f in join::fits(folder)? {
        all.push_str(&join::entry(folder, &f)?);
    }
    Ok(all.into())
}

pub fn fingerprint(text: &str) -> String {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    format!("{:x}", h.finish())
}

/// Longest place between two sections which the lanes cross, e.g., a junction,
/// in meters.
const GAP: f64 = 80.0;
/// Longest edge without a name inside a junction, and least distance of a bus bay
/// from the ends of a trace and from the next bay, in meters.
const NEAR: f64 = 45.0;
/// Shortest piece of a street with lanes of another kind, in meters.
const SHORT: f64 = 6.0;
/// Shortest raised island, and shortest opening in a median, in meters.
const ISLAND: f64 = 2.5;
/// Shortest bus lane which tells traffic to keep out.  Shorter ones are bays at
/// stops.
const BUS_LANE: f64 = 200.0;
/// Meters before an opening in which a curb bends into the corner, and the least
/// bend.
const CORNER: f64 = 14.0;
const BEND: f64 = 1.2;
/// Meters from a node within which a crosswalk is at the node.
const NODE: f64 = 3.0;
/// Meters between points of a street.
const STEP: f64 = 4.0;
/// Meters over which a half of a divided street leaves the middle.
const LEAVE: f64 = 24.0;
/// Meters to each side over which the middle of the lanes is evened out.
const STEADY: f64 = 12.0;
/// Farthest from the junction that a stop bar or a crosswalk lies, in meters.
const MARK: f64 = 45.0;
/// Farthest from a junction that people cross there, in meters.
const CROSS: f64 = 32.0;
/// Farthest that a line runs aside across a junction, in meters.
const ASIDE: f64 = 1.7;

struct TracedLane {
    kind: LaneKind,
    /// Along the line of the trace; `None` serves both ways, or stands between.
    along: Option<bool>,
    turns: u8,
}

/// A stretch with the same lanes.  Offsets are positive to the left.
struct Section {
    lanes: Vec<TracedLane>,
    paint: Vec<Paint>,
    curbs: bool,
    s: Vec<f64>,
    at: Vec<Vec<f64>>,
}

impl Section {
    fn from(&self) -> f64 {
        self.s[0]
    }

    fn to(&self) -> f64 {
        self.s[self.s.len() - 1]
    }

    fn row(&self, s: f64) -> Vec<f64> {
        let k = self
            .s
            .partition_point(|&x| x < s)
            .clamp(1, self.s.len() - 1);
        let t = ((s - self.s[k - 1]) / (self.s[k] - self.s[k - 1]).max(1e-6)).clamp(0.0, 1.0);
        let both = self.at[k - 1].iter().zip(&self.at[k]);
        both.map(|(a, b)| a + (b - a) * t).collect()
    }
}

#[derive(Clone, Copy)]
struct Mark {
    /// Whether the marked lanes lead along the line, for stop bars.
    along: bool,
    /// Stations and offsets of the left and the right end.
    s: [f64; 2],
    at: [f64; 2],
}

impl Mark {
    fn read(along: bool, words: &[&str]) -> Result<Self> {
        let [s, left, right] = words else {
            bail!("a mark needs both ends");
        };
        let (a, b) = s.split_once('/').unwrap_or((s, s));
        Ok(Self {
            along,
            s: [number(a)?, number(b)?],
            at: [number(left)?, number(right)?],
        })
    }

    fn middle(&self) -> f64 {
        f64::midpoint(self.s[0], self.s[1])
    }
}

struct Street {
    file: String,
    names: Vec<String>,
    /// OpenStreetMap's ways, for slip lanes, which have no names.
    ways: Vec<i64>,
    /// Points a meter apart, meters along, and directions.
    pts: Vec<DVec2>,
    cum: Vec<f64>,
    dir: Vec<DVec2>,
    sections: Vec<Section>,
    stops: Vec<Mark>,
    yields: Vec<Mark>,
    /// Those of one half also have the way of that half's lanes along the line.
    walks: Vec<(Option<bool>, Mark)>,
    /// Corners, as meters along and to the left.
    islands: Vec<Vec<(f64, f64)>>,
}

/// Crosswalks of a street, once the junctions are known.
#[derive(Default)]
struct Walks {
    /// Those on the sides of junctions, before and after along the line, for the
    /// lanes against and along the line.
    at: HashMap<(JunctionIx, bool), [Option<Mark>; 2]>,
    between: Vec<(Option<bool>, f64)>,
    /// Edges of the street, as the ways of their lanes and the stations at both
    /// ends.
    edges: Vec<(Option<bool>, f64, f64)>,
}

impl Walks {
    /// The one before or after a junction for lanes which lead `way`, or both
    /// ways.
    fn at(&self, j: JunctionIx, after: bool, way: Option<bool>) -> Option<Mark> {
        let sides = self.at.get(&(j, after))?;
        match way {
            Some(w) => sides[usize::from(w)],
            None => sides[0].filter(|a| sides[1].is_some_and(|b| a.s == b.s)),
        }
    }

    /// Every one before or after its junction for lanes which lead `way`, or both
    /// ways, in order.
    fn beside(&self, after: bool, way: Option<bool>) -> Vec<Mark> {
        let here = self.at.keys().filter(|k| k.1 == after);
        let mut out: Vec<Mark> = here.filter_map(|k| self.at(k.0, after, way)).collect();
        out.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
        out
    }

    /// Stations between junctions where people cross lanes which lead `way`, or
    /// both ways.
    fn between(&self, way: Option<bool>) -> impl Iterator<Item = f64> {
        let here = move |half: Option<bool>| half.is_none() || half == way;
        let all = self.between.iter().filter(move |w| here(w.0));
        all.map(|w| w.1)
    }
}

/// Way of an edge's lanes along the line of the trace; `None` when they lead both
/// ways.
fn leads(e: &Edge, along: bool) -> Option<bool> {
    let ways = |f: bool| {
        e.attr
            .lanes
            .iter()
            .any(|l| travel(l.kind) && l.forward == f)
    };
    (ways(true) != ways(false)).then(|| ways(true) == along)
}

impl Street {
    fn new(file: &str) -> Self {
        Self {
            file: file.into(),
            names: vec![],
            ways: vec![],
            pts: vec![],
            cum: vec![],
            dir: vec![],
            sections: vec![],
            stops: vec![],
            yields: vec![],
            walks: vec![],
            islands: vec![],
        }
    }

    fn set_line(&mut self, line: &[DVec2]) {
        let cum = geom::cumulative(line);
        let len = cum[cum.len() - 1];
        let n = (len.round() as usize).max(1);
        let at = |k: usize| geom::point_at(line, &cum, len * k as f64 / n as f64).0;
        self.pts = (0..=n).map(at).collect();
        self.cum = geom::cumulative(&self.pts);
        self.dir = (0..=n)
            .map(|i| (self.pts[(i + 1).min(n)] - self.pts[i.max(1) - 1]).normalize_or(DVec2::X))
            .collect();
    }

    fn len(&self) -> f64 {
        self.cum[self.cum.len() - 1]
    }

    /// Point of the line, and the direction.
    fn at(&self, s: f64) -> (DVec2, DVec2) {
        let k = self
            .cum
            .partition_point(|&x| x < s)
            .clamp(1, self.cum.len() - 1);
        let t = (s - self.cum[k - 1]) / (self.cum[k] - self.cum[k - 1]).max(1e-6);
        let t = t.clamp(0.0, 1.0);
        let d = self.dir[k - 1].lerp(self.dir[k], t).normalize_or(DVec2::X);
        (self.pts[k - 1].lerp(self.pts[k], t), d)
    }

    fn place(&self, s: f64, offset: f64) -> DVec2 {
        let (p, d) = self.at(s);
        p + geom::left(d) * offset
    }

    /// Meters along the line, and to the left.
    fn project(&self, p: DVec2) -> (f64, f64) {
        let near = (0..self.pts.len())
            .min_by(|&a, &b| {
                let d = |i: usize| self.pts[i].distance_squared(p);
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(0);
        let mut s = self.cum[near];
        for _ in 0..3 {
            let (q, d) = self.at(s);
            s = (s + (p - q).dot(d)).clamp(0.0, self.len());
        }
        let (q, d) = self.at(s);
        (s, (p - q).dot(geom::left(d)))
    }

    /// Where the borders of section `i` lie, also past the ends of the section.
    fn borders(&self, i: usize, s: f64) -> Vec<f64> {
        let me = &self.sections[i];
        let (mut k, mut row) = (i, me.row(s));
        // Follow the lines through the sections between.
        while s > self.sections[k].to() && k + 1 < self.sections.len() {
            let (a, b) = (&self.sections[k], &self.sections[k + 1]);
            if b.from() - a.to() > GAP {
                break;
            }
            let start = b.row(b.from());
            if s < b.from() {
                let t = (s - a.to()) / (b.from() - a.to());
                return self.across(k, row, start, t);
            }
            row = follow(&row, &start, &b.row(s));
            k += 1;
        }
        while s < self.sections[k].from() && k > 0 {
            let (a, b) = (&self.sections[k], &self.sections[k - 1]);
            if a.from() - b.to() > GAP {
                break;
            }
            let start = b.row(b.to());
            if s > b.to() {
                let t = (a.from() - s) / (a.from() - b.to());
                return self.across(k - 1, row, start, t);
            }
            row = follow(&row, &start, &b.row(s));
            k -= 1;
        }
        row
    }

    /// Borders between section `k` and the next one: `t` is 0 at `row`, and 1 at
    /// `other`.  A curb which bends into a corner stays there, since a turn lane
    /// and an island may lie beside the opening.
    fn across(&self, k: usize, mut row: Vec<f64>, mut other: Vec<f64>, t: f64) -> Vec<f64> {
        let (from, to) = (self.sections[k].to(), self.sections[k + 1].from());
        if to - from > SHORT {
            let (a, b) = (self.sides(from, -1.0), self.sides(to, 1.0));
            let (left, right) = (a[0].max(b[0]), a[1].min(b[1]));
            for v in [&mut row, &mut other] {
                let n = v.len() - 1;
                if v[0] - left > BEND {
                    v[0] = left.max(v[1]);
                }
                if right - v[n] > BEND {
                    v[n] = right.min(v[n - 1]);
                }
            }
        }
        mix(&row, &follow(&row, &other, &other), t)
    }

    /// The outer borders beside an opening which begins at `s`, without the bend
    /// into a corner.  `way` leads away from the opening.
    fn sides(&self, s: f64, way: f64) -> [f64; 2] {
        const STEPS: u32 = 5;
        let mut out = [f64::INFINITY, f64::NEG_INFINITY];
        for i in 0..=STEPS {
            let s = s + way * CORNER * f64::from(i) / f64::from(STEPS);
            let here = |x: &&Section| x.s.len() > 1 && (x.from()..=x.to()).contains(&s);
            let Some(x) = self.sections.iter().find(here) else {
                break;
            };
            let row = x.row(s);
            out = [out[0].min(row[0]), out[1].max(row[row.len() - 1])];
        }
        out
    }

    /// Offsets of the left and the right side of the lanes which lead one way.
    fn reach(&self, s: f64, along: bool) -> Result<[f64; 2]> {
        const AWAY: f64 = 12.0;
        let away = |x: &Section| (x.from() - s).max(s - x.to()).max(0.0);
        let near = self.sections.iter().filter(|x| x.s.len() > 1);
        let near = near.min_by(|a, b| away(a).total_cmp(&away(b)));
        let sec = near.filter(|x| away(x) < AWAY).context("no lanes there")?;
        let goes = |l: &TracedLane| travel(l.kind) && l.along == Some(along);
        let first = sec.lanes.iter().position(goes);
        let last = sec.lanes.iter().rposition(goes);
        let (first, last) = first.zip(last).context("no lanes lead that way")?;
        let row = sec.row(s);
        Ok([row[first], row[last + 1]])
    }

    /// Whether section `k` has lanes which lead one way.
    fn leads(&self, k: usize, along: bool) -> bool {
        let lanes = &self.sections[k].lanes;
        lanes
            .iter()
            .any(|l| travel(l.kind) && l.along == Some(along))
    }

    /// Stations between which the lanes that lead `way` go on from section `k`.
    fn run(&self, k: usize, way: bool) -> (f64, f64) {
        let ends = |j: &usize| !self.leads(*j, way);
        let before = (0..k).rev().find(ends);
        let after = (k + 1..self.sections.len()).find(ends);
        (
            before.map_or(f64::NEG_INFINITY, |j| self.sections[j + 1].from()),
            after.map_or(f64::INFINITY, |j| self.sections[j - 1].to()),
        )
    }

    /// Whether the lanes at `s` are traced, or cross a junction.
    fn covers(&self, s: f64) -> bool {
        let k = self.sections.partition_point(|x| x.to() < s);
        let Some(next) = self.sections.get(k) else {
            return false;
        };
        next.from() <= s || k > 0 && next.from() - self.sections[k - 1].to() <= GAP
    }
}

fn mix(a: &[f64], b: &[f64], t: f64) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| a + (b - a) * t).collect()
}

/// Lays borders along those of another section, which lie at `other` where the
/// two sections meet, and at `there` farther on.  Borders which the other
/// section lacks move with their neighbors, and end between them.
fn follow(mine: &[f64], other: &[f64], there: &[f64]) -> Vec<f64> {
    let (n, m) = (mine.len(), other.len());
    let mut to: Vec<Option<usize>> = vec![None; n];
    to[0] = Some(0);
    to[n - 1] = Some(m - 1);
    // The most pairs in order, and then the closest.
    let mut best = vec![vec![(0i32, 0.0f64, None::<(usize, usize)>); m]; n];
    let worth = |c: &(i32, f64, Option<(usize, usize)>)| f64::from(c.0) * ASIDE - c.1;
    for i in 1..n.saturating_sub(1) {
        for j in 1..m.saturating_sub(1) {
            let mut b = best[i - 1][j];
            if worth(&best[i][j - 1]) > worth(&b) {
                b = best[i][j - 1];
            }
            let off = (mine[i] - other[j]).abs();
            let p = best[i - 1][j - 1];
            let with = (p.0 + 1, p.1 + off, Some((i, j)));
            if off < ASIDE && worth(&with) > worth(&b) {
                b = with;
            }
            best[i][j] = b;
        }
    }
    if n > 2 && m > 2 {
        let mut cell = best[n - 2][m - 2].2;
        while let Some((i, j)) = cell {
            to[i] = Some(j);
            cell = best[i - 1][j - 1].2;
        }
    }
    let known: Vec<(usize, usize)> = (0..n).filter_map(|i| Some((i, to[i]?))).collect();
    let mut out = vec![0.0; n];
    for w in known.windows(2) {
        let ((a, p), (b, q)) = (w[0], w[1]);
        let (left, right) = (there[p], there[q]);
        out[a] = left;
        out[b] = right;
        for i in a + 1..b {
            // A lane which ends leaves its border to the one beside it.
            let same = [p, q]
                .into_iter()
                .find(|&j| (other[j] - mine[i]).abs() < ASIDE)
                .map(|j| there[j]);
            let by = if mine[a] - mine[i] < mine[i] - mine[b] {
                left - mine[a]
            } else {
                right - mine[b]
            };
            out[i] = same.unwrap_or((mine[i] + by).clamp(right.min(left), left.max(right)));
        }
    }
    out
}

fn paint(word: &str) -> Result<Paint> {
    Ok(match word {
        "curb" => Paint::Curb,
        "edge" | "none" => Paint::None,
        "dash" => Paint::Dash,
        "dots" => Paint::Dots,
        "solid" => Paint::Solid,
        "wide" => Paint::Wide,
        "y" => Paint::Yellow,
        "ydash" => Paint::YellowDash,
        "yturn" => Paint::YellowTurn,
        "yy" => Paint::DoubleYellow,
        _ => bail!("no line is named {word:?}"),
    })
}

fn lane(word: &str) -> Result<TracedLane> {
    let along = match word.chars().next() {
        Some('>') => Some(true),
        Some('<') => Some(false),
        _ => None,
    };
    let rest = word.trim_start_matches(['<', '>']);
    let (kind, turns) = rest.split_once(':').unwrap_or((rest, ""));
    let kind = match kind {
        "drive" => LaneKind::Drive,
        "bus" => LaneKind::Bus,
        "bike" => LaneKind::Bike,
        "parking" => LaneKind::Parking,
        "center" => LaneKind::CenterTurn,
        "express" => LaneKind::Express,
        "shoulder" => LaneKind::Shoulder,
        "median" => LaneKind::Median,
        _ => bail!("no lane is named {word:?}"),
    };
    let mut bits = 0;
    for turn in turns.split('+').filter(|t| !t.is_empty()) {
        bits |= match turn {
            "left" => TURN_LEFT,
            "through" => TURN_THROUGH,
            "right" => TURN_RIGHT,
            "uturn" => TURN_UTURN,
            "green" => GREEN,
            "red" => RED,
            "angled" if kind == LaneKind::Parking => ANGLED,
            _ => bail!("no turn is named {turn:?}"),
        };
    }
    Ok(TracedLane {
        kind,
        along,
        turns: bits,
    })
}

fn number(word: &str) -> Result<f64> {
    word.parse()
        .with_context(|| format!("{word:?} is no number"))
}

impl Street {
    fn read(&mut self, text: &str) -> Result<()> {
        let words: Vec<&str> = text.split_whitespace().collect();
        match words[0] {
            "street" => self.names.push(text["street".len()..].trim().into()),
            "way" => {
                let id = words.get(1).context("which?")?;
                self.ways
                    .push(id.parse().with_context(|| format!("way {id:?}"))?);
            }
            "line" => {
                let points = words[1..].iter().map(|w| {
                    let (lat, lon) = w.split_once(',').context("a point is LAT,LON")?;
                    Ok(project(number(lat)?, number(lon)?))
                });
                let points = points.collect::<Result<Vec<_>>>()?;
                ensure!(points.len() > 1, "a line needs two points");
                self.set_line(&points);
            }
            "stop" if words.len() > 2 => {
                let mark = Mark::read(words[1] == ">", &words[2..])?;
                self.stops.push(mark);
            }
            "yield" if words.len() > 2 => {
                let along = words[1] == ">";
                let (s, at) = (words[2], &words[3..]);
                if at.is_empty() {
                    let (a, b) = s.split_once('/').unwrap_or((s, s));
                    let s = [number(a)?, number(b)?];
                    match self.reach(f64::midpoint(s[0], s[1]), along) {
                        Ok(at) => self.yields.push(Mark { along, s, at }),
                        Err(e) => warn!("{}: yield at {}: {e}", self.file, s[0]),
                    }
                } else {
                    self.yields.push(Mark::read(along, &words[2..])?);
                }
            }
            "island" => {
                let corner = |w: &&str| {
                    let (s, o) = w.split_once(',').context("a corner is ALONG,LEFT")?;
                    Ok((number(s)?, number(o)?))
                };
                let corners = words[1..].iter().map(corner).collect::<Result<Vec<_>>>()?;
                ensure!(corners.len() > 2, "an island needs three corners");
                self.islands.push(corners);
            }
            "walk" => {
                let (half, rest) = match words.get(1) {
                    Some(&">") => (Some(true), 2),
                    Some(&"<") => (Some(false), 2),
                    _ => (None, 1),
                };
                self.walks.push((half, Mark::read(true, &words[rest..])?));
            }
            w if paint(w).is_ok() => {
                ensure!(
                    words.len() % 2 == 1 && words.len() > 2,
                    "lines and lanes alternate"
                );
                let lines = words.iter().step_by(2);
                self.sections.push(Section {
                    paint: lines.map(|w| paint(w)).collect::<Result<_>>()?,
                    lanes: words[1..]
                        .iter()
                        .step_by(2)
                        .map(|w| lane(w))
                        .collect::<Result<_>>()?,
                    curbs: words[0] == "curb" || words[words.len() - 1] == "curb",
                    s: vec![],
                    at: vec![],
                });
            }
            w if number(w).is_ok() => {
                let v = words
                    .iter()
                    .map(|w| number(w))
                    .collect::<Result<Vec<_>>>()?;
                let sec = self.sections.last_mut().context("a row before its lanes")?;
                ensure!(v.len() == sec.paint.len() + 1, "one number for each line");
                ensure!(sec.s.last().is_none_or(|&s| v[0] > s), "rows go forward");
                ensure!(v[1..].is_sorted_by(|a, b| a + 0.1 >= *b), "lines cross");
                sec.s.push(v[0]);
                sec.at.push(v[1..].to_vec());
            }
            // For readers.
            "photo" | "unseen" | "open" | "note" | "gap" => {}
            w => bail!("no line begins with {w:?}"),
        }
        Ok(())
    }

    /// Tells bays at stops from bus lanes, which are long, red, have arrows, or
    /// go on past the end of the trace.
    fn mark_bays(&mut self) {
        let len = self.len();
        let is = |x: &Section, way: bool| {
            let mut lanes = x.lanes.iter();
            lanes.any(|l| l.kind == LaneKind::Bus && l.along == Some(way))
        };
        for way in [false, true] {
            let all: Vec<usize> = (0..self.sections.len())
                .filter(|&i| !self.sections[i].s.is_empty() && is(&self.sections[i], way))
                .collect();
            let close =
                |a: &usize, b: &usize| self.sections[*b].from() - self.sections[*a].to() < NEAR;
            let runs: Vec<Vec<usize>> = all.chunk_by(close).map(<[_]>::to_vec).collect();
            for run in runs {
                let from = self.sections[run[0]].from();
                let to = self.sections[run[run.len() - 1]].to();
                let bus = |l: &&TracedLane| l.kind == LaneKind::Bus && l.along == Some(way);
                let mut lanes = run.iter().flat_map(|&i| &self.sections[i].lanes);
                let marked = lanes.any(|l| bus(&l) && l.turns != 0);
                if marked || to - from > BUS_LANE || from < NEAR || len - to < NEAR {
                    continue;
                }
                for i in run {
                    let lanes = self.sections[i].lanes.iter_mut();
                    for l in lanes.filter(|l| l.kind == LaneKind::Bus && l.along == Some(way)) {
                        l.turns |= BAY;
                    }
                }
            }
        }
    }
}

fn read(text: &str) -> Result<Vec<Street>> {
    let mut out: Vec<Street> = Vec::new();
    for (i, l) in text.lines().enumerate() {
        let l = l.split('#').next().unwrap_or("").trim();
        if let Some(f) = l.strip_prefix("file ") {
            out.push(Street::new(f));
        } else if !l.is_empty() {
            let street = out.last_mut().context("no file")?;
            let file = street.file.clone();
            street
                .read(l)
                .with_context(|| format!("{file}: {l:?}, line {i} of all traces"))?;
        }
    }
    for s in &mut out {
        ensure!(
            !(s.names.is_empty() && s.ways.is_empty() || s.pts.is_empty()),
            "{}: a street and a line",
            s.file
        );
        s.sections.retain(|x| x.s.len() > 1);
        ensure!(
            s.sections.is_sorted_by(|a, b| a.to() <= b.from() + 0.5),
            "{}: sections overlap",
            s.file
        );
        s.mark_bays();
    }
    Ok(out)
}

/// An edge of the map which lies on a traced street.
struct Piece {
    edge: u32,
    /// Runs along the street's line.
    along: bool,
    /// Stations at both ends, the smaller one first.
    span: (f64, f64),
}

/// Finds the edges of the map below a trace, and splits those which run on past
/// the ends of the trace, or where the lanes change.
fn pieces(roads: &mut Roads, street: &Street, taken: &HashSet<u32>) -> (Vec<Piece>, Walks) {
    let names: HashSet<u32> = (0..)
        .zip(&roads.names)
        .filter(|(_, n)| street.names.contains(n))
        .map(|(i, _)| i)
        .collect();
    let named = |e: &Edge| e.attr.name.or(e.attr.ref_).map(|n| names.contains(&n));
    let (low, high) = geom::bounds(street.pts.iter().copied());
    let mut out = Vec::new();
    for i in 0..roads.edges.len() {
        if taken.contains(&(i as u32)) {
            continue;
        }
        let e = &roads.edges[i];
        let chosen = street.ways.contains(&e.way);
        // Pieces inside a crossing may lack the name.
        let name = named(e).unwrap_or(!street.names.is_empty());
        if !chosen && !(is_street(e.attr.class) && !e.attr.link && name) {
            continue;
        }
        let near = |p: DVec2| (p.cmpge(low - 40.0) & p.cmple(high + 40.0)).all();
        if !e.pts.iter().any(|&p| near(p)) {
            continue;
        }
        let cum = geom::cumulative(&e.pts);
        let len = cum[cum.len() - 1];
        if !chosen && named(e).is_none() && len > NEAR {
            continue;
        }
        let n = (len / 2.0).ceil().max(2.0) as usize;
        let steps: Vec<(f64, f64, f64, bool)> = (0..=n)
            .map(|k| {
                let d = len * k as f64 / n as f64;
                let (p, way) = geom::point_at(&e.pts, &cum, d);
                let (s, off) = street.project(p);
                let on = p.distance(street.place(s, off)) < 1.0 && s >= 0.0;
                let turn = street.at(s).1.dot(way);
                let fits = street.covers(s) && {
                    let k = street.sections.partition_point(|x| x.to() < s);
                    let row = street.borders(k.min(street.sections.len() - 1), s);
                    off < row[0] + 5.0 && off > row[row.len() - 1] - 5.0
                };
                (d, s, turn, on && fits && turn.abs() > 0.8)
            })
            .collect();
        // The longest part which lies on the trace.
        let mut best: Option<(usize, usize)> = None;
        let mut start = None;
        for k in 0..=n + 1 {
            let on = steps.get(k).is_some_and(|s| s.3);
            match (on, start) {
                (true, None) => start = Some(k),
                (false, Some(a)) => {
                    if best.is_none_or(|(b, c)| k - 1 - a > c - b) {
                        best = Some((a, k - 1));
                    }
                    start = None;
                }
                _ => {}
            }
        }
        let Some((a, b)) = best else { continue };
        let covered = steps[b].0 - steps[a].0;
        // Near a crossing, halves of a street may bend toward each other.
        let whole = covered > len - 14.0 && covered > 0.5 * len;
        if !whole && covered < 12.0 || (a == b) {
            continue;
        }
        let (mut lo, mut hi) = (steps[a].0, steps[b].0);
        if lo < 7.0 || whole && lo < 14.0 {
            lo = 0.0;
        }
        if len - hi < 7.0 || whole && len - hi < 14.0 {
            hi = len;
        }
        let along = steps[(a + b) / 2].2 > 0.0;
        let mut i = i as u32;
        if hi < len {
            busways::split(roads, i, hi);
        }
        if lo > 0.0 {
            i = busways::split(roads, i, lo);
        }
        let ends = [0, roads.edges[i as usize].pts.len() - 1]
            .map(|k| street.project(roads.edges[i as usize].pts[k]).0);
        let span = if along {
            (ends[0], ends[1])
        } else {
            (ends[1], ends[0])
        };
        if span.1 - span.0 < 1.0 {
            continue;
        }
        out.push(Piece {
            edge: i,
            along,
            span,
        });
    }
    let walks = crossings(roads, street, &out);
    let mut all = Vec::new();
    for mut p in out {
        // Where people cross, and where the lanes change.
        let (a, b) = p.span;
        let way = leads(&roads.edges[p.edge as usize], p.along);
        let mut at: Vec<f64> = walks.between(way).collect();
        at.retain(|&w| w > a + NODE && w < b - NODE);
        let crossed = at.len();
        for (cut, least) in cuts(street, p.span) {
            if at[..crossed].iter().all(|w| (w - cut).abs() > least) {
                at.push(cut);
            }
        }
        at.sort_by(f64::total_cmp);
        for cut in at.into_iter().rev() {
            let e = &roads.edges[p.edge as usize];
            let cum = geom::cumulative(&e.pts);
            let (mut a, mut b) = (0.0, cum[cum.len() - 1]);
            for _ in 0..20 {
                let mid = (a + b) / 2.0;
                let s = street.project(geom::point_at(&e.pts, &cum, mid).0).0;
                if (s < cut) == p.along {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            if a < 1.0 || a > cum[cum.len() - 1] - 1.0 {
                continue;
            }
            let later = busways::split(roads, p.edge, a);
            let (near, far) = if p.along {
                (p.edge, later)
            } else {
                (later, p.edge)
            };
            all.push(Piece {
                edge: far,
                along: p.along,
                span: (cut, p.span.1),
            });
            p.edge = near;
            p.span.1 = cut;
        }
        all.push(p);
    }
    for p in &all {
        let way = leads(&roads.edges[p.edge as usize], p.along);
        for (n, s) in ends(roads, p) {
            let node = &mut roads.nodes[n.ix()];
            if node.junction.is_some() {
                continue;
            }
            node.crosswalk = walks.between(way).any(|w| (w - s).abs() <= NODE);
            node.control = match node.control {
                Control::None if node.crosswalk => Control::Crossing,
                Control::Crossing if !node.crosswalk => Control::None,
                c => c,
            };
        }
    }
    (all, walks)
}

/// Nodes at both ends of a piece, and their stations.
fn ends(roads: &Roads, p: &Piece) -> [(NodeIx, f64); 2] {
    let e = &roads.edges[p.edge as usize].attr;
    let (from, to) = if p.along {
        (e.from, e.to)
    } else {
        (e.to, e.from)
    };
    [(from, p.span.0), (to, p.span.1)]
}

/// Gives each half on each side of a junction the closest crosswalk.
fn crossings(roads: &Roads, street: &Street, pieces: &[Piece]) -> Walks {
    let mut spans: BTreeMap<JunctionIx, (f64, f64)> = BTreeMap::new();
    for (n, s) in pieces.iter().flat_map(|p| ends(roads, p)) {
        if let Some(j) = roads.nodes[n.ix()].junction {
            let x = spans.entry(j).or_insert((s, s));
            *x = (x.0.min(s), x.1.max(s));
        }
    }
    let mut out = Walks::default();
    let mut near: Vec<(f64, JunctionIx, bool, Option<bool>, Mark)> = Vec::new();
    for &(half, w) in &street.walks {
        let s = w.middle();
        let sides = spans.iter().map(|(&j, &(a, b))| {
            let after = s > (a + b) / 2.0;
            (if after { s - b } else { a - s }, j, after, half, w)
        });
        match sides.min_by(|x, y| x.0.total_cmp(&y.0)) {
            Some(x) if x.0 < CROSS => near.push(x),
            _ => out.between.push((half, s)),
        }
    }
    near.sort_by(|x, y| x.0.total_cmp(&y.0));
    for (_, j, after, half, w) in near {
        let mut taken = false;
        let sides = out.at.entry((j, after)).or_default();
        for (way, side) in [false, true].into_iter().zip(sides) {
            if side.is_none() && half.is_none_or(|h| h == way) {
                *side = Some(w);
                taken = true;
            }
        }
        if !taken {
            out.between.push((half, w.middle()));
        }
    }
    out
}

/// Shortest that part `k` of a stretch may be.
fn least(street: &Street, parts: &[(usize, f64, f64)], k: usize) -> f64 {
    let medians = |k: usize| {
        let lanes = &street.sections[parts[k].0].lanes;
        lanes.iter().filter(|l| l.kind == LaneKind::Median).count()
    };
    let beside = [k.checked_sub(1), Some(k + 1).filter(|&j| j < parts.len())];
    let beside: Vec<usize> = beside.into_iter().flatten().map(medians).collect();
    let island = beside.iter().any(|&n| n < medians(k));
    let opening = beside.len() == 2 && beside.iter().all(|&n| n > medians(k));
    if island || opening { ISLAND } else { SHORT }
}

/// Sections with their parts of a stretch.  Those which are short there leave
/// their place to a neighbor.
fn shares(street: &Street, span: (f64, f64)) -> Vec<(usize, f64, f64)> {
    let mut out: Vec<(usize, f64, f64)> = street
        .sections
        .iter()
        .enumerate()
        .map(|(i, x)| (i, x.from().max(span.0), x.to().min(span.1)))
        .filter(|x| x.2 > x.1)
        .collect();
    let lanes = |i: usize| street.sections[i].lanes.len();
    while out.len() > 1 {
        let Some(k) = (0..out.len())
            .filter(|&k| out[k].2 - out[k].1 < least(street, &out, k))
            .min_by(|&a, &b| (out[a].2 - out[a].1).total_cmp(&(out[b].2 - out[b].1)))
        else {
            break;
        };
        let beside = [k.checked_sub(1), Some(k + 1)];
        let near = beside.into_iter().flatten().filter(|&j| j < out.len());
        let long = |j: usize| out[j].2 - out[j].1 >= SHORT;
        let Some(j) = near.max_by_key(|&j| (long(j), lanes(out[j].0))) else {
            break;
        };
        out[j].1 = out[j].1.min(out[k].1);
        out[j].2 = out[j].2.max(out[k].2);
        out.remove(k);
    }
    out
}

/// Stations where the lanes change, and how far from a crosswalk each has to lie.
fn cuts(street: &Street, span: (f64, f64)) -> Vec<(f64, f64)> {
    let parts = shares(street, span);
    let least: Vec<f64> = (0..parts.len()).map(|k| least(street, &parts, k)).collect();
    let pairs = parts.windows(2).zip(least.windows(2));
    pairs
        .map(|(p, l)| ((p[0].2 + p[1].1) / 2.0, l[0].min(l[1])))
        .collect()
}

/// Stations between which the rows go on without a break around section `k`.
fn shown(street: &Street, k: usize) -> (f64, f64) {
    const BREAK: f64 = 1.0;
    let all = &street.sections;
    let joins = |i: usize| all[i + 1].from() - all[i].to() < BREAK;
    let first = (0..k).rev().take_while(|&i| joins(i)).last().unwrap_or(k);
    let last = (k..all.len() - 1).take_while(|&i| joins(i)).last();
    (all[first].from(), all[last.map_or(k, |i| i + 1)].to())
}

/// Adds the painted strips and turn lanes between two halves of a street to the
/// lanes of one half, up to a median.  Without a median, the half along the line
/// takes them all.
fn with_strips(lanes: &[TracedLane], mine: (usize, usize), along: bool) -> (usize, usize) {
    let paved = |l: &&TracedLane| l.along.is_none() && l.kind != LaneKind::Median;
    let (first, last) = mine;
    if along {
        let strips = lanes[..first].iter().rev().take_while(paved).count();
        return (first - strips, last);
    }
    let strips = lanes[last + 1..].iter().take_while(paved).count();
    let next = lanes.get(last + 1 + strips);
    let ends = next.is_some_and(|l| l.kind == LaneKind::Median);
    (first, if ends { last + strips } else { last })
}

/// A piece with lanes, before the ends are placed.
struct Laid {
    piece: Piece,
    lanes: Vec<Lane>,
    paint: Vec<Paint>,
    curbs: bool,
    /// Meters without rows at the first and the last station.
    open: [f64; 2],
    /// Carries both directions.
    both: bool,
    /// Stations, and the borders there from left to right along the line.
    s: Vec<f64>,
    at: Vec<Vec<f64>>,
    /// Where the line of the edge runs at the stations.
    mid: Vec<f64>,
}

fn dress(roads: &Roads, street: &Street, piece: Piece) -> Option<Laid> {
    let e = &roads.edges[piece.edge as usize];
    let ways = |f: bool| {
        let mut lanes = e.attr.lanes.iter();
        lanes.any(|l| travel(l.kind) && l.forward == f)
    };
    let both = ways(true) && ways(false);
    let way = leads(e, piece.along);
    let parts = shares(street, piece.span);
    let longest = parts
        .iter()
        .filter(|x| way.is_none_or(|w| street.leads(x.0, w)))
        .max_by(|a, b| (a.2 - a.1).total_cmp(&(b.2 - b.1)));
    let mid = f64::midpoint(piece.span.0, piece.span.1);
    let k = match longest {
        Some(x) => x.0,
        None if !parts.is_empty() => return None,
        None => {
            // Inside a junction, the turn lanes have ended.
            let k = street.sections.partition_point(|x| x.to() < mid);
            let sides = [k.checked_sub(1), Some(k)];
            let sides = sides
                .into_iter()
                .flatten()
                .filter(|&k| k < street.sections.len());
            // Beyond the junction, the street may lack one direction.
            let lacks = |k: usize| match way {
                Some(w) => !street.leads(k, w),
                None => both && !(street.leads(k, true) && street.leads(k, false)),
            };
            sides.min_by_key(|&k| (lacks(k), street.sections[k].lanes.len()))?
        }
    };
    let sec = &street.sections[k];
    let traced = |f: bool| street.leads(k, f);
    // A trace may hold only the other half.
    if way.is_some_and(|w| traced(!w) && !traced(w)) {
        return None;
    }
    // One half of a divided street.
    let half = !both && traced(true) && traced(false);
    let along = ways(true) == piece.along;
    let mine = |l: &TracedLane| !half || l.along == Some(along);
    let first = sec.lanes.iter().position(mine)?;
    let last = sec.lanes.iter().rposition(mine)?;
    if !sec.lanes[first..=last].iter().any(|l| travel(l.kind)) {
        return None;
    }
    let mine = (first, last);
    let (first, last) = if half {
        with_strips(&sec.lanes, mine, along)
    } else {
        mine
    };
    let (from, to) = piece.span;
    let n = ((to - from) / STEP).ceil().max(1.0) as usize;
    let mut s: Vec<f64> = (0..=n)
        .map(|k| from + (to - from) * k as f64 / n as f64)
        .collect();
    let rows = street.sections.iter().flat_map(|x| &x.s);
    s.extend(rows.filter(|&&x| x > from + 0.5 && x < to - 0.5));
    s.sort_by(f64::total_cmp);
    s.dedup_by(|b, a| *b - *a < 0.5 && *b != to);
    // Past the last lanes of a half, the lines would lead across to the other.
    let run = match way {
        Some(w) if traced(w) => street.run(k, w),
        _ => (f64::NEG_INFINITY, f64::INFINITY),
    };
    let at: Vec<Vec<f64>> = s
        .iter()
        .map(|&s| street.borders(k, s.clamp(run.0, run.1))[first..=last + 1].to_vec())
        .collect();
    let width = |i: usize| {
        let sum: f64 = at.iter().map(|r| (r[i] - r[i + 1]).max(0.0)).sum();
        (sum / at.len() as f64).max(0.2) as f32
    };
    let mut lanes: Vec<Lane> = (first..=last)
        .map(|i| Lane {
            kind: sec.lanes[i].kind,
            forward: sec.lanes[i].along.unwrap_or(!half || along) == piece.along,
            width: width(i - first),
            turns: sec.lanes[i].turns,
        })
        .collect();
    let mut paint = sec.paint[first..=last + 1].to_vec();
    if !piece.along {
        lanes.reverse();
        paint.reverse();
    }
    let rows = shown(street, k);
    let centers = |r: &Vec<f64>| middle(&r[mine.0 - first..=mine.1 + 1 - first]);
    Some(Laid {
        curbs: sec.curbs,
        open: [rows.0 - from, to - rows.1].map(|d| d.max(0.0)),
        both,
        lanes,
        paint,
        mid: steady(&s, &at.iter().map(centers).collect::<Vec<_>>()),
        s,
        at,
        piece,
    })
}

/// Lays the traced streets, and returns their length in meters.
pub fn lay(roads: &mut Roads, text: &str) -> Result<f64> {
    let streets = read(text)?;
    let mut laid: Vec<(usize, Laid)> = Vec::new();
    let mut walks: Vec<Walks> = Vec::new();
    // Edges stay with the first street which lays them, and must not be split again.
    let mut taken: HashSet<u32> = HashSet::new();
    for (i, street) in streets.iter().enumerate() {
        let (found, at) = pieces(roads, street, &taken);
        walks.push(at);
        let on = found.len();
        let more = found.into_iter().filter_map(|p| dress(roads, street, p));
        laid.extend(more.map(|l| (i, l)));
        taken.extend(laid.iter().map(|(_, l)| l.piece.edge));
        if on == 0 {
            warn!("{}: no street of the map lies there", street.file);
        }
    }
    for (i, all) in splits(roads, &laid) {
        for (_, l) in laid.iter_mut().filter(|(k, l)| *k == i && !l.both) {
            for (m, &s) in l.mid.iter_mut().zip(&l.s) {
                *m = lead(*m, s, &all);
            }
        }
    }
    for (i, l) in &laid {
        let way = leads(&roads.edges[l.piece.edge as usize], l.piece.along);
        let (from, to) = l.piece.span;
        walks[*i].edges.push((way, from, to));
    }
    // Whole streets place a node before halves of divided ones, and slip lanes
    // come last.
    let mut wants: HashMap<NodeIx, [Vec<DVec2>; 3]> = HashMap::new();
    for (i, l) in &laid {
        let e = &roads.edges[l.piece.edge as usize].attr;
        for ((n, _), k) in ends(roads, &l.piece).into_iter().zip([0, l.s.len() - 1]) {
            let p = streets[*i].place(l.s[k], l.mid[k]);
            let rank = if e.link { 2 } else { usize::from(!l.both) };
            wants.entry(n).or_default()[rank].push(p);
        }
    }
    // A slip lane must not pull a street which has no trace out of place.
    let street_ends = |n: NodeIx| {
        let mut edges = roads.nodes[n.ix()].edges.iter();
        edges.any(|j| {
            let e = &roads.edges[*j as usize].attr;
            is_street(e.class) && !e.link && !taken.contains(j)
        })
    };
    let mut total = 0.0;
    let mut places: Vec<(NodeIx, DVec2)> = wants
        .into_iter()
        .filter_map(|(n, by_rank)| {
            let rank = by_rank.iter().position(|v| !v.is_empty())?;
            let held = rank == 2 && street_ends(n);
            (!held).then(|| (n, by_rank[rank].clone()))
        })
        .map(|(n, all)| (n, all.iter().sum::<DVec2>() / all.len() as f64))
        .collect();
    places.sort_by_key(|p| p.0);
    for (n, p) in places {
        move_node(roads, n, p);
    }
    for (i, l) in laid {
        total += l.piece.span.1 - l.piece.span.0;
        place(roads, &streets[i], &walks[i], l);
    }
    Ok(total)
}

fn middle(row: &[f64]) -> f64 {
    f64::midpoint(row[0], row[row.len() - 1])
}

/// The middle at stations `s` without steps, e.g., where a curb steps back for a
/// bus stop: a line fitted to what lies close by.
fn steady(s: &[f64], middle: &[f64]) -> Vec<f64> {
    let last = s.len() - 1;
    let share = |k: usize| s[(k + 1).min(last)] - s[k.max(1) - 1];
    let fit = |at: f64| {
        let [mut w, mut d, mut dd, mut m, mut dm] = [0.0; 5];
        for (k, (&s, &y)) in s.iter().zip(middle).enumerate() {
            let x = s - at;
            let by = share(k) * (1.0 - x.abs() / STEADY).max(0.0);
            w += by;
            d += by * x;
            dd += by * x * x;
            m += by * y;
            dm += by * x * y;
        }
        (dd * m - d * dm) / (w * dd - d * d)
    };
    let all = s.iter().zip(middle).map(|(&s, &y)| (fit(s), y));
    all.map(|(f, y)| if f.is_finite() { f } else { y })
        .collect()
}

/// Stations where each street splits into halves, and the middle of the whole
/// street there.
fn splits(roads: &Roads, laid: &[(usize, Laid)]) -> BTreeMap<usize, Vec<(f64, f64)>> {
    let mut whole = HashMap::new();
    for (i, l) in laid.iter().filter(|(_, l)| l.both) {
        let [(from, a), (to, b)] = ends(roads, &l.piece);
        whole.insert((*i, from), (a, l.mid[0]));
        whole.insert((*i, to), (b, l.mid[l.mid.len() - 1]));
    }
    let mut out: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
    for (i, l) in laid.iter().filter(|(_, l)| !l.both) {
        for (n, _) in ends(roads, &l.piece) {
            let all = out.entry(*i).or_default();
            if let Some(&at) = whole.get(&(*i, n))
                && !all.contains(&at)
            {
                all.push(at);
            }
        }
    }
    out
}

/// Leads the middle of a half from the middle of the whole street, past the
/// ends of short edges, since borders cross each other where a line bends
/// tightly.
fn lead(mid: f64, s: f64, splits: &[(f64, f64)]) -> f64 {
    let (mut free, mut sum, mut all) = (1.0, 0.0, 0.0);
    for &(at, whole) in splits {
        let far = (s - at).abs();
        let t = smooth(1.0 - far / LEAVE);
        let weight = t / far.max(0.01);
        free *= 1.0 - t;
        sum += weight * whole;
        all += weight;
    }
    if all > 0.0 {
        mid + (sum / all - mid) * (1.0 - free)
    } else {
        mid
    }
}

/// Gives an edge its line and its lanes.
fn place(roads: &mut Roads, street: &Street, walks: &Walks, l: Laid) {
    let ix = l.piece.edge as usize;
    let along = l.piece.along;
    let ends = ends(roads, &l.piece).map(|e| e.0);
    let last = l.s.len() - 1;
    let off = |k: usize, n: NodeIx| {
        let (p, d) = street.at(l.s[k]);
        (roads.nodes[n.ix()].p - p).dot(geom::left(d)) - l.mid[k]
    };
    let aside = [off(0, ends[0]), off(last, ends[1])];
    let center = |k: usize| {
        let t = |d: f64| smooth(1.0 - d / LEAVE.min(l.s[last] - l.s[0]));
        let (a, b) = (l.s[k] - l.s[0], l.s[last] - l.s[k]);
        l.mid[k] + aside[0] * t(a) + aside[1] * t(b)
    };
    let mut pts: Vec<DVec2> = (0..=last)
        .map(|k| street.place(l.s[k], center(k)))
        .collect();
    pts[0] = roads.nodes[ends[0].ix()].p;
    pts[last] = roads.nodes[ends[1].ix()].p;
    let borders: Vec<Vec<DVec2>> = (0..l.at[0].len())
        .map(|i| {
            (0..=last)
                .map(|k| street.place(l.s[k], l.at[k][i]))
                .collect()
        })
        .collect();
    let normals = normals(&pts);
    let right = |k: usize| -> Vec<f32> {
        let c = center(k);
        let row = borders.iter().zip(&l.at[k]);
        let row = row.map(|(b, o)| -across(b, pts[k], normals[k], o - c) as f32);
        if along {
            row.collect()
        } else {
            row.rev().map(|o| -o).collect()
        }
    };
    let mut rows: Vec<Vec<f32>> = (0..=last).map(right).collect();
    if !along {
        pts.reverse();
        rows.reverse();
    }
    let cum = geom::cumulative(&pts);
    // As seen from the start or from the end of the line.
    let bar = |m: &Mark, start: bool| {
        let mut ends = [0, 1].map(|i| beside(&pts, &cum, street.place(m.s[i], m.at[i])));
        if !along {
            ends.reverse();
        }
        if start != along {
            ends = ends.map(|(x, s)| (x, cum[last] - s));
        }
        Bar {
            x: ends.map(|e| e.0 as f32),
            s: ends.map(|e| e.1 as f32),
        }
    };
    // Traffic stops at the end of an edge.
    let here = |s: f64| (l.s[0]..l.s[last]).contains(&s);
    let bars = |marks: &[Mark]| {
        let mut out = [vec![], vec![]];
        for m in marks {
            let goes = |x: &Lane| travel(x.kind) && (x.forward == along) == m.along;
            let bar = bar(m, !m.along);
            if here(m.middle()) && bar.middle() < MARK && l.lanes.iter().any(goes) {
                out[usize::from(m.along == along)].push(bar);
            }
        }
        out
    };
    let (stops, yields) = (bars(&street.stops), bars(&street.yields));
    let islands = street.islands.iter().filter(|c| {
        let sum: f64 = c.iter().map(|p| p.0).sum();
        here(sum / c.len() as f64)
    });
    let islands = islands
        .map(|c| {
            c.iter()
                .map(|&(s, o)| street.place(s, o).as_vec2())
                .collect()
        })
        .collect();
    let mut open = l.open.map(|d| d as f32);
    if !along {
        open.reverse();
    }
    let way = leads(&roads.edges[ix], along);
    let mut crosswalks = [None; 2];
    for (n, after) in ends.into_iter().zip([true, false]) {
        // A driveway may lie between the junction and the crosswalk.
        let mut all = walks.beside(after, way);
        if !after {
            all.reverse();
        }
        let on = all.into_iter().find(|m| here(m.middle()));
        let j = roads.nodes[n.ix()].junction;
        let elsewhere = |m: &Mark| {
            let mut all = walks.edges.iter();
            all.any(|&(w, a, b)| w == way && (a..b).contains(&m.middle()))
        };
        let close = || {
            j.and_then(|j| walks.at(j, after, way))
                .filter(|m| !elsewhere(m))
        };
        let walk = on.or_else(close).map(|m| bar(&m, after));
        crosswalks[usize::from(after != along)] = walk.filter(|b| b.at(0.0) > 0.0);
    }
    let e = &mut roads.edges[ix];
    e.pts = pts;
    e.attr.lanes = l.lanes;
    e.attr.curb = Some(l.curbs);
    e.attr.traced = Some(Arc::new(Traced {
        paint: l.paint,
        s: cum.iter().map(|&s| s as f32).collect(),
        borders: rows.concat(),
        stops,
        yields,
        crosswalks,
        open,
        islands,
    }));
}

/// Meters along the unit way `n` from `p` to a line, close to `guess`.
fn across(line: &[DVec2], p: DVec2, n: DVec2, guess: f64) -> f64 {
    const PAST: f64 = 10.0;
    let last = line.len() - 1;
    let beyond = |a: DVec2, b: DVec2| b + (b - a).normalize_or_zero() * PAST;
    let mut line = line.to_vec();
    line.push(beyond(line[last - 1], line[last]));
    line.insert(0, beyond(line[1], line[0]));
    let met = line.windows(2).filter_map(|w| {
        let [a, b] = [w[0] - p, w[1] - p].map(|q| (n.perp_dot(q), n.dot(q)));
        (a.0 * b.0 <= 0.0 && a.0 != b.0).then(|| a.1 + (b.1 - a.1) * a.0 / (a.0 - b.0))
    });
    met.min_by(|a, b| (a - guess).abs().total_cmp(&(b - guess).abs()))
        .unwrap_or(guess)
}

/// Meters to the right of a line, and along the line, also before the start and
/// past the end.
fn beside(line: &[DVec2], cum: &[f64], p: DVec2) -> (f64, f64) {
    let last = line.len() - 2;
    let all = (0..=last).map(|i| {
        let (a, d) = (line[i], (line[i + 1] - line[i]).normalize_or(DVec2::X));
        let low = if i == 0 { f64::MIN } else { 0.0 };
        let high = if i == last {
            f64::MAX
        } else {
            cum[i + 1] - cum[i]
        };
        let t = (p - a).dot(d).clamp(low, high);
        (p.distance(a + d * t), (p - a).perp_dot(d), cum[i] + t)
    });
    let near = all.min_by(|a, b| a.0.total_cmp(&b.0));
    near.map_or((0.0, 0.0), |(_, x, s)| (x, s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_which_meet_farther_on_stay_a_pair() {
        // A painted median narrows to a tip, and the curb lane ends.
        let median = [5.4, 1.5, -0.3, -5.0, -7.0];
        let next = [5.4, 1.5, -0.3, -7.0];
        let tip = [5.4, 1.4, 1.3, -5.6];
        assert_eq!(follow(&median, &next, &tip)[..3], tip[..3]);
    }

    #[test]
    fn a_pocket_opens_from_the_lane_beside_it() {
        // Two lanes go on, and a turn lane begins at the curb.
        let with_pocket = [3.0, 0.0, -3.0, -6.0];
        let before = [3.1, 0.2, -3.1];
        let row = follow(&with_pocket, &before, &before);
        assert_eq!(row, vec![3.1, 0.2, -3.1, -3.1]);
    }

    #[test]
    fn a_slanted_normal_meets_the_border_farther_on() {
        let border = [DVec2::new(0.0, 5.0), DVec2::new(20.0, 5.0)];
        let n = DVec2::new(-0.6, 0.8);
        assert!((across(&border, DVec2::new(10.0, 0.0), n, 5.0) - 6.25).abs() < 1e-9);
        // Also past the end of the border.
        assert!((across(&border, DVec2::new(1.0, 0.0), n, 5.0) - 6.25).abs() < 1e-9);
    }

    #[test]
    fn the_middle_does_not_step() {
        let s: Vec<f64> = (0..=40).map(f64::from).collect();
        let ramp: Vec<f64> = s.iter().map(|s| 0.1 * s).collect();
        for (a, b) in steady(&s, &ramp).iter().zip(&ramp) {
            assert!((a - b).abs() < 1e-9);
        }
        let step: Vec<f64> = s.iter().map(|&s| f64::from(s > 20.0)).collect();
        let even = steady(&s, &step);
        assert!(even.windows(2).all(|w| (w[1] - w[0]).abs() < 0.15));
        assert!(even[0].abs() < 1e-9 && (even[40] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn halves_leave_the_middle_slowly() {
        let one = |s: f64| lead(6.0, s, &[(100.0, 1.0)]);
        assert!((one(100.0) - 1.0).abs() < 1e-3);
        assert!(one(109.0) < 3.0);
        assert_eq!(one(125.0), 6.0);
        let two = |s: f64| lead(6.0, s, &[(100.0, 1.0), (110.0, 2.0)]);
        assert!((two(100.0) - 1.0).abs() < 1e-3 && (two(110.0) - 2.0).abs() < 1e-3);
        assert!(two(105.0) < 2.0);
    }

    #[test]
    fn marks_lie_beside_the_line() {
        let line = [DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(20.0, 0.0)];
        let cum = geom::cumulative(&line);
        assert_eq!(beside(&line, &cum, DVec2::new(12.0, -3.0)), (3.0, 12.0));
        assert_eq!(beside(&line, &cum, DVec2::new(-2.0, 3.0)), (-3.0, -2.0));
    }

    fn street(rows: &str) -> Street {
        let text = format!("file x\nstreet X\nline 40.0,-105.0 40.01,-105.0\n{rows}");
        read(&text).unwrap().remove(0)
    }

    #[test]
    fn short_islands_stay_and_short_tapers_go() {
        let plain = "curb <drive yy >drive curb\n";
        let s = street(&format!(
            "{plain}100 4 0 -4\n150 4 0 -4\n\
             curb <drive curb median curb >drive curb\n150 5 1 -1 -5\n155 5 1 -1 -5\n\
             {plain}155 4 0 -4\n200 4 0 -4\n\
             curb <drive yy >drive none >shoulder curb\n200 4 0 -4 -5\n205 4 0 -4 -5\n\
             {plain}205 4 0 -4\n300 4 0 -4\n"
        ));
        let kept: Vec<usize> = shares(&s, (100.0, 300.0)).iter().map(|x| x.0).collect();
        assert_eq!(kept, [0, 1, 2, 4]);
    }

    #[test]
    fn one_half_takes_a_painted_strip() {
        let s = street(
            "curb <drive yy shoulder yy >drive curb\n100 5 1 -1 -5\n200 5 1 -1 -5\n\
             curb <drive yy shoulder curb median curb >drive curb\n\
             200 6 3 2 -2 -6\n300 6 3 2 -2 -6\n",
        );
        let [a, b] = [0, 1].map(|i| &s.sections[i].lanes);
        assert_eq!(with_strips(a, (2, 2), true), (1, 2));
        assert_eq!(with_strips(a, (0, 0), false), (0, 0));
        assert_eq!(with_strips(b, (3, 3), true), (3, 3));
        assert_eq!(with_strips(b, (0, 0), false), (0, 1));
    }

    #[test]
    fn a_bent_curb_stays_at_the_corner() {
        let s = street(
            "curb >drive curb\n0 5 -5\n20 5 -5\n30 9 -5\n\
             curb >drive curb\n50 5 -5\n80 5 -5",
        );
        assert_eq!(s.borders(0, 30.0), [9.0, -5.0]);
        assert_eq!(s.borders(0, 40.0), [5.0, -5.0]);
        // The street stays wide.
        let s = street(
            "curb >drive curb\n0 5 -5\n20 5 -5\n30 9 -5\n\
             curb >drive curb\n50 9 -5\n80 9 -5",
        );
        assert_eq!(s.borders(0, 40.0), [9.0, -5.0]);
    }

    #[test]
    fn bays_are_short_bus_lanes_without_marks() {
        let bus = |from: u32, to: u32, turns: &str| {
            let s = street(&format!(
                "curb <drive yy >bus{turns} curb\n{from} 4 0 -4\n{to} 4 0 -4\n"
            ));
            s.sections[0].lanes[1].turns & BAY != 0
        };
        assert!(bus(300, 340, ""));
        assert!(!bus(300, 340, ":red"));
        assert!(!bus(300, 340, ":right"));
        assert!(!bus(0, 40, ""));
        assert!(!bus(300, 600, ""));
    }

    #[test]
    fn traces_read() {
        read(FITS).unwrap();
    }
}
