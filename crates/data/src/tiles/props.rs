//! Street furniture, signs, signals, and trees.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use glam::DVec2;
use rayon::prelude::*;
use rstar::RTree;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::network::Mode;
use rtd_core::world::*;

use super::{Env, Site};
use crate::geom;
use crate::layers;
use crate::roads::{Edge, RoadsExt};

type Props = HashMap<TileId, Vec<Prop>>;

struct Placer<'a> {
    env: &'a Env<'a>,
    out: Props,
}

impl Placer<'_> {
    fn put(&mut self, p: DVec2, z: f64, facing: DVec2, kind: PropKind) {
        let id = TileId::containing(p);
        if self.env.input.mask.contains(&id) {
            self.out
                .entry(id)
                .or_default()
                .push(prop(p, z, facing, kind));
        }
    }

    fn ground(&mut self, p: DVec2, facing: DVec2, kind: PropKind) {
        if self.env.input.mask.contains(&TileId::containing(p)) {
            let z = self.env.grader.surface(p);
            self.put(p, z, facing, kind);
        }
    }
}

fn prop(p: DVec2, z: f64, facing: DVec2, kind: PropKind) -> Prop {
    Prop {
        pos: [p.x as f32, p.y as f32, z as f32],
        heading: facing.y.atan2(facing.x) as f32,
        kind,
    }
}

pub fn collect(env: &Env) -> Result<Props> {
    let stages: [fn(&mut Placer) -> Result<()>; 6] = [
        mapped,
        trees,
        intersections,
        along_streets,
        along_tracks,
        stops,
    ];
    let parts: Vec<Props> = stages
        .par_iter()
        .map(|stage| {
            let mut p = Placer {
                env,
                out: Props::new(),
            };
            stage(&mut p)?;
            Ok(p.out)
        })
        .collect::<Result<_>>()?;
    let mut out = Props::new();
    for (id, props) in parts.into_iter().flatten() {
        out.entry(id).or_default().extend(props);
    }
    Ok(out)
}

/// Nearest street edge: closest point, direction of the edge, and distance.
fn nearest_street(env: &Env, p: DVec2, r: f64) -> Option<(DVec2, DVec2, f64)> {
    env.streets
        .locate(geom::around(p, r))
        .filter(|s| {
            let c = env.input.roads.edges[s.id as usize].attr.class;
            c.street() || c == RoadClass::Busway
        })
        .map(|s| {
            let (d, t) = geom::seg_dist(p, s.a, s.b);
            (s.a.lerp(s.b, t), (s.b - s.a).normalize_or(DVec2::X), d)
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

/// Direction from a point toward the nearest street.
fn to_street(env: &Env, p: DVec2) -> DVec2 {
    nearest_street(env, p, 40.0).map_or(DVec2::X, |(q, ..)| (q - p).normalize_or(DVec2::X))
}

/// Furniture mapped as OpenStreetMap nodes.
fn mapped(out: &mut Placer) -> Result<()> {
    let env = out.env;
    let osm = env.input.osm;
    let mut nodes: Vec<_> = osm.node_tags.iter().collect();
    nodes.sort_by_key(|n| n.0);
    for (&n, t) in nodes {
        let p = osm.pos[n as usize];
        if !env.input.mask.contains(&TileId::containing(p)) {
            continue;
        }
        let kind = match (t.get("highway"), t.get("amenity"), t.get("man_made")) {
            (Some("street_lamp"), ..) => PropKind::StreetLight,
            (_, Some("bench"), _) => PropKind::Bench,
            (_, Some("waste_basket" | "waste_disposal"), _) => PropKind::TrashCan,
            (_, Some("bicycle_parking"), _) => PropKind::BikeRack,
            (_, Some("vending_machine"), _)
                if t.get("vending")
                    .is_some_and(|v| v.contains("public_transport")) =>
            {
                PropKind::TicketMachine
            }
            (.., Some("flagpole")) => PropKind::Flagpole,
            _ if t.is("emergency", "fire_hydrant") => PropKind::Hydrant,
            _ if t.is("barrier", "bollard") => PropKind::Bollard,
            _ if t.is("power", "pole") => PropKind::PowerPole,
            _ if t.is("power", "tower") => PropKind::PowerTower,
            _ if t.is("tourism", "artwork") => PropKind::PublicArt {
                name: t.get("name").map(str::to_owned),
            },
            _ => continue,
        };
        out.ground(p, to_street(env, p), kind);
    }
    Ok(())
}

fn conifer(species: &str) -> bool {
    const GENERA: [&str; 11] = [
        "picea",
        "pinus",
        "juniperus",
        "abies",
        "pseudotsuga",
        "thuja",
        "taxus",
        "sequoia",
        "cedrus",
        "calocedrus",
        "cupressus",
    ];
    let s = species.to_lowercase();
    GENERA.iter().any(|g| s.contains(g))
}

fn tree(height: f64, conifer: bool) -> PropKind {
    PropKind::Tree {
        height: height as f32,
        conifer,
    }
}

/// Typical height in meters for a trunk diameter in inches.
fn tree_height(dbh: f64, conifer: bool) -> f64 {
    if conifer {
        2.0 + 0.95 * dbh.min(26.0)
    } else {
        3.2 + 0.62 * dbh.min(34.0)
    }
}

fn trees(out: &mut Placer) -> Result<()> {
    let env = out.env;
    let osm = env.input.osm;
    let mut seen: HashSet<(i64, i64)> = HashSet::new();
    let mut add = |out: &mut Placer, p: DVec2, h: f64, c: bool| {
        let cell = (p / 2.5).round();
        let (x, y) = (cell.x as i64, cell.y as i64);
        let taken = (-1..=1).any(|dx| (-1..=1).any(|dy| seen.contains(&(x + dx, y + dy))));
        if !taken && !env.on_street(p, 0.3) {
            seen.insert((x, y));
            out.ground(p, DVec2::X, tree(h, c));
        }
    };
    let near = |p: DVec2| env.input.mask.contains(&TileId::containing(p));
    for f in layers::read(env.input.sources, "denver-trees")? {
        let p = f.parts[0][0];
        if !near(p) || f.text("SPECIES_COMMON").contains("Vacant") {
            continue;
        }
        let c = conifer(f.text("SPECIES_BOTANIC"));
        // Diameter classes read, e.g., "12 to 18".
        let d: Vec<f64> = f
            .text("DIAMETER")
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .filter_map(|s| s.parse().ok())
            .collect();
        let d = if d.is_empty() {
            8.0
        } else {
            d.iter().sum::<f64>() / d.len() as f64
        };
        add(out, p, tree_height(d, c), c);
    }
    for f in layers::read(env.input.sources, "boulder-trees")? {
        let p = f.parts[0][0];
        if near(p) {
            let c = conifer(f.text("LATINNAME"));
            add(out, p, tree_height(f.num("DBHINT").unwrap_or(8.0), c), c);
        }
    }
    let mut nodes: Vec<_> = osm
        .node_tags
        .iter()
        .filter(|(_, t)| t.is("natural", "tree"))
        .collect();
    nodes.sort_by_key(|n| n.0);
    for (&n, t) in nodes {
        let p = osm.pos[n as usize];
        if !near(p) {
            continue;
        }
        let species = ["genus", "species", "taxon"]
            .iter()
            .find_map(|k| t.get(k))
            .unwrap_or("");
        let c = t.is("leaf_type", "needleleaved") || conifer(species);
        let r = geom::hash01(p.x as i64, p.y as i64, 11);
        let h = t.num("height").unwrap_or(6.0 + 7.0 * r);
        add(out, p, h.clamp(2.0, 35.0), c);
    }
    for w in osm.ways.iter().filter(|w| w.tags.is("natural", "tree_row")) {
        let p = osm.points(w);
        let cum = geom::cumulative(&p);
        let total = cum[cum.len() - 1];
        for k in 0..=(total / 8.0) as usize {
            let q = geom::point_at(&p, &cum, k as f64 * 8.0).0;
            if near(q) {
                add(
                    out,
                    q,
                    8.0 + 4.0 * geom::hash01(q.x as i64, q.y as i64, 12),
                    false,
                );
            }
        }
    }
    Ok(())
}

/// Unit direction of travel arriving at an edge's `to` (or `from`) node.
fn arrival(e: &Edge, at_to: bool) -> DVec2 {
    let n = if at_to { e.attr.to.0 } else { e.attr.from.0 };
    -crate::roads::heading_from(e, n)
}

fn intersections(out: &mut Placer) -> Result<()> {
    let env = out.env;
    let roads = env.input.roads;
    let half = |e: &Edge| e.attr.width() as f64 / 2.0;
    for j in &roads.junctions {
        let nodes: Vec<usize> = j.nodes.iter().map(|n| n.ix()).collect();
        let mut arms: Vec<(&Edge, bool)> = Vec::new();
        for &n in &nodes {
            for &e in &roads.nodes[n].edges {
                let e = &roads.edges[e as usize];
                let inside = nodes.contains(&e.attr.from.ix()) && nodes.contains(&e.attr.to.ix());
                if e.attr.class.street() && !inside {
                    arms.push((e, e.attr.to.ix() == n));
                }
            }
        }
        // Half width of the street crossed when traveling along `d`.
        let cross = |d: DVec2| {
            arms.iter()
                .filter(|(e, at)| arrival(e, *at).dot(d).abs() < 0.6)
                .map(|(e, _)| half(e))
                .fold(0.0, f64::max)
        };
        let mut names: Vec<(u32, DVec2)> = Vec::new();
        for (e, at_to) in &arms {
            if let Some(n) = e.attr.name
                && !names.iter().any(|x| x.0 == n)
            {
                names.push((n, arrival(e, *at_to)));
            }
        }
        for &(e, at_to) in &arms {
            let c = if at_to {
                e.attr.control_to
            } else {
                e.attr.control_from
            };
            let node = if at_to { e.attr.to } else { e.attr.from };
            let p = roads.nodes[node.ix()].p;
            let d = arrival(e, at_to);
            let r = -geom::left(d);
            match c {
                Control::Signal => {
                    let far = nodes
                        .iter()
                        .map(|&n| (roads.nodes[n].p - p).dot(d))
                        .fold(0.0, f64::max)
                        .min(45.0);
                    let q = p + d * (far + cross(d) + 1.8) + r * (half(e) + 1.5);
                    let q = off_pavement(env, q, r);
                    out.ground(q, -d, PropKind::TrafficSignal);
                }
                Control::MinorStop | Control::AllWayStop | Control::Yield => {
                    let q = p - d * (cross(d) + 2.5) + r * (half(e) + 1.0);
                    let q = off_pavement(env, q, r);
                    let kind = if c == Control::Yield {
                        PropKind::YieldSign
                    } else {
                        PropKind::StopSign
                    };
                    out.ground(q, -d, kind);
                }
                _ => {}
            }
            // One-way streets leaving the junction.
            let leaves = !at_to && e.attr.lanes.iter().all(|l| l.forward);
            if leaves && !e.attr.link && e.attr.class != RoadClass::Motorway {
                let go = -d;
                let right = -geom::left(go);
                let q = p + go * (cross(d) + 2.0) + right * (half(e) + 1.0);
                out.ground(off_pavement(env, q, right), right, PropKind::OneWaySign);
            }
        }
        if names.len() >= 2 {
            let d = names[0].1;
            let r = -geom::left(d);
            let along = arms
                .iter()
                .filter(|(e, at)| arrival(e, *at).dot(d).abs() > 0.8)
                .map(|(e, _)| half(e))
                .fold(0.0, f64::max);
            let c = DVec2::new(j.center[0] as f64, j.center[1] as f64);
            let q = off_pavement(env, c + d * (cross(d) + 1.3) + r * (along + 1.3), r);
            let names = names
                .iter()
                .map(|(n, _)| roads.names[*n as usize].clone())
                .collect();
            out.ground(q, -d, PropKind::StreetNameSign { names });
        }
    }
    for n in roads.nodes.iter() {
        match n.control {
            Control::Signal if n.junction.is_none() => {
                for &e in &n.edges {
                    let e = &roads.edges[e as usize];
                    if !e.attr.class.street() {
                        continue;
                    }
                    let at_to = roads.nodes[e.attr.to.ix()].osm == n.osm;
                    if !at_to && e.attr.lanes.iter().all(|l| l.forward) {
                        continue;
                    }
                    let d = arrival(e, at_to);
                    let q = n.p + d * 5.0 - geom::left(d) * (half(e) + 1.5);
                    out.ground(q, -d, PropKind::TrafficSignal);
                }
            }
            Control::RailCrossing { gated: true } => {
                for &e in &n.edges {
                    let e = &roads.edges[e as usize];
                    let at_to = roads.nodes[e.attr.to.ix()].osm == n.osm;
                    let arrives = at_to || e.attr.lanes.iter().any(|l| !l.forward);
                    if !e.attr.class.drivable() || !arrives {
                        continue;
                    }
                    let d = arrival(e, at_to);
                    let q = n.p - d * 5.0 - geom::left(d) * (half(e) + 1.0);
                    out.ground(q, -d, PropKind::CrossingGate);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Steps a post outward until it clears the pavement.
fn off_pavement(env: &Env, p: DVec2, out: DVec2) -> DVec2 {
    (0..8)
        .map(|k| p + out * k as f64)
        .find(|q| !env.on_street(*q, 0.4))
        .unwrap_or(p)
}

fn along_streets(out: &mut Placer) -> Result<()> {
    let env = out.env;
    let roads = env.input.roads;
    let lamps: RTree<[f64; 2]> = RTree::bulk_load(
        env.input
            .osm
            .node_tags
            .iter()
            .filter(|(_, t)| t.is("highway", "street_lamp"))
            .map(|(n, _)| env.input.osm.pos[*n as usize].to_array())
            .collect(),
    );
    let found: Vec<Vec<(DVec2, DVec2, PropKind)>> = roads
        .edges
        .par_iter()
        .map(|e| {
            let mut v = Vec::new();
            let a = &e.attr;
            if a.tunnel || a.bridge || !a.class.street() {
                return v;
            }
            let half = a.width() as f64 / 2.0;
            let cum = geom::cumulative(&e.pts);
            let total = cum[cum.len() - 1];
            let spacing = match a.class {
                RoadClass::Residential => 75.0,
                RoadClass::Tertiary => 60.0,
                _ => 48.0,
            };
            if a.lit && !a.link && a.class > RoadClass::Trunk && total > 30.0 {
                let n = (total / spacing).round().max(1.0) as usize;
                for k in 0..n {
                    let (p, d) = geom::point_at(&e.pts, &cum, total * (k as f64 + 0.5) / n as f64);
                    let side = if a.class == RoadClass::Residential || k % 2 == 0 {
                        -1.0
                    } else {
                        1.0
                    };
                    let dir = geom::left(d) * side;
                    let q = p + dir * (half + 0.9);
                    let mapped = lamps
                        .nearest_neighbor(q.to_array())
                        .is_some_and(|l| DVec2::from(*l).distance(q) < 45.0);
                    if !mapped && env.buildings_near(q, 60.0) > 1 && !env.on_street(q, 0.3) {
                        v.push((q, -dir, PropKind::StreetLight));
                    }
                }
            }
            let r = geom::hash01(e.way, a.from.0 as i64, 21);
            if !a.link && total > 130.0 && a.class <= RoadClass::Tertiary && r < 0.4 {
                let (p, d) = geom::point_at(&e.pts, &cum, 45.0);
                let q = p - geom::left(d) * (half + 1.6);
                if !env.on_street(q, 0.3) {
                    let mph = (a.speed_limit / 0.44704).round() as u8;
                    v.push((q, -d, PropKind::SpeedLimit { mph }));
                }
            }
            if let Some(text) = &e.destination
                && a.link
                && total > 40.0
            {
                let (p, d) = geom::point_at(&e.pts, &cum, 12.0);
                let q = p - geom::left(d) * (half + 2.0);
                if !env.on_street(q, 0.3) {
                    v.push((
                        q,
                        -d,
                        PropKind::GuideSign {
                            text: text.clone(),
                            exit: e.exit.clone(),
                        },
                    ));
                }
            }
            v
        })
        .collect();
    for (p, facing, kind) in found.into_iter().flatten() {
        out.ground(p, facing, kind);
    }
    Ok(())
}

fn along_tracks(out: &mut Placer) -> Result<()> {
    let env = out.env;
    let rails = env.input.rails;
    let index = geom::index(
        rails
            .edges
            .iter()
            .enumerate()
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let mut placed: HashMap<(i64, i64), Vec<DVec2>> = HashMap::new();
    const SPAN: f64 = 48.0;
    for (i, e) in rails.edges.iter().enumerate() {
        if !e.attr.electrified || e.attr.tunnel {
            continue;
        }
        let cum = geom::cumulative(&e.pts);
        let total = cum[cum.len() - 1];
        let n = (total / SPAN).ceil() as usize;
        for k in 0..n {
            let s = total * (k as f64 + 0.5) / n as f64;
            let (p, d) = geom::point_at(&e.pts, &cum, s);
            let z = geom::lerp_at(&cum, &e.z, s);
            let clear = |q: DVec2, skip: bool| {
                !index
                    .locate(geom::around(q, 2.0))
                    .any(|s| !(skip && s.id == i as u32) && geom::seg_dist(q, s.a, s.b).0 < 1.9)
            };
            let side = [-1.0, 1.0].into_iter().find(|side| {
                let q = p + geom::left(d) * *side * 2.9;
                clear(q, false)
                    && clear(p + geom::left(d) * *side * 5.5, true)
                    && (e.attr.in_street || !env.on_street(q, 0.0))
            });
            let Some(side) = side else {
                continue;
            };
            let q = p + geom::left(d) * side * 2.9;
            let cell = ((q.x / 20.0) as i64, (q.y / 20.0) as i64);
            let close = (-1..=1).any(|x| {
                (-1..=1).any(|y| {
                    placed
                        .get(&(cell.0 + x, cell.1 + y))
                        .is_some_and(|l| l.iter().any(|o| o.distance(q) < 18.0))
                })
            });
            if !close {
                placed.entry(cell).or_default().push(q);
                let base = if e.attr.bridge {
                    z - 0.4
                } else {
                    env.grader.surface(q).max(z - 0.6)
                };
                out.put(q, base, p - q, PropKind::CatenaryPole);
            }
        }
    }
    Ok(())
}

fn stops(out: &mut Placer) -> Result<()> {
    let env = out.env;
    let osm = env.input.osm;
    let net = &env.input.feed.network;
    let sites: Vec<(usize, Site)> = env
        .input
        .served
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((i, (*s)?)))
        .collect();
    let index: RTree<rstar::primitives::GeomWithData<[f64; 2], usize>> = RTree::bulk_load(
        sites
            .iter()
            .enumerate()
            .map(|(k, (_, s))| rstar::primitives::GeomWithData::new(s.p.to_array(), k))
            .collect(),
    );
    let (mut shelter, mut bench) = (HashSet::new(), HashSet::new());
    let nearest = |p: DVec2, r: f64| {
        index
            .nearest_neighbor(p.to_array())
            .filter(|g| DVec2::from(*g.geom()).distance(p) < r)
            .map(|g| g.data)
    };
    for (&n, t) in &osm.node_tags {
        let p = osm.pos[n as usize];
        let stop = t.is("highway", "bus_stop") || t.is("public_transport", "platform");
        let hut = t.is("amenity", "shelter") && t.is("shelter_type", "public_transport");
        if (stop && t.is("shelter", "yes")) || hut {
            shelter.extend(nearest(p, 25.0));
        }
        if stop && t.is("bench", "yes") {
            bench.extend(nearest(p, 25.0));
        }
    }
    // Mapped shelters keep their place and face the street.
    let mut standing = Vec::new();
    for w in &osm.ways {
        if w.tags.is("amenity", "shelter") && w.closed() {
            let p = geom::centroid(&osm.points(w));
            if let Some(k) = nearest(p, 25.0)
                && sites[k].1.mode == Mode::Bus
                && w.nodes.len() < 12
            {
                shelter.remove(&k);
                standing.push((k, p));
            }
        }
    }
    let done: HashSet<usize> = standing.iter().map(|s| s.0).collect();
    for (k, p) in standing {
        let s = sites[k].1;
        out.put(p, s.z, geom::left(s.dir), PropKind::BusShelter);
    }
    for (k, (i, s)) in sites.iter().enumerate() {
        let r = -geom::left(s.dir);
        let stop = &net.stops[*i];
        if s.mode != Mode::Bus {
            for along in [-12.0, 12.0] {
                out.put(
                    s.p + s.dir * along + r * 0.8,
                    s.z,
                    -r,
                    PropKind::FareValidator,
                );
            }
            out.put(s.p + r * 1.2, s.z, -r, PropKind::TicketMachine);
            continue;
        }
        out.put(
            s.p,
            s.z,
            -s.dir,
            PropKind::BusStopSign {
                stop: stop.id.clone(),
            },
        );
        let gate = stop.gate.is_some() || stop.parent.is_some();
        if !done.contains(&k) && (shelter.contains(&k) || (gate && stop.desc.is_empty())) {
            out.put(s.p - s.dir * 5.0 + r * 1.4, s.z, -r, PropKind::BusShelter);
        } else if bench.contains(&k) || gate {
            out.put(s.p - s.dir * 2.5 + r * 0.8, s.z, -r, PropKind::Bench);
        }
    }
    Ok(())
}

/// Plants trees where no inventory reaches: yards, woods, and foothills.
pub fn scatter(env: &Env, id: TileId, terrain: &[f32], props: &mut Vec<Prop>) {
    let o = id.origin();
    let mapped: Vec<DVec2> = props
        .iter()
        .filter(|p| matches!(p.kind, PropKind::Tree { .. }))
        .map(|p| DVec2::new(p.pos[0] as f64, p.pos[1] as f64))
        .collect();
    let index: RTree<[f64; 2]> = RTree::bulk_load(mapped.iter().map(|p| p.to_array()).collect());
    let crowd = |p: DVec2, r: f64| index.locate_within_distance(p.to_array(), r * r).count();
    let mut add = |p: DVec2, h: f64, c: bool| {
        if TileId::containing(p) == id && !env.on_street(p, 1.2) && !env.in_building(p, 1.5) {
            props.push(prop(p, env.grader.surface(p), DVec2::X, tree(h, c)));
        }
    };
    let box_ = rstar::AABB::from_corners(o.to_array(), (o + TILE_SIZE).to_array());
    let mean = terrain.iter().sum::<f32>() / terrain.len() as f32;
    let (low, high) = terrain
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), z| (l.min(*z), h.max(*z)));
    let steep = high - low > 120.0;
    let hills = mean > 1900.0 || steep;
    for b in env.footprint_ix.locate_in_envelope(box_) {
        let f = &env.footprints[b.data];
        if !(80.0..500.0).contains(&f.area) || crowd(f.center, 22.0) > 1 {
            continue;
        }
        let r = |s| geom::hash01(f.center.x as i64, f.center.y as i64, s);
        let count = (r(30) * 3.4) as usize;
        for k in 0..count as u64 {
            let a = r(31 + k) * std::f64::consts::TAU;
            let d = f.area.sqrt() * 0.75 + 2.0 + 6.0 * r(41 + k);
            let c = r(51 + k) < if hills { 0.8 } else { 0.22 };
            add(
                f.center + DVec2::from_angle(a) * d,
                4.0 + 7.5 * r(61 + k),
                c,
            );
        }
    }
    if !hills && !env.zones.planted(id) {
        return;
    }
    // Jittered grid over woods, parks, and wild slopes.
    const CELL: f64 = 9.0;
    let n = (TILE_SIZE / CELL) as i64;
    let side = terrain.len().isqrt();
    // Rise toward the south, per meter: north slopes hold snow, and grow trees.
    let shade = |p: DVec2| {
        let step = TILE_SIZE / (side - 1) as f64;
        let q = ((p - o) / step)
            .as_uvec2()
            .min(glam::UVec2::splat(side as u32 - 2));
        let at = |y: usize| terrain[y * side + q.x as usize] as f64;
        (at(q.y as usize) - at(q.y as usize + 1)) / step
    };
    for i in 0..n {
        for j in 0..n {
            let (gx, gy) = (id.x as i64 * n + i, id.y as i64 * n + j);
            let r = |s| geom::hash01(gx, gy, s);
            let p = o + DVec2::new(i as f64 + r(1), j as f64 + r(2)) * CELL;
            let pick = r(3);
            // Clumps a few hundred meters across.
            let clump = geom::hash01(gx.div_euclid(5), gy.div_euclid(5), 9);
            let (density, evergreen) = match env.zones.cover(p) {
                Some(AreaKind::Forest) => (0.75, if hills { 0.95 } else { 0.25 }),
                Some(AreaKind::Park | AreaKind::Cemetery) if crowd(p, 25.0) == 0 => (0.09, 0.3),
                None | Some(AreaKind::Scrub | AreaKind::Residential) if mean > 2050.0 => {
                    (0.12 + 0.6 * clump * clump, 0.95)
                }
                None | Some(AreaKind::Scrub) if hills => {
                    let shade = (shade(p) * 1.8).clamp(-0.1, 0.65);
                    (
                        0.1 * (0.4 + shade.min(0.0)) + 0.18 * clump * clump + shade.max(0.0),
                        0.9,
                    )
                }
                _ => continue,
            };
            if pick < density {
                add(p, 5.0 + 10.0 * r(4), r(5) < evergreen);
            }
        }
    }
}
