//! Compiles downloaded sources into packs.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::network::*;
use rtd_core::pack;
use rtd_core::world::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::info;

use crate::dem::{self, Raster};
use crate::gtfs::{Feed, RawShape};
use crate::matching::{Leg, MatchEdge, Matcher, Params};
use crate::osm::{Bounds, Osm};
use crate::rails::{self, Rails};
use crate::roads::{self, Mask, Roads, RoadsExt};
use crate::vertical::{self, Line};
use crate::{geom, layers, paths, ridership, strands, tiles};

/// Bump when a cached intermediate changes shape or meaning.
const CACHE_VERSION: u32 = 1;

pub struct Options {
    pub bbox: Option<Bounds>,
    pub tiles: bool,
}

struct Timer(Instant);
impl Timer {
    fn lap(&mut self, what: &str) {
        info!("{what}: {:.1} s", self.0.elapsed().as_secs_f64());
        self.0 = Instant::now();
    }
}

/// Loads `name` from the cache, or builds and stores it.  `key` identifies the
/// inputs.
fn cached<T: Serialize + DeserializeOwned>(
    data: &Path,
    name: &str,
    key: &str,
    build: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let path = data.join("cache").join(name);
    let stamp = path.with_extension("key");
    let key = format!("{CACHE_VERSION} {key}");
    if fs::read_to_string(&stamp).is_ok_and(|k| k == key)
        && let Ok(raw) = fs::read(&path)
        && let Ok(v) = postcard::from_bytes(&raw)
    {
        return Ok(v);
    }
    let v = build()?;
    fs::create_dir_all(data.join("cache"))?;
    let _ = fs::remove_file(&stamp);
    fs::write(&path, postcard::to_stdvec(&v)?)?;
    fs::write(&stamp, key)?;
    Ok(v)
}

fn fingerprint(p: &Path) -> Result<String> {
    let m = fs::metadata(p)
        .with_context(|| format!("{} is missing; run `rtd-data fetch`", p.display()))?;
    let t = m.modified()?.duration_since(std::time::UNIX_EPOCH)?;
    Ok(format!("{}:{}", m.len(), t.as_secs()))
}

fn mask_around(shapes: &[RawShape], radius: f64, bbox: Option<Bounds>) -> Mask {
    let mut cells: HashSet<(i32, i32)> = HashSet::new();
    const CELL: f64 = 64.0;
    for s in shapes {
        for w in s.points.windows(2) {
            let n = (w[0].distance(w[1]) / CELL).ceil().max(1.0) as usize;
            for k in 0..=n {
                let p = (w[0].lerp(w[1], k as f64 / n as f64) / CELL).floor();
                cells.insert((p.x as i32, p.y as i32));
            }
        }
    }
    let r = (radius / TILE_SIZE).ceil() as i32;
    let mut out = Mask::new();
    for (x, y) in cells {
        let p = DVec2::new(x as f64 + 0.5, y as f64 + 0.5) * CELL;
        let t = TileId::containing(p);
        for dy in -r..=r {
            for dx in -r..=r {
                let id = TileId {
                    x: t.x + dx,
                    y: t.y + dy,
                };
                let o = id.origin();
                let near = p.clamp(o, o + TILE_SIZE);
                if near.distance(p) <= radius
                    && bbox.is_none_or(|(a, b)| (o + TILE_SIZE).cmpgt(a).all() && o.cmplt(b).all())
                {
                    out.insert(id);
                }
            }
        }
    }
    out
}

fn edge_rank(c: RoadClass, link: bool) -> u8 {
    use RoadClass::*;
    match c {
        Motorway if !link => 0,
        Motorway => 3,
        Trunk => 4,
        Primary => 5,
        Secondary => 6,
        Tertiary => 7,
        Residential | Busway => 8,
        Service | Alley => 9,
        ParkingAisle => 10,
        Pedestrian | Cycleway => 11,
        Footway => 12,
    }
}
const RAIL_RANK: u8 = 2;
const STREET_RAIL_RANK: u8 = 13;

/// Smooths alignments in place, and returns the strands.
fn align(
    nodes: usize,
    ends: Vec<strands::End>,
    pts: &mut [Vec<DVec2>],
    max_turn: f64,
    curved: impl Fn(u32) -> bool + Sync,
    step: f64,
) -> Vec<strands::Strand> {
    let list = {
        let refs: Vec<&[DVec2]> = pts.iter().map(|p| &p[..]).collect();
        strands::build(nodes, &ends, &refs, max_turn)
    };
    let new: Vec<Vec<(u32, Vec<DVec2>)>> = list
        .par_iter()
        .map(|s| {
            if curved(s[0].0) {
                strands::curve(s, pts, step)
            } else {
                s.iter()
                    .map(|&(e, _)| {
                        let p = &pts[e as usize];
                        let mut v = vec![p[0]];
                        for w in p.windows(2) {
                            let n = (w[0].distance(w[1]) / step).ceil().max(1.0) as usize;
                            v.extend((1..=n).map(|k| w[0].lerp(w[1], k as f64 / n as f64)));
                        }
                        (e, v)
                    })
                    .collect()
            }
        })
        .collect();
    for (e, p) in new.into_iter().flatten() {
        pts[e as usize] = p;
    }
    list
}

/// Marks light rail laid in a street, and ties each sample to the pavement.
fn street_running(
    roads: &Roads,
    rails: &mut Rails,
    first: u32,
) -> HashMap<(u32, u32), (u32, u32, f64)> {
    let index = geom::index(
        roads
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                (e.attr.class.street() || e.attr.class == RoadClass::Busway)
                    && !e.attr.bridge
                    && !e.attr.tunnel
            })
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let mut out = HashMap::new();
    for (i, r) in rails.edges.iter_mut().enumerate() {
        if r.attr.kind != RailKind::LightRail || r.attr.bridge || r.attr.tunnel {
            continue;
        }
        let hits: Vec<Option<(u32, u32, f64)>> = r
            .pts
            .iter()
            .enumerate()
            .map(|(k, &p)| {
                let d = (r.pts[(k + 1).min(r.pts.len() - 1)] - r.pts[k.saturating_sub(1)])
                    .normalize_or_zero();
                index
                    .locate(geom::around(p, 14.0))
                    .filter_map(|s| {
                        let (dist, t) = geom::seg_dist(p, s.a, s.b);
                        let half = roads.edges[s.id as usize].attr.width() as f64 / 2.0;
                        let along = (s.b - s.a).normalize_or_zero().dot(d).abs() > 0.94;
                        (along && dist < half + 2.5).then_some((dist, (s.id, s.i, t)))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|h| h.1)
            })
            .collect();
        let n = hits.iter().flatten().count();
        if n * 10 < r.pts.len() * 6 {
            continue;
        }
        r.attr.in_street = true;
        for (k, h) in hits.into_iter().enumerate() {
            if let Some(h) = h {
                out.insert((first + i as u32, k as u32), h);
            }
        }
    }
    out
}

fn profiles(dem: &Raster, roads: &mut Roads, rails: &mut Rails) {
    // Roads and rails share a node where they cross at grade.
    let road_nodes = roads.nodes.len() as u32;
    let by_osm: HashMap<u32, u32> = roads
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.osm, i as u32))
        .collect();
    let mut nodes = road_nodes;
    let rail_node: Vec<u32> = rails
        .nodes
        .iter()
        .map(|n| {
            by_osm.get(&n.osm).copied().unwrap_or_else(|| {
                nodes += 1;
                nodes - 1
            })
        })
        .collect();

    let ends = roads
        .edges
        .iter()
        .map(|e| strands::End {
            from: e.attr.from.0,
            to: e.attr.to.0,
            group: u8::from(!e.attr.class.drivable()),
            rank: edge_rank(e.attr.class, e.attr.link),
            name: e.attr.name,
        })
        .collect();
    let mut pts: Vec<_> = roads
        .edges
        .iter_mut()
        .map(|e| std::mem::take(&mut e.pts))
        .collect();
    let drivable: Vec<bool> = roads
        .edges
        .iter()
        .map(|e| e.attr.class.drivable())
        .collect();
    let mut all = align(
        roads.nodes.len(),
        ends,
        &mut pts,
        0.8,
        |e| drivable[e as usize],
        8.0,
    );
    for (e, p) in roads.edges.iter_mut().zip(pts) {
        e.pts = p;
    }
    let ends = rails
        .edges
        .iter()
        .map(|e| strands::End {
            from: e.attr.from.0,
            to: e.attr.to.0,
            group: 0,
            rank: u8::from(e.service),
            name: None,
        })
        .collect();
    let mut pts: Vec<_> = rails
        .edges
        .iter_mut()
        .map(|e| std::mem::take(&mut e.pts))
        .collect();
    let first = roads.edges.len() as u32;
    let rail_strands = align(rails.nodes.len(), ends, &mut pts, 0.4, |_| true, 6.0);
    for (e, p) in rails.edges.iter_mut().zip(pts) {
        e.pts = p;
    }
    all.extend(rail_strands.into_iter().map(|s| {
        s.into_iter()
            .map(|(e, f)| (e + first, f))
            .collect::<Vec<_>>()
    }));
    tracing::debug!("aligned");
    let follow = street_running(roads, rails, first);

    use RoadClass::*;
    let mut lines: Vec<Line> = roads
        .edges
        .iter_mut()
        .map(|e| {
            let a = &e.attr;
            Line {
                from: a.from.0,
                to: a.to.0,
                pts: std::mem::take(&mut e.pts),
                z: vec![],
                rank: edge_rank(a.class, a.link),
                stiffness: match (a.class, a.link) {
                    (Motorway, false) => 70.0,
                    (_, true) => 35.0,
                    (Trunk, _) => 50.0,
                    (Primary, _) => 40.0,
                    (Secondary, _) => 35.0,
                    (Tertiary, _) => 28.0,
                    (Residential, _) => 20.0,
                    (Busway, _) => 16.0,
                    (Service | Alley, _) => 12.0,
                    (ParkingAisle, _) => 10.0,
                    _ => 6.0,
                },
                max_grade: match a.class {
                    Motorway | Trunk => 0.065,
                    Primary | Secondary => 0.08,
                    Tertiary | Busway => 0.09,
                    Residential => 0.11,
                    Service | Alley | ParkingAisle => 0.13,
                    _ => 0.25,
                },
                bridge: a.bridge,
                tunnel: a.tunnel,
                layer: a.layer,
                headroom: if a.class.drivable() { 6.3 } else { 3.5 },
            }
        })
        .collect();
    lines.extend(rails.edges.iter_mut().map(|e| {
        let a = &e.attr;
        Line {
            from: rail_node[a.from.ix()],
            to: rail_node[a.to.ix()],
            pts: std::mem::take(&mut e.pts),
            z: vec![],
            rank: if a.in_street {
                STREET_RAIL_RANK
            } else {
                RAIL_RANK
            },
            stiffness: match a.kind {
                RailKind::LightRail if a.in_street => 20.0,
                RailKind::LightRail => 45.0,
                _ => 70.0,
            },
            max_grade: match a.kind {
                RailKind::LightRail => 0.06,
                RailKind::CommuterRail => 0.04,
                RailKind::Freight => 0.025,
            },
            bridge: a.bridge,
            tunnel: a.tunnel,
            layer: e.layer,
            headroom: match a.kind {
                RailKind::LightRail => 6.8,
                _ => 8.2,
            },
        }
    }));
    let report = vertical::solve(dem, &mut lines, &all, nodes as usize, &follow);
    info!(
        "{} grade-separated crossings, {} short of clearance, {} steep edges",
        report.crossings,
        report.short.len(),
        report.steep
    );
    let mut short = report.short;
    short.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (p, gap) in short.iter().take(8) {
        let (lat, lon) = geo::unproject(*p);
        info!("  {gap:.1} m short at {lat:.5},{lon:.5}");
    }
    let rail_lines = lines.split_off(first as usize);
    for (e, l) in roads.edges.iter_mut().zip(lines) {
        roads.nodes[l.from as usize].z = l.z[0];
        roads.nodes[l.to as usize].z = l.z[l.z.len() - 1];
        (e.pts, e.z) = (l.pts, l.z);
    }
    for (e, l) in rails.edges.iter_mut().zip(rail_lines) {
        rails.nodes[e.attr.from.ix()].z = l.z[0];
        rails.nodes[e.attr.to.ix()].z = l.z[l.z.len() - 1];
        (e.pts, e.z) = (l.pts, l.z);
    }
}

fn road_matcher(roads: &Roads) -> Matcher {
    use RoadClass::*;
    let edges = roads
        .edges
        .iter()
        .map(|e| {
            let a = &e.attr;
            let base = match a.class {
                c if !c.drivable() => f64::INFINITY,
                Service => 1.6,
                Alley => 3.0,
                ParkingAisle => 3.0,
                _ => 1.0,
            };
            let open = |f: bool| {
                a.lanes
                    .iter()
                    .any(|l| l.forward == f && l.kind != LaneKind::Parking)
            };
            let one = |f| base * if open(f) { 1.0 } else { 8.0 };
            MatchEdge {
                from: a.from.0,
                to: a.to.0,
                pts: e.pts.clone(),
                cum: geom::cumulative(&e.pts),
                cost: [one(true), one(false)],
            }
        })
        .collect();
    Matcher::new(
        edges,
        roads.nodes.len(),
        Params {
            radius: 40.0,
            sigma: 7.0,
            shift: 0.0,
            min_turn_cos: -0.96,
        },
    )
}

fn rail_matcher(rails: &Rails, mode: Mode) -> Matcher {
    let edges = rails
        .edges
        .iter()
        .map(|e| {
            let fits = match mode {
                Mode::LightRail => e.attr.kind == RailKind::LightRail,
                _ => e.attr.kind != RailKind::LightRail,
            };
            let base = match (fits, e.attr.kind) {
                (false, _) => f64::INFINITY,
                (_, RailKind::Freight) => 5.0,
                _ if e.attr.yard => 4.0,
                _ if e.service => 2.0,
                _ => 1.0,
            };
            let way = |d: i8| base * if e.direction == -d { 3.0 } else { 1.0 };
            MatchEdge {
                from: e.attr.from.0,
                to: e.attr.to.0,
                pts: e.pts.clone(),
                cum: geom::cumulative(&e.pts),
                cost: [way(1), way(-1)],
            }
        })
        .collect();
    Matcher::new(
        edges,
        rails.nodes.len(),
        Params {
            radius: 40.0,
            sigma: 6.0,
            shift: 1.2,
            min_turn_cos: 0.7,
        },
    )
}

#[derive(Default, Clone)]
struct Quality {
    length: f64,
    off: f64,
    wrong_way: f64,
    deviation: f64,
    worst: f64,
    worst_at: DVec2,
    stop_gap: f64,
    stops: f64,
}

fn quality(m: &Matcher, legs: &[Leg], shape: &[DVec2], path: &[DVec2]) -> Quality {
    let mut q = Quality {
        length: geom::length(shape),
        ..Default::default()
    };
    for l in legs {
        match l.arc {
            None => q.off += l.end - l.start,
            Some(a) if m.edges[a as usize / 2].cost[a as usize & 1] >= 8.0 => {
                q.wrong_way += l.end - l.start;
            }
            _ => {}
        }
    }
    let index = geom::index(std::iter::once((0, path)));
    let cum = geom::cumulative(shape);
    let n = (q.length / 25.0).ceil().max(1.0) as usize;
    for i in 0..=n {
        let p = geom::point_at(shape, &cum, q.length * i as f64 / n as f64).0;
        let mut r = 30.0;
        let d = loop {
            let d = index
                .locate(geom::around(p, r))
                .map(|s| geom::seg_dist(p, s.a, s.b).0)
                .fold(f64::MAX, f64::min);
            if d <= r || r > 5000.0 {
                break d.min(5000.0);
            }
            r *= 3.0;
        };
        q.deviation += d / (n + 1) as f64;
        if d > q.worst {
            (q.worst, q.worst_at) = (d, p);
        }
    }
    q
}

fn f3(p: DVec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

fn shape_paths(
    data: &Path,
    feed: &mut Feed,
    roads: &Roads,
    rails: &Rails,
    dem: &Raster,
) -> Result<Vec<Vec<DVec2>>> {
    let bus = road_matcher(roads);
    let light = rail_matcher(rails, Mode::LightRail);
    let commuter = rail_matcher(rails, Mode::CommuterRail);
    // Patterns on each shape, with their stops and schedule hints.
    let mut on_shape: Vec<Vec<usize>> = vec![vec![]; feed.shapes.len()];
    for (i, p) in feed.network.patterns.iter().enumerate() {
        on_shape[p.shape.ix()].push(i);
    }
    let stops_of = |p: usize| -> Vec<(DVec2, f64)> {
        let pat = &feed.network.patterns[p];
        let raw = &feed.shapes[pat.shape.ix()];
        let total = raw.traveled.last().copied().unwrap_or(0.0).max(1.0);
        pat.stops
            .iter()
            .zip(&feed.traveled[p])
            .map(|(s, t)| (feed.stop_pos[s.stop.ix()], t / total))
            .collect()
    };
    struct Out {
        shape: Shape,
        flat: Vec<DVec2>,
        stops: Vec<(usize, Vec<f64>)>,
        quality: Quality,
    }
    let done: Vec<Out> = feed
        .shapes
        .par_iter()
        .enumerate()
        .map(|(i, raw)| {
            let patterns: Vec<Vec<(DVec2, f64)>> =
                on_shape[i].iter().map(|&p| stops_of(p)).collect();
            let m = match raw.mode {
                Mode::Bus => &bus,
                Mode::LightRail => &light,
                Mode::CommuterRail => &commuter,
            };
            let mut legs = m.matches(&raw.points);
            if legs.is_empty() {
                legs = vec![Leg {
                    arc: None,
                    start: 0.0,
                    end: geom::length(&raw.points),
                }];
            }
            let path = if raw.mode == Mode::Bus {
                paths::bus_path(m, roads, &legs, &raw.points, dem, &patterns)
            } else {
                let z = |e: usize| rails.edges[e].z.clone();
                paths::rail_path(m, &z, &legs, &raw.points, dem)
            };
            let flat: Vec<DVec2> = path.pts.iter().map(|p| p.truncate()).collect();
            let mut q = quality(m, &legs, &raw.points, &flat);
            let stops: Vec<(usize, Vec<f64>)> = on_shape[i]
                .iter()
                .zip(&patterns)
                .map(|(&p, s)| (p, paths::locate(&flat, &path.dist, s)))
                .collect();
            for ((_, at), want) in stops.iter().zip(&patterns) {
                for (s, w) in at.iter().zip(want) {
                    q.stop_gap += geom::point_at(&flat, &path.dist, *s).0.distance(w.0);
                    q.stops += 1.0;
                }
            }
            Out {
                shape: Shape {
                    id: raw.id.clone(),
                    path: path.pts.iter().map(|p| f3(*p)).collect(),
                    dist: path.dist.iter().map(|d| *d as f32).collect(),
                    legs: path
                        .legs
                        .iter()
                        .map(|&(k, a, b)| PathLeg {
                            edge: legs[k].arc.map(|a| a / 2),
                            forward: legs[k].arc.is_none_or(|a| a & 1 == 0),
                            start: a as f32,
                            end: b as f32,
                        })
                        .collect(),
                },
                flat,
                stops,
                quality: q,
            }
        })
        .collect();

    let mut flats = Vec::new();
    let mut quality = Vec::new();
    for o in done {
        for (p, at) in o.stops {
            for (s, d) in feed.network.patterns[p].stops.iter_mut().zip(at) {
                s.dist = d as f32;
            }
        }
        feed.network.shapes.push(o.shape);
        flats.push(o.flat);
        quality.push(o.quality);
    }
    report(data, feed, &quality)?;
    Ok(flats)
}

fn report(data: &Path, feed: &Feed, quality: &[Quality]) -> Result<()> {
    let net = &feed.network;
    let mut by_route: Vec<HashSet<usize>> = vec![HashSet::new(); net.routes.len()];
    for p in &net.patterns {
        by_route[p.route.ix()].insert(p.shape.ix());
    }
    let mut lines = Vec::new();
    for (r, shapes) in net.routes.iter().zip(&by_route) {
        if shapes.is_empty() {
            continue;
        }
        let mut t = Quality::default();
        for &s in shapes {
            let q = &quality[s];
            t.length += q.length;
            t.off += q.off;
            t.wrong_way += q.wrong_way;
            t.deviation += q.deviation * q.length;
            t.stop_gap += q.stop_gap;
            t.stops += q.stops;
            if q.worst > t.worst {
                (t.worst, t.worst_at) = (q.worst, q.worst_at);
            }
        }
        lines.push((r, t));
    }
    lines.sort_by(|a, b| (b.1.off / b.1.length).total_cmp(&(a.1.off / a.1.length)));
    let mut text = String::from(
        "route\tkm\toff_graph_pct\twrong_way_m\tmean_deviation_m\tworst_m\tworst_at\tstop_gap_m\n",
    );
    for (r, q) in &lines {
        let (lat, lon) = geo::unproject(q.worst_at);
        text += &format!(
            "{}\t{:.0}\t{:.2}\t{:.0}\t{:.1}\t{:.0}\t{lat:.5},{lon:.5}\t{:.1}\n",
            r.short_name,
            q.length / 1000.0,
            100.0 * q.off / q.length,
            q.wrong_way,
            q.deviation / q.length,
            q.worst,
            q.stop_gap / q.stops.max(1.0)
        );
    }
    fs::create_dir_all(data.join("cache"))?;
    fs::write(data.join("cache/match-report.tsv"), text)?;
    for mode in [Mode::Bus, Mode::LightRail, Mode::CommuterRail] {
        let mine: Vec<&Quality> = feed
            .shapes
            .iter()
            .zip(quality)
            .filter(|(s, _)| s.mode == mode)
            .map(|(_, q)| q)
            .collect();
        let sum = |f: &dyn Fn(&Quality) -> f64| mine.iter().map(|q| f(q)).sum::<f64>();
        let km = sum(&|q| q.length);
        info!(
            "{mode:?}: {} shapes, {:.2}% matched, {:.1} m mean deviation, {:.2}% wrong way, \
             {:.1} m from stops",
            mine.len(),
            100.0 * (1.0 - sum(&|q| q.off) / km),
            sum(&|q| q.deviation * q.length) / km,
            100.0 * sum(&|q| q.wrong_way) / km,
            sum(&|q| q.stop_gap) / sum(&|q| q.stops)
        );
    }
    Ok(())
}

fn simplified(pts: &[DVec2], z: &[f64]) -> Vec<[f32; 3]> {
    let full: Vec<DVec3> = pts.iter().zip(z).map(|(p, z)| p.extend(*z)).collect();
    geom::simplify(&full, 0.04, 0.04, 60.0)
        .into_iter()
        .map(|i| f3(full[i]))
        .collect()
}

fn pack_roads(roads: &Roads) -> RoadGraph {
    RoadGraph {
        nodes: roads
            .nodes
            .iter()
            .map(|n| RoadNode {
                pos: f3(n.p.extend(n.z)),
                control: n.control,
                junction: n.junction,
                crosswalk: n.crosswalk,
                edges: n.edges.iter().map(|&e| EdgeIx(e)).collect(),
            })
            .collect(),
        edges: roads
            .edges
            .par_iter()
            .map(|e| RoadEdge {
                points: simplified(&e.pts, &e.z),
                ..e.attr.clone()
            })
            .collect(),
        names: roads.names.clone(),
        junctions: roads
            .junctions
            .iter()
            .map(|j| {
                let z = j.nodes.iter().map(|n| roads.nodes[n.ix()].z).sum::<f64>();
                Junction {
                    center: [j.center[0], j.center[1], (z / j.nodes.len() as f64) as f32],
                    ..j.clone()
                }
            })
            .collect(),
    }
}

fn pack_rails(rails: &Rails) -> RailGraph {
    RailGraph {
        nodes: rails
            .nodes
            .iter()
            .map(|n| RailNode {
                pos: f3(n.p.extend(n.z)),
                edges: n.edges.iter().map(|&e| RailEdgeIx(e)).collect(),
            })
            .collect(),
        edges: rails
            .edges
            .iter()
            .map(|e| RailEdge {
                points: simplified(&e.pts, &e.z),
                ..e.attr.clone()
            })
            .collect(),
    }
}

/// Marks bus lanes that the city lists, but OpenStreetMap lacks.
fn city_bus_lanes(roads: &mut Roads, lanes: &[layers::Feature]) {
    let lines: Vec<&[DVec2]> = lanes
        .iter()
        .filter(|f| f.text("LANE_TYPE") != "Transit Way")
        .flat_map(|f| f.parts.iter().map(|p| &p[..]))
        .collect();
    let index = geom::index(lines.iter().enumerate().map(|(i, l)| (i as u32, *l)));
    let mut added = 0;
    for e in &mut roads.edges {
        let a = &mut e.attr;
        if a.class > RoadClass::Residential
            || a.link
            || a.lanes.iter().any(|l| l.kind == LaneKind::Bus)
        {
            continue;
        }
        let cum = geom::cumulative(&e.pts);
        let (mid, dir) = geom::point_at(&e.pts, &cum, cum[cum.len() - 1] / 2.0);
        let forward = [true, false].into_iter().find(|f| {
            let d = if *f { dir } else { -dir };
            index.locate(geom::around(mid, 14.0)).any(|s| {
                geom::seg_dist(mid, s.a, s.b).0 < 14.0
                    && (s.b - s.a).normalize_or_zero().dot(d) > 0.9
            })
        });
        let Some(forward) = forward else {
            continue;
        };
        let mine: Vec<usize> = (0..a.lanes.len())
            .filter(|&i| a.lanes[i].forward == forward && a.lanes[i].kind == LaneKind::Drive)
            .collect();
        if mine.len() >= 2 {
            let i = if forward {
                mine[mine.len() - 1]
            } else {
                mine[0]
            };
            a.lanes[i].kind = LaneKind::Bus;
            added += 1;
        }
    }
    info!("{added} edges gained a bus lane from Denver's inventory");
}

pub fn build(data: &Path, opt: &Options) -> Result<()> {
    let mut t = Timer(Instant::now());
    let sources = data.join("sources");
    let gtfs = sources.join("google_transit.zip");
    let pbf = sources.join("colorado-latest.osm.pbf");
    let key = fingerprint(&gtfs)?;
    let mut feed: Feed = cached(data, "feed.bin", &key, || Feed::read(&gtfs))?;
    t.lap("GTFS");

    let points = || feed.shapes.iter().flat_map(|s| s.points.iter().copied());
    let pad = 4096.0;
    let snap = |p: DVec2| (p / TILE_SIZE).floor() * TILE_SIZE;
    let bounds = (
        snap(points().reduce(DVec2::min).context("no shapes")? - pad),
        snap(points().reduce(DVec2::max).context("no shapes")? + pad),
    );
    let mask = mask_around(&feed.shapes, 1500.0, opt.bbox);
    let near = mask_around(&feed.shapes, 500.0, opt.bbox);
    let key = format!("{} {} {}", fingerprint(&pbf)?, bounds.0, bounds.1);
    let (osm, dem) = rayon::join(
        || cached(data, "osm.bin", &key, || Osm::extract(&pbf, bounds)),
        || {
            let key = format!("{} {}", bounds.0, bounds.1);
            cached(data, "dem.bin", &key, || {
                Raster::district(&sources, bounds, TILE_SIZE / TERRAIN_CELLS as f64)
            })
        },
    );
    let (osm, dem): (Osm, Raster) = (osm?, dem?);
    t.lap("OpenStreetMap and elevation");

    let signals: Vec<DVec2> = layers::read(&sources, "denver-signals")?
        .iter()
        .filter(|f| matches!(f.text("SIGNAL_STATUS"), "" | "IN USE"))
        .map(|f| f.parts[0][0])
        .collect();
    let mut roads = roads::build(&osm, &mask, &near, &signals);
    city_bus_lanes(&mut roads, &layers::read(&sources, "denver-transit-lanes")?);
    let road_nodes = roads
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.osm, i as u32))
        .collect();
    let mut rails = rails::build(&osm, &mask, &road_nodes);
    info!(
        "{} road edges, {} junctions, {} rail edges, {} tiles",
        roads.edges.len(),
        roads.junctions.len(),
        rails.edges.len(),
        mask.len()
    );
    t.lap("graphs");
    profiles(&dem, &mut roads, &mut rails);
    t.lap("vertical profiles");

    if let Some((a, b)) = opt.bbox {
        clip_shapes(&mut feed, a, b);
    }
    let flats = shape_paths(data, &mut feed, &roads, &rails, &dem)?;
    t.lap("map matching");

    let pack_dir = data.join("pack");
    let grader = tiles::Grader::new(&dem, &roads, &rails);
    grader.drape_footways(&mut roads, &mask);
    let grader = tiles::Grader::new(&dem, &roads, &rails);
    let served = tiles::place_stops(&mut feed, &flats, &grader);
    pack::save(&pack_dir.join("network.bin"), &feed.network)?;
    let (riders, text) = ridership::build(&feed.network)?;
    pack::save(&pack_dir.join("ridership.bin"), &riders)?;
    info!("ridership:\n{text}");
    let (a, b) = rayon::join(
        || pack::save(&pack_dir.join("roads.bin"), &pack_roads(&roads)),
        || pack::save(&pack_dir.join("rails.bin"), &pack_rails(&rails)),
    );
    a?;
    b?;
    t.lap("network, road, and rail packs");

    if opt.tiles {
        tiles::build(
            &tiles::Inputs {
                sources: &sources,
                pack_dir: &pack_dir,
                osm: &osm,
                roads: &roads,
                rails: &rails,
                feed: &feed,
                served: &served,
                mask: &mask,
                partial: opt.bbox.is_some(),
            },
            &grader,
        )?;
        t.lap("tiles");
    }
    let horizon: PathBuf = pack_dir.join("horizon.bin");
    if opt.bbox.is_none() && pack::load::<Horizon>(&horizon).is_err() {
        pack::save(&horizon, &dem::horizon(&sources)?)?;
        t.lap("horizon");
    }
    Ok(())
}

/// Keeps the part of each shape inside a `--bbox` build.
fn clip_shapes(feed: &mut Feed, a: DVec2, b: DVec2) {
    for s in &mut feed.shapes {
        let inside = |p: &DVec2| p.cmpge(a).all() && p.cmple(b).all();
        let runs: Vec<usize> = (0..s.points.len())
            .filter(|&i| inside(&s.points[i]))
            .collect();
        let (Some(&i), Some(&j)) = (runs.first(), runs.last()) else {
            continue;
        };
        if j > i {
            s.points = s.points[i..=j].to_vec();
            s.traveled = s.traveled[i..=j].to_vec();
        }
    }
}
