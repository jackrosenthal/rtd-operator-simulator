//! Compares roads with DRCOG's pavement outlines.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use anyhow::Result;
use glam::DVec2;
use rayon::prelude::*;
use rstar::AABB;
use rtd_core::geo;
use rtd_core::network::{Mode, Network};
use rtd_core::pack;
use rtd_core::world::*;

use crate::geom::{self, SegIndex};
use crate::pavement::{self, Shapes};
use crate::roads::RoadsExt;

/// Meters between cross sections.
const STEP: f64 = 4.0;
/// Widest half of a carriageway that a cross section looks for.
const REACH: f64 = 40.0;
/// Meters from a junction within which corners widen the pavement.
const CORNER: f64 = 18.0;
/// Widest island that the lanes of one road may surround.
const ISLAND: f64 = 5.0;

/// Pavement edges near some roads.
pub struct Curbs(SegIndex);

impl Curbs {
    /// `near` holds the 64 m cells to keep.
    pub fn new(shapes: &Shapes, near: &HashSet<(i32, i32)>) -> Self {
        let keep = |w: &[DVec2]| {
            let c = cell((w[0] + w[1]) / 2.0);
            near.contains(&c)
        };
        let lines: Vec<Vec<&[DVec2]>> = shapes
            .par_iter()
            // A median repeats a hole of the pavement around the median.
            .filter(|(_, median)| !median)
            .map(|(rings, _)| {
                rings
                    .iter()
                    .flat_map(|r| r.windows(2))
                    .filter(|w| keep(w))
                    .collect()
            })
            .collect();
        Self(geom::index(lines.iter().flatten().map(|l| (0, *l))))
    }

    /// Meters from a place on the pavement along `d` to the curb, when closer
    /// than `reach`.
    pub fn ahead(&self, p: DVec2, d: DVec2, reach: f64) -> Option<f64> {
        /// Widest seam between two outlines.
        const SEAM: f64 = 0.5;
        let b = p + d * reach;
        let mut hits: Vec<(f64, bool)> = self
            .0
            .locate(AABB::from_corners(p.min(b).to_array(), p.max(b).to_array()))
            .filter_map(|s| {
                let (t, _) = geom::seg_cross(p, b, s.a, s.b)?;
                Some((t * reach, (s.b - s.a).dot(geom::left(d)) > 0.0))
            })
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Outlines may overlap.
        let mut depth = 1;
        for (i, &(at, enters)) in hits.iter().enumerate() {
            depth += if enters { 1 } else { -1 };
            let next = hits.get(i + 1);
            if depth == 0 && next.is_none_or(|n| n.0 - at > SEAM) {
                return Some(at);
            }
        }
        None
    }

    /// Whether the pavement of a road toward `d` reaches `p`.
    pub fn holds(&self, p: DVec2, d: DVec2) -> bool {
        self.across(p, d, |_, _| false)
            .is_some_and(|(a, b)| a < 0.0 && b > 0.0)
    }

    /// Pavement across a road at `p`: meters left of `p` where the pavement
    /// begins and ends.  Gaps, from and to meters left of `p`, count as
    /// pavement where `island` holds.
    pub fn across(
        &self,
        p: DVec2,
        d: DVec2,
        island: impl Fn(f64, f64) -> bool,
    ) -> Option<(f64, f64)> {
        let left = geom::left(d);
        let (a, b) = (p - left * REACH, p + left * REACH);
        let (lo, hi) = (a.min(b), a.max(b));
        // Outer rings run clockwise, and holes the other way, so pavement lies
        // to the right of each segment.
        let mut hits: Vec<(f64, bool)> = self
            .0
            .locate(AABB::from_corners(lo.to_array(), hi.to_array()))
            .filter_map(|s| {
                let (t, _) = geom::seg_cross(a, b, s.a, s.b)?;
                Some((t * 2.0 * REACH - REACH, (s.b - s.a).dot(d) < 0.0))
            })
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut spans: Vec<(f64, f64)> = Vec::new();
        for w in hits.windows(2) {
            let ((from, true), (to, false)) = (w[0], w[1]) else {
                continue;
            };
            match spans.last_mut() {
                Some(last) if island(last.1, from) => last.1 = to,
                _ => spans.push((from, to)),
            }
        }
        spans
            .into_iter()
            .map(|s| (s.0.max(-s.1).max(0.0), s))
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .filter(|s| s.0 < 4.0)
            .map(|s| s.1)
    }
}

/// Pavement that belongs to a road, as meters left of the centerline.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub right: f64,
    pub left: f64,
    /// Paint alone parts the road from another one beside it.
    pub shared: bool,
    /// The left edge is a guess, halfway to the other half of the street, and
    /// the right edge is a curb.
    pub split: bool,
    /// Lanes which run the same way as those of the road lie on the same ground.
    pub crowded: bool,
    /// Where only a slip lane crowds the road on one side, the right and left
    /// edges of the lanes when they follow the other curb.
    pub clear: Option<[f64; 2]>,
}

impl Section {
    pub fn width(&self) -> f64 {
        self.left - self.right
    }
}

/// A road as the measurement sees it.
pub struct Way<'a> {
    pub pts: &'a [DVec2],
    pub attr: &'a RoadEdge,
    /// Whether the ends meet a junction.
    pub ends: [bool; 2],
}

fn one_way(e: &RoadEdge) -> bool {
    e.lanes.iter().all(|l| l.forward)
}

/// Whether pavement is only cut into pieces, which touch.
pub fn seam(from: f64, to: f64) -> bool {
    to - from < 0.3
}

/// Which gaps in the pavement are islands between the lanes of a road.  The map
/// lacks some medians, so a gap under the lanes both ways is one, too.
fn islands(e: &RoadEdge) -> impl Fn(f64, f64) -> bool + use<> {
    let known = e.lanes.iter().any(|l| l.kind == LaneKind::Median);
    let inner = if one_way(e) || known {
        0.0
    } else {
        f64::from(e.width()) / 2.0 - 2.0
    };
    move |from, to| seam(from, to) || to - from < ISLAND && (known || from > -inner && to < inner)
}

/// The raised median under a road at `s` meters: right and left edge, in meters
/// left of the centerline.
pub fn median(curbs: &Curbs, way: &Way, s: f64) -> Option<(f64, f64)> {
    let (p, d) = geom::point_at(way.pts, &geom::cumulative(way.pts), s);
    let island = islands(way.attr);
    let gaps = std::cell::RefCell::new(Vec::new());
    let span = curbs.across(p, d, |from, to| {
        let inside = island(from, to);
        if inside && to - from > 0.6 {
            gaps.borrow_mut().push((from, to));
        }
        inside
    })?;
    gaps.into_inner()
        .into_iter()
        .filter(|g| g.0 > span.0 && g.1 < span.1)
        .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
}

/// Cross sections along a road, as `(meters, section)`.
pub fn sections(curbs: &Curbs, ways: &[Way], index: &SegIndex, i: usize) -> Vec<(f64, Section)> {
    let way = &ways[i];
    let cum = geom::cumulative(way.pts);
    let total = cum[cum.len() - 1];
    let (from, to) = (
        if way.ends[0] {
            CORNER.min(total * 0.4)
        } else {
            0.5
        },
        total
            - if way.ends[1] {
                CORNER.min(total * 0.4)
            } else {
                0.5
            },
    );
    if to <= from {
        return vec![];
    }
    let n = ((to - from) / STEP).ceil().max(1.0) as usize;
    let half = f64::from(way.attr.width()) / 2.0;
    let island = islands(way.attr);
    (0..=n)
        .filter_map(|k| {
            let s = from + (to - from) * k as f64 / n as f64;
            let (p, d) = geom::point_at(way.pts, &cum, s);
            if beneath(ways, index, i, p) {
                return None;
            }
            let (from, to) = curbs.across(p, d, &island)?;
            // Other roads on the same pavement, e.g., past a painted median.
            let side = geom::left(d);
            let (a, b) = (p + side * from, p + side * to);
            let (mut right, mut left) = (from, to);
            let (mut shared, mut crowded, mut split) = (false, false, false);
            let (mut slips, mut others) = ([false; 2], false);
            let (lo, hi) = (a.min(b), a.max(b));
            for o in index.locate(AABB::from_corners(lo.to_array(), hi.to_array())) {
                let other = &ways[o.id as usize].attr;
                if o.id as usize == i || other.layer != way.attr.layer {
                    continue;
                }
                let Some((t, _)) = geom::seg_cross(a, b, o.a, o.b) else {
                    continue;
                };
                let along = (o.b - o.a).normalize_or_zero().dot(d);
                if along.abs() < 0.9 {
                    return None;
                }
                let at = from + (to - from) * t;
                let theirs = f64::from(other.width()) / 2.0;
                if at.abs() < 0.5 {
                    continue;
                }
                shared = true;
                let halves = along < 0.0 && one_way(way.attr) && one_way(other);
                if !halves && at.abs() < half + theirs - 1.0 {
                    crowded = true;
                    if other.link && !way.attr.link {
                        slips[usize::from(at > 0.0)] = true;
                    } else {
                        others = true;
                    }
                }
                if at > 0.0 {
                    let edge = (half + at - theirs) / 2.0;
                    if edge < left {
                        (left, split) = (edge, halves);
                    }
                } else {
                    right = right.max((at + theirs - half) / 2.0);
                }
            }
            let clear = match slips {
                [true, false] => Some([left - 2.0 * half, left]),
                [false, true] => Some([right, right + 2.0 * half]),
                _ => None,
            };
            let paved = |c: &[f64; 2]| !others && c[0] > from - 0.5 && c[1] < to + 0.5;
            Some((
                s,
                Section {
                    right,
                    left,
                    shared,
                    split: split && right == from,
                    crowded,
                    clear: clear.filter(paved),
                },
            ))
        })
        .collect()
}

/// The section typical of a road.
pub fn typical(all: &[(f64, Section)]) -> Option<Section> {
    let median = |f: &dyn Fn(&Section) -> f64| {
        let mut v: Vec<f64> = all.iter().map(|s| f(&s.1)).collect();
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied()
    };
    Some(Section {
        right: median(&|s| s.right)?,
        left: median(&|s| s.left)?,
        shared: all.iter().filter(|s| s.1.shared).count() * 2 > all.len(),
        split: all.iter().filter(|s| s.1.split).count() * 2 > all.len(),
        crowded: all.iter().all(|s| s.1.crowded),
        clear: None,
    })
}

pub fn cell(p: DVec2) -> (i32, i32) {
    let c = (p / 64.0).floor();
    (c.x as i32, c.y as i32)
}

/// Cells around the given lines.
pub fn cells<'a>(lines: impl Iterator<Item = &'a [DVec2]>) -> HashSet<(i32, i32)> {
    let mut out = HashSet::new();
    for w in lines.flat_map(|l| l.windows(2)) {
        let n = (w[0].distance(w[1]) / 32.0).ceil().max(1.0);
        for k in 0..=n as usize {
            let (x, y) = cell(w[0].lerp(w[1], k as f64 / n));
            out.extend((-1..=1).flat_map(|i| (-1..=1).map(move |j| (x + i, y + j))));
        }
    }
    out
}

/// Weekday trips over each road, by route.
fn traffic(net: &Network, roads: usize) -> Vec<BTreeMap<u32, u32>> {
    let mut trips = vec![0u32; net.patterns.len()];
    for t in &net.trips {
        // Tuesday, for the services in force the longest.
        let s = &net.services[t.service.ix()];
        if s.weekdays[1] {
            trips[t.pattern.ix()] += 1;
        }
    }
    let mut out = vec![BTreeMap::new(); roads];
    for (p, n) in net.patterns.iter().zip(trips) {
        if n == 0 || net.routes[p.route.ix()].mode != Mode::Bus {
            continue;
        }
        let mut seen = HashSet::new();
        for e in net.shapes[p.shape.ix()].legs.iter().filter_map(|l| l.edge) {
            if seen.insert(e) {
                *out[e as usize].entry(p.route.0).or_default() += n;
            }
        }
    }
    out
}

pub fn describe(lanes: &[Lane]) -> String {
    lanes
        .iter()
        .map(|l| {
            let kind = match l.kind {
                LaneKind::Drive => "D",
                LaneKind::Bus => "B",
                LaneKind::Bike => "k",
                LaneKind::Parking => "p",
                LaneKind::CenterTurn => "C",
                LaneKind::Express => "X",
                LaneKind::Shoulder => "s",
                LaneKind::Median => "m",
            };
            let turn: String = [(TURN_LEFT, 'l'), (TURN_THROUGH, 't'), (TURN_RIGHT, 'r')]
                .iter()
                .filter(|(bit, _)| l.turns & bit != 0)
                .map(|x| x.1)
                .collect();
            format!(
                "{}{kind}{turn}{:.1}",
                if l.forward { '>' } else { '<' },
                l.width
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The pack's roads, ready to measure.
pub struct Survey {
    pub net: Network,
    pub graph: RoadGraph,
    pub traffic: Vec<BTreeMap<u32, u32>>,
    pub lines: Vec<Vec<DVec2>>,
}

impl Survey {
    pub fn load(data: &Path) -> Result<Self> {
        let net: Network = pack::load(&data.join("pack/network.bin"))?;
        let graph: RoadGraph = pack::load(&data.join("pack/roads.bin"))?;
        let xy = |p: &[f32; 3]| DVec2::new(p[0].into(), p[1].into());
        Ok(Self {
            traffic: traffic(&net, graph.edges.len()),
            lines: graph
                .edges
                .iter()
                .map(|e| e.points.iter().map(xy).collect())
                .collect(),
            net,
            graph,
        })
    }

    pub fn ways(&self) -> Vec<Way<'_>> {
        let nodes = &self.graph.nodes;
        self.graph
            .edges
            .iter()
            .zip(&self.lines)
            .map(|(attr, pts)| Way {
                pts,
                attr,
                ends: [attr.from, attr.to].map(|n| nodes[n.ix()].junction.is_some()),
            })
            .collect()
    }
}

/// Meters left of the centerline where lanes for traffic begin and end.
fn traffic_span(a: &RoadEdge) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    let mut x = f64::from(a.width()) / 2.0;
    for l in &a.lanes {
        let next = x - f64::from(l.width);
        if matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express) {
            span = Some(span.map_or((next, x), |s| (next, s.1)));
        }
        x = next;
    }
    span
}

/// Whether road `i` has one lane for traffic, and an island on the left that
/// parts traffic the other way, as on the way into a roundabout.
pub fn parted(ways: &[Way], index: &SegIndex, i: usize) -> bool {
    const REACH: f64 = 25.0;
    let way = &ways[i];
    let one_way = |a: &RoadEdge| a.lanes.iter().all(|l| l.forward);
    let drives = way.attr.lanes.iter().filter(|l| l.kind == LaneKind::Drive);
    if !one_way(way.attr) || drives.count() != 1 {
        return false;
    }
    let cum = geom::cumulative(way.pts);
    let (p, d) = geom::point_at(way.pts, &cum, cum[cum.len() - 1] / 2.0);
    let q = p + geom::left(d) * REACH;
    index
        .locate(AABB::from_corners(p.min(q).to_array(), p.max(q).to_array()))
        .any(|o| {
            let other = &ways[o.id as usize].attr;
            o.id as usize != i
                && one_way(other)
                && other.name == way.attr.name
                && (o.b - o.a).normalize_or_zero().dot(d) < -0.7
                && geom::seg_cross(p, q, o.a, o.b).is_some()
        })
}

/// Whether `p` on road `i` lies under a bridge, whose pavement hides the road.
fn beneath(ways: &[Way], index: &SegIndex, i: usize, p: DVec2) -> bool {
    const REACH: f64 = 25.0;
    index
        .locate(AABB::from_corners(
            (p - REACH).to_array(),
            (p + REACH).to_array(),
        ))
        .any(|o| {
            let other = &ways[o.id as usize].attr;
            other.layer > ways[i].attr.layer
                && geom::seg_dist(p, o.a, o.b).0 < f64::from(other.width()) / 2.0 + 3.0
        })
}

/// Lanes for traffic on a road with shoulders, and the pavement around them,
/// in meters left of the centerline.
pub struct Verge {
    pub lanes: (f64, f64),
    pub right: f64,
    pub left: f64,
}

/// Finds how far the shoulders of road `i` reach: to the edge of the pavement,
/// or to the lanes of a road beside it.  Between two roads in one direction,
/// the space belongs to the road on the left.
pub fn verge(curbs: &Curbs, ways: &[Way], index: &SegIndex, i: usize) -> Option<Verge> {
    /// Widest gap that is only paint.
    const PAINT: f64 = 2.5;
    let way = &ways[i];
    let (tr, tl) = traffic_span(way.attr)?;
    let cum = geom::cumulative(way.pts);
    let total = cum[cum.len() - 1];
    let n = (total / STEP).ceil().max(1.0) as usize;
    let (mut rights, mut lefts) = (vec![], vec![]);
    for k in 0..n {
        let (p, d) = geom::point_at(way.pts, &cum, total * (k as f64 + 0.5) / n as f64);
        let Some((mut right, mut left)) = curbs.across(p, d, seam) else {
            continue;
        };
        if beneath(ways, index, i, p) {
            continue;
        }
        let side = geom::left(d);
        let (a, b) = (p + side * right, p + side * left);
        let start = right;
        let (lo, hi) = (a.min(b), a.max(b));
        let mut crossed = false;
        for o in index.locate(AABB::from_corners(lo.to_array(), hi.to_array())) {
            let other = &ways[o.id as usize].attr;
            if o.id as usize == i || other.layer != way.attr.layer {
                continue;
            }
            let Some((t, _)) = geom::seg_cross(a, b, o.a, o.b) else {
                continue;
            };
            let along = (o.b - o.a).normalize_or_zero().dot(d);
            let Some((from, to)) = traffic_span(other) else {
                continue;
            };
            if along.abs() < 0.9 {
                crossed = true;
                break;
            }
            let at = (b - a).length() * t + start;
            if at.abs() < 0.5 {
                continue;
            }
            let (from, to) = if along > 0.0 {
                (from, to)
            } else {
                (-to, -from)
            };
            let same = along > 0.0;
            if at > 0.0 {
                let gap = at + from - tl;
                left = left.min(if same && gap < PAINT {
                    tl
                } else {
                    tl + gap / 2.0
                });
            } else {
                let gap = tr - (at + to);
                right = right.max(if same && gap < PAINT {
                    tr - gap.max(0.0)
                } else {
                    tr - gap / 2.0
                });
            }
        }
        if !crossed {
            rights.push(right);
            lefts.push(left);
        }
    }
    if lefts.len() < 2 || lefts.len() * 5 < n * 2 {
        return None;
    }
    let middle = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    Some(Verge {
        lanes: (tr, tl),
        right: middle(&mut rights),
        left: middle(&mut lefts),
    })
}

/// A place on a road, the direction there, and the roads whose lanes for
/// traffic overlap, with whether both run one way against each other.
type Overlap = (DVec2, DVec2, Vec<(u32, bool)>);

/// Overlaps every few meters along road `i`.
fn overlaps(ways: &[Way], index: &SegIndex, i: usize) -> Vec<Overlap> {
    let way = &ways[i];
    let Some((right, left)) = traffic_span(way.attr) else {
        return vec![];
    };
    let cum = geom::cumulative(way.pts);
    let total = cum[cum.len() - 1];
    let n = (total / STEP).ceil().max(1.0) as usize;
    let one_way = |a: &RoadEdge| a.lanes.iter().all(|l| l.forward);
    let beside = 12.0;
    (0..n)
        .map(|k| {
            let s = total * (k as f64 + 0.5) / n as f64;
            let (p, d) = geom::point_at(way.pts, &cum, s);
            let side = geom::left(d);
            let (a, b) = (p + side * (right - beside), p + side * (left + beside));
            let (lo, hi) = (a.min(b), a.max(b));
            let hits = index
                .locate(AABB::from_corners(lo.to_array(), hi.to_array()))
                .filter_map(|o| {
                    let other = &ways[o.id as usize].attr;
                    if o.id as usize == i || other.layer != way.attr.layer {
                        return None;
                    }
                    let along = (o.b - o.a).normalize_or_zero().dot(d);
                    let (t, _) = geom::seg_cross(a, b, o.a, o.b)?;
                    // The halves of a street come together at an angle.
                    let against = along < 0.0 && one_way(way.attr) && one_way(other);
                    let least = if against { 0.8 } else { 0.97 };
                    let (from, to) = traffic_span(other).filter(|_| along.abs() > least)?;
                    let (from, to) = if along > 0.0 {
                        (from, to)
                    } else {
                        (-to, -from)
                    };
                    let at = right - beside + (left - right + 2.0 * beside) * t;
                    (left.min(at + to) - right.max(at + from) > 0.5).then_some((o.id, against))
                })
                .collect();
            (p, d, hits)
        })
        .collect()
}

/// Meters of a road which overlap a road beside it, and those roads, among the
/// roads which count.  `counts` also takes whether both run one way against each
/// other.
pub fn overlap(
    ways: &[Way],
    index: &SegIndex,
    i: usize,
    counts: impl Fn(&RoadEdge, bool) -> bool,
) -> (f64, Vec<u32>) {
    let all = overlaps(ways, index, i).into_iter().map(|x| {
        let hits = x.2.into_iter();
        hits.filter(|&(o, against)| counts(ways[o as usize].attr, against))
            .map(|h| h.0)
            .collect::<Vec<_>>()
    });
    let all: Vec<Vec<u32>> = all.collect();
    let each = geom::length(ways[i].pts) / all.len().max(1) as f64;
    let n = all.iter().filter(|x| !x.is_empty()).count();
    (n as f64 * each, all.concat())
}

/// Meters of a road which overlap a road beside it, meters where that road
/// runs the other way, and meters whose lanes for traffic leave the pavement.
fn astray(curbs: &Curbs, ways: &[Way], index: &SegIndex, i: usize) -> [f64; 3] {
    let attr = ways[i].attr;
    let island = islands(attr);
    let all = overlaps(ways, index, i);
    let each = geom::length(ways[i].pts) / all.len().max(1) as f64;
    let leaves = |p: DVec2, d: DVec2| {
        let (right, left) = traffic_span(attr).filter(|_| !beneath(ways, index, i, p))?;
        let c = curbs.across(p, d, &island)?;
        Some(right < c.0 - 0.5 || left > c.1 + 0.5)
    };
    let count = |f: &dyn Fn(&Overlap) -> bool| all.iter().filter(|x| f(x)).count() as f64 * each;
    [
        count(&|x| !x.2.is_empty()),
        count(&|x| x.2.iter().any(|h| h.1)),
        count(&|x| leaves(x.0, x.1) == Some(true)),
    ]
}

/// Writes every road under a bus path, or every street with `all`, with the
/// width that the pack gives and the width that DRCOG traced, worst first.
pub fn report(data: &Path, out: &Path, all: bool) -> Result<()> {
    let survey = Survey::load(data)?;
    let Survey {
        net,
        graph,
        traffic,
        lines,
    } = &survey;
    let used: Vec<usize> = (0..lines.len())
        .filter(|&i| !traffic[i].is_empty() || all && graph.edges[i].class.street())
        .collect();
    let curbs = Curbs::new(
        &pavement::load(data)?,
        &cells(used.iter().map(|&i| &lines[i][..])),
    );
    let ways = survey.ways();
    let index = index(&ways);
    let mut rows: Vec<(f64, usize, Option<Section>, usize)> = used
        .par_iter()
        .map(|&i| {
            let all = sections(&curbs, &ways, &index, i);
            let s = typical(&all);
            let off = s.map_or(0.0, |s| {
                let half = f64::from(ways[i].attr.width()) / 2.0;
                (s.left - half).abs() + (s.right + half).abs()
            });
            let trips: u32 = traffic[i].values().sum();
            (
                off * f64::from(trips) * geom::length(&lines[i]).min(200.0),
                i,
                s,
                all.len(),
            )
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let head = String::from(
        "edge\tlat\tlon\tmeters\ttrips\troutes\tclass\tname\twidth\ttraced\tleft\tright\tshared\tsamples\toverlap\tagainst\toff\tlanes\n",
    );
    let row = |(_, i, s, n): &(f64, usize, Option<Section>, usize)| {
        let i = *i;
        let e = &graph.edges[i];
        let cum = geom::cumulative(&lines[i]);
        let total = cum[cum.len() - 1];
        let (lat, lon) = geo::unproject(geom::point_at(&lines[i], &cum, total / 2.0).0);
        let routes: BTreeSet<&str> = traffic[i]
            .keys()
            .map(|r| &net.routes[*r as usize].short_name[..])
            .collect();
        let routes = routes.into_iter().collect::<Vec<_>>().join(",");
        let half = f64::from(e.width()) / 2.0;
        let measured = s.map_or("\t\t\t".to_owned(), |s| {
            format!(
                "{:.1}\t{:+.1}\t{:+.1}\t{}",
                s.width(),
                s.left - half,
                -s.right - half,
                u8::from(s.shared)
            )
        });
        let [over, against, bare] = astray(&curbs, &ways, &index, i);
        format!(
            "{i}\t{lat:.5}\t{lon:.5}\t{total:.0}\t{}\t{routes}\t{:?}{}\t{}\t{:.1}\t{measured}\t{n}\t{over:.0}\t{against:.0}\t{bare:.0}\t{}\n",
            traffic[i].values().sum::<u32>(),
            e.class,
            if e.link { "+" } else { "" },
            e.name.map_or("", |n| &graph.names[n as usize]),
            e.width(),
            describe(&e.lanes)
        )
    };
    let table: Vec<String> = rows.par_iter().map(row).collect();
    std::fs::write(out, head + &table.concat())?;
    Ok(())
}

/// Streets which may share pavement.
pub fn index(ways: &[Way]) -> SegIndex {
    geom::index(
        ways.iter()
            .enumerate()
            .filter(|(_, w)| w.attr.class.street() || w.attr.class == RoadClass::Busway)
            .map(|(i, w)| (i as u32, w.pts)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn road(y: f64) -> (RoadEdge, [DVec2; 2]) {
        let attr = RoadEdge {
            from: NodeIx(0),
            to: NodeIx(1),
            points: vec![],
            control_from: Control::None,
            control_to: Control::None,
            class: RoadClass::Primary,
            link: false,
            name: None,
            ref_: None,
            speed_limit: 13.0,
            lanes: vec![Lane {
                kind: LaneKind::Drive,
                forward: true,
                width: 4.0,
                turns: 0,
            }],
            sidewalk_left: false,
            sidewalk_right: false,
            curb: None,
            bridge: false,
            tunnel: false,
            layer: 0,
            surface: Surface::Asphalt,
            lit: false,
            traced: None,
        };
        (attr, [DVec2::new(0.0, y), DVec2::new(50.0, y)])
    }

    #[test]
    fn roads_share_pavement_halfway() {
        let sides = [
            [DVec2::new(50.0, -3.0), DVec2::new(0.0, -3.0)],
            [DVec2::new(0.0, 23.0), DVec2::new(50.0, 23.0)],
        ];
        let curbs = Curbs(geom::index(sides.iter().map(|s| (0, &s[..]))));
        // The order in which the index finds the others must not matter.
        for others in [[10.0, 20.0], [20.0, 10.0]] {
            let roads = [0.0, others[0], others[1]].map(road);
            let ways = roads.each_ref().map(|(attr, pts)| Way {
                pts,
                attr,
                ends: [false; 2],
            });
            let found = sections(&curbs, &ways, &index(&ways), 0);
            assert!(!found.is_empty());
            for (_, s) in found {
                assert!((s.right + 3.0).abs() < 1e-6, "{s:?}");
                assert!((s.left - 5.0).abs() < 1e-6, "{s:?}");
            }
        }
    }

    #[test]
    fn lanes_beside_a_slip_lane_follow_the_other_curb() {
        let sides = [
            [DVec2::new(50.0, -8.0), DVec2::new(0.0, -8.0)],
            [DVec2::new(0.0, 3.0), DVec2::new(50.0, 3.0)],
        ];
        let curbs = Curbs(geom::index(sides.iter().map(|s| (0, &s[..]))));
        for link in [true, false] {
            let mut roads = [0.0, -2.5].map(road);
            roads[1].0.link = link;
            let ways = roads.each_ref().map(|(attr, pts)| Way {
                pts,
                attr,
                ends: [false; 2],
            });
            let found = sections(&curbs, &ways, &index(&ways), 0);
            assert!(!found.is_empty());
            for (_, s) in found {
                assert!(s.crowded);
                let clear = s.clear.map(|c| c.map(f64::round));
                assert_eq!(clear, link.then_some([-1.0, 3.0]));
            }
        }
    }
}
