//! Reads the lanes of streets that buses use from aerial photos.

use std::fmt::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Result, bail};
use glam::DVec2;
use rstar::primitives::GeomWithData;
use rtd_core::geo;
use rtd_core::world::*;
use tracing::{info, warn};

use crate::curbs::{self, Curbs, Section, Survey, Way, cells, describe};
use crate::geom;
use crate::imagery::arrows::{self, Arrow};
use crate::imagery::stripes::{Profile, Stripe};
use crate::imagery::{Source, local_shift};
use crate::layout::{self, Layout, Marks, Street};
use crate::{busways, lanes, pavement, trust};

/// Longest and shortest stretch to read at once, in meters.
const LONGEST: f64 = 220.0;
const SHORTEST: f64 = 16.0;
/// Least length of a stretch with parking on one side, in meters.
const SPOTS: f64 = 30.0;
/// Length of a window, in meters: a dash and the gap after.
const CYCLE: f64 = 12.2;

/// How far right and left of the guess the line between the halves of a street
/// may lie, in meters.
const CLOSE: f64 = 2.0;
const BEYOND: f64 = 4.5;

/// How to weigh paint against the map.
#[derive(clap::Args, Clone)]
pub struct Tuning {
    /// Cost of lanes which change along a street.
    #[arg(long, default_value_t = 2.5)]
    change: f64,
    /// Cost of parking where nobody was seen to park, on the map of a large
    /// street or new.
    #[arg(long, default_value_t = 4.0)]
    doubt: f64,
    /// Cost of a right-turn lane which the map lacks.
    #[arg(long, default_value_t = 2.0)]
    turn_lane: f64,
    /// Ways to lay the lanes to try from each part of a street.
    #[arg(long, default_value_t = 6)]
    tries: usize,
    /// Share of the lines between lanes which must show, to trust a reading.
    #[arg(long, default_value_t = 0.6)]
    trust: f64,
    /// Places about 15 m apart, as `lat<TAB>lon<TAB>yes|no` lines, where cars
    /// park or never do.  Places beside the middle of a street speak for one
    /// side.
    #[arg(long)]
    parking: Option<std::path::PathBuf>,
    /// Least likeness to an arrow, from 0 to 1.
    #[arg(long, default_value_t = 0.62)]
    arrow: f32,
    /// How much a yellow line must swell with every dash to count as dashed.
    #[arg(long, default_value_t = 0.22)]
    beat: f64,
    /// Kinds of changes to trust, when only rows which beat the map are written:
    /// `+` or `-` and a kind of lane, e.g., `gore` for painted ground between the
    /// directions, `width` for lines which lie elsewhere, and `moved` for the
    /// line between the halves of a street.
    #[arg(
        long,
        value_delimiter = ',',
        allow_hyphen_values = true,
        default_value = "+center,-center,+gore,+parking,-parking,-shoulder,width,moved"
    )]
    kinds: Vec<String>,
}

/// Edges which carry the same lanes on, head to tail.
fn chains(s: &Survey, take: &[bool]) -> Vec<Vec<usize>> {
    let g = &s.graph;
    let same = |a: &RoadEdge, b: &RoadEdge| {
        a.name == b.name
            && a.class == b.class
            && a.layer == b.layer
            && describe(&a.lanes) == describe(&b.lanes)
    };
    let next = |i: usize| -> Option<usize> {
        let e = &g.edges[i];
        let node = &g.nodes[e.to.ix()];
        if matches!(node.control, Control::Signal | Control::AllWayStop) && node.junction.is_some()
        {
            return None;
        }
        let mut found = node
            .edges
            .iter()
            .map(|x| x.ix())
            .filter(|&j| j != i && take[j] && g.edges[j].from == e.to && same(e, &g.edges[j]));
        let j = found.next()?;
        found.next().is_none().then_some(j)
    };
    let mut before = vec![false; take.len()];
    let follow: Vec<Option<usize>> = (0..take.len())
        .map(|i| if take[i] { next(i) } else { None })
        .collect();
    for j in follow.iter().flatten() {
        before[*j] = true;
    }
    let mut done = vec![false; take.len()];
    let mut out = Vec::new();
    let starts = (0..take.len()).filter(|&i| take[i] && !before[i]);
    // Rings have no start, so begin anywhere.
    let rest = (0..take.len()).filter(|&i| take[i]);
    for start in starts.chain(rest) {
        let mut chain = Vec::new();
        let mut len = 0.0;
        let mut at = Some(start);
        while let Some(i) = at.filter(|&i| !done[i]) {
            done[i] = true;
            let l = geom::length(&s.lines[i]);
            if len + l > LONGEST && !chain.is_empty() {
                out.push(std::mem::take(&mut chain));
                len = 0.0;
            }
            chain.push(i);
            len += l;
            at = follow[i];
        }
        if !chain.is_empty() {
            out.push(chain);
        }
    }
    out
}

/// Edge, and the meters along the edge.
type Place = (usize, f64);

fn median(v: impl Iterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = v.collect();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// A short stretch of a street, with the paint in meters from the left curb.
#[derive(Clone)]
struct Window {
    /// Meters along the chain.
    from: f64,
    to: f64,
    width: f64,
    shared: bool,
    /// Meters by which the line between the halves of a street lies farther
    /// left than the map guesses.
    moved: f64,
    /// Left and right edge of a raised median, from the left curb.
    median: Option<(f64, f64)>,
    paint: Profile,
    arrows: Vec<Arrow>,
}

impl Window {
    fn joined(all: &[Self]) -> Option<Self> {
        let (first, last) = (all.first()?, all.last()?);
        let mut paint = first.paint.clone();
        for w in &all[1..] {
            paint.join(&w.paint);
        }
        Some(Self {
            from: first.from,
            to: last.to,
            width: median(all.iter().map(|w| w.width)),
            shared: all.iter().filter(|w| w.shared).count() * 2 > all.len(),
            moved: median(all.iter().map(|w| w.moved)),
            median: {
                let found = || all.iter().filter_map(|w| w.median);
                (found().count() * 2 > all.len())
                    .then(|| (median(found().map(|m| m.0)), median(found().map(|m| m.1))))
            },
            paint,
            arrows: all.iter().flat_map(|w| w.arrows.clone()).collect(),
        })
    }

    fn marks<'a>(&'a self, stripes: &'a [Stripe]) -> Marks<'a> {
        Marks {
            stripes,
            arrows: &self.arrows,
            median: self.median,
        }
    }

    /// Lines from the left curb.
    fn stripes(&self) -> Vec<Stripe> {
        let from_curb = |x: &Stripe| Stripe {
            at: self.width / 2.0 - x.at,
            ..*x
        };
        self.paint.stripes().iter().rev().map(from_curb).collect()
    }
}

struct Row {
    trips: u32,
    /// How much better the paint fits these lanes than the map's.
    gain: f64,
    /// Whether enough paint shows to trust the lanes.
    read: bool,
    /// Whether the paint proves lanes which differ in trusted ways.
    proven: bool,
    /// Whether the map has the same kinds of lanes.
    same: bool,
    street: String,
    ends: [DVec2; 2],
    seen: Vec<Lane>,
    captured: String,
    stripes: String,
    /// More to say about the stretch, for people.
    notes: String,
}

type Spot = GeomWithData<[f64; 2], bool>;

struct Reader<'a> {
    data: &'a Path,
    source: Source,
    tuning: Tuning,
    survey: &'a Survey,
    ways: Vec<Way<'a>>,
    index: geom::SegIndex,
    /// Bike paths, by edge.
    cycleways: geom::SegIndex,
    curbs: Curbs,
    /// Places where cars park, or do not.
    parked: rstar::RTree<Spot>,
}

impl Reader<'_> {
    fn point(&self, (e, s): Place) -> DVec2 {
        let line = &self.survey.lines[e];
        geom::point_at(line, &geom::cumulative(line), s).0
    }

    /// Whether cars park on the left and on the right, where anyone looked.
    fn parks(&self, (e, s): Place) -> [Option<bool>; 2] {
        let line = &self.survey.lines[e];
        let (p, d) = geom::point_at(line, &geom::cumulative(line), s);
        let mut out = [None; 2];
        for q in self
            .parked
            .locate_within_distance(p.to_array(), 14.0_f64.powi(2))
        {
            let aside = (DVec2::from(*q.geom()) - p).dot(geom::left(d));
            for (seen, here) in out.iter_mut().zip([aside > -2.0, aside < 2.0]) {
                if here && *seen != Some(false) {
                    *seen = Some(q.data);
                }
            }
        }
        out
    }

    /// Whether a bike path of its own runs in the pavement, left and right.
    fn guarded(&self, (e, s): Place) -> [bool; 2] {
        let g = &self.survey.graph;
        let line = &self.survey.lines[e];
        let (p, d) = geom::point_at(line, &geom::cumulative(line), s);
        let width: f32 = g.edges[e].lanes.iter().map(|l| l.width).sum();
        let half = f64::from(width) / 2.0 + 0.5;
        let mut out = [false; 2];
        for o in self.cycleways.locate(geom::around(p, half)) {
            let along = (o.b - o.a).normalize_or_zero();
            if along.dot(d).abs() < 0.97 {
                continue;
            }
            let t = (p - o.a).dot(along);
            let aside = (o.a - p).dot(geom::left(d));
            if (-1.0..=(o.b - o.a).length() + 1.0).contains(&t) && aside.abs() < half {
                out[usize::from(aside < 0.0)] |= aside.abs() > 1.5;
            }
        }
        out
    }

    /// Whether the other half of a divided street runs left of edge `i`.
    fn parted(&self, i: usize) -> bool {
        let g = &self.survey.graph;
        let e = &g.edges[i];
        if e.lanes.iter().any(|l| !l.forward) || e.name.is_none() {
            return false;
        }
        let line = &self.survey.lines[i];
        let middle = geom::length(line) / 2.0;
        let (p, d) = geom::point_at(line, &geom::cumulative(line), middle);
        let far = p + geom::left(d) * 40.0;
        let (lo, hi) = (p.min(far), p.max(far));
        self.index
            .locate(rstar::AABB::from_corners(lo.to_array(), hi.to_array()))
            .any(|o| {
                g.edges[o.id as usize].name == e.name
                    && (o.b - o.a).normalize_or_zero().dot(d) < -0.9
                    && geom::seg_cross(p, far, o.a, o.b).is_some()
            })
    }

    fn windows(&self, chain: &[usize]) -> Result<(Vec<Window>, String)> {
        let s = self.survey;
        let mut date = String::new();
        let found: Vec<Vec<(f64, Section)>> = chain
            .iter()
            .map(|&i| curbs::sections(&self.curbs, &self.ways, &self.index, i))
            .collect();
        let widest = found.iter().flatten().map(|x| x.1.width());
        // The line between halves may lie beyond the guess.
        let split = found.iter().flatten().any(|x| x.1.split);
        let half = widest.fold(0.0, f64::max) / 2.0 + if split { 1.0 + BEYOND / 2.0 } else { 1.0 };
        let mut out: Vec<Window> = Vec::new();
        let mut start = 0.0;
        for (&i, r) in chain.iter().zip(&found) {
            let line = &s.lines[i];
            let long = geom::length(line);
            let begin = start;
            start += long;
            let (Some(first), Some(last)) = (r.first(), r.last()) else {
                continue;
            };
            let (from, to) = (first.0, last.0);
            if to - from < 2.0 {
                continue;
            }
            let at: Vec<f64> = r.iter().map(|x| x.0).collect();
            // Smooth out bus bulbs and bad traces.
            let near = |f: &dyn Fn(&Section) -> f64| -> Vec<f64> {
                let around = |k: usize| &r[k.saturating_sub(3)..(k + 4).min(r.len())];
                (0..r.len())
                    .map(|k| median(around(k).iter().map(|x| f(&x.1))))
                    .collect()
            };
            let mut middle = near(&|x| (x.left + x.right) / 2.0);
            let mut wide = near(&Section::width);
            let cum = geom::cumulative(line);
            let ends = [from, to].map(|s| geom::point_at(line, &cum, s).0);
            let inner = line
                .iter()
                .zip(&cum)
                .filter(|(_, c)| **c > from && **c < to)
                .map(|(p, _)| *p);
            let (lo, hi) = geom::bounds(inner.chain(ends));
            let shift = local_shift(self.source, self.data, (lo + hi) / 2.0)?;
            let margin = half + 6.0 + BEYOND;
            let photo =
                self.source
                    .read(self.data, &[lo - margin + shift, hi + margin + shift], 0.05)?;
            date.clone_from(&photo.date);
            let parts = ((to - from) / CYCLE).round().max(1.0) as usize;
            let cut = |k: usize| from + (to - from) * k as f64 / parts as f64;
            let mut moved = vec![0.0; r.len()];
            if r.iter().filter(|x| x.1.split).count() * 2 > r.len() {
                let edge =
                    |s: f64| geom::lerp_at(&at, &middle, s) + geom::lerp_at(&at, &wide, s) / 2.0;
                // Meters along, and from the guess to the yellow line.
                let lines: Vec<(f64, f64)> = (0..parts)
                    .filter_map(|k| {
                        let mut paint = Profile::new(-CLOSE - 1.0, BEYOND + 1.0);
                        paint.add(&photo, shift, line, (cut(k), cut(k + 1)), edge);
                        let near = |x: &&Stripe| {
                            x.yellow && x.duty > 0.4 && x.at > -CLOSE && x.at < BEYOND
                        };
                        let line = paint.stripes().iter().find(near)?.at;
                        Some((f64::midpoint(cut(k), cut(k + 1)), line))
                    })
                    .collect();
                for (k, s) in at.iter().enumerate() {
                    let close = lines.iter().filter(|x| (x.0 - s).abs() < CYCLE * 1.6);
                    let by = median(close.map(|x| x.1));
                    moved[k] = by;
                    middle[k] += by / 2.0;
                    wide[k] += by;
                }
            }
            let drift = |s: f64| geom::lerp_at(&at, &middle, s);
            let width = |s: f64| geom::lerp_at(&at, &wide, s);
            let arrows = arrows::find(
                &photo,
                shift,
                line,
                (from, to),
                half,
                self.tuning.arrow,
                drift,
            );
            for k in 0..parts {
                let (a, b) = (cut(k), cut(k + 1));
                let mut paint = Profile::new(-half, half);
                paint.add(&photo, shift, line, (a, b), drift);
                let mid = f64::midpoint(a, b);
                let shared = r
                    .iter()
                    .min_by(|x, y| (x.0 - mid).abs().total_cmp(&(y.0 - mid).abs()));
                // Meters left of the centerline, seen at most of three places.
                let raised: Vec<(f64, f64)> = [0.2, 0.5, 0.8]
                    .into_iter()
                    .filter_map(|t| {
                        let s = a + (b - a) * t;
                        let m = curbs::median(&self.curbs, &self.ways[i], s)?;
                        let left = drift(s) + width(s) / 2.0;
                        Some((left - m.1, left - m.0))
                    })
                    .collect();
                out.push(Window {
                    median: (raised.len() > 1).then(|| {
                        let side = |f: &dyn Fn(&(f64, f64)) -> f64| median(raised.iter().map(f));
                        (side(&|m| m.0), side(&|m| m.1))
                    }),
                    from: begin + a,
                    to: begin + b,
                    width: width(mid),
                    shared: shared.is_some_and(|x| x.1.shared),
                    moved: geom::lerp_at(&at, &moved, mid),
                    paint,
                    arrows: arrows
                        .iter()
                        .filter(|x| x.along >= a && x.along < b)
                        .map(|x| Arrow {
                            along: begin + x.along,
                            at: width(x.along) / 2.0 + x.at,
                            ..*x
                        })
                        .collect(),
                });
            }
        }
        Ok((out, date))
    }

    fn read(&self, chain: &[usize]) -> Result<Vec<Row>> {
        let s = self.survey;
        let (all, date) = self.windows(chain)?;
        let e = &s.graph.edges[chain[0]];
        let mut street = Street::of(e);
        // Cars seldom park on arterials here, but the map guesses that they do.
        let lanes = e.lanes.iter().filter(|l| l.kind == LaneKind::Drive).count();
        let many = if e.lanes.iter().all(|l| l.forward) {
            3
        } else {
            4
        };
        let parted = self.parted(chain[chain.len() / 2]);
        let large =
            parted || e.speed_limit > 17.0 || e.class <= RoadClass::Primary || lanes >= many;
        // What holds at most of three places holds along the street.
        let long: f64 = chain.iter().map(|&i| geom::length(&s.lines[i])).sum();
        let places = [0.25, 0.5, 0.75].map(|t| along(s, chain, long * t));
        let looks = places.map(|p| self.parks(p));
        let paths = places.map(|p| self.guarded(p));
        for side in 0..2 {
            let most = |v| looks.iter().filter(|l| l[side] == Some(v)).count() > 1;
            let cost = self.tuning.doubt;
            let (yes, no) = (most(true), most(false));
            street.guarded[side] = paths.iter().filter(|p| p[side]).count() > 1;
            street.doubt[side] = if no || large && !yes { cost } else { 0.0 };
            street.unseen[side] = if yes { 0.0 } else { cost };
        }
        street.turn_lane = self.tuning.turn_lane;
        street.parted = parted;
        let lay = |lanes: &[Lane], w: &Window, stripes: &[Stripe]| {
            let marks = w.marks(stripes);
            let street = Street {
                shared: w.shared,
                ..street
            };
            layout::lay(lanes, w.width, street, marks)
        };
        // Lanes to try, from windows and those beside them.
        let mut tries: Vec<Layout> = Vec::new();
        let key = |l: &Layout| -> Vec<(LaneKind, bool, u8)> {
            l.lanes
                .iter()
                .map(|l| (l.kind, l.forward, l.turns))
                .collect()
        };
        let alike = |i: usize| {
            let (mut a, mut b) = (i, i + 1);
            let like = |k: usize| (all[k].width - all[i].width).abs() < 0.8;
            if a > 0 && like(a - 1) {
                a -= 1;
            }
            if b < all.len() && like(b) {
                b += 1;
            }
            a..b
        };
        for i in 0..all.len() {
            // Every window with an arrow, and else every other.
            if i % 2 == 1 && all[i].arrows.is_empty() && i + 1 < all.len() {
                continue;
            }
            let Some(w) = Window::joined(&all[alike(i)]) else {
                continue;
            };
            let stripes = w.stripes();
            let marks = w.marks(&stripes);
            let street = Street {
                shared: w.shared,
                ..street
            };
            for l in layout::options(&e.lanes, w.width, street, Some(marks), self.tuning.tries) {
                match tries.iter_mut().find(|x| key(x) == key(&l)) {
                    Some(x) => x.edits = x.edits.min(l.edits),
                    None => tries.push(l),
                }
            }
        }
        if tries.is_empty() {
            return Ok(vec![]);
        }
        // The cheapest way through the windows.
        let mut cost = vec![0.0_f64; tries.len()];
        let mut back: Vec<Vec<usize>> = Vec::new();
        for w in &all {
            let (from, least) = cost
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(b.1))
                .map_or((0, 0.0), |x| (x.0, *x.1));
            let mut came = Vec::new();
            let stripes = w.stripes();
            for (k, t) in tries.iter().enumerate() {
                if least + self.tuning.change < cost[k] {
                    cost[k] = least + self.tuning.change;
                    came.push(from);
                } else {
                    came.push(k);
                }
                // Lanes which do not fit are bad, and yet a flare is no change.
                let fit = lay(&t.lanes, w, &stripes).map_or(12.0, |l| l.cost.min(12.0));
                cost[k] += (fit + t.edits) * (w.to - w.from) / CYCLE / 3.0;
            }
            back.push(came);
        }
        let mut at = (0..tries.len())
            .min_by(|&a, &b| cost[a].total_cmp(&cost[b]))
            .unwrap_or(0);
        let mut way = vec![0; all.len()];
        for i in (0..all.len()).rev() {
            way[i] = at;
            at = back[i][at];
        }
        // Runs with the same lanes and the same curbs.
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut first = 0;
        for i in 1..=all.len() {
            let moved = i < all.len() && {
                let m = median(all[first..i].iter().rev().take(4).map(|w| w.width));
                let raised = all[first].median.is_some();
                let far = |w: &Window| (w.width - m).abs() > 0.8 || w.median.is_some() != raised;
                far(&all[i]) && all.get(i + 1).is_none_or(far)
            };
            if i == all.len() || way[i] != way[i - 1] || moved {
                if all[i - 1].to - all[first].from >= SHORTEST * 0.6 || runs.is_empty() {
                    runs.push((first, i));
                } else if let Some(r) = runs.last_mut() {
                    r.1 = i;
                }
                first = i;
            }
        }
        let total: f64 = chain.iter().map(|&i| geom::length(&s.lines[i])).sum();
        let place = |x: f64| along(s, chain, x);
        // Room which opens on the way into another lane is no parking.
        let parks = |k: usize, left: bool| {
            let l = &tries[way[runs[k].0]].lanes;
            let side = if left { l.first() } else { l.last() };
            side.is_some_and(|l| l.kind == LaneKind::Parking)
        };
        let mut out = Vec::new();
        for (n, &(a, b)) in runs.iter().enumerate() {
            let Some(w) = Window::joined(&all[a..b]) else {
                continue;
            };
            let stripes = w.stripes();
            let mut kinds = tries[way[a]].lanes.clone();
            if w.to - w.from < SPOTS {
                let lone = |left: bool| {
                    let beside = [n.checked_sub(1), (n + 1 < runs.len()).then_some(n + 1)];
                    let beside: Vec<usize> = beside.into_iter().flatten().collect();
                    parks(n, left) && !beside.is_empty() && beside.iter().all(|&k| !parks(k, left))
                };
                let (left, right) = (lone(true), lone(false));
                let mut less = kinds.clone();
                if right {
                    less.pop();
                }
                if left {
                    less.remove(0);
                }
                if lay(&less, &w, &stripes).is_some() {
                    kinds = less;
                }
            }
            // Inset, so that the ends lie on this road and not on the next.
            let from = if a == 0 {
                (total / 3.0).min(5.0)
            } else {
                w.from + 1.0
            };
            let to = if n + 1 == runs.len() {
                total - (total / 3.0).min(5.0)
            } else {
                w.to - 1.0
            };
            if to - from < 6.0 {
                continue;
            }
            let t = &tries[way[a]];
            let Some(best) = lay(&kinds, &w, &stripes) else {
                continue;
            };
            let mut lanes = best.lanes;
            let (found, needed) = layout::support(&lanes, e.class, &stripes, w.median.is_some());
            let covered = w.paint.meters() > (w.to - w.from) * 0.25;
            let read = covered && found as f64 >= needed as f64 * self.tuning.trust;
            if w.median.is_none() {
                lanes.iter_mut().for_each(layout::painted);
            }
            unmark(&mut lanes, &e.lanes, &stripes);
            turn(&mut lanes, &w.arrows);
            // A lane added on the way into a signal is a turn pocket.
            let signal = |n: NodeIx| s.graph.nodes[n.ix()].control == Control::Signal;
            for (forward, edge, near) in [
                (true, chain[chain.len() - 1], total - w.to < 30.0),
                (false, chain[0], w.from < 30.0),
            ] {
                let edge = &s.graph.edges[edge];
                let node = if forward { edge.to } else { edge.from };
                pocket(&mut lanes, &e.lanes, forward, near && signal(node));
            }
            let trips = chain.iter().map(|&i| s.traffic[i].values().sum::<u32>());
            let trips = trips.max().unwrap_or(0);
            let unmarked = Window {
                arrows: vec![],
                ..w.clone()
            };
            let kept = lay(&e.lanes, &unmarked, &stripes);
            let bare = lay(&kinds, &unmarked, &stripes);
            let gain = match (kept, bare) {
                (Some(k), Some(b)) => k.cost - b.cost - t.edits,
                _ => 99.0,
            };
            let seen: Vec<String> = stripes
                .iter()
                .map(|x| {
                    let hue = if x.yellow { "y" } else { "w" };
                    format!("{:.1}{hue}{:.0}", x.at, x.duty * 100.0)
                })
                .collect();
            let beats: Vec<String> = stripes
                .iter()
                .filter(|x| x.yellow)
                .map(|x| format!("{:.1}~{:.0}", x.at, x.beat * 100.0))
                .collect();
            let painted: Vec<String> = w
                .arrows
                .iter()
                .map(|x| {
                    let way = if x.forward { ">" } else { "<" };
                    format!("{:.1}{way}{}", x.at, x.turns)
                })
                .collect();
            trust::center(&mut lanes, &stripes, w.width, self.tuning.beat);
            let mut changes = trust::changes(&e.lanes, &lanes);
            let same = changes.is_empty();
            if w.moved.abs() >= 0.3 {
                changes.insert("moved".into());
            } else if same && trust::shifted(&e.lanes, &lanes) {
                changes.insert("width".into());
            }
            let proven = trust::proven(&lanes, &e.lanes, &stripes, w.width, w.moved);
            let known = !changes.is_empty()
                && (changes.iter()).all(|c| self.tuning.kinds.iter().any(|k| k == c));
            let changes = changes.into_iter().collect::<Vec<_>>().join(" ");
            out.push(Row {
                trips,
                gain,
                proven: proven && known,
                same,
                read,
                street: e
                    .name
                    .map_or(String::new(), |n| s.graph.names[n as usize].clone()),
                ends: [self.point(place(from)), self.point(place(to))],
                seen: lanes,
                captured: date.clone(),
                stripes: seen.join(" "),
                notes: format!(
                    "{:.0}\t{trips}\t{:?}\t{:.1}\t{}\t{}\t{:.1}\t{found}/{needed}{}\t{}\t{:.1}\t{}\t{changes}\t{}",
                    to - from,
                    e.class,
                    w.width,
                    u8::from(w.shared),
                    describe(&e.lanes),
                    best.cost,
                    if covered { "" } else { " dark" },
                    painted.join(" "),
                    w.moved,
                    u8::from(proven),
                    beats.join(" "),
                ),
            });
        }
        Ok(out)
    }
}

/// The place `x` meters along a chain.
fn along(s: &Survey, chain: &[usize], x: f64) -> Place {
    let mut at = x;
    for &i in chain {
        let l = geom::length(&s.lines[i]);
        if at <= l {
            return (i, at);
        }
        at -= l;
    }
    let last = chain[chain.len() - 1];
    (last, geom::length(&s.lines[last]))
}

/// Lets traffic go on from new lanes at the curb which no solid line sets off
/// as right-turn lanes.
fn unmark(lanes: &mut [Lane], map: &[Lane], stripes: &[Stripe]) {
    let turns = |l: &Lane| l.kind == LaneKind::Drive && l.turns & 7 == TURN_RIGHT;
    let total: f64 = lanes.iter().map(|l| f64::from(l.width)).sum();
    for i in [0, lanes.len() - 1] {
        let l = lanes[i];
        let curb = if l.forward { lanes.len() - 1 } else { 0 };
        if i != curb || !turns(&l) || map.iter().any(|m| turns(m) && m.forward == l.forward) {
            continue;
        }
        let border = if l.forward {
            total - f64::from(l.width)
        } else {
            f64::from(l.width)
        };
        let solid = |s: &Stripe| (s.at - border).abs() < 0.4 && s.duty > 0.6;
        if !stripes.iter().any(solid) {
            lanes[i].turns = 0;
        }
    }
}

/// Gives lanes the turns of the arrows painted in them.
fn turn(lanes: &mut [Lane], arrows: &[Arrow]) {
    let mut left = 0.0;
    for l in lanes {
        let right = left + f64::from(l.width);
        let mine = arrows
            .iter()
            .filter(|a| a.at > left && a.at <= right && a.forward == l.forward && a.weight > 0.6);
        let seen = mine.fold(0, |t, a| t | a.turns);
        let travels = matches!(l.kind, LaneKind::Drive | LaneKind::Bus);
        if travels && seen != 0 {
            l.turns = seen;
        }
        left = right;
    }
}

/// Marks the inner lane one way as a left-turn pocket where the map has fewer
/// lanes.
fn pocket(lanes: &mut [Lane], map: &[Lane], forward: bool, near: bool) {
    let mine = |l: &Lane| l.forward == forward && l.kind == LaneKind::Drive;
    let through = |v: &[Lane]| {
        let ahead = |l: &&Lane| mine(l) && l.turns & 7 != TURN_RIGHT;
        v.iter().filter(ahead).count()
    };
    let two_way = lanes.iter().any(|l| l.forward != lanes[0].forward);
    if !near || !two_way || through(lanes) <= through(map) {
        return;
    }
    let inner = if forward {
        lanes.iter_mut().find(|l| mine(l))
    } else {
        lanes.iter_mut().rev().find(|l| mine(l))
    };
    if let Some(l) = inner.filter(|l| l.turns == 0) {
        l.turns = TURN_LEFT;
    }
}

fn degrees(p: DVec2) -> [f64; 2] {
    geo::unproject(p).into()
}

/// Writes a table of the lanes seen on every street with at least `trips` bus
/// trips on a weekday, or on the streets in `only`.  With a `gain`, keeps only
/// the rows which beat the map by that much, as `assets/network` wants them, and
/// leaves out stretches whose paint does not prove the lanes.
pub fn run(
    data: &Path,
    source: Source,
    trips: u32,
    only: &[String],
    gain: Option<f64>,
    tuning: Tuning,
    out: &Path,
) -> Result<()> {
    let survey = Survey::load(data)?;
    let g = &survey.graph;
    let take: Vec<bool> = g
        .edges
        .iter()
        .zip(&survey.traffic)
        .map(|(e, t)| {
            let n: u32 = t.values().sum();
            let name = e.name.map_or("", |n| &g.names[n as usize]);
            let junction = |n: NodeIx| g.nodes[n.ix()].junction;
            n > 0
                && (junction(e.from).is_none() || junction(e.from) != junction(e.to))
                && e.class > RoadClass::Motorway
                && e.class <= RoadClass::Residential
                && !e.tunnel
                && !busways::center_running(e)
                && (if only.is_empty() {
                    n >= trips
                } else {
                    only.iter().any(|o| o == name)
                })
        })
        .collect();
    let used = (0..take.len()).filter(|&i| take[i]);
    let near = cells(used.map(|i| &survey.lines[i][..]));
    let ways = survey.ways();
    let parked = tuning.parking.as_ref().map(|p| -> Result<_> {
        let place = |l: &str| -> Result<Spot> {
            let [lat, lon, seen] = l.split('\t').collect::<Vec<_>>()[..] else {
                bail!("expected three columns in {l:?}");
            };
            let p = geo::project(lat.parse()?, lon.parse()?);
            Ok(GeomWithData::new(p.to_array(), seen == "yes"))
        };
        let text = std::fs::read_to_string(p)?;
        text.lines().map(place).collect::<Result<Vec<_>>>()
    });
    let reader = Reader {
        parked: rstar::RTree::bulk_load(parked.transpose()?.unwrap_or_default()),
        data,
        source,
        tuning,
        survey: &survey,
        index: curbs::index(&ways),
        cycleways: geom::index(
            (0u32..)
                .zip(&survey.lines)
                .filter(|(i, _)| g.edges[*i as usize].class == RoadClass::Cycleway)
                .map(|(i, l)| (i, &l[..])),
        ),
        ways,
        curbs: Curbs::new(&pavement::load(data)?, &near),
    };
    let mut chains = chains(&survey, &take);
    // Neighbors in turn, since they share photos.
    chains.sort_by_cached_key(|c| {
        let p = survey.lines[c[0]][0] / 250.0;
        (p.x.floor() as i32, p.y.floor() as i32)
    });
    info!("{} stretches", chains.len());
    // Threads of their own, because a rayon worker that waits for the pool that
    // downloads would start on the next stretch, and nest without end.
    let next = AtomicUsize::new(0);
    let work = || {
        let mut rows = Vec::new();
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            let Some(c) = chains.get(n) else {
                return rows;
            };
            if n % 1000 == 999 {
                info!("{n} of {}", chains.len());
            }
            match reader.read(c) {
                Ok(r) => rows.extend(r),
                Err(e) => warn!("{e:#}"),
            }
        }
    };
    let mut rows: Vec<Row> = std::thread::scope(|s| {
        let all: Vec<_> = (0..rayon::current_num_threads())
            .map(|_| s.spawn(work))
            .collect();
        all.into_iter()
            .flat_map(|t| t.join().expect("a reader panicked"))
            .collect()
    });
    rows.sort_by(|a, b| {
        b.trips
            .cmp(&a.trips)
            .then_with(|| a.street.cmp(&b.street))
            .then(a.ends[0].x.total_cmp(&b.ends[0].x))
    });
    let mut text =
        String::from("street\tfrom_lat\tfrom_lon\tto_lat\tto_lon\tlanes\tcaptured\tstripes");
    text += if gain.is_none() {
        "\tgain\tmeters\ttrips\tclass\twidth\tshared\tmap\tcost\tlines\tarrows\tmoved\tproven\tchanges\tbeats\n"
    } else {
        "\n"
    };
    for r in rows
        .iter()
        .filter(|r| gain.is_none_or(|g| r.read && r.proven && (r.same || r.gain >= g)))
    {
        let [[la, lo], [lb, lp]] = r.ends.map(degrees);
        write!(
            text,
            "{}\t{la:.6}\t{lo:.6}\t{lb:.6}\t{lp:.6}\t{}\t{}\t{}",
            r.street,
            lanes::spell(&r.seen),
            r.captured,
            r.stripes
        )?;
        if gain.is_none() {
            write!(text, "\t{:.1}\t{}", r.gain, r.notes)?;
        }
        text.push('\n');
    }
    std::fs::write(out, text)?;
    Ok(())
}
