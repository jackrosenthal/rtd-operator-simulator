//! Shoulders on which buses may drive.

use std::iter::once;

use anyhow::{Context, Result, ensure};
use glam::{DVec2, DVec3};
use rtd_core::geo;
use rtd_core::world::*;
use serde::Deserialize;
use tracing::warn;

use crate::geom;

pub const STRETCHES: &str = include_str!("../../../assets/network/bus-shoulders.toml");

/// Meters between points of a path.
const STEP: f64 = 5.0;
/// Half the length over which a path moves to another shoulder.
const EASE: f64 = 60.0;
/// A path runs this close to the edge line on a wide shoulder.
const ROOM: f64 = 3.7;
const HALF_BUS: f64 = 1.3;
/// Buses are back in the general lanes this far before an exit, or where the
/// exit's lane begins, up to `EARLIEST`.
const LATEST: f64 = 120.0;
const EARLIEST: f64 = 400.0;
const SHORTEST: f64 = 400.0;

#[derive(Deserialize)]
struct File {
    stretch: Vec<Stretch>,
}

#[derive(Deserialize)]
struct Stretch {
    from: [f64; 2],
    to: [f64; 2],
    /// Meters of pavement right of the edge line.
    width: f32,
}

/// The listed stretches, with the lanes beside them.  A graph of a small area
/// lacks some.
fn stretches(g: &RoadGraph) -> Result<Vec<(Stretch, Chain<'_>)>> {
    let file: File = toml::from_str(STRETCHES).context("bus-shoulders.toml")?;
    let find = |s: Stretch| match Chain::new(g, &s) {
        Ok(c) => Some((s, c)),
        Err(e) => {
            warn!("no bus shoulder from {:?} to {:?}: {e:#}", s.from, s.to);
            None
        }
    };
    Ok(file.stretch.into_iter().filter_map(find).collect())
}

fn traffic(l: &Lane) -> bool {
    matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

fn general(e: &RoadEdge) -> usize {
    let drive = |l: &&Lane| l.kind == LaneKind::Drive;
    e.lanes.iter().filter(drive).count()
}

/// Meters right of the centerline to the right edge of the outer lane.
fn edge_line(e: &RoadEdge) -> f64 {
    let outer = e.lanes.iter().rposition(traffic).unwrap_or(0);
    f64::from(e.lane_offset(outer) + e.lanes[outer].width / 2.0)
}

struct Line {
    p: Vec<DVec2>,
    z: Vec<f64>,
    s: Vec<f64>,
}

impl Line {
    fn new(e: &RoadEdge) -> Self {
        let p: Vec<DVec2> = e
            .points
            .iter()
            .map(|p| DVec2::new(p[0].into(), p[1].into()))
            .collect();
        Self {
            z: e.points.iter().map(|p| p[2].into()).collect(),
            s: geom::cumulative(&p),
            p,
        }
    }

    fn len(&self) -> f64 {
        self.s[self.s.len() - 1]
    }

    /// Meters along the line to the point nearest `p`, and the distance to
    /// the right of the line there.
    fn place(&self, p: DVec2) -> (f64, f64) {
        let near = (0..self.p.len() - 1)
            .map(|i| (geom::seg_dist(p, self.p[i], self.p[i + 1]), i))
            .min_by(|a, b| a.0.0.total_cmp(&b.0.0));
        let ((_, t), i) = near.expect("a line has two points");
        let along = (self.p[i + 1] - self.p[i]).normalize_or_zero();
        let right = -geom::left(along).dot(p - self.p[i]);
        (self.s[i] + t * (self.s[i + 1] - self.s[i]), right)
    }
}

/// The general lanes along one stretch.
struct Chain<'a> {
    g: &'a RoadGraph,
    edges: Vec<EdgeIx>,
    lines: Vec<Line>,
    /// Meters along the chain where each edge begins, and the end.
    starts: Vec<f64>,
}

/// Whether an edge joins or leaves the chain on the right.
struct Ramp {
    edge: EdgeIx,
    at: usize,
    enters: bool,
}

impl<'a> Chain<'a> {
    fn new(g: &'a RoadGraph, s: &Stretch) -> Result<Self> {
        let at = |p: [f64; 2]| geo::project(p[0], p[1]);
        let (from, to) = (at(s.from), at(s.to));
        let main = |e: &RoadEdge| e.class == RoadClass::Motorway && !e.link && general(e) > 0;
        let nearest = |p: DVec2| {
            g.edges
                .iter()
                .enumerate()
                .filter(|(_, e)| main(e))
                .map(|(i, e)| (i, Line::new(e)))
                .filter(|(_, l)| (l.p[l.p.len() - 1] - l.p[0]).dot(to - from) > 0.0)
                .map(|(i, l)| {
                    let (m, _) = l.place(p);
                    (i, geom::point_at(&l.p, &l.s, m).0.distance(p))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|(_, far)| *far < 100.0)
                .map(|(i, _)| EdgeIx(i as u32))
        };
        let last = nearest(to).context("no freeway at the end")?;
        let mut edges = vec![nearest(from).context("no freeway at the start")?];
        while edges[edges.len() - 1] != last {
            let e = &g.edges[edges[edges.len() - 1].ix()];
            let turn = heading(e, true);
            let next = g.nodes[e.to.ix()]
                .edges
                .iter()
                .filter(|n| g.edges[n.ix()].from == e.to && main(&g.edges[n.ix()]))
                .max_by(|a, b| {
                    let straight = |n: &EdgeIx| heading(&g.edges[n.ix()], false).dot(turn);
                    straight(a).total_cmp(&straight(b))
                });
            edges.push(*next.context("the freeway ends inside a stretch")?);
            ensure!(edges.len() < 2000, "a stretch misses its end");
        }
        let lines: Vec<Line> = edges.iter().map(|e| Line::new(&g.edges[e.ix()])).collect();
        let mut starts = vec![0.0];
        for l in &lines {
            starts.push(starts[starts.len() - 1] + l.len());
        }
        Ok(Self {
            g,
            edges,
            lines,
            starts,
        })
    }

    fn edge(&self, i: usize) -> &'a RoadEdge {
        &self.g.edges[self.edges[i].ix()]
    }

    fn len(&self) -> f64 {
        self.starts[self.edges.len()]
    }

    fn find(&self, s: f64) -> (usize, f64) {
        let i = self.starts.partition_point(|&x| x <= s);
        let i = i.clamp(1, self.edges.len()) - 1;
        (i, (s - self.starts[i]).clamp(0.0, self.lines[i].len()))
    }

    fn at(&self, s: f64) -> (DVec3, DVec2) {
        let (i, m) = self.find(s);
        let l = &self.lines[i];
        let (p, t) = geom::point_at(&l.p, &l.s, m);
        (p.extend(geom::lerp_at(&l.s, &l.z, m)), t)
    }

    /// Center of the shoulder, or of the part a bus uses.
    fn shoulder(&self, s: f64) -> DVec2 {
        let (p, t) = self.at(s);
        let e = self.edge(self.find(s).0);
        let line = edge_line(e);
        let room = (f64::from(e.width()) / 2.0 - line).clamp(0.0, ROOM);
        p.truncate() - geom::left(t) * (line + room / 2.0)
    }

    fn ramps(&self) -> Vec<Ramp> {
        let mut out = Vec::new();
        for i in 1..self.edges.len() {
            let e = self.edge(i);
            for &n in &self.g.nodes[e.from.ix()].edges {
                let x = &self.g.edges[n.ix()];
                if self.edges.contains(&n) || !x.link || !x.lanes.iter().any(traffic) {
                    continue;
                }
                let enters = x.to == e.from;
                // Compare well away from the node, where headings differ.
                let l = Line::new(x);
                let far = if enters { l.p[0] } else { l.p[l.p.len() - 1] };
                let here = if enters { i - 1 } else { i };
                if self.lines[here].place(far).1 > 0.0 {
                    out.push(Ramp {
                        edge: n,
                        at: i,
                        enters,
                    });
                }
            }
        }
        out
    }

    /// Parts of the chain which buses must leave to pass an exit.
    fn exits(&self, ramps: &[Ramp]) -> Vec<(f64, f64)> {
        let leaves = ramps.iter().filter(|r| !r.enters);
        leaves
            .map(|r| {
                let node = self.starts[r.at];
                let after = general(self.edge(r.at));
                let mut i = r.at;
                while i > 0 && general(self.edge(i - 1)) > after {
                    i -= 1;
                }
                let begin = self.starts[i].clamp(node - EARLIEST, node - LATEST);
                let e = &self.g.edges[r.edge.ix()];
                let l = Line::new(e);
                let left = f64::from(e.width()) / 2.0;
                let clear = |s: &f64| {
                    let p = self.shoulder(*s);
                    let (m, right) = l.place(p);
                    -right > left + HALF_BUS || m >= l.len()
                };
                let steps = (0..).map(|k| node + f64::from(k) * STEP);
                let end = steps.take_while(|&s| s < self.len()).find(clear);
                (begin, end.unwrap_or(self.len()))
            })
            .collect()
    }

    fn path(&self, from: f64, to: f64) -> Vec<[f32; 3]> {
        let n = ((to - from) / STEP).ceil() as usize;
        let s = |k: usize| from + (to - from) * k as f64 / n as f64;
        let average = |v: &[DVec3]| -> Vec<DVec3> {
            let r = (EASE / 2.0 / STEP) as usize;
            (0..v.len())
                .map(|i| {
                    // A window as long on both sides keeps the ends in place.
                    let r = r.min(i).min(v.len() - 1 - i);
                    let w = &v[i - r..=i + r];
                    w.iter().sum::<DVec3>() / w.len() as f64
                })
                .collect()
        };
        let center: Vec<DVec3> = average(&(0..=n).map(|k| self.at(s(k)).0).collect::<Vec<_>>());
        let right = |k: usize| {
            let (a, b) = (center[k.saturating_sub(1)], center[(k + 1).min(n)]);
            -geom::left((b - a).truncate().normalize_or_zero())
        };
        let aside: Vec<DVec3> = (0..=n)
            .map(|k| DVec3::X * (self.shoulder(s(k)) - center[k].truncate()).dot(right(k)))
            .collect();
        let aside = average(&average(&aside));
        (0..=n)
            .map(|k| {
                let p = center[k].truncate() + right(k) * aside[k].x;
                p.extend(center[k].z).as_vec3().to_array()
            })
            .collect()
    }

    /// Where a bus on the path is in the way of traffic from a ramp: on the
    /// ramp, and on the lane which the ramp becomes.
    fn conflicts(&self, path: &Line, ramp: &Ramp) -> Vec<ShoulderRamp> {
        let before = general(self.edge(ramp.at - 1));
        let later = (ramp.at..self.edges.len())
            .take_while(|&i| general(self.edge(i)) > before)
            .take_while(|&i| self.starts[i] < self.starts[ramp.at] + 4.0 * EASE);
        once((ramp.edge, 0))
            .chain(later.map(|i| (self.edges[i], before)))
            .filter_map(|(ix, skip)| {
                let e = &self.g.edges[ix.ix()];
                let l = Line::new(e);
                let drive = |&i: &usize| e.lanes[i].kind == LaneKind::Drive;
                let lanes: Vec<usize> = (0..e.lanes.len()).filter(drive).skip(skip).collect();
                let hit = |p: &DVec2| {
                    let (m, right) = l.place(*p);
                    lanes
                        .iter()
                        .any(|&i| {
                            let off = right - f64::from(e.lane_offset(i));
                            off.abs() < f64::from(e.lanes[i].width) / 2.0 + HALF_BUS
                        })
                        .then_some(m)
                        .filter(|m| *m > 0.0 && *m < l.len())
                };
                let hits: Vec<(f64, f64)> = path
                    .p
                    .iter()
                    .zip(&path.s)
                    .filter_map(|(p, &s)| Some((s, hit(p)?)))
                    .collect();
                let (a, b) = (hits.first()?, hits.last()?);
                if a.0 == b.0 {
                    return None;
                }
                Some(ShoulderRamp {
                    edge: ix,
                    enters: true,
                    start: a.0 as f32,
                    end: b.0 as f32,
                    edge_start: a.1 as f32,
                    edge_end: b.1 as f32,
                })
            })
            .collect()
    }
}

fn heading(e: &RoadEdge, end: bool) -> DVec2 {
    let l = Line::new(e);
    geom::point_at(&l.p, &l.s, if end { l.len() } else { 0.0 }).1
}

/// Edges whose right shoulder a bus may use, with the width that is needed.
pub fn needed(g: &RoadGraph) -> Result<Vec<(EdgeIx, f32)>> {
    let mut out = Vec::new();
    for (s, c) in stretches(g)? {
        out.extend(c.edges.iter().map(|&e| (e, s.width)));
    }
    Ok(out)
}

pub fn build(g: &RoadGraph) -> Result<Vec<Shoulder>> {
    let mut out = Vec::new();
    for (s, c) in stretches(g)? {
        let end =
            |p: [f64; 2], i: usize| c.starts[i] + c.lines[i].place(geo::project(p[0], p[1])).0;
        let (from, to) = (end(s.from, 0), end(s.to, c.edges.len() - 1));
        let ramps = c.ramps();
        let mut exits = c.exits(&ramps);
        exits.push((to, f64::MAX));
        exits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut at = from;
        for (begin, clear) in exits {
            if begin - at >= SHORTEST {
                let points = c.path(at, begin);
                let p: Vec<DVec2> = points
                    .iter()
                    .map(|p| DVec2::new(p[0].into(), p[1].into()))
                    .collect();
                let path = Line {
                    z: vec![0.0; p.len()],
                    s: geom::cumulative(&p),
                    p,
                };
                let beside = (c.find(at).0..=c.find(begin).0)
                    .map(|i| {
                        let start = path.place(c.shoulder(c.starts[i].max(at))).0;
                        (c.edges[i], start as f32)
                    })
                    .collect();
                let mut ramps: Vec<ShoulderRamp> = ramps
                    .iter()
                    .filter(|r| r.enters && (at..begin).contains(&c.starts[r.at]))
                    .flat_map(|r| c.conflicts(&path, r))
                    .collect();
                ramps.sort_by(|a, b| a.start.total_cmp(&b.start));
                out.push(Shoulder {
                    points,
                    width: s.width,
                    beside,
                    ramps,
                });
            }
            at = at.max(clear);
        }
    }
    Ok(out)
}

/// Where drivers on ramps are warned of buses: the foot of each sign, right of
/// the ramp, and the direction that the sign faces.
pub fn signs(g: &RoadGraph) -> Vec<(DVec2, DVec2)> {
    /// Meters before the bus's path.
    const AHEAD: f64 = 60.0;
    let ramps = g.shoulders.iter().flat_map(|s| &s.ramps);
    ramps
        .filter(|r| r.enters && g.edges[r.edge.ix()].link)
        .map(|r| {
            let e = &g.edges[r.edge.ix()];
            let l = Line::new(e);
            let at = (f64::from(r.edge_start) - AHEAD).max(l.len().min(10.0));
            let (p, along) = geom::point_at(&l.p, &l.s, at);
            let aside = f64::from(e.width()) / 2.0 + 1.6;
            (p - geom::left(along) * aside, -along)
        })
        .collect()
}

pub fn report(g: &RoadGraph) -> Result<()> {
    for s in build(g)? {
        let place = |p: &[f32; 3]| {
            let (lat, lon) = geo::unproject(DVec2::new(p[0].into(), p[1].into()));
            format!("{lat:.5},{lon:.5}")
        };
        let p = &s.points;
        println!(
            "{} to {}: {:.0} m, {} edges",
            place(&p[0]),
            place(&p[p.len() - 1]),
            p.windows(2)
                .map(|w| glam::Vec3::from(w[0]).distance(w[1].into()))
                .sum::<f32>(),
            s.beside.len()
        );
        for r in &s.ramps {
            println!(
                "  ramp edge {}: {:.0} to {:.0} m, {:.0} to {:.0} m along the edge",
                r.edge.0, r.start, r.end, r.edge_start, r.edge_end
            );
        }
    }
    for (p, _) in signs(g) {
        let (lat, lon) = geo::unproject(p);
        println!("sign at {lat:.5},{lon:.5}");
    }
    Ok(())
}
