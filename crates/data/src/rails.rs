//! Builds the rail graph from OpenStreetMap ways.

use std::collections::HashMap;

use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo::TileId;
use rtd_core::world::*;
use serde::{Deserialize, Serialize};

use crate::geom::{self, SegIndex};
use crate::osm::Osm;
use crate::roads::{Mask, level, speed_limit};
use crate::strands::Strand;

#[derive(Serialize, Deserialize)]
pub struct Rail {
    pub attr: RailEdge,
    pub layer: i8,
    pub pts: Vec<DVec2>,
    pub z: Vec<f64>,
    /// Preferred running along `pts` (1), against (-1), or either (0).
    pub direction: i8,
    pub service: bool,
    /// The way's name, e.g., `RTD A Line`, interned.
    pub name: Option<u32>,
    /// Number of the track at a station.
    pub track: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Node {
    pub osm: u32,
    pub p: DVec2,
    pub z: f64,
    pub edges: Vec<u32>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Rails {
    pub nodes: Vec<Node>,
    pub edges: Vec<Rail>,
}

pub fn build(osm: &Osm, mask: &Mask, road_nodes: &HashMap<u32, u32>) -> Rails {
    let ways: Vec<_> = osm
        .ways
        .iter()
        .filter(|w| matches!(w.tags.get("railway"), Some("rail" | "light_rail" | "tram")))
        .filter(|w| {
            w.nodes
                .iter()
                .any(|&n| mask.contains(&TileId::containing(osm.pos[n as usize])))
        })
        .collect();
    let mut uses: HashMap<u32, u8> = HashMap::new();
    for w in &ways {
        for &n in &w.nodes {
            *uses.entry(n).or_default() += 1;
        }
    }
    let mut out = Rails::default();
    let mut ix: HashMap<u32, u32> = HashMap::new();
    let mut names: HashMap<&str, u32> = HashMap::new();
    for w in ways {
        let t = &w.tags;
        let rtd = |k| {
            t.get(k).is_some_and(|v| {
                [
                    "RTD",
                    "Denver Transit Partners",
                    "Regional Transportation District",
                ]
                .iter()
                .any(|o| v.contains(o))
            })
        };
        let electrified = matches!(t.get("electrified"), Some("contact_line" | "yes"))
            || t.has("voltage")
            || rtd("name")
            || rtd("operator");
        let kind = match t.get("railway") {
            Some("rail") if electrified => RailKind::CommuterRail,
            Some("rail") => RailKind::Freight,
            _ => RailKind::LightRail,
        };
        let next = names.len() as u32;
        let name = t.get("name").map(|n| *names.entry(n).or_insert(next));
        // The second track of a station may be tagged as a siding of the line.
        let line = t.get("name").is_some_and(|n| n.ends_with("Line"));
        let service = t.has("service") && !(line && t.is("service", "siding"));
        let lv = level(t);
        let mut start = 0;
        for i in 1..w.nodes.len() {
            let n = w.nodes[i];
            if i + 1 != w.nodes.len() && uses[&n] < 2 && !road_nodes.contains_key(&n) {
                continue;
            }
            let mut run = w.nodes[start..=i].to_vec();
            start = i;
            run.dedup();
            if run.len() < 2 {
                continue;
            }
            let mut node = |n: u32| {
                *ix.entry(n).or_insert_with(|| {
                    out.nodes.push(Node {
                        osm: n,
                        p: osm.pos[n as usize],
                        z: 0.0,
                        edges: vec![],
                    });
                    out.nodes.len() as u32 - 1
                })
            };
            let (from, to) = (node(run[0]), node(run[run.len() - 1]));
            let e = out.edges.len() as u32;
            out.nodes[from as usize].edges.push(e);
            if from != to {
                out.nodes[to as usize].edges.push(e);
            }
            out.edges.push(Rail {
                attr: RailEdge {
                    from: RailNodeIx(from),
                    to: RailNodeIx(to),
                    points: vec![],
                    kind,
                    electrified: electrified || kind == RailKind::LightRail,
                    in_street: false,
                    bridge: lv.bridge,
                    tunnel: lv.tunnel,
                    yard: t.is("service", "yard"),
                    speed_limit: t
                        .has("maxspeed")
                        .then(|| speed_limit(t, RoadClass::Motorway, false)),
                },
                layer: lv.layer,
                pts: run.iter().map(|&n| osm.pos[n as usize]).collect(),
                z: vec![],
                direction: match t.get("railway:preferred_direction") {
                    Some("forward") => 1,
                    Some("backward") => -1,
                    _ => 0,
                },
                service,
                name,
                track: t.get("railway:track_ref").map(str::to_string),
            });
        }
    }
    out
}

/// Meters between the two tracks of one line, which spread around a platform.
pub const APART: std::ops::Range<f64> = 2.5..18.0;
/// Meters of unclear track, e.g., at a crossover, between two stretches with
/// one direction.
const UNCLEAR: f64 = 500.0;

/// Meters left of a point on a track to a segment of the line's other track.
/// Leaves out the track's continuation, which lies ahead or behind.
pub fn beside(p: DVec2, dir: DVec2, a: DVec2, b: DVec2) -> Option<f64> {
    let (d, t) = geom::seg_dist(p, a, b);
    let to = a.lerp(b, t) - p;
    let square = to.dot(dir).abs() < 0.3 * d;
    (APART.contains(&d) && square).then(|| to.dot(geom::left(dir)))
}

/// Which way trains usually run on an edge, judging by which side the line's
/// other track is on, since trains keep to the right.
fn side_of_pair(rails: &Rails, index: &SegIndex, e: &Rail) -> i8 {
    let cum = geom::cumulative(&e.pts);
    let total = cum[cum.len() - 1];
    let n = (total / 20.0).ceil().max(2.0) as usize;
    let (mut left, mut right) = (0, 0);
    for k in 0..n {
        let (p, dir) = geom::point_at(&e.pts, &cum, total * (k as f64 + 0.5) / n as f64);
        let nearest = index
            .locate(geom::around(p, APART.end))
            .filter(|h| {
                let o = &rails.edges[h.id as usize];
                let same = o.name == e.name || o.name.is_none() || e.name.is_none();
                let along = (h.b - h.a).normalize_or_zero().dot(dir).abs() > 0.97;
                o.attr.kind == e.attr.kind && same && along
            })
            .filter_map(|h| beside(p, dir, h.a, h.b))
            .min_by(|a, b| a.abs().total_cmp(&b.abs()));
        match nearest {
            Some(side) if side > 0.0 => left += 1,
            Some(_) => right += 1,
            None => {}
        }
    }
    match () {
        _ if left * 2 > n && left > 4 * right => 1,
        _ if right * 2 > n && right > 4 * left => -1,
        _ => 0,
    }
}

/// Rounds the corners of light rail, which the map draws with few points, and
/// moves the nodes along.
pub fn ease(rails: &mut Rails, strands: &[Strand]) {
    let light: Vec<&Strand> = strands
        .iter()
        .filter(|s| {
            s.iter()
                .any(|&(e, _)| rails.edges[e as usize].attr.kind == RailKind::LightRail)
        })
        .collect();
    let far_end = |&(e, forward): &(u32, bool)| {
        let a = &rails.edges[e as usize].attr;
        (if forward { a.to } else { a.from }).ix()
    };
    // Tracks which cross stay where they are, to meet in one point.
    let mut passing = vec![0; rails.nodes.len()];
    for s in &light {
        for l in &s[..s.len() - 1] {
            passing[far_end(l)] += 1;
        }
    }
    let line = |s: &Strand, moved: &HashMap<usize, DVec2>| {
        let mut pts: Vec<DVec2> = Vec::new();
        let mut joints = vec![0];
        let mut pinned = vec![0];
        for l in s {
            let p = &rails.edges[l.0 as usize].pts;
            let p: Vec<DVec2> = if l.1 {
                p.clone()
            } else {
                p.iter().rev().copied().collect()
            };
            pts.extend(&dense(&p)[usize::from(!pts.is_empty())..]);
            joints.push(pts.len() - 1);
            if passing[far_end(l)] > 1 {
                pinned.push(pts.len() - 1);
            }
        }
        let last = pts.len() - 1;
        pinned.push(last);
        let (e, forward) = s[0];
        for (i, node) in [
            (0, far_end(&(e, !forward))),
            (last, far_end(&s[s.len() - 1])),
        ] {
            if let Some(&p) = moved.get(&node) {
                pts[i] = p;
            }
        }
        (rounded(&pts, &pinned), joints)
    };
    let mut lines: Vec<_> = light.par_iter().map(|s| line(s, &HashMap::new())).collect();
    let mut moved = HashMap::new();
    for (s, (pts, joints)) in light.iter().zip(&lines) {
        for (l, &j) in s[..s.len() - 1].iter().zip(&joints[1..]) {
            moved.insert(far_end(l), pts[j]);
        }
    }
    // Branches follow the switches.
    lines = light.par_iter().map(|s| line(s, &moved)).collect();
    for (s, (pts, joints)) in light.iter().zip(lines) {
        for (&(e, forward), j) in s.iter().zip(joints.windows(2)) {
            let mut p = pts[j[0]..=j[1]].to_vec();
            if !forward {
                p.reverse();
            }
            rails.edges[e as usize].pts = p;
        }
    }
    for (n, p) in moved {
        rails.nodes[n].p = p;
    }
}

/// Adds points, at most a meter apart.
fn dense(p: &[DVec2]) -> Vec<DVec2> {
    let mut out = vec![p[0]];
    for w in p.windows(2) {
        let n = w[0].distance(w[1]).ceil().max(1.0) as usize;
        out.extend((1..=n).map(|k| w[0].lerp(w[1], k as f64 / n as f64)));
    }
    out
}

/// Evens the bends of a line out, except at the points `pinned`.
fn rounded(p: &[DVec2], pinned: &[usize]) -> Vec<DVec2> {
    /// Meters over which a corner spreads each way.
    const SPREAD: f64 = 4.0;
    let s = geom::cumulative(p);
    let mut weight: Vec<f64> = (0..p.len())
        .map(|i| (s[(i + 1).min(p.len() - 1)] - s[i.saturating_sub(1)]) / 2.0)
        .collect();
    for &i in pinned {
        weight[i] = 1e6;
    }
    let stiff = vec![SPREAD.powi(4); p.len()];
    let [x, y] = [|p: &DVec2| p.x, |p: &DVec2| p.y].map(|f| {
        let t: Vec<f64> = p.iter().map(f).collect();
        geom::smooth(&s, &t, &weight, &stiff)
    });
    x.into_iter()
        .zip(y)
        .map(|(x, y)| DVec2::new(x, y))
        .collect()
}

/// Sets the usual direction of untagged double track.
pub fn directions(rails: &mut Rails, strands: &[Strand]) {
    let main = |e: &Rail| !e.service && !e.attr.yard && e.attr.kind != RailKind::Freight;
    let index = geom::index(
        rails
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| main(e))
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let mut found: Vec<i8> = rails
        .edges
        .par_iter()
        .map(|e| {
            if e.direction != 0 || !main(e) {
                e.direction
            } else {
                side_of_pair(rails, &index, e)
            }
        })
        .collect();
    for s in strands {
        // Direction along the strand of the last edge that has one, and the
        // edges since then.
        let mut last = 0;
        let mut since: Vec<(u32, i8)> = Vec::new();
        let mut gap = 0.0;
        for &(e, forward) in s {
            let way = if forward { 1 } else { -1 };
            let d = found[e as usize] * way;
            if d == 0 {
                since.push((e, way));
                gap += geom::length(&rails.edges[e as usize].pts);
                continue;
            }
            if d == last && gap < UNCLEAR {
                for &(e, way) in &since {
                    if main(&rails.edges[e as usize]) {
                        found[e as usize] = d * way;
                    }
                }
            }
            last = d;
            since.clear();
            gap = 0.0;
        }
    }
    for (e, d) in rails.edges.iter_mut().zip(found) {
        e.direction = d;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_track_ahead_is_not_the_other_track() {
        let (p, east) = (DVec2::ZERO, DVec2::X);
        let ahead = beside(p, east, DVec2::new(4.0, 0.0), DVec2::new(14.0, 0.5));
        assert_eq!(ahead, None);
        let north = beside(p, east, DVec2::new(20.0, 5.0), DVec2::new(-20.0, 5.0));
        assert_eq!(north, Some(5.0));
    }

    #[test]
    fn a_corner_of_track_becomes_a_curve_nearby() {
        let turn = DVec2::from_angle(0.32);
        let line = dense(&[DVec2::X * -40.0, DVec2::ZERO, turn * 40.0]);
        let new = rounded(&line, &[0, line.len() - 1]);
        for (p, q) in line.iter().zip(&new) {
            assert!(p.distance(*q) < 0.5);
        }
        for w in new.windows(3) {
            let radius = 1.0 / (w[1] - w[0]).angle_to(w[2] - w[1]).abs();
            assert!(radius > 25.0, "{radius}");
        }
        assert!(new[0].distance(line[0]) < 0.001);
    }
}
