//! Compiles downloaded sources into packs.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use glam::{DVec2, DVec3, FloatExt};
use rayon::prelude::*;
use rtd_core::curbs::{Bay, measured};
use rtd_core::geo::{self, TILE_SIZE, TileId, project};
use rtd_core::network::*;
use rtd_core::pack;
use rtd_core::underpasses;
use rtd_core::world::*;
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::cut::depths;
use rtd_world::surface::paved::Paved;
use rtd_world::surface::ribbon::Drift;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::{info, warn};

use crate::dem::{self, Raster};
use crate::gtfs::{Feed, RawShape};
use crate::lidar::{Lidar, Roadbeds};
use crate::matching::{Leg, MatchEdge, Matcher, Params};
use crate::measured::Measured;
use crate::osm::{Bounds, Osm, Tags, Way};
use crate::rails::{self, Rail, Rails};
use crate::roads::{self, Mask, Roads, RoadsExt};
use crate::turns::{self, Bus, Done, Outcome};
use crate::vertical::{self, Line};
use crate::{
    abutments, apart, bends, boarding, busways, corners, curbing, ends, folds, geom, glide, ground,
    halls, hop, islands, lanes, layers, paths, pavement, paving, restored, ridership, shoulders, sidewalks,
    strands, tiles, traced, underpass, whole,
};

/// Bump when a cached intermediate changes shape or meaning.
const CACHE_VERSION: u32 = 1;
/// Bump when the schedule is read in another way.
const FEED_VERSION: u32 = 2;
/// Bump when the extract from OpenStreetMap changes.
const OSM_VERSION: u32 = 2;
/// Bump when code which builds the graphs or the profiles changes.
const GRAPH_VERSION: u32 = 87;

pub const REALIGNED: &str = include_str!("../../../assets/network/realigned-ways.toml");

pub struct Options {
    pub bbox: Option<Bounds>,
    pub tiles: bool,
    pub traces: Option<PathBuf>,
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
pub fn cached<T: Serialize + DeserializeOwned>(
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
    let _ = fs::remove_file(&stamp);
    pack::replace(&path, &postcard::to_stdvec(&v)?)?;
    pack::replace(&stamp, key.as_bytes())?;
    Ok(v)
}

pub fn fingerprint(p: &Path) -> Result<String> {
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

/// Order of the vertical solution: later lines meet earlier ones, so ramps
/// meet the roads they join.
fn edge_rank(c: RoadClass, link: bool) -> u8 {
    use RoadClass::*;
    match c {
        _ if link => vertical::RAMP,
        Motorway => 0,
        Trunk => 3,
        Primary => 4,
        Secondary => 5,
        Tertiary => 6,
        Residential | Busway => vertical::STREET,
        Service | Alley => 9,
        ParkingAisle => 10,
        Pedestrian | Cycleway => 11,
        Footway => 12,
    }
}
const RAIL_RANK: u8 = 2;
const STREET_RAIL_RANK: u8 = 13;
const STAIRS_RANK: u8 = 14;
/// Other paths meet the surveyed deck of a footbridge.
const DECK_RANK: u8 = 11;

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

/// Light rail in concrete outside the traffic lanes, too: from Colfax Avenue
/// at 7th Street around the downtown loop to 30th and Downing Streets.
const PAVED: &[&[(f64, f64)]] = &[
    &[
        (39.74038, -105.00680),
        (39.74025, -105.00280),
        (39.74046, -105.00086),
        (39.74132, -104.99953),
    ],
    &[
        (39.74297, -104.99821),
        (39.74367, -104.99734),
        (39.74405, -104.99536),
        (39.74855, -104.98962),
        (39.74854, -104.98923),
        (39.74745, -104.98772),
        (39.74748, -104.98735),
        (39.75767, -104.97416),
        (39.75826, -104.97355),
        (39.75935, -104.97352),
    ],
];

/// Tracks of the loop in the traffic lanes of 14th, California, and 19th
/// Streets.
const CALIFORNIA: &[(f64, f64)] = &[
    (39.74405, -104.99536),
    (39.74348, -104.99443),
    (39.74803, -104.98853),
    (39.74854, -104.98923),
];

/// Tracks of the R Line in Exposition and 2nd Avenues.
const AURORA: &[&[(f64, f64)]] = &[
    &[
        (39.70370, -104.82840),
        (39.70389, -104.82780),
        (39.70389, -104.81950),
        (39.70410, -104.81900),
    ],
    &[
        (39.71625, -104.81910),
        (39.71655, -104.81970),
        (39.71655, -104.82450),
    ],
];

fn along<'a>(p: DVec2, mut lines: impl Iterator<Item = &'a &'a [(f64, f64)]>) -> bool {
    lines.any(|l| {
        l.windows(2).any(|w| {
            let [a, b] = [w[0], w[1]].map(|(lat, lon)| geo::project(lat, lon));
            geom::seg_dist(p, a, b).0 < 20.0
        })
    })
}

/// Whether traffic lights, and not gates, stop the street for trains here.
pub fn ungated(p: DVec2) -> bool {
    along(p, PAVED.iter().chain([&CALIFORNIA]).chain(AURORA))
}

/// Crossovers between tracks in a street lie in the pavement, too.
fn pave_crossovers(rails: &mut Rails) {
    const LONGEST: f64 = 150.0;
    let mut street = vec![false; rails.nodes.len()];
    for r in rails.edges.iter().filter(|r| r.attr.in_street) {
        street[r.attr.from.ix()] = true;
        street[r.attr.to.ix()] = true;
    }
    for r in &mut rails.edges {
        let a = &r.attr;
        let between = street[a.from.ix()] && street[a.to.ix()];
        let short = geom::length(&r.pts) < LONGEST;
        r.attr.in_street |=
            a.kind == RailKind::LightRail && between && !a.bridge && !a.tunnel && short;
    }
}

fn paved(rail: &rails::Rail) -> bool {
    rail.attr.kind == RailKind::LightRail
        && !rail.attr.bridge
        && !rail.attr.tunnel
        && along(rail.pts[rail.pts.len() / 2], PAVED.iter())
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
    // Track beside a street is not in the street when a tunnel or a bridge
    // comes next.
    let mut leaves = vec![false; rails.nodes.len()];
    for e in rails
        .edges
        .iter()
        .filter(|e| e.attr.bridge || e.attr.tunnel)
    {
        leaves[e.attr.from.ix()] = true;
        leaves[e.attr.to.ix()] = true;
    }
    let tie = |r: &rails::Rail| -> Option<Vec<Option<(u32, u32, f64)>>> {
        if leaves[r.attr.from.ix()] || leaves[r.attr.to.ix()] {
            return None;
        }
        if r.attr.kind != RailKind::LightRail || r.attr.bridge || r.attr.tunnel {
            return None;
        }
        // Downtown tracks run in a lane beside the mapped traffic lanes.
        let beside = match r.attr.speed_limit {
            Some(v) if v < 14.0 => 6.0,
            Some(_) => -0.5,
            None => 2.5,
        };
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
                        (along && dist < half + beside).then_some((dist, (s.id, s.i, t)))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|h| h.1)
            })
            .collect();
        let n = hits.iter().flatten().count();
        (n * 10 >= r.pts.len() * 6).then_some(hits)
    };
    let ties: Vec<_> = rails.edges.par_iter().map(tie).collect();
    // Of two tracks at a station beside a street, one may lie close enough.
    let tracks = geom::index(
        rails
            .edges
            .iter()
            .enumerate()
            .filter(|(_, r)| r.attr.kind == RailKind::LightRail)
            .map(|(i, r)| (i as u32, &r.pts[..])),
    );
    let alone = |i: usize| {
        let p = &rails.edges[i].pts;
        let k = p.len() / 2;
        let dir = (p[k] - p[k - 1]).normalize_or_zero();
        tracks.locate(geom::around(p[k], 16.0)).any(|s| {
            let d = (s.b - s.a).normalize_or_zero();
            let (_, t) = geom::seg_dist(p[k], s.a, s.b);
            let q = s.a.lerp(s.b, t) - p[k];
            ties[s.id as usize].is_none()
                && d.dot(dir).abs() > 0.97
                && q.dot(dir).abs() < 0.5
                && (2.5..16.0).contains(&q.length())
        })
    };
    let alone: Vec<bool> = (0..ties.len())
        .map(|i| ties[i].is_some() && alone(i))
        .collect();
    let mut out = HashMap::new();
    for (i, hits) in ties.into_iter().enumerate() {
        let Some(hits) = hits.filter(|_| !alone[i]) else {
            continue;
        };
        rails.edges[i].attr.in_street = true;
        for (k, h) in hits.into_iter().enumerate() {
            if let Some(h) = h {
                out.insert((first + i as u32, k as u32), h);
            }
        }
    }
    out
}

/// Sidewalks mapped on a road's bridge, which share the road's deck.
fn deck_sidewalks(osm: &Osm, roads: &Roads) -> HashMap<(u32, u32), (u32, u32, f64)> {
    /// Meters from the lanes to the middle of a sidewalk.
    const BESIDE: f64 = 8.0;
    let sidewalks: HashSet<i64> = osm
        .ways
        .iter()
        .filter(|w| w.tags.is("footway", "sidewalk"))
        .map(|w| w.id)
        .collect();
    let bridges = || {
        roads
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.attr.bridge)
    };
    let decks = geom::index(
        bridges()
            .filter(|(_, e)| e.attr.class.drivable())
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let mut out = HashMap::new();
    for (i, e) in bridges().filter(|(_, e)| sidewalks.contains(&e.way)) {
        for (k, &p) in e.pts.iter().enumerate() {
            let d = (e.pts[(k + 1).min(e.pts.len() - 1)] - e.pts[k.saturating_sub(1)])
                .normalize_or_zero();
            let deck = decks
                .locate(geom::around(p, 30.0))
                .filter(|s| (s.b - s.a).normalize_or_zero().dot(d).abs() > 0.94)
                .filter(|s| roads.edges[s.id as usize].attr.layer == e.attr.layer)
                .map(|s| (geom::seg_dist(p, s.a, s.b), s))
                .map(|((m, t), s)| {
                    let half = roads.edges[s.id as usize].attr.width() as f64 / 2.0;
                    (m - half, (s.id, s.i, t))
                })
                .filter(|h| h.0 < BESIDE)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, at)) = deck {
                out.insert((i as u32, k as u32), at);
            }
        }
    }
    info!(
        "{} points of sidewalks on bridges take the road's height",
        out.len()
    );
    out
}

/// Surveyed points on the decks of footbridges and on ramps, by way.
fn footbridge_decks() -> Result<HashMap<i64, Vec<(DVec2, f64)>>> {
    let mut out: HashMap<i64, Vec<(DVec2, f64)>> = HashMap::new();
    for l in include_str!("../../../assets/network/footbridge-decks.tsv").lines() {
        if l.starts_with('#') {
            continue;
        }
        let mut f = l.split('\t');
        let mut next = || {
            f.next()
                .context("a column is missing in footbridge-decks.tsv")
        };
        let way = next()?.parse()?;
        let p = geo::project(next()?.parse()?, next()?.parse()?);
        out.entry(way).or_default().push((p, next()?.parse()?));
    }
    Ok(out)
}

/// Heights of a deck at the points of an edge, `NaN` past the survey's ends.
fn on_deck(deck: &[(DVec2, f64)], pts: &[DVec2]) -> Vec<f64> {
    /// Meters that a smoothed edge may stray from the mapped way.
    const STRAY: f64 = 4.0;
    let at = |p: &DVec2| {
        deck.windows(2)
            .map(|w| (geom::seg_dist(*p, w[0].0, w[1].0), w))
            .min_by(|a, b| a.0.0.total_cmp(&b.0.0))
            .filter(|((d, _), _)| *d < STRAY)
            .map_or(f64::NAN, |((_, t), w)| w[0].1 + (w[1].1 - w[0].1) * t)
    };
    pts.iter().map(at).collect()
}

/// Gives each level its own node at an elevator, and at the end of a surveyed
/// deck high above the ground, so that the walk below stays there.  Surveyed
/// decks of one layer may lie at different heights, e.g., at County Line.
/// Stairs start from the highest level, as do bridges which no survey shows.
fn split_levels(osm: &Osm, dem: &Raster, roads: &Roads, lines: &mut [Line], nodes: &mut u32) {
    /// Meters above the ground from which a deck ends at stairs or a lift.
    const HIGH: f64 = 2.5;
    /// Meters between the decks of two levels.
    const APART: f64 = 2.0;
    for (i, n) in roads.nodes.iter().enumerate() {
        let tags = osm.node_tags.get(&n.osm);
        let end = |l: &Line| {
            let z = if l.from == i as u32 {
                l.deck.first()
            } else {
                l.deck.last()
            };
            z.copied().filter(|z| z.is_finite())
        };
        let mut decks: Vec<f64> = n
            .edges
            .iter()
            .map(|e| &lines[*e as usize])
            .filter(|l| l.half == 0.0)
            .filter_map(end)
            .collect();
        decks.sort_by(f64::total_cmp);
        let high = decks.last().is_some_and(|z| z - dem.at(n.p) > HIGH);
        if !tags.is_some_and(|t| t.is("highway", "elevator")) && !high {
            continue;
        }
        let level = |l: &Line| {
            let unknown = if l.layer > 0 {
                f64::INFINITY
            } else {
                f64::NEG_INFINITY
            };
            let z = end(l).unwrap_or(unknown);
            let steps = decks
                .windows(2)
                .filter(|w| w[1] - w[0] > APART && w[1] <= z);
            (l.layer, steps.count())
        };
        let mut levels: Vec<_> = n.edges.iter().map(|e| level(&lines[*e as usize])).collect();
        let top = levels.iter().copied().max().unwrap_or_default();
        for (l, e) in levels.iter_mut().zip(&n.edges) {
            if lines[*e as usize].rank == STAIRS_RANK {
                *l = top;
            }
        }
        levels.sort_by_key(|l| (l.0 != 0, *l));
        levels.dedup();
        for &this in levels.iter().skip(1) {
            for &e in &n.edges {
                let l = &mut lines[e as usize];
                let at = if l.rank == STAIRS_RANK { top } else { level(l) };
                if at != this {
                    continue;
                }
                for end in [&mut l.from, &mut l.to] {
                    if *end == i as u32 {
                        *end = *nodes;
                    }
                }
            }
            *nodes += 1;
        }
    }
}

/// I-70 between York Street and Colorado Boulevard, which the terrain survey
/// shows as before CDOT lowered the freeway about 30 feet below ground.
fn in_lowered(p: DVec2) -> bool {
    let (a, b) = (
        geo::project(39.7785, -104.9630),
        geo::project(39.7815, -104.9407),
    );
    p.cmpge(a.min(b)).all() && p.cmple(a.max(b)).all()
}
const LOWERED_DEPTH: f64 = 8.5;

fn profiles(
    data: &Path,
    osm: &Osm,
    dem: &Raster,
    roads: &mut Roads,
    rails: &mut Rails,
) -> Result<()> {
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
    let eased = bends::ease(roads, &all);
    info!("{eased} edges of mountain roads eased into even curves");
    roads::round_forks(roads);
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
    rails::ease(rails, &rail_strands);
    rails::directions(rails, &rail_strands);
    let moved = abutments::retreat(roads, rails);
    info!("{moved} abutments moved back from the road or track below");
    let mut follow = street_running(roads, rails, first);
    follow.extend(deck_sidewalks(osm, roads));
    // Track in a street follows the finished pavement, so the rest of the line
    // solves apart from that track.
    let in_street = |e: u32| rails.edges[e as usize].attr.in_street;
    for s in rail_strands {
        for run in s.chunk_by(|a, b| in_street(a.0) == in_street(b.0)) {
            all.push(run.iter().map(|&(e, f)| (e + first, f)).collect());
        }
    }

    use RoadClass::*;
    let stairs: HashSet<i64> = osm
        .ways
        .iter()
        .filter(|w| w.tags.is("highway", "steps"))
        .map(|w| w.id)
        .collect();
    let decks = footbridge_decks()?;
    let mut lines: Vec<Line> = roads
        .edges
        .iter_mut()
        .map(|e| {
            let a = &e.attr;
            let steps = stairs.contains(&e.way);
            let deck = decks.get(&e.way);
            let deck = deck.map_or(vec![], |d| on_deck(d, &e.pts));
            let lowered = a.class == Motorway && !a.link && a.layer == 0 && in_lowered(e.pts[0]);
            Line {
                from: a.from.0,
                to: a.to.0,
                pts: std::mem::take(&mut e.pts),
                z: vec![],
                rank: match edge_rank(a.class, a.link) {
                    _ if steps => STAIRS_RANK,
                    r if !deck.is_empty() => r.min(DECK_RANK),
                    r => r,
                },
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
                    // The deck of a footbridge.
                    _ if a.bridge && !steps => 20.0,
                    _ => 6.0,
                },
                max_grade: match a.class {
                    Motorway | Trunk => 0.065,
                    Primary | Secondary => 0.08,
                    Tertiary | Busway => 0.09,
                    Residential => 0.11,
                    Service | Alley | ParkingAisle => 0.13,
                    _ if steps => 0.65,
                    _ => 0.25,
                },
                half: match a.class.drivable() {
                    true => f64::from(a.width()) / 2.0,
                    false => 0.0,
                },
                bridge: a.bridge,
                tunnel: a.tunnel,
                layer: a.layer,

                headroom: match a.class.drivable() {
                    // A slab roof is thinner than a bridge's girders.
                    true if a.tunnel => 5.6,
                    true if lowered => LOWERED_DEPTH,
                    true if a.class == ParkingAisle => 4.3,
                    true if matches!(a.class, Motorway | Trunk | Primary) => 6.3,
                    true => 5.8,
                    false => 3.5,
                },
                low: a.class == ParkingAisle,
                sunk: lowered || a.layer < 0 && !a.tunnel,
                walk: !a.class.drivable(),
                track: None,
                platform: vec![],
                covered: vec![],
                deck,
            }
        })
        .collect();
    let platforms: Vec<Vec<DVec2>> = osm
        .ways
        .iter()
        .filter(|w| w.closed() && tiles::area_kind(&w.tags) == Some(AreaKind::Platform))
        .map(|w| osm.points(w))
        .collect();
    let edges = geom::index(platforms.iter().map(|p| (0, &p[..])));
    let beside = |p: &DVec2| {
        edges
            .locate(geom::around(*p, 4.0))
            .any(|s| geom::seg_dist(*p, s.a, s.b).0 < 4.0)
    };
    let buildings = roads::Buildings::new(osm);
    let footbridges = geom::index(
        lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.walk && l.bridge)
            .map(|(i, l)| (i as u32, &l.pts[..])),
    );
    let covered = |p: &DVec2, layer: i8| {
        buildings.at(*p).is_some()
            || footbridges
                .locate(geom::around(*p, 8.0))
                .any(|s| lines[s.id as usize].layer > layer && geom::seg_dist(*p, s.a, s.b).0 < 8.0)
    };
    let covered: Vec<Vec<bool>> = rails
        .edges
        .par_iter()
        .map(|e| {
            let c: Vec<bool> = e.pts.iter().map(|p| covered(p, e.layer)).collect();
            if c.contains(&true) { c } else { vec![] }
        })
        .collect();
    lines.extend(rails.edges.iter_mut().zip(covered).map(|(e, covered)| {
        let mut platform: Vec<bool> = e.pts.iter().map(beside).collect();
        if !platform.contains(&true) {
            platform.clear();
        }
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
            half: 0.0,
            bridge: a.bridge,
            tunnel: a.tunnel,
            layer: e.layer,
            low: false,
            sunk: e.layer < 0 && !a.tunnel,
            walk: false,
            track: Some(a.kind),
            platform,
            covered,
            deck: vec![],
            headroom: match a.kind {
                RailKind::LightRail => 6.8,
                _ => 8.2,
            },
        }
    }));
    split_levels(osm, dem, roads, &mut lines, &mut nodes);
    let end = |&(e, forward): &(u32, bool)| {
        let l = &lines[e as usize];
        if forward {
            (l.from, l.to)
        } else {
            (l.to, l.from)
        }
    };
    let all: Vec<_> = all
        .iter()
        .flat_map(|s| s.chunk_by(|a, b| end(a).1 == end(b).0).map(<[_]>::to_vec))
        .collect();
    let uphill = lines
        .iter()
        .filter(|l| l.track.is_none())
        .flat_map(|l| l.pts.iter().copied())
        .filter(|p| bends::in_mountains(*p));
    let far = {
        let paths = lines.iter().filter(|l| l.walk && !l.bridge);
        depths(
            nodes as usize,
            paths.map(|l| (l.from, l.to, geom::length(&l.pts), l.tunnel)),
        )
    };
    let below = underpass::places(&lines, &far);
    let beds = Roadbeds::load(&Lidar::open(&data.join("sources"))?, uphill.chain(below))?;
    let steps: HashSet<(u32, u32)> = lines
        .iter()
        .filter(|l| l.rank == STAIRS_RANK)
        .map(|l| (l.from, l.to))
        .collect();
    let surveyed = underpass::survey(&mut lines, &far, &beds, |l| steps.contains(&(l.from, l.to)));
    info!(
        "{} mouths of tunnels for paths below a street",
        surveyed.mouths.len()
    );
    for l in lines.iter_mut().filter(|l| l.walk && l.rank != STAIRS_RANK) {
        if l.deck.iter().any(|z| z.is_finite()) {
            l.rank = l.rank.min(DECK_RANK);
        }
    }
    let ground = |p| {
        let (z, bed) = (dem.at(p), beds.at(p));
        let z = bed.map_or(z, |bed| z.lerp(bed, bends::uphill(p)));
        surveyed.land(p, z, bed)
    };
    let report = vertical::solve(dem, ground, &mut lines, &all, nodes as usize, &follow);
    drop(beds);
    info!(
        "{} grade-separated crossings, {} short of clearance, {} steep edges, \
         {} street edges over 5 m from the terrain",
        report.crossings,
        report.short.len(),
        report.steep,
        report.adrift.len()
    );
    let mut merges = report.merges;
    merges.retain(|m| m.1.abs() > 0.5);
    merges.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    info!(
        "{} roads moved more than 0.5 m, level with the road they join",
        merges.len()
    );
    let mut table = String::from("lat\tlon\tup_m\n");
    for (p, by) in &merges {
        let (lat, lon) = geo::unproject(*p);
        writeln!(table, "{lat:.5}\t{lon:.5}\t{by:.2}")?;
    }
    pack::replace(&data.join("cache/merge-report.tsv"), table.as_bytes())?;
    let mut short = report.short;
    short.sort_by(|a, b| b.gap.total_cmp(&a.gap));
    let label = |i: u32| {
        let l = &lines[i as usize];
        let at = format!(
            "layer {}{}{}",
            l.layer,
            if l.bridge { " bridge" } else { "" },
            if l.tunnel { " tunnel" } else { "" }
        );
        match roads.edges.get(i as usize) {
            Some(e) => {
                let name = e.attr.name.map_or("", |n| &roads.names[n as usize]);
                format!("{:?} {name} {at}", e.attr.class)
            }
            None => format!("{:?} {at}", rails.edges[(i - first) as usize].attr.kind),
        }
    };
    let mut out = String::from("lat\tlon\tshort_m\tover\tover_z\tunder\tunder_z\tground_z\n");
    for s in &short {
        let (lat, lon) = geo::unproject(s.at);
        writeln!(
            out,
            "{lat:.5}\t{lon:.5}\t{:.1}\t{}\t{:.1}\t{}\t{:.1}\t{:.1}",
            s.gap,
            label(s.over.0),
            s.over.1,
            label(s.under.0),
            s.under.1,
            s.ground
        )?;
    }
    let mut adrift = report.adrift;
    adrift.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
    let mut far = String::from("lat\tlon\tabove_ground_m\tline\n");
    for &(i, p, d) in &adrift {
        let (lat, lon) = geo::unproject(p);
        writeln!(far, "{lat:.5}\t{lon:.5}\t{d:.1}\t{}", label(i))?;
    }
    pack::replace(&data.join("cache/terrain-report.tsv"), far.as_bytes())?;
    pack::replace(&data.join("cache/clearance-report.tsv"), out.as_bytes())?;
    let rail_lines = lines.split_off(first as usize);
    for (e, l) in roads.edges.iter_mut().zip(lines) {
        for (n, z) in [(l.from, l.z[0]), (l.to, l.z[l.z.len() - 1])] {
            // Upstairs at an elevator has no node in the graph.
            if let Some(n) = roads.nodes.get_mut(n as usize) {
                n.z = z;
            }
        }
        (e.pts, e.z) = (l.pts, l.z);
    }
    for (e, l) in rails.edges.iter_mut().zip(rail_lines) {
        rails.nodes[e.attr.from.ix()].z = l.z[0];
        rails.nodes[e.attr.to.ix()].z = l.z[l.z.len() - 1];
        (e.pts, e.z) = (l.pts, l.z);
    }
    Ok(())
}

fn road_matcher(roads: &Roads) -> Matcher {
    use RoadClass::*;
    /// The road to the bus gates at the airport.  Some of RTD's shapes follow the
    /// viaduct above, 43 m away.
    const AIRPORT: [i64; 5] = [563582808, 1207406073, 1207406074, 647076130, 647076131];
    let edges = roads
        .edges
        .iter()
        .map(|e| {
            let a = &e.attr;
            let base = match a.class {
                c if !c.drivable() => f64::INFINITY,
                _ if AIRPORT.contains(&e.way) => 0.9,
                Busway => 0.9,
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
            // A shape drawn on the opposite carriageway is a drafting error.
            let against = match a.class {
                Motorway | Trunk | Primary | Secondary => 40.0,
                _ => 8.0,
            };
            let one = |f| base * if open(f) { 1.0 } else { against };
            MatchEdge {
                from: a.from.0,
                to: a.to.0,
                pts: e.pts.clone(),
                cum: geom::cumulative(&e.pts),
                aloft: e.attr.bridge || e.attr.tunnel,
                cost: [one(true), one(false)],
                // Shapes often follow the street beside a busway.
                slack: match e.attr.class {
                    _ if AIRPORT.contains(&e.way) => 45.0,
                    Busway => 10.0,
                    _ => 0.0,
                },
                half: f64::from(a.width()) / 2.0,
            }
        })
        .collect();
    Matcher::new(
        edges,
        roads.nodes.len(),
        Params {
            radius: 80.0,
            sigma: 7.0,
            off_cost: 20.0,
            keep: 16,
            shift: 0.0,
            min_turn_cos: -0.96,
        },
    )
}

/// The numbered track where a train starts or ends its trip.
struct Berth<'a> {
    at: DVec2,
    track: &'a str,
}

/// Matches trains to tracks.  Published shapes run between the tracks of a
/// terminal, so `berths` closes the tracks there with other numbers.
fn rail_matcher(rails: &Rails, mode: Mode, berths: &[Berth]) -> Matcher {
    const TERMINAL: f64 = 300.0;
    let beside = |e: &Rail, b: &Berth| {
        let mut ends = e.pts.windows(2);
        ends.any(|w| geom::seg_dist(b.at, w[0], w[1]).0 < TERMINAL)
    };
    let is = |e: &Rail, b: &Berth| e.track.as_deref() == Some(b.track) && beside(e, b);
    let mapped: Vec<&Berth> = berths
        .iter()
        .filter(|b| rails.edges.iter().any(|e| is(e, b)))
        .collect();
    let closed = |e: &Rail| {
        let other = |b: &&Berth| e.track.is_some() && !is(e, b) && beside(e, b);
        mapped.iter().any(other)
    };
    let edges = rails
        .edges
        .iter()
        .map(|e| {
            let fits = match mode {
                Mode::LightRail => e.attr.kind == RailKind::LightRail,
                _ => e.attr.kind != RailKind::LightRail,
            };
            let base = match (fits && !closed(e), e.attr.kind) {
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
                aloft: e.attr.bridge || e.attr.tunnel,
                cost: [way(1), way(-1)],
                slack: 0.0,
                half: 0.0,
            }
        })
        .collect();
    Matcher::new(
        edges,
        rails.nodes.len(),
        Params {
            // Published shapes stray up to 250 m from the track.
            radius: 400.0,
            sigma: 25.0,
            off_cost: 60.0,
            keep: 24,
            shift: 1.2,
            min_turn_cos: 0.7,
        },
    )
}

/// Places where the published shapes are schematic, with the way buses take.
struct Detour {
    gate: (f64, f64),
    /// From a point on the shape to the gate, and from the gate to a point on
    /// the shape.
    inbound: &'static [(f64, f64)],
    outbound: &'static [(f64, f64)],
}

const DETOURS: &[Detour] = &[
    // Denver Airport Station: in at the west end by the commercial vehicles'
    // road, and out by the "Shuttle Bus East Terminal Exit", as OpenStreetMap
    // maps them.
    Detour {
        gate: (39.84794, -104.67400),
        inbound: &[
            (39.84038, -104.67177),
            (39.84690, -104.67634),
            (39.84799, -104.67535),
        ],
        outbound: &[(39.84560, -104.67165), (39.83858, -104.67615)],
    },
];

/// The terminal of Route 15, which published shapes overshoot.
const WAREHOUSE: (f64, f64) = (39.73624, -104.74086);

/// Published shapes which run against traffic.  A shape which passes the first
/// point and later the last one takes the legal way between them.
const REDRAWN: &[&[(f64, f64)]] = &[
    // Route 20 eastbound.  RTD's shape until January 2027 takes Blake Street;
    // the stop at Wazee and 16th, the operators' turn list, and the next shape
    // take Wazee Street.
    &[(39.75060, -105.00160), (39.75105, -104.99755)],
    // AL into the airport's holding area, along the north side of the lot.
    &[(39.83985, -104.67114), (39.83890, -104.66951)],
    // BOLT southbound, on the Diagonal's new roadway at Mineral Road.
    &[(40.09350, -105.18614), (40.08450, -105.19600)],
    // Route 0 from Ohio Avenue to gate A4 of I-25 & Broadway Station.
    &[(39.70262, -104.98910), (39.70187, -104.98991)],
    // Route 287 out of US 36 & Broomfield Station by the northern roadway.
    &[(39.90679, -105.08645), (39.90698, -105.08751)],
    // Short trips of 402L to gate D of Littleton/Mineral Station, around the
    // one-way loop.
    &[(39.58141, -105.02620), (39.58081, -105.02576)],
    // Routes 38 and 72 at Clear Creek Crossing.  The shapes cross a parking
    // lot and a building site; the streets are on Esri's photo of November
    // 16, 2025.  Eastbound, and then westbound.
    &[
        (39.76830, -105.14655),
        (39.76930, -105.14427),
        (39.77061, -105.14370),
        (39.77110, -105.14500),
        (39.76932, -105.14250),
    ],
    &[(39.77110, -105.14500), (39.76893, -105.14754)],
    // Route 31 at Clear Creek & Federal Station takes 60th Avenue, as in the
    // operators' turn list, and not the empty lot north of there: in from both
    // sides, and out to both.
    &[(39.80376, -105.02521), (39.80434, -105.02364)],
    &[(39.80596, -105.02531), (39.80434, -105.02364)],
    &[(39.80460, -105.02236), (39.80596, -105.02531)],
    &[(39.80460, -105.02236), (39.80376, -105.02539)],
    // Route 15 at the warehouse on 14th Avenue: around the parking lot to the
    // northbound stop on the driveway, and back to Colfax by Picadilly Road.  The
    // driveways are on Esri's photo of November 8, 2025, but the way around the
    // lot is assumed.
    &[
        (39.74008, -104.74700),
        (39.73638, -104.74271),
        (39.73593, -104.74184),
        WAREHOUSE,
    ],
    &[WAREHOUSE, (39.74021, -104.74200)],
    // Original Thornton & 88th Station by the bus lanes north of the lot, which
    // the shapes of Routes 80, 88L, and 92 cross: out, and then in.
    &[(39.85870, -104.95287), (39.85917, -104.95115)],
    &[(39.85917, -104.95115), (39.85870, -104.95298)],
    // Route 7 to the last stop, by the streets around an empty lot.
    &[
        (39.94360, -104.98248),
        (39.94440, -104.98376),
        (39.94527, -104.98531),
        (39.94581, -104.98649),
    ],
    // Route 23 westbound past the stop west of Sheridan, which some shapes leave
    // out.
    &[
        (39.74398, -105.05210),
        (39.74403, -105.05466),
        (39.74600, -105.05790),
        (39.74780, -105.05900),
    ],
    // Route 46 around the loop at gate A of Yale Station: eastbound, and then
    // westbound.
    &[
        (39.66861, -104.92798),
        (39.66877, -104.92743),
        (39.66829, -104.92747),
    ],
    &[
        (39.66829, -104.92747),
        (39.66877, -104.92743),
        (39.66861, -104.92798),
    ],
    // Eastbound buses past gate A of US 36 & Table Mesa Station, where shapes stay
    // on the ramp beside the bus bay.
    &[
        (39.98591, -105.23609),
        (39.98578, -105.23470),
        (39.98553, -105.23257),
    ],
    // Route 169L onto Tower Road by the ramp from Peña Boulevard.
    &[(39.83508, -104.76854), (39.83410, -104.77199)],
    // Westbound buses out of US 36 & McCaslin Station merge where the busway
    // ends.
    &[(39.95913, -105.16824), (39.96101, -105.17371)],
];

/// Stops where a trip begins, but the published shape begins elsewhere: the
/// stop's ID, the start of the way buses take, and a point where that way joins
/// the shape.
const STARTS: &[(&str, [(f64, f64); 2])] = &[
    // Gate K of Downtown Boulder Station, on Canyon Boulevard.  The FF5's shape
    // begins in the station's hall, and the GS's shape begins here.
    (
        "33557",
        [(40.016608, -105.275957), (40.016486, -105.276555)],
    ),
];

/// Stops in the middle of routes, by ID, which published shapes miss.
const MISSED: &[&str] = &[
    // Gate A of Northglenn & 112th Station.  Route 7's shapes to the outlets
    // cross the parking lot.
    "23700",
    // Chestnut Place at 28th Street.  The shapes take the old bend west of the
    // new street, which is open on Esri's photo of September 6, 2025.
    "35571", "35572",
];

/// Finds how far along a shape passes within `r` of a point, given the part of
/// the shape to search.
fn passing(shape: &[DVec2]) -> impl Fn(DVec2, f64, Range<f64>) -> Option<f64> {
    let cum = geom::cumulative(shape);
    let index = geom::index(std::iter::once((0, shape)));
    move |p, r, within| {
        index
            .locate(geom::around(p, r))
            .map(|s| {
                let (d, t) = geom::seg_dist(p, s.a, s.b);
                (d, cum[s.i as usize] + s.a.distance(s.b) * t)
            })
            .filter(|x| x.0 < r && within.contains(&x.1))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }
}

fn detour(m: &Matcher, shape: &[DVec2]) -> Option<Vec<DVec2>> {
    let at = |p: &(f64, f64)| geo::project(p.0, p.1);
    let cum = geom::cumulative(shape);
    let passes = passing(shape);
    let way = |via: &[DVec2]| {
        let way = m.route(via);
        if way.is_none() {
            warn!(at = ?geo::unproject(via[0]), "no way for a detour");
        }
        way
    };
    for d in DETOURS {
        let gate = at(&d.gate);
        let Some(mid) = passes(gate, 60.0, 0.0..f64::MAX) else {
            continue;
        };
        let part = |lo: f64, hi: f64| {
            shape
                .iter()
                .zip(&cum)
                .filter(move |(_, c)| **c >= lo && **c <= hi)
                .map(|(p, _)| *p)
        };
        let mut out: Vec<DVec2> = Vec::new();
        match passes(at(&d.inbound[0]), 120.0, 0.0..mid) {
            Some(s) => {
                let via: Vec<DVec2> = d.inbound.iter().map(at).chain([gate]).collect();
                out.extend(part(0.0, s));
                out.extend(way(&via)?);
            }
            None => out.extend(part(0.0, mid)),
        }
        match passes(at(&d.outbound[d.outbound.len() - 1]), 120.0, mid..f64::MAX) {
            Some(s) => {
                let via: Vec<DVec2> = [gate]
                    .into_iter()
                    .chain(d.outbound.iter().map(at))
                    .collect();
                out.extend(way(&via)?);
                out.extend(part(s, f64::MAX));
            }
            None => out.extend(part(mid, f64::MAX)),
        }
        out.dedup();
        return Some(out);
    }
    None
}

/// Moves the start of a shape to its first stop.
fn restart(shape: &[DVec2], first_stop: &str) -> Option<Vec<DVec2>> {
    let (_, ends) = STARTS.iter().find(|s| s.0 == first_stop)?;
    let [start, join] = ends.map(|p| geo::project(p.0, p.1));
    if shape[0].distance(start) < 25.0 {
        return None;
    }
    let from = passing(shape)(join, 25.0, 0.0..500.0)?;
    let rest = shape.iter().zip(geom::cumulative(shape));
    let rest = rest.filter(|(_, c)| *c > from).map(|(p, _)| *p);
    Some([start, join].into_iter().chain(rest).collect())
}

/// `ends` are the first and the last stop.
fn redraw(m: &Matcher, shape: &[DVec2], ends: &[DVec2]) -> Option<Vec<DVec2>> {
    let mut now = shape.to_vec();
    let mut changed = false;
    for via in REDRAWN {
        let via: Vec<DVec2> = via.iter().map(|p| geo::project(p.0, p.1)).collect();
        if let Some(new) = redraw_part(m, &now, &via, ends) {
            now = new;
            changed = true;
        }
    }
    changed.then_some(now)
}

fn redraw_part(m: &Matcher, shape: &[DVec2], via: &[DVec2], ends: &[DVec2]) -> Option<Vec<DVec2>> {
    let cum = geom::cumulative(shape);
    let passes = passing(shape);
    let a = passes(via[0], 25.0, 0.0..f64::MAX)?;
    let b = passes(via[via.len() - 1], 25.0, a..a + 2000.0)?;
    let part = |r: Range<f64>| {
        let near = shape.iter().zip(&cum).filter(move |(_, c)| r.contains(c));
        near.map(|(p, _)| *p)
    };
    let terminal = geo::project(WAREHOUSE.0, WAREHOUSE.1);
    let head = if via[0] == terminal { 0.0 } else { a };
    let tail = if via[via.len() - 1] == terminal {
        f64::INFINITY
    } else {
        b
    };
    let Some(way) = m.route(via) else {
        warn!(at = ?geo::unproject(via[0]), "no way for a redrawn shape");
        return None;
    };
    // Another route may start or end between the two points.
    let old: Vec<DVec2> = part(head..tail).collect();
    let near = |line: &[DVec2], p: DVec2, r: f64| passing(line)(p, r, 0.0..f64::MAX).is_some();
    if ends
        .iter()
        .any(|&p| near(&old, p, 30.0) && !near(&way, p, 40.0))
    {
        return None;
    }
    let mut out: Vec<DVec2> = part(0.0..head).collect();
    out.extend(way);
    out.extend(part(tail..f64::INFINITY));
    out.dedup();
    Some(out)
}

/// Published shapes may cut from a bridge to the road below.  Leads such a
/// shape over the ramps between the two, where there are any nearby.
fn take_ramps(m: &Matcher, roads: &Roads, legs: &[Leg], shape: &[DVec2]) -> Option<Vec<DVec2>> {
    const WINDOW: f64 = 1200.0;
    let height = |l: &Leg, s: f64| {
        let a = l.arc? as usize;
        let (e, x) = (&roads.edges[a / 2], &m.edges[a / 2]);
        let along = if a & 1 == 0 {
            s
        } else {
            x.cum[x.cum.len() - 1] - s
        };
        Some(geom::lerp_at(&x.cum, &e.z, along))
    };
    // The matched way so far, and the next leg to add.
    let mut out: Vec<DVec2> = Vec::new();
    let mut next = legs.first().copied()?;
    let mut done = 0;
    let cum = geom::cumulative(shape);
    let push = |out: &mut Vec<DVec2>, l: &Leg| match l.arc {
        Some(_) => out.extend(m.leg_points(l).iter().map(|p| p.1)),
        None => {
            let n = ((l.end - l.start) / 5.0).ceil().max(1.0);
            let at = |k| l.start + (l.end - l.start) * k as f64 / n;
            out.extend((0..=n as usize).map(|k| geom::point_at(shape, &cum, at(k)).0));
        }
    };
    let mut changed = false;
    for i in 1..legs.len().saturating_sub(1) {
        let (a, hop, b) = (&legs[i - 1], &legs[i], &legs[i + 1]);
        let (Some(za), Some(zb), None) = (height(a, a.end), height(b, b.start), hop.arc) else {
            continue;
        };
        let rise = (zb - za).abs();
        if rise < 2.5 || rise < 0.12 * (hop.end - hop.start) || i <= done {
            continue;
        }
        // Legs before and after, each with the meters traveled between the
        // hop and the end or the start of the leg's edge.
        let walk = |it: &mut dyn Iterator<Item = usize>| {
            let mut d = 0.0;
            let mut v = Vec::new();
            for k in it {
                if d > WINDOW {
                    break;
                }
                let l = &legs[k];
                let legal = |a: &u32| m.edges[*a as usize / 2].cost[*a as usize & 1] < 8.0;
                v.extend(l.arc.filter(legal).map(|a| (a, d, k)));
                d += l.end - l.start;
            }
            v
        };
        let before = walk(&mut (done..i).rev());
        let after = walk(&mut (i + 1..legs.len()));
        let Some((first, line, last)) = m.link(&before, &after, 2.0 * WINDOW) else {
            continue;
        };
        for (k, l) in legs.iter().enumerate().take(first + 1).skip(done) {
            let mut l = if k == done { next } else { *l };
            if let (true, Some(a)) = (k == first, l.arc) {
                l.end = geom::length(&m.edges[a as usize / 2].pts);
            }
            push(&mut out, &l);
        }
        out.extend(line);
        next = Leg {
            start: 0.0,
            ..legs[last]
        };
        done = last;
        changed = true;
    }
    changed.then(|| {
        push(&mut out, &next);
        for l in &legs[done + 1..] {
            push(&mut out, l);
        }
        out.dedup();
        out
    })
}

#[derive(Default, Clone)]
struct Quality {
    length: f64,
    off: f64,
    wrong_way: f64,
    /// Where the shape first leaves the graph or runs against traffic.
    trouble_at: Option<DVec2>,
    /// Steepest grade over 20 m.
    grade: f64,
    grade_at: DVec2,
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
    let shape_cum = geom::cumulative(shape);
    for l in legs {
        if l.arc.is_none() && q.trouble_at.is_none() {
            q.trouble_at = Some(geom::point_at(shape, &shape_cum, l.start).0);
        }
        match l.arc {
            None => q.off += l.end - l.start,
            Some(a) if m.edges[a as usize / 2].cost[a as usize & 1] >= 8.0 => {
                q.wrong_way += l.end - l.start;
                q.trouble_at.get_or_insert(m.leg_points(l)[0].1);
            }
            _ => {}
        }
    }
    let index = geom::index(std::iter::once((0, path)));
    let n = (q.length / 25.0).ceil().max(1.0) as usize;
    for i in 0..=n {
        let p = geom::point_at(shape, &shape_cum, q.length * i as f64 / n as f64).0;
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

/// Widens driveways which buses use, since the map seldom says how wide a
/// driveway is, and two buses have to pass each other.
fn make_room(roads: &mut Roads, ridden: &HashSet<usize>) {
    for &e in ridden {
        let attr = &mut roads.edges[e].attr;
        let narrow = matches!(attr.class, RoadClass::Service | RoadClass::Busway);
        if narrow && attr.traced.is_none() {
            let travel = |k| matches!(k, LaneKind::Drive | LaneKind::Bus);
            let lanes = || attr.lanes.iter().filter(|l| travel(l.kind));
            // The bus ramp at Union Station measures 7.9 m in DRAPP's photo.
            let pair = lanes().any(|l| l.forward) && lanes().any(|l| !l.forward);
            let busway = attr.class == RoadClass::Busway && !busways::center_running(attr);
            let least = if pair && busway { 3.9 } else { 3.3 };
            for l in attr.lanes.iter_mut().filter(|l| travel(l.kind)) {
                l.width = l.width.max(least);
            }
        }
    }
}

fn shape_paths(
    data: &Path,
    feed: &mut Feed,
    roads: &mut Roads,
    rails: &Rails,
    dem: &Raster,
) -> Result<(Vec<Vec<DVec2>>, corners::Radii)> {
    let bus = road_matcher(roads);
    let light = rail_matcher(rails, Mode::LightRail, &[]);
    let commuter = rail_matcher(rails, Mode::CommuterRail, &[]);
    // Patterns on each shape, with their stops and schedule hints.
    let mut on_shape: Vec<Vec<usize>> = vec![vec![]; feed.shapes.len()];
    for (i, p) in feed.network.patterns.iter().enumerate() {
        on_shape[p.shape.ix()].push(i);
    }
    let marks: Vec<DVec2> = feed
        .network
        .stops
        .iter()
        .zip(&feed.stop_pos)
        .map(|(s, &p)| {
            let bay = measured().bays.iter().find(|b| b.stop_id == s.id);
            bay.map_or(p, Bay::mark)
        })
        .collect();
    let stops_of = |p: usize| -> Vec<(DVec2, f64)> {
        let pat = &feed.network.patterns[p];
        let raw = &feed.shapes[pat.shape.ix()];
        let total = raw.traveled.last().copied().unwrap_or(0.0).max(1.0);
        let mut stops: Vec<(DVec2, f64)> = pat
            .stops
            .iter()
            .zip(&feed.traveled[p])
            .map(|(s, t)| (marks[s.stop.ix()], t / total))
            .collect();
        if let Some(at) = pat.stops.first().and_then(|s| feed.starts.get(&s.stop)) {
            stops[0].0 = *at;
        }
        stops
    };
    struct Out {
        shape: Shape,
        flat: Vec<DVec2>,
        stops: Vec<(usize, Vec<f64>)>,
        quality: Quality,
        turned: Vec<Outcome>,
    }
    let matcher = |mode| match mode {
        Mode::Bus => &bus,
        Mode::LightRail => &light,
        Mode::CommuterRail => &commuter,
    };
    let berths = |shape: usize| -> Vec<Berth> {
        let net = &feed.network;
        let ends = on_shape[shape].iter().flat_map(|&p| {
            let stops = &net.patterns[p].stops;
            [stops.first(), stops.last()].into_iter().flatten()
        });
        ends.filter_map(|s| {
            Some(Berth {
                at: marks[s.stop.ix()],
                track: net.stops[s.stop.ix()].gate.as_deref()?,
            })
        })
        .collect()
    };
    let ends_of = |shape: usize| -> Vec<DVec2> {
        let stops = on_shape[shape].first().map(|&p| stops_of(p));
        let ends = |s: Vec<(DVec2, f64)>| [s.first(), s.last()].map(|e| e.map(|e| e.0));
        stops.into_iter().flat_map(ends).flatten().collect()
    };
    let reach_ends = |m: &Matcher, shape: &mut Vec<DVec2>, i: usize| {
        let Some(&p) = on_shape[i].first() else {
            return;
        };
        let stops = &feed.network.patterns[p].stops;
        let id = |s: &PatternStop| feed.network.stops[s.stop.ix()].id.as_str();
        for s in stops {
            let bay = measured().bays.iter().find(|b| b.stop_id == id(s));
            bay.into_iter().for_each(|b| ends::slide(shape, b));
        }
        let placed = stops_of(p);
        let last = stops.len() - 1;
        for (k, &(at, part)) in placed.iter().enumerate() {
            let end = k == 0 || k == last;
            if !end && !MISSED.contains(&id(&stops[k])) {
                continue;
            }
            let long = geom::length(shape);
            // A detour before this changed the length.
            let off = 500.0 + (long - geom::length(&feed.shapes[i].points)).abs();
            let stop = ends::End {
                shape: &feed.shapes[i].id,
                id: id(&stops[k]),
                at,
                traveled: (part * long, off),
            };
            let led = if end {
                ends::lead(m, shape, &stop, k > 0)
            } else {
                ends::call(m, shape, &stop)
            };
            if let Some(led) = led {
                *shape = led;
            }
        }
    };
    let matched: Vec<(Vec<Leg>, Vec<DVec2>)> = feed
        .shapes
        .par_iter()
        .enumerate()
        .map(|(i, raw)| {
            let berthed =
                (raw.mode == Mode::CommuterRail).then(|| rail_matcher(rails, raw.mode, &berths(i)));
            let m = berthed.as_ref().unwrap_or(matcher(raw.mode));
            let first_stop = on_shape[i].first().and_then(|&p| {
                let stop = feed.network.patterns[p].stops.first()?.stop;
                Some(feed.network.stops[stop.ix()].id.as_str())
            });
            let moved = (raw.mode == Mode::Bus)
                .then(|| restart(&raw.points, first_stop?))
                .flatten();
            let straight = paths::unfold(moved.as_deref().unwrap_or(&raw.points));
            let fixed = (raw.mode == Mode::Bus)
                .then(|| detour(m, &straight))
                .flatten();
            let points = fixed.unwrap_or(straight);
            let redrawn = (raw.mode == Mode::Bus)
                .then(|| redraw(m, &points, &ends_of(i)))
                .flatten();
            let mut points = redrawn.unwrap_or(points);
            if raw.mode == Mode::Bus {
                reach_ends(m, &mut points, i);
            }
            let points = &points[..];
            let mut legs = m.matches(points);
            let ramped = (raw.mode == Mode::Bus)
                .then(|| take_ramps(m, roads, &legs, points))
                .flatten();
            let points = ramped.as_deref().unwrap_or(points);
            if ramped.is_some() {
                legs = m.matches(points);
            }
            if legs.is_empty() {
                legs = vec![Leg {
                    arc: None,
                    start: 0.0,
                    end: geom::length(points),
                }];
            }
            (legs, points.to_vec())
        })
        .collect();
    let buses = feed.shapes.iter().zip(&matched);
    let ridden: HashSet<usize> = buses
        .filter(|(s, _)| s.mode == Mode::Bus)
        .flat_map(|(_, (legs, _))| legs.iter().filter_map(|l| l.arc))
        .map(|a| a as usize / 2)
        .collect();
    make_room(roads, &ridden);
    let roads = &*roads;
    let mut graph = pack_roads(roads);
    let rebuilt = rebuilt(roads)?;
    let outlines = pavement::load(data)?;
    let corners = corners::measure(graph.clone(), &ridden, &rebuilt, &outlines)?;
    graph.corners.clone_from(&corners);
    let drifts: HashMap<usize, Drift> = ridden
        .par_iter()
        .map(|&e| (e, Drift::new(&graph, EdgeIx(e as u32))))
        .collect();
    let surface = SurfaceBuilder::new(Arc::new(graph), Arc::default());
    /// Meters from a path to a stop which tell that buses do not reach the curb.
    const FAR: f64 = 8.0;
    let done: Vec<Out> = feed
        .shapes
        .par_iter()
        .zip(&matched)
        .enumerate()
        .map(|(i, (raw, (legs, points)))| {
            let patterns: Vec<Vec<(DVec2, f64)>> =
                on_shape[i].iter().map(|&p| stops_of(p)).collect();
            let m = matcher(raw.mode);
            let net = &feed.network;
            let mut buses: Vec<Bus> = Vec::new();
            for &p in &on_shape[i] {
                let route = &net.routes[net.patterns[p].route.ix()];
                for &b in turns::buses(&route.short_name) {
                    if !buses.contains(&b) {
                        buses.push(b);
                    }
                }
            }
            let draw = |sharp: &[DVec2]| {
                let mut path =
                    paths::bus_path(m, roads, &drifts, legs, points, dem, &patterns, sharp);
                let beside = |path: &paths::Path| Beside {
                    flat: path.pts.iter().map(|p| p.truncate()).collect(),
                    dist: path.dist.clone(),
                    along: path.legs.clone(),
                    legs,
                    roads,
                    drifts: &drifts,
                    surface: &surface,
                };
                let old = beside(&path);
                let paved = |s: f64, reach: f64| old.paved(s, reach);
                let mut left = turns::left_over(&path, &buses, paved);
                let mut now = beside(&path);
                if !left.is_empty() {
                    let places: Vec<DVec2> = left.iter().map(|o| o.0).collect();
                    let stops = old.stops(&patterns);
                    let room = |s| old.room(s, true);
                    turns::redraw_left(&mut path, &places, &buses, &stops, room, paved);
                    now = beside(&path);
                    left = turns::left_over(&path, &buses, |s, reach| now.paved(s, reach));
                }
                let paved = |s: f64, reach: f64| now.paved(s, reach);
                let (swings, turned) = turns::redraw(
                    &mut path,
                    &buses,
                    &now.stops(&patterns),
                    |s| now.room(s, false),
                    paved,
                    |from, to| now.island(from, to),
                );
                let right = turned.iter().filter_map(|t| Some((t.at, t.over()?)));
                let over: Vec<(DVec2, f64)> = left.into_iter().chain(right).collect();
                ((path, swings, turned), over)
            };
            let (path, swings, turned) = if raw.mode == Mode::Bus {
                best(draw)
            } else {
                let z = |e: usize| rails.edges[e].z.clone();
                let path = paths::rail_path(m, &z, legs, points, dem);
                (path, Vec::new(), Vec::new())
            };
            let flat: Vec<DVec2> = path.pts.iter().map(|p| p.truncate()).collect();
            let mut q = quality(m, legs, points, &flat);
            for (k, a) in path.pts.iter().enumerate() {
                let j = path.dist.partition_point(|d| *d < path.dist[k] + 20.0);
                let Some(b) = path.pts.get(j) else { break };
                let g = (b.z - a.z) / (path.dist[j] - path.dist[k]);
                if g.abs() > q.grade.abs() {
                    (q.grade, q.grade_at) = (g, a.truncate());
                }
            }
            let stops: Vec<(usize, Vec<f64>)> = on_shape[i]
                .iter()
                .zip(&patterns)
                .map(|(&p, s)| (p, paths::locate(&flat, &path.dist, s)))
                .collect();
            for ((_, at), want) in stops.iter().zip(&patterns) {
                for (s, w) in at.iter().zip(want) {
                    let gap = geom::point_at(&flat, &path.dist, *s).0.distance(w.0);
                    if raw.mode == Mode::Bus && gap > FAR {
                        let at = geo::unproject(w.0);
                        info!(shape = raw.id.as_str(), ?at, gap, "a path misses a stop");
                    }
                    q.stop_gap += gap;
                    q.stops += 1.0;
                }
            }
            Out {
                shape: Shape {
                    id: raw.id.clone(),
                    path: path.pts.iter().map(|p| f3(*p)).collect(),
                    dist: path.dist.iter().map(|d| *d as f32).collect(),
                    swings,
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
                turned,
            }
        })
        .collect();

    let mut flats = Vec::new();
    let mut quality = Vec::new();
    let mut turned = Vec::new();
    for o in done {
        for (p, at) in o.stops {
            for (s, d) in feed.network.patterns[p].stops.iter_mut().zip(at) {
                s.dist = d as f32;
            }
        }
        feed.network.shapes.push(o.shape);
        flats.push(o.flat);
        quality.push(o.quality);
        turned.push(o.turned);
    }
    report_turns(data, &feed.network, &turned)?;
    report(data, feed, &quality)?;
    Ok((flats, corners))
}

/// What lies beside a path, by meters along that path.
struct Beside<'a> {
    flat: Vec<DVec2>,
    dist: Vec<f64>,
    /// As in [`paths::Path::legs`].
    along: Vec<(usize, f64, f64)>,
    legs: &'a [Leg],
    roads: &'a Roads,
    drifts: &'a HashMap<usize, Drift>,
    surface: &'a SurfaceBuilder,
}

impl Beside<'_> {
    fn stops(&self, patterns: &[Vec<(DVec2, f64)>]) -> Vec<f64> {
        let mut stops: Vec<f64> = patterns
            .iter()
            .flat_map(|s| paths::locate(&self.flat, &self.dist, s))
            .collect();
        stops.sort_by(f64::total_cmp);
        stops
    }

    fn leg(&self, s: f64) -> usize {
        let after = self.along.partition_point(|l| l.2 <= s);
        after.min(self.along.len() - 1)
    }

    fn arc(&self, s: f64) -> Option<u32> {
        self.legs[self.along[self.leg(s)].0].arc
    }

    /// See [`turns::room`].
    fn room(&self, s: f64, mirrored: bool) -> Option<turns::Room> {
        let arc = self.arc(s)?;
        let edge = &self.roads.edges[arc as usize / 2];
        let drift = &self.drifts[&(arc as usize / 2)];
        let mut at = geom::point_at(&self.flat, &self.dist, s);
        if mirrored {
            at = (turns::mirror(at.0), turns::mirror(at.1));
        }
        Some(turns::room(edge, drift, arc & 1 == 0, at.0, at.1, mirrored))
    }

    fn paved(&self, s: f64, reach: f64) -> Option<Paved> {
        // The path may leave the roads at the corner itself.
        let mut back = self.along[..=self.leg(s)].iter().rev();
        let road = back.find_map(|l| self.legs[l.0].arc)?;
        let part = self.surface.part(EdgeIx(road / 2));
        let at = geom::point_at(&self.flat, &self.dist, s).0;
        Some(self.surface.paved(at, reach, part))
    }

    /// The curb to the left of the slip lanes between two places.
    fn island(&self, from: f64, to: f64) -> Vec<DVec2> {
        let end = self.dist[self.dist.len() - 1];
        let (from, to) = (from.max(0.0), to.min(end));
        let slip = |s: f64| {
            let arc = self.arc(s)?;
            let link = self.roads.edges[arc as usize / 2].attr.link;
            Some((arc, self.room(s, false).filter(|_| link)?.edge.0))
        };
        let places = (0..=(to - from).max(0.0) as usize).map(|i| from + i as f64);
        let mut edge: Vec<(u32, DVec2)> = places.filter_map(slip).collect();
        let Some(&(arc, at)) = edge.get(edge.len() / 2) else {
            return vec![];
        };
        // Near its ends, a slip lane lies on the streets.
        let part = self.surface.part(EdgeIx(arc / 2));
        let streets = self.surface.streets(at, to - from, part);
        edge.retain(|(_, p)| streets.gap(*p) < -0.3);
        edge.into_iter().map(|(_, p)| p).collect()
    }
}

/// Draws a path, and draws those turns tighter which run over the curb, where that
/// helps.  `draw` takes the corners to tighten, and also returns the turns over the
/// curb, with the meters.
fn best<T>(draw: impl Fn(&[DVec2]) -> (T, Vec<(DVec2, f64)>)) -> T {
    /// Meters between the same turn on two paths.
    const SAME: f64 = 15.0;
    let (first, over) = draw(&[]);
    if over.is_empty() {
        return first;
    }
    let all: Vec<DVec2> = over.iter().map(|o| o.0).collect();
    let (second, left) = draw(&all);
    let better = |&&(at, by): &&(DVec2, f64)| {
        let still = left.iter().filter(|o| o.0.distance(at) < SAME);
        still.map(|o| o.1).fold(0.0, f64::max) < by - 0.2
    };
    let some: Vec<DVec2> = over.iter().filter(better).map(|o| o.0).collect();
    match some.len() {
        0 => first,
        k if k == all.len() => second,
        _ => draw(&some).0,
    }
}

/// Lists what became of every right turn of the buses, by shape.
fn report_turns(data: &Path, net: &Network, turned: &[Vec<Outcome>]) -> Result<()> {
    let mut routes: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); turned.len()];
    for p in &net.patterns {
        routes[p.shape.ix()].insert(&net.routes[p.route.ix()].short_name);
    }
    let mut text = "routes\tshape\tlat\tlon\tresult\troom_before\troom\tleft_old_street\t\
                    left_new_street\toncoming_old_street\toncoming_new_street\tfar_curb\n"
        .to_owned();
    for ((routes, shape), turns) in routes.iter().zip(&net.shapes).zip(turned) {
        let routes = routes.iter().copied().collect::<Vec<_>>().join(" ");
        for t in turns {
            let (lat, lon) = geo::unproject(t.at);
            let before = t.before.map_or(String::new(), |b| format!("{b:.2}"));
            let rest = match t.done {
                Done::Fits => format!("fits\t{before}\t{before}\t\t\t\t\t"),
                Done::Left(why) => format!("{why:?}\t{before}\t{before}\t\t\t\t\t"),
                Done::Drawn {
                    room,
                    wide: [a, b],
                    against: [c, d],
                    beyond,
                } => format!(
                    "drawn\t{before}\t{room:.2}\t{a:.2}\t{b:.2}\t{c:.2}\t{d:.2}\t{beyond:.2}"
                ),
            };
            writeln!(text, "{routes}\t{}\t{lat:.6}\t{lon:.6}\t{rest}", shape.id)?;
        }
    }
    pack::replace(&data.join("cache/turn-report.tsv"), text.as_bytes())?;
    Ok(())
}

fn report(data: &Path, feed: &Feed, quality: &[Quality]) -> Result<()> {
    let net = &feed.network;
    for s in &net.shapes {
        for (from, to) in folds::find(s) {
            warn!(
                "shape {} runs back over itself from {from:.0} to {to:.0} m",
                s.id
            );
        }
    }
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
            t.trouble_at = t.trouble_at.or(q.trouble_at);
            t.deviation += q.deviation * q.length;
            t.stop_gap += q.stop_gap;
            t.stops += q.stops;
            if q.grade.abs() > t.grade.abs() {
                (t.grade, t.grade_at) = (q.grade, q.grade_at);
            }
            if q.worst > t.worst {
                (t.worst, t.worst_at) = (q.worst, q.worst_at);
            }
        }
        lines.push((r, t));
    }
    lines.sort_by(|a, b| (b.1.off / b.1.length).total_cmp(&(a.1.off / a.1.length)));
    let mut text = String::from(
        "route\tkm\toff_graph_pct\twrong_way_m\tmean_deviation_m\tworst_m\tworst_at\tstop_gap_m\ttrouble_at\tsteepest_pct\tsteepest_at\n",
    );
    for (r, q) in &lines {
        let (lat, lon) = geo::unproject(q.worst_at);
        let (glat, glon) = geo::unproject(q.grade_at);
        let trouble = q.trouble_at.map_or(String::new(), |p| {
            let (lat, lon) = geo::unproject(p);
            format!("{lat:.5},{lon:.5}")
        });
        text += &format!(
            "{}\t{:.0}\t{:.2}\t{:.0}\t{:.1}\t{:.0}\t{lat:.5},{lon:.5}\t{:.1}\t{trouble}\t{:.1}\t{glat:.5},{glon:.5}\n",
            r.short_name,
            q.length / 1000.0,
            100.0 * q.off / q.length,
            q.wrong_way,
            q.deviation / q.length,
            q.worst,
            q.stop_gap / q.stops.max(1.0),
            100.0 * q.grade
        );
    }
    pack::replace(&data.join("cache/match-report.tsv"), text.as_bytes())?;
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

/// `off` is the most that the line moves sideways, in meters.
fn simplified(pts: &[DVec2], z: &[f64], off: f64) -> Vec<[f32; 3]> {
    let z = z.iter().copied().chain(std::iter::repeat(0.0));
    let full: Vec<DVec3> = pts.iter().zip(z).map(|(p, z)| p.extend(z)).collect();
    geom::simplify(&full, off, 0.04, 60.0)
        .into_iter()
        .map(|i| f3(full[i]))
        .collect()
}

pub fn pack_roads(roads: &Roads) -> RoadGraph {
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
                points: simplified(&e.pts, &e.z, 0.04),
                ..e.attr.clone()
            })
            .collect(),
        names: roads.names.clone(),
        bans: roads.bans(),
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
        shoulders: vec![],
        corners: vec![],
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
                points: simplified(&e.pts, &e.z, 0.01),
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

/// Bus stops named as stations, with the direction of travel.
fn stations(feed: &Feed) -> Vec<(DVec2, DVec2)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in &feed.network.patterns {
        let shape = &feed.shapes[p.shape.ix()];
        for s in &p.stops {
            let named = feed.network.stops[s.stop.ix()].name.ends_with(" Station");
            if shape.mode != Mode::Bus || !named || !seen.insert(s.stop) {
                continue;
            }
            let at = feed.stop_pos[s.stop.ix()];
            let near = shape.points.windows(2).min_by(|a, b| {
                let d = |w: &[DVec2]| geom::seg_dist(at, w[0], w[1]).0;
                d(a).total_cmp(&d(b))
            });
            if let Some(w) = near {
                out.push((at, (w[1] - w[0]).normalize_or_zero()));
            }
        }
    }
    out
}

pub fn build(data: &Path, opt: &Options) -> Result<()> {
    let mut t = Timer(Instant::now());
    let sources = data.join("sources");
    let gtfs = sources.join("google_transit.zip");
    let pbf = sources.join("colorado-latest.osm.pbf");
    let timetable = format!(
        "{FEED_VERSION} {} {}",
        fingerprint(&gtfs)?,
        restored::fingerprint()?
    );
    let cache = data.join("cache");
    fs::create_dir_all(&cache)?;
    let mut feed: Feed = cached(data, "feed.bin", &timetable, || {
        Feed::read(&gtfs, &cache.join("restored-report.tsv"))
    })?;
    for (s, p) in feed.network.stops.iter().zip(&mut feed.stop_pos) {
        if let Some(b) = measured().bays.iter().find(|b| b.stop_id == s.id) {
            *p = b.sign;
        }
    }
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
        || {
            let key = format!("{OSM_VERSION} {key}");
            cached(data, "osm.bin", &key, || Osm::extract(&pbf, bounds))
        },
        || {
            let key = format!("{} {}", bounds.0, bounds.1);
            cached(data, "dem.bin", &key, || {
                Raster::district(&sources, bounds, TILE_SIZE / TERRAIN_CELLS as f64)
            })
        },
    );
    let (mut osm, mut dem): (Osm, Raster) = (osm?, dem?);
    dem.restore_dam();
    realign(&mut osm)?;
    halls::clear(&mut dem, &osm);
    close_dam(&mut osm);
    t.lap("OpenStreetMap and elevation");

    let traces = traced::text(opt.traces.as_deref())?;
    let key = format!(
        "{GRAPH_VERSION} {key} {timetable} {} {} {:?} {}",
        layers::fingerprint(&sources, &["denver-signals", "denver-transit-lanes"]),
        lanes::fingerprint(data)?,
        opt.bbox,
        traced::fingerprint(&traces),
    );
    let (mut roads, rails): (Roads, Rails) = cached(data, "graph.bin", &key, || {
        let signals: Vec<DVec2> = layers::read(&sources, "denver-signals")?
            .iter()
            .filter(|f| matches!(f.text("SIGNAL_STATUS"), "" | "IN USE"))
            .map(|f| f.parts[0][0])
            .collect();
        let mut roads = roads::build(&osm, &mask, &near, &signals);
        city_bus_lanes(&mut roads, &layers::read(&sources, "denver-transit-lanes")?);
        let repaved = paving::correct(&mut roads)?;
        info!("{repaved} roads with a surface from aerial photos");
        let known = lanes::correct(&mut roads)?;
        let measured = Measured::new(&roads, &measured_ways()?);
        let outlines = pavement::load(data)?;
        lanes::fit(&mut roads, &outlines, &known, &osm);
        let (lines, walks) = (pavement::lines(data)?, pavement::walks(data)?);
        curbing::mark(&mut roads, &outlines, &lines, &walks);
        info!(
            "{} edges of divided streets moved apart",
            apart::part(&mut roads)
        );
        let wide = shoulders::needed(&pack_roads(&roads))?;
        lanes::widen(&mut roads, &wide);
        let graph = pack_roads(&roads);
        let grown = glide::lengthen(&mut roads, &graph);
        info!("{grown} short pieces of freeways beside forks lengthened");
        let graph = pack_roads(&roads);
        info!(
            "{} roads of freeways straightened",
            glide::straighten(&mut roads, &graph)
        );
        let graph = pack_roads(&roads);
        info!(
            "{} roads of freeways moved off the one beside them",
            apart::part_lanes(&mut roads, &graph)
        );
        measured.restore(&mut roads);
        let graph = pack_roads(&roads);
        whole::lay(&mut roads, &graph, &outlines, &osm, &placed()?);
        info!(
            "{:.1} km of traced streets",
            traced::lay(&mut roads, &traces)? / 1e3
        );
        let platforms = busways::build(&mut roads, &stations(&feed));
        info!("{platforms} platforms beside center-running bus lanes");
        info!(
            "{} footways moved off the pavement",
            apart::clear_walks(&mut roads)
        );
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
        profiles(data, &osm, &dem, &mut roads, &mut rails)?;
        // Track outside the lanes keeps the heights of the terrain.
        for r in rails.edges.iter_mut().filter(|r| paved(r)) {
            r.attr.in_street = true;
        }
        pave_crossovers(&mut rails);
        let decks = sidewalks::level(&mut roads);
        info!("{decks} sidewalks on bridges, level with the lanes");
        Ok((roads, rails))
    })?;
    t.lap("graphs and vertical profiles");

    if let Some((a, b)) = opt.bbox {
        clip_shapes(&mut feed, a, b);
    }
    let (flats, corners) = shape_paths(data, &mut feed, &mut roads, &rails, &dem)?;
    t.lap("map matching");

    let pack_dir = data.join("pack");
    let grader = tiles::Grader::new(&dem, &roads, &rails);
    grader.drape_footways(&mut roads, &mask);
    let grader = tiles::Grader::new(&dem, &roads, &rails);
    let added = hop::add_stops(&mut feed)?;
    let served = tiles::place_stops(&mut feed, &flats, &roads, &grader, &added);
    pack::save(&pack_dir.join("network.bin"), &feed.network)?;
    let (riders, text) = ridership::build(&feed.network)?;
    pack::save(&pack_dir.join("ridership.bin"), &riders)?;
    info!("ridership:\n{text}");
    let mut packed = pack_roads(&roads);
    packed.shoulders = shoulders::build(&packed)?;
    packed.corners = corners;
    let packed_rails = pack_rails(&rails);
    let (a, b) = rayon::join(
        || pack::save(&pack_dir.join("roads.bin"), &packed),
        || pack::save(&pack_dir.join("rails.bin"), &packed_rails),
    );
    a?;
    b?;
    t.lap("network, road, and rail packs");

    if opt.tiles {
        let signs = shoulders::signs(&packed);
        let surface = SurfaceBuilder::new(Arc::new(packed), Arc::new(packed_rails));
        tiles::build(
            &tiles::Inputs {
                corners: &surface.rounded(),
                paint: {
                    let rebuilt = rebuilt(&roads)?;
                    let lines = rebuilt.iter().map(|&e| (0, &roads.edges[e].pts[..]));
                    let paint =
                        islands::painted(&surface, &pavement::load(data)?, &geom::index(lines));
                    info!("{} gaps between lanes which are only paint", paint.len());
                    paint
                },
                sources: &sources,
                pack_dir: &pack_dir,
                osm: &osm,
                roads: &roads,
                rails: &rails,
                feed: &feed,
                served: &served,
                shoulder_signs: &signs,
                mask: &mask,
                partial: opt.bbox.is_some(),
            },
            &grader,
        )?;
        t.lap("tiles");
        ground::build(data)?;
        t.lap("ground");
        boarding::check(data)?;
        t.lap("heights at stops");
    }
    let horizon: PathBuf = pack_dir.join("horizon.bin");
    if opt.bbox.is_none() && pack::load::<Horizon>(&horizon).is_err() {
        pack::save(&horizon, &dem::horizon(&sources)?)?;
        t.lap("horizon");
    }
    Ok(())
}

/// Ways whose lanes `realigned-ways.toml` measures.
fn measured_ways() -> Result<HashSet<i64>> {
    #[derive(serde::Deserialize)]
    struct File {
        redrawn: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        way: i64,
        lanes: Option<String>,
    }
    let file: File = toml::from_str(REALIGNED).context("parsing realigned-ways.toml")?;
    let ways = file.redrawn.into_iter().filter(|e| e.lanes.is_some());
    Ok(ways.map(|e| e.way).collect())
}

/// Ways which `realigned-ways.toml` places by hand.
fn placed() -> Result<HashSet<i64>> {
    #[derive(serde::Deserialize)]
    struct Entry {
        way: Option<i64>,
        #[serde(default)]
        ways: Vec<i64>,
    }
    let file: HashMap<String, Vec<Entry>> =
        toml::from_str(REALIGNED).context("parsing realigned-ways.toml")?;
    // Divided ways gain a half with the negative number.
    let ways = file.into_values().flatten();
    let ways = ways.flat_map(|e| e.ways.into_iter().chain(e.way));
    Ok(ways.flat_map(|w| [w, -w]).collect())
}

/// Edges whose curbs moved after DRCOG's survey of 2022: ways placed by hand, and
/// Colfax Avenue with LYNX, from Broadway to Colorado Boulevard.
fn rebuilt(roads: &Roads) -> Result<HashSet<usize>> {
    let placed = placed()?;
    let [west, east] = [-104.9874, -104.9403].map(|lon| geo::project(39.74, lon).x);
    let lynx = |e: &roads::Edge| {
        let name = e.attr.name.map(|n| roads.names[n as usize].as_str());
        name == Some("East Colfax Avenue") && e.pts.iter().any(|p| p.x > west && p.x < east)
    };
    let edges = roads.edges.iter().enumerate();
    Ok(edges
        .filter(|(_, e)| placed.contains(&e.way) || lynx(e))
        .map(|(i, _)| i)
        .collect())
}

/// Moves the ways that aerial photos show elsewhere.
fn realign(osm: &mut Osm) -> Result<()> {
    #[derive(serde::Deserialize)]
    struct File {
        realigned: Vec<Realigned>,
        redrawn: Vec<Redrawn>,
        divided: Vec<Divided>,
        gone: Vec<Gone>,
        added: Vec<Added>,
    }
    #[derive(serde::Deserialize)]
    struct Gone {
        way: i64,
    }
    #[derive(serde::Deserialize)]
    struct Realigned {
        ways: Vec<i64>,
        #[serde(default)]
        line: Vec<[f64; 2]>,
        #[serde(default)]
        part: bool,
        shift: Option<Shift>,
    }
    #[derive(serde::Deserialize)]
    struct Shift {
        by: [f64; 2],
        center: [f64; 2],
        radius: f64,
        fade: f64,
    }
    #[derive(serde::Deserialize)]
    struct Redrawn {
        way: i64,
        line: Vec<[f64; 2]>,
        onto: Option<i64>,
        lane: Option<f64>,
        lanes: Option<String>,
        #[serde(default)]
        signal: bool,
    }
    #[derive(serde::Deserialize)]
    struct Divided {
        way: i64,
        onto: i64,
        line: Vec<[f64; 2]>,
        lane: f64,
    }
    #[derive(serde::Deserialize)]
    struct Added {
        way: i64,
        class: String,
        private: bool,
        line: Vec<[f64; 2]>,
        lane: f64,
    }
    let file: File = toml::from_str(REALIGNED).context("parsing realigned-ways.toml")?;
    osm.ways.retain(|w| file.gone.iter().all(|g| g.way != w.id));
    let widths = underpasses::measured().iter().flat_map(|u| &u.widths);
    for (way, meters) in widths {
        for w in osm.ways.iter_mut().filter(|w| w.id == *way) {
            w.tags.set("width", &meters.to_string());
        }
    }
    let project =
        |line: &[[f64; 2]]| -> Vec<DVec2> { line.iter().map(|p| project(p[0], p[1])).collect() };
    let open = underpasses::measured().iter().flat_map(|u| &u.open);
    for way in open {
        for w in osm.ways.iter_mut().filter(|w| w.id == *way) {
            w.tags.0.retain(|(k, _)| &**k != "tunnel");
        }
    }
    for d in file.divided {
        let line = project(&d.line);
        divide(osm, d.way, d.onto, &line).with_context(|| format!("dividing way {}", d.way))?;
        one_lane(osm, -d.way, d.lane);
    }
    for a in file.added {
        let mut tags = Tags::default();
        tags.set("highway", &a.class);
        tags.set("lanes", "2");
        tags.set(roads::LANE_WIDTH, &a.lane.to_string());
        if a.private {
            tags.set("access", "private");
        }
        add_way(osm, a.way, project(&a.line), tags);
    }
    for r in file.redrawn {
        let line = project(&r.line);
        if let (Some(onto), Some(&end)) = (r.onto, line.last()) {
            join(osm, r.way, onto, end);
        }
        redraw_way(osm, r.way, &line).with_context(|| format!("redrawing way {}", r.way))?;
        if let Some(width) = r.lane {
            one_lane(osm, r.way, width);
        }
        if let Some(text) = r.lanes {
            lanes::parse(&text).with_context(|| format!("lanes of way {}", r.way))?;
            for w in osm.ways.iter_mut().filter(|w| w.id == r.way) {
                w.tags.set(roads::LANES, &text);
            }
        }
        if r.signal {
            let mine = osm.ways.iter().filter(|w| w.id == r.way);
            for n in mine.flat_map(|w| &w.nodes) {
                if let Some(t) = osm
                    .node_tags
                    .get_mut(n)
                    .filter(|t| t.is("highway", "crossing"))
                {
                    t.set("crossing", "traffic_signals");
                }
            }
            // The street which the way joins has the same signal.
            let last = osm.ways.iter().find(|w| w.id == r.way);
            if let Some(&n) = last.and_then(|w| w.nodes.last()) {
                let t = osm.node_tags.entry(n).or_default();
                t.set("highway", "traffic_signals");
            }
        }
    }
    for r in file.realigned {
        let line = project(&r.line);
        let nodes: HashSet<u32> = osm
            .ways
            .iter()
            .filter(|w| r.ways.contains(&w.id))
            .flat_map(|w| w.nodes.iter().copied())
            .collect();
        for n in nodes {
            let p = &mut osm.pos[n as usize];
            if let Some(s) = &r.shift {
                let far = p.distance(geo::project(s.center[0], s.center[1])) - s.radius;
                *p += DVec2::from(s.by) * (1.0 - far / s.fade).clamp(0.0, 1.0);
            }
            let near = line
                .windows(2)
                .map(|w| (geom::seg_dist(*p, w[0], w[1]), w))
                .min_by(|a, b| a.0.0.total_cmp(&b.0.0));
            if let Some(((_, t), w)) = near {
                let to = w[0].lerp(w[1], t);
                if !(r.part && (to == line[0] || to == line[line.len() - 1])) {
                    *p = to;
                }
            }
        }
    }
    Ok(())
}

fn one_lane(osm: &mut Osm, way: i64, width: f64) {
    for w in osm.ways.iter_mut().filter(|w| w.id == way) {
        w.tags.set("oneway", "yes");
        w.tags.set("lanes", "1");
        w.tags.set(roads::LANE_WIDTH, &width.to_string());
    }
}

/// Adds the way `-way` for the opposite direction, along `line`.  Ways which cross
/// `way` cross both, and `onto` starts where the new way ends.
fn divide(osm: &mut Osm, way: i64, onto: i64, line: &[DVec2]) -> Result<()> {
    let Some(old) = osm.ways.iter().find(|w| w.id == way).cloned() else {
        return Ok(());
    };
    let (Some(&first), Some(&last)) = (old.nodes.first(), old.nodes.last()) else {
        return Ok(());
    };
    let twin = |osm: &mut Osm, n: u32, p: DVec2| {
        let new = osm.pos.len() as u32;
        osm.pos.push(p);
        if let Some(t) = osm.node_tags.get(&n).cloned() {
            osm.node_tags.insert(new, t);
        }
        new
    };
    let mut nodes = vec![last];
    for &n in old.nodes[1..old.nodes.len() - 1].iter().rev() {
        let p = osm.pos[n as usize];
        let near = line.windows(2).map(|w| {
            let (d, t) = geom::seg_dist(p, w[0], w[1]);
            (d, w[0].lerp(w[1], t))
        });
        let Some((_, q)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            continue;
        };
        let across = |w: &Way| w.id != way && w.nodes.contains(&n);
        let Some(i) = osm.ways.iter().position(across) else {
            continue;
        };
        let new = twin(osm, n, q);
        nodes.push(new);
        let at = osm.ways[i].nodes.iter().position(|m| *m == n).unwrap_or(0);
        let next = osm.ways[i].nodes.get(at + 1);
        let ahead = next.is_some_and(|m| (osm.pos[*m as usize] - p).dot(q - p) > 0.0);
        osm.ways[i].nodes.insert(at + usize::from(ahead), new);
    }
    let end = twin(osm, first, line[line.len() - 1]);
    nodes.push(end);
    if let Some(w) = osm.ways.iter_mut().find(|w| w.id == onto) {
        w.nodes[0] = end;
    }
    osm.ways.push(Way {
        id: -way,
        nodes,
        tags: old.tags,
    });
    redraw_way(osm, -way, line)
}

/// Ends `way` on `onto`, at a new node near `p`.
fn join(osm: &mut Osm, way: i64, onto: i64, p: DVec2) {
    let find = |id: i64| osm.ways.iter().position(|w| w.id == id);
    let (Some(way), Some(onto)) = (find(way), find(onto)) else {
        return;
    };
    let line = osm.ways[onto].nodes.windows(2).enumerate().map(|(i, n)| {
        let [a, b] = [n[0], n[1]].map(|n| osm.pos[n as usize]);
        let (d, t) = geom::seg_dist(p, a, b);
        (d, i + 1, a.lerp(b, t))
    });
    let Some((_, i, q)) = line.min_by(|a, b| a.0.total_cmp(&b.0)) else {
        return;
    };
    let new = osm.pos.len() as u32;
    osm.pos.push(q);
    osm.ways[onto].nodes.insert(i, new);
    if let Some(last) = osm.ways[way].nodes.last_mut() {
        *last = new;
    }
}

/// Adds a way along `line`, whose ends move onto the street beside them.
fn add_way(osm: &mut Osm, id: i64, mut line: Vec<DVec2>, tags: Tags) {
    /// Meters from an end to the middle of the street there.
    const REACH: f64 = 5.0;
    let last = line.len() - 1;
    let ends = [0, last].map(|e| {
        let streets = osm.ways.iter().enumerate();
        let streets = streets
            .filter(|(_, w)| roads::classify(&w.tags).is_some_and(|(class, _)| class.drivable()));
        let pieces = streets.flat_map(|(w, way)| (1..way.nodes.len()).map(move |i| (w, i)));
        let near = pieces.map(|(w, i)| {
            let [a, b] = [i - 1, i].map(|i| osm.pos[osm.ways[w].nodes[i] as usize]);
            let (d, t) = geom::seg_dist(line[e], a, b);
            (d, w, i, a.lerp(b, t))
        });
        let near = near.filter(|n| n.0 < REACH);
        let Some((_, w, i, p)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            osm.pos.push(line[e]);
            return osm.pos.len() as u32 - 1;
        };
        let node = node_at(osm, w, i, p);
        line[e] = osm.pos[node as usize];
        node
    });
    let cum = geom::cumulative(&line);
    let inner = 1.0..cum[last] - 1.0;
    let mut met = Vec::new();
    for (w, way) in osm.ways.iter().enumerate() {
        if !way.tags.has("highway") {
            continue;
        }
        for i in 1..way.nodes.len() {
            let [a, b] = [i - 1, i].map(|i| osm.pos[way.nodes[i] as usize]);
            for (l, s) in line.windows(2).zip(&cum) {
                if let Some(t) = crossing(l[0], l[1], a, b) {
                    let s = s + t * l[0].distance(l[1]);
                    if inner.contains(&s) {
                        met.push((w, i, s, l[0].lerp(l[1], t)));
                    }
                }
            }
        }
    }
    let mut along = vec![(0.0, ends[0]), (cum[last], ends[1])];
    // From the last piece of a way to the first, since new nodes move those
    // which follow.
    for (w, i, s, p) in met.into_iter().rev() {
        let node = node_at(osm, w, i, p);
        if along.iter().all(|a| a.1 != node) {
            along.push((s, node));
        }
    }
    for (p, &s) in line.iter().zip(&cum) {
        if along.iter().all(|a| (a.0 - s).abs() > 1.0) {
            along.push((s, osm.pos.len() as u32));
            osm.pos.push(*p);
        }
    }
    along.sort_by(|a, b| a.0.total_cmp(&b.0));
    let nodes = along.into_iter().map(|a| a.1).collect();
    osm.ways.push(Way { id, nodes, tags });
}

/// The node of a way at `p`, on the piece before the way's node `i`.
fn node_at(osm: &mut Osm, way: usize, i: usize, p: DVec2) -> u32 {
    let nodes = &mut osm.ways[way].nodes;
    let near = |n: &u32| osm.pos[*n as usize].distance(p) < 1.0;
    if let Some(n) = [nodes[i - 1], nodes[i]].into_iter().find(near) {
        return n;
    }
    let new = osm.pos.len() as u32;
    osm.pos.push(p);
    nodes.insert(i, new);
    new
}

/// How far from `a` to `b`, from 0 to 1, the line from `c` to `d` crosses.
fn crossing(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Option<f64> {
    let (u, v) = (b - a, d - c);
    let across = u.perp_dot(v);
    let t = (c - a).perp_dot(v) / across;
    let s = (c - a).perp_dot(u) / across;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s)).then_some(t)
}

/// Lays a way along `line` from end to end.
fn redraw_way(osm: &mut Osm, way: i64, line: &[DVec2]) -> Result<()> {
    // Parts of an extract may leave the way out.
    let Some(i) = osm.ways.iter().position(|w| w.id == way) else {
        return Ok(());
    };
    let shared: HashSet<u32> = osm
        .ways
        .iter()
        .filter(|w| w.id != way)
        .flat_map(|w| w.nodes.iter().copied())
        .collect();
    let w = &mut osm.ways[i];
    let ends = [w.nodes.first(), w.nodes.last()].map(|n| n.copied());
    w.nodes.retain(|n| {
        ends.contains(&Some(*n)) || shared.contains(n) || osm.node_tags.contains_key(n)
    });
    let cum = geom::cumulative(line);
    let (n, last) = (w.nodes.len(), cum.len() - 1);
    ensure!(n >= 2 && last >= 1, "too short");
    let mut along: Vec<(f64, u32)> = Vec::new();
    for (i, &node) in w.nodes.iter().enumerate() {
        let p = &mut osm.pos[node as usize];
        let s = match i {
            0 => 0.0,
            i if i + 1 == n => cum[last],
            _ => {
                let near = line.windows(2).zip(&cum).map(|(w, s)| {
                    let (d, t) = geom::seg_dist(*p, w[0], w[1]);
                    (d, s + t * w[0].distance(w[1]))
                });
                near.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |n| n.1)
            }
        };
        ensure!(along.last().is_none_or(|a| a.0 < s), "nodes out of order");
        *p = geom::point_at(line, &cum, s).0;
        along.push((s, node));
    }
    for (p, &s) in line.iter().zip(&cum) {
        if along.iter().all(|a| (a.0 - s).abs() > 1.0) {
            along.push((s, osm.pos.len() as u32));
            osm.pos.push(*p);
        }
    }
    along.sort_by(|a, b| a.0.total_cmp(&b.0));
    w.nodes = along.into_iter().map(|a| a.1).collect();
    Ok(())
}

/// Drops the gated way along the crest of Barker Dam, which belongs to the
/// model of the dam.
fn close_dam(osm: &mut Osm) {
    let crest = dem::dam_crest();
    let mid = crest[3];
    let along = (crest[6] - crest[0]).normalize();
    for w in &mut osm.ways {
        let on = |&n: &u32| {
            let d = osm.pos[n as usize] - mid;
            d.dot(along).abs() < 90.0 && d.perp_dot(along).abs() < 14.0
        };
        if w.tags.get("highway").is_some() && w.nodes.iter().filter(|n| on(n)).count() >= 3 {
            info!("closed way {} on Barker Dam", w.id);
            w.tags = Default::default();
        }
    }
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
