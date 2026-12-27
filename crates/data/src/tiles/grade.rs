//! Cuts and fills the terrain to meet roads and tracks.

use std::collections::HashMap;

use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo::TileId;
use rtd_core::world::*;
use rtd_world::surface::cut::{REACH, depths};

use crate::dem::Raster;
use crate::geom::{self, Seg, SegIndex};
use crate::rails::Rails;
use crate::roads::{Mask, Roads, RoadsExt};

/// How far the terrain sits below a road surface, and below top of rail.
const ROAD_DROP: f64 = 0.15;
const RAIL_DROP: f64 = 0.55;
/// Terrain within this distance of the pavement edge stays level with the
/// road.  `rtd_world::surface` meets the pavement inside this strip.
const LEVEL: f64 = 3.0;

struct Corridor {
    z: Vec<f64>,
    half: f64,
    drop: f64,
    street: bool,
}

struct Deck {
    z: Vec<f64>,
    half: f64,
    /// Whether the first and the last point meet a way on the ground.
    lands: [bool; 2],
}

impl Deck {
    /// Whether `p` lies past an end of the deck on the ground, beside a segment.
    fn past(&self, p: DVec2, s: &Seg) -> bool {
        let along = s.b - s.a;
        let i = s.i as usize;
        self.lands[0] && i == 0 && (p - s.a).dot(along) < 0.0
            || self.lands[1] && i + 2 == self.z.len() && (p - s.b).dot(along) > 0.0
    }
}

pub struct Grader<'a> {
    dem: &'a Raster,
    corridors: Vec<Corridor>,
    index: SegIndex,
    decks: Vec<Deck>,
    deck_index: SegIndex,
    /// Open cuts beside tunnel portals: points, elevations, and half width.
    trenches: Vec<(Vec<DVec2>, Vec<f64>, f64)>,
    /// Land over tunnels which the survey smoothed away, by its height.
    lids: Vec<f64>,
    lid_index: SegIndex,
}

/// Points over rail tunnels where the land over the track beside is higher.
/// Next to a wall or a cut, the survey blends the roof of the tunnel with the
/// low ground outside.
fn lids(dem: &Raster, rails: &Rails) -> Vec<(DVec2, f64)> {
    /// Meters between points, and to a track of the same tunnel.
    const STEP: f64 = 2.0;
    const BESIDE: f64 = 16.0;
    /// Land which covers a train and the ceiling.
    const COVER: f64 = 5.5;
    let tunnels: Vec<_> = rails.edges.iter().filter(|e| e.attr.tunnel).collect();
    let index = segments(tunnels.iter().map(|e| &e.pts[..]));
    let mut out = Vec::new();
    for (i, e) in tunnels.iter().enumerate() {
        for (w, z) in e.pts.windows(2).zip(e.z.windows(2)) {
            let n = (w[0].distance(w[1]) / STEP).ceil().max(1.0);
            for k in 0..=n as usize {
                let t = k as f64 / n;
                let (p, floor) = (w[0].lerp(w[1], t), z[0] + (z[1] - z[0]) * t);
                if dem.at(p) - floor > COVER {
                    continue;
                }
                let top = index
                    .locate(geom::around(p, BESIDE))
                    .filter(|s| s.id as usize != i)
                    .filter_map(|s| {
                        let o = tunnels[s.id as usize];
                        let (d, t) = geom::seg_dist(p, s.a, s.b);
                        let j = s.i as usize;
                        let rail = o.z[j] + (o.z[j + 1] - o.z[j]) * t;
                        let land = dem.at(s.a.lerp(s.b, t));
                        let same = d < BESIDE && (rail - floor).abs() < 1.5;
                        (same && land - rail > COVER).then_some((d, land))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                out.extend(top.map(|(_, land)| (p, land)));
            }
        }
    }
    out
}

fn segments<'a>(it: impl Iterator<Item = &'a [DVec2]>) -> SegIndex {
    geom::index(it.enumerate().map(|(i, p)| (i as u32, p)))
}

impl<'a> Grader<'a> {
    pub fn new(dem: &'a Raster, roads: &Roads, rails: &Rails) -> Self {
        let trench = trenches(dem, roads);
        let mut corridors = Vec::new();
        let mut lines: Vec<&[DVec2]> = Vec::new();
        let mut decks = Vec::new();
        let mut deck_lines: Vec<&[DVec2]> = Vec::new();
        let mut landed = vec![false; roads.nodes.len()];
        for e in roads.edges.iter().filter(|e| !e.attr.bridge) {
            landed[e.attr.from.ix()] = true;
            landed[e.attr.to.ix()] = true;
        }
        for (e, trench) in roads.edges.iter().zip(&trench) {
            let half = e.attr.width() as f64 / 2.0;
            let height = e
                .pts
                .iter()
                .zip(&e.z)
                .map(|(p, z)| z - dem.at(*p))
                .max_by(|a, b| a.abs().total_cmp(&b.abs()))
                .unwrap_or(0.0);
            // Levels of a garage stand on columns, not on fill.
            let upper = e.attr.layer > 0 && height > 2.0;
            let lower = e.attr.layer < 0 && height < -2.0;
            if e.attr.bridge || upper {
                deck_lines.push(&e.pts);
                decks.push(Deck {
                    z: e.z.clone(),
                    half,
                    lands: [e.attr.from, e.attr.to].map(|n| e.attr.bridge && landed[n.ix()]),
                });
            } else if e.attr.class.drivable() && !e.attr.tunnel && !trench && !lower {
                lines.push(&e.pts);
                corridors.push(Corridor {
                    z: e.z.clone(),
                    half,
                    drop: ROAD_DROP,
                    street: true,
                });
            }
        }
        for e in &rails.edges {
            if e.attr.bridge {
                deck_lines.push(&e.pts);
                decks.push(Deck {
                    z: e.z.clone(),
                    half: 2.5,
                    lands: [false; 2],
                });
            } else if !e.attr.tunnel && !e.attr.in_street {
                lines.push(&e.pts);
                corridors.push(Corridor {
                    z: e.z.clone(),
                    half: 2.0,
                    drop: RAIL_DROP,
                    street: false,
                });
            }
        }
        let (at, lids): (Vec<_>, Vec<_>) = lids(dem, rails)
            .into_iter()
            .map(|l| ([l.0; 2], l.1))
            .unzip();
        Self {
            dem,
            lid_index: segments(at.iter().map(|p| &p[..])),
            lids,
            index: segments(lines.into_iter()),
            corridors,
            deck_index: segments(deck_lines.into_iter()),
            decks,
            trenches: roads
                .edges
                .iter()
                .zip(&trench)
                .filter(|(_, t)| **t)
                .map(|(e, _)| (e.pts.clone(), e.z.clone(), e.attr.width() as f64 / 2.0))
                .collect(),
        }
    }

    /// Closest point on each corridor within `r`: corridor, distance beyond
    /// the pavement edge, and elevation.
    fn nearby(&self, p: DVec2, r: f64) -> Vec<(u32, f64, f64)> {
        let mut v: Vec<(u32, f64, f64)> = Vec::new();
        for s in self.index.locate(geom::around(p, r)) {
            let c = &self.corridors[s.id as usize];
            let (d, t) = geom::seg_dist(p, s.a, s.b);
            let e = d - c.half;
            if e > r {
                continue;
            }
            let i = s.i as usize;
            let z = c.z[i] + (c.z[i + 1] - c.z[i]) * t;
            match v.iter_mut().find(|x| x.0 == s.id) {
                Some(x) if e < x.1 => *x = (s.id, e, z),
                Some(_) => {}
                None => v.push((s.id, e, z)),
            }
        }
        v
    }

    /// The survey's height, with the roofs of tunnels.
    fn land(&self, p: DVec2) -> f64 {
        /// The terrain's cells must lie on the roof with all corners.
        const REACH: f64 = 10.0;
        let near = self.lid_index.locate(geom::around(p, REACH));
        near.filter(|s| s.a.distance(p) < REACH)
            .map(|s| self.lids[s.id as usize])
            .fold(self.dem.at(p), f64::max)
    }

    /// Finished terrain elevation.
    pub fn graded(&self, p: DVec2) -> f64 {
        let base = self.land(p);
        let (mut sum, mut total, mut reach) = (0.0, 0.0, 0.0f64);
        let mut lowest = f64::MAX;
        for (id, e, z) in self.nearby(p, 45.0) {
            let c = &self.corridors[id as usize];
            let e = e.max(0.0);
            let z = z - c.drop;
            // Fill spreads out, and cuts through hills stand steep.
            let fade = if z > base {
                (2.0 * (z - base)).clamp(8.0, 30.0)
            } else {
                (0.6 * (base - z)).clamp(6.0, 14.0)
            };
            let t = (1.0 - (e - LEVEL) / fade).clamp(0.0, 1.0);
            let w = t * t * (3.0 - 2.0 * t);
            if w <= 0.0 {
                continue;
            }
            reach = reach.max(w);
            let k = w / (0.5 + e).powi(3);
            sum += z * k;
            total += k;
            if e < 9.0 {
                lowest = lowest.min(z);
            }
        }
        let mut z = base;
        if total > 0.0 {
            z += (sum / total - base) * reach;
        }
        z = z.min(lowest);
        for s in self.deck_index.locate(geom::around(p, 25.0)) {
            let deck = &self.decks[s.id as usize];
            let (d, t) = geom::seg_dist(p, s.a, s.b);
            if d < deck.half + 6.0 && !deck.past(p, s) {
                let i = s.i as usize;
                let top = deck.z[i] + (deck.z[i + 1] - deck.z[i]) * t;
                // The ends of many decks lie on fill.
                let clear = d < deck.half && top - base > 1.0;
                z = z.min(top - if clear { 0.4 } else { ROAD_DROP });
            }
        }
        z
    }

    /// Elevation to stand on: pavement, a raised sidewalk beside a street, or
    /// the terrain.
    pub fn surface(&self, p: DVec2) -> f64 {
        let street = self
            .nearby(p, 9.0)
            .into_iter()
            .filter(|(id, ..)| self.corridors[*id as usize].street)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match street {
            Some((_, e, z)) if e < 0.2 => z + 0.02,
            Some((_, _, z)) => z + 0.13,
            None => self.graded(p) + 0.04,
        }
    }

    /// Lays paths on the finished ground, except where they lead down to a
    /// tunnel.
    pub fn drape_footways(&self, roads: &mut Roads, mask: &Mask) {
        let mut fixed = vec![false; roads.nodes.len()];
        let path =
            |e: &crate::roads::Edge| !e.attr.class.drivable() && !e.attr.bridge && !e.attr.tunnel;
        for e in roads.edges.iter().filter(|e| !path(e)) {
            fixed[e.attr.from.ix()] = true;
            fixed[e.attr.to.ix()] = true;
        }
        let paths = roads.edges.iter();
        let paths = paths.filter(|e| !e.attr.class.drivable() && !e.attr.bridge);
        let far = depths(
            roads.nodes.len(),
            paths.map(|e| {
                (
                    e.attr.from.0,
                    e.attr.to.0,
                    geom::length(&e.pts),
                    e.attr.tunnel,
                )
            }),
        );
        // The streets fill the land around a way down, so the solved height
        // counts there, and gives way to the land's farther out.
        let sunk = |far: f64, land: f64, solved: f64| {
            land + (solved - land).min(0.0) * ((REACH - far) / 12.0).clamp(0.0, 1.0)
        };
        roads
            .nodes
            .par_iter_mut()
            .zip(&fixed)
            .zip(&far)
            .for_each(|((n, fixed), far)| {
                if !fixed && !n.edges.is_empty() && mask.contains(&TileId::containing(n.p)) {
                    n.z = sunk(*far, self.surface(n.p), n.z);
                }
            });
        let nodes = &roads.nodes;
        roads.edges.par_iter_mut().for_each(|e| {
            if !path(e) || !mask.contains(&TileId::containing(e.pts[0])) {
                return;
            }
            let mut pts = vec![e.pts[0]];
            for w in e.pts.windows(2) {
                let n = (w[0].distance(w[1]) / 4.0).ceil().max(1.0) as usize;
                pts.extend((1..=n).map(|k| w[0].lerp(w[1], k as f64 / n as f64)));
            }
            let cum = geom::cumulative(&pts);
            let total = cum[cum.len() - 1];
            let mut z: Vec<f64> = pts.iter().map(|p| self.surface(*p)).collect();
            let ends = [e.attr.from, e.attr.to].map(|n| far[n.ix()]);
            if ends.iter().any(|f| f.is_finite()) {
                let before = geom::cumulative(&e.pts);
                let solved = |s: f64| {
                    let i = before.partition_point(|&v| v < s).clamp(1, e.z.len() - 1);
                    let t = (s - before[i - 1]) / (before[i] - before[i - 1]).max(1e-9);
                    e.z[i - 1] + (e.z[i] - e.z[i - 1]) * t.clamp(0.0, 1.0)
                };
                for (z, &s) in z.iter_mut().zip(&cum) {
                    *z = sunk((ends[0] + s).min(ends[1] + total - s), *z, solved(s));
                }
            }
            let n = z.len() - 1;
            let da = nodes[e.attr.from.ix()].z - z[0];
            let db = nodes[e.attr.to.ix()].z - z[n];
            // Meet the nodes, spreading a bridge's step over a ramp.
            let ramp = |d: f64| (d.abs() * 12.0).clamp(3.0, 60.0).min(total);
            for (z, c) in z.iter_mut().zip(&cum) {
                *z += da * (1.0 - c / ramp(da)).max(0.0);
                *z += db * (1.0 - (total - c) / ramp(db)).max(0.0);
            }
            (e.pts, e.z) = (pts, z);
        });
    }

    pub fn holes(&self) -> Vec<Polygon> {
        let mut out = Vec::new();
        for (pts, z, half) in &self.trenches {
            let open: Vec<bool> = pts
                .iter()
                .zip(z)
                .map(|(p, z)| self.graded(*p) > z - 0.05)
                .collect();
            let mut i = 0;
            while i < pts.len() {
                if !open[i] {
                    i += 1;
                    continue;
                }
                let mut j = i;
                while j + 1 < pts.len() && open[j + 1] {
                    j += 1;
                }
                if j > i {
                    out.push(strip(&pts[i..=j], half + 0.4));
                }
                i = j + 1;
            }
        }
        out
    }
}

/// Counterclockwise outline of a polyline widened by `half` to each side.
pub fn strip(p: &[DVec2], half: f64) -> Polygon {
    let normal = |i: usize| {
        let d = p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)];
        geom::left(d.normalize_or(DVec2::X)) * half
    };
    let right = (0..p.len()).map(|i| p[i] - normal(i));
    let left = (0..p.len()).rev().map(|i| p[i] + normal(i));
    Polygon {
        outer: right.chain(left).map(super::f2).collect(),
        holes: vec![],
    }
}

/// Edges that descend below the terrain on their way into a tunnel.
fn trenches(dem: &Raster, roads: &Roads) -> Vec<bool> {
    let mut out = vec![false; roads.edges.len()];
    let mut dist: HashMap<u32, f64> = HashMap::new();
    let mut queue: Vec<u32> = Vec::new();
    for e in &roads.edges {
        if e.attr.tunnel && e.attr.class.drivable() {
            for n in [e.attr.from.0, e.attr.to.0] {
                dist.insert(n, 0.0);
                queue.push(n);
            }
        }
    }
    while let Some(n) = queue.pop() {
        let d = dist[&n];
        for &i in &roads.nodes[n as usize].edges {
            let e = &roads.edges[i as usize];
            if e.attr.tunnel || e.attr.bridge || !e.attr.class.drivable() {
                continue;
            }
            // A road along a mountainside has high ground on one side alone.
            let half = e.attr.width() as f64 / 2.0;
            let below = |i: usize| {
                let (j, k) = (i.saturating_sub(1), (i + 1).min(e.pts.len() - 1));
                let side = geom::left((e.pts[k] - e.pts[j]).normalize_or(DVec2::X)) * (half + 9.0);
                [DVec2::ZERO, side, -side, side * 2.0, -side * 2.0]
                    .iter()
                    .all(|o| dem.at(e.pts[i] + *o) - e.z[i] > 0.8)
            };
            let below = (0..e.pts.len()).filter(|&i| below(i)).count() * 3 > e.pts.len();
            if !below {
                continue;
            }
            out[i as usize] = true;
            let m = if e.attr.from.0 == n {
                e.attr.to.0
            } else {
                e.attr.from.0
            };
            let far = d + geom::length(&e.pts);
            if far < 250.0 && dist.get(&m).is_none_or(|x| far < *x) {
                dist.insert(m, far);
                queue.push(m);
            }
        }
    }
    out
}
