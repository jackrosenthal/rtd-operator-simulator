//! Surveyed sidewalks beside roads without curbs.  A sidewalk flag on a road
//! draws the walk behind a curb, so these become footways.

use std::collections::{HashMap, HashSet};

use glam::DVec2;
use rstar::AABB;
use rtd_core::world::{Control, Lane, LaneKind, NodeIx, RoadClass, RoadEdge, Surface};

use crate::curbs;
use crate::geom::{self, SegIndex};
use crate::pavement::Shapes;
use crate::roads::{Edge, Node, Roads, RoadsExt};

/// Meters between places where a road is measured.
const STEP: f64 = 5.0;
/// Meters from the pavement within which a walk belongs to the road.
const REACH: f64 = 9.0;
/// Meters by which a walk may overlap the pavement, since lanes are fitted.
const OVERLAP: f64 = 1.5;
/// Narrowest walk, in meters.
const NARROW: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    /// Meters from the road's centerline to the middle of the walk.
    pub at: f64,
    pub width: f64,
}

pub struct Survey {
    outlines: SegIndex,
    /// Walks which the map has already.
    mapped: SegIndex,
}

impl Survey {
    /// `near` holds the 64 m cells to keep.
    pub fn new(roads: &Roads, walks: &Shapes, near: &HashSet<(i32, i32)>) -> Self {
        let keep = |w: &[DVec2]| {
            let n = (w[0].distance(w[1]) / 32.0).ceil().max(1.0);
            (0..=n as usize).any(|k| near.contains(&curbs::cell(w[0].lerp(w[1], k as f64 / n))))
        };
        let rings = walks.iter().flat_map(|(rings, _)| rings);
        let lines = rings.flat_map(|r| r.windows(2)).filter(|w| keep(w));
        let path = |e: &&Edge| matches!(e.attr.class, RoadClass::Footway | RoadClass::Cycleway);
        let mapped = roads.edges.iter().filter(path);
        Self {
            outlines: geom::index(lines.map(|w| (0, w))),
            mapped: geom::index(mapped.map(|e| (0, &e.pts[..]))),
        }
    }

    /// The unmapped walk along at least half of a road.  `side` is 1 for the
    /// left, and -1 for the right.
    pub fn beside(&self, e: &Edge, side: f64) -> Option<Walk> {
        let half = f64::from(e.attr.width()) / 2.0;
        let cum = geom::cumulative(&e.pts);
        let total = cum[cum.len() - 1];
        let n = (total / STEP).ceil().max(1.0) as usize;
        let from = (half - OVERLAP).max(0.0);
        let mut found: Vec<Walk> = (0..n)
            .filter_map(|k| {
                let (p, d) = geom::point_at(&e.pts, &cum, total * (k as f64 + 0.5) / n as f64);
                let out = geom::left(d) * side;
                let (a, b) = across(&self.outlines, p + out * from, p + out * (half + REACH))?;
                let walk = Walk {
                    at: from + (a + b) / 2.0,
                    width: b - a,
                };
                (!self.mapped(p + out * walk.at, d)).then_some(walk)
            })
            .collect();
        if found.len() * 2 < n {
            return None;
        }
        let mut median = |f: fn(&Walk) -> f64| {
            found.sort_by(|a, b| f(a).total_cmp(&f(b)));
            f(&found[found.len() / 2])
        };
        Some(Walk {
            at: median(|w| w.at),
            width: median(|w| w.width),
        })
    }

    fn mapped(&self, p: DVec2, along: DVec2) -> bool {
        const SAME: f64 = 3.0;
        self.mapped.locate(geom::around(p, SAME)).any(|s| {
            geom::seg_dist(p, s.a, s.b).0 < SAME
                && (s.b - s.a).normalize_or_zero().dot(along).abs() > 0.85
        })
    }
}

/// Where the line from `a` to `b` first enters and leaves an outline, in
/// meters from `a`.  Outlines run clockwise, and holes counterclockwise.
fn across(outlines: &SegIndex, a: DVec2, b: DVec2) -> Option<(f64, f64)> {
    let (lo, hi) = (a.min(b), a.max(b));
    let mut hits: Vec<(f64, bool)> = outlines
        .locate(AABB::from_corners(lo.to_array(), hi.to_array()))
        .filter_map(|s| {
            let (t, _) = geom::seg_cross(a, b, s.a, s.b)?;
            Some((t * a.distance(b), (s.b - s.a).perp_dot(b - a) < 0.0))
        })
        .collect();
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut start = 0.0;
    for (at, enters) in hits {
        if enters {
            start = at;
        } else if at - start > NARROW {
            return Some((start, at));
        }
    }
    None
}

/// Adds a footway for each walk, given as the road, the side, and the walk.
/// Returns how many were added.
pub fn draw(roads: &mut Roads, walks: &[(usize, f64, Walk)]) -> usize {
    /// Shortest footway, in meters.
    const SHORT: f64 = 8.0;
    /// Meters between the ends of two walks which go on as one.
    const JOIN: f64 = 1.5;
    let mut ends: HashMap<NodeIx, Vec<u32>> = HashMap::new();
    let mut added = 0;
    for &(i, side, walk) in walks {
        let e = &roads.edges[i];
        let cum = geom::cumulative(&e.pts);
        let total = cum[cum.len() - 1];
        let cuts = [e.attr.from, e.attr.to].map(|n| crossing(roads, i, n));
        let (from, to) = (cuts[0], total - cuts[1]);
        if to - from < SHORT {
            continue;
        }
        let inner = cum.iter().copied().filter(|&s| s > from && s < to);
        let mut pts: Vec<DVec2> = [from]
            .into_iter()
            .chain(inner)
            .chain([to])
            .map(|s| {
                let [a, b] = [s - 0.01, s + 0.01].map(|s| geom::point_at(&e.pts, &cum, s).1);
                let out = geom::left((a + b).normalize_or(a)) * side;
                geom::point_at(&e.pts, &cum, s).0 + out * walk.at
            })
            .collect();
        let attr = RoadEdge {
            control_from: Control::None,
            control_to: Control::None,
            class: RoadClass::Footway,
            link: false,
            name: None,
            ref_: None,
            lanes: vec![Lane {
                kind: LaneKind::Drive,
                forward: true,
                width: walk.width.clamp(1.2, 3.0) as f32,
                turns: 0,
            }],
            sidewalk_left: false,
            sidewalk_right: false,
            curb: None,
            surface: Surface::Concrete,
            traced: None,
            ..e.attr.clone()
        };
        let (way, last) = (e.way, pts.len() - 1);
        let new = roads.edges.len() as u32;
        let [a, b] = [(0, attr.from, cuts[0]), (last, attr.to, cuts[1])].map(|(k, at, cut)| {
            let near = ends.entry(at).or_default();
            let met = near
                .iter()
                .copied()
                .find(|&n| roads.nodes[n as usize].p.distance(pts[k]) < JOIN);
            let n = match met.filter(|_| cut == 0.0) {
                Some(n) => n,
                None => {
                    let n = roads.nodes.len() as u32;
                    roads.nodes.push(Node {
                        // Not an OpenStreetMap node; ids count down from the top.
                        osm: u32::MAX - n,
                        p: pts[k],
                        z: 0.0,
                        control: Control::None,
                        junction: None,
                        crosswalk: false,
                        edges: vec![],
                    });
                    near.push(n);
                    n
                }
            };
            let node = &mut roads.nodes[n as usize];
            pts[k] = node.p;
            node.edges.push(new);
            NodeIx(n)
        });
        roads.edges.push(Edge {
            attr: RoadEdge {
                from: a,
                to: b,
                ..attr
            },
            pts,
            z: vec![],
            way,
            destination: None,
            exit: None,
        });
        added += 1;
    }
    added
}

/// Meters to end a walk before a node, where another street crosses.
fn crossing(roads: &Roads, i: usize, node: NodeIx) -> f64 {
    let leaves = |e: &Edge| {
        let n = e.pts.len();
        let (a, b) = match e.attr.from == node {
            true => (e.pts[0], e.pts[1]),
            false => (e.pts[n - 1], e.pts[n - 2]),
        };
        (b - a).normalize_or_zero()
    };
    let along = leaves(&roads.edges[i]);
    roads.nodes[node.ix()]
        .edges
        .iter()
        .map(|&o| &roads.edges[o as usize])
        .filter(|o| o.attr.class.street() && leaves(o).dot(along).abs() < 0.8)
        .map(|o| f64::from(o.attr.width()) / 2.0 + 0.5)
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_first_walk_which_is_wide_enough() {
        let ring = |x0: f64, x1: f64| {
            [(x0, -9.0), (x0, 9.0), (x1, 9.0), (x1, -9.0), (x0, -9.0)].map(DVec2::from)
        };
        let rings = [ring(1.0, 1.2), ring(3.0, 5.0), ring(7.0, 9.0)];
        let index = geom::index(rings.iter().map(|r| (0, &r[..])));
        let far = DVec2::new(12.0, 0.0);
        let near = |found: Option<(f64, f64)>, a: f64, b: f64| {
            found.is_some_and(|f| (f.0 - a).abs() < 1e-9 && (f.1 - b).abs() < 1e-9)
        };
        assert!(near(across(&index, DVec2::ZERO, far), 3.0, 5.0));
        let inside = DVec2::new(4.0, 0.0);
        assert!(near(across(&index, inside, far), 0.0, 1.0));
        assert_eq!(across(&index, DVec2::new(9.5, 0.0), far), None);
    }
}
