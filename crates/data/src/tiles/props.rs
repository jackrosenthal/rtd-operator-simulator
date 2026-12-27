//! Street furniture, signs, signals, and trees.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use glam::DVec2;
use rayon::prelude::*;
use rstar::RTree;
use rstar::primitives::GeomWithData;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::network::Mode;
use rtd_core::signals::{Pole, measured};
use rtd_core::world::*;
use rtd_world::surface::halls::indoors;
use rtd_world::{ObstacleKind, prop_size};

use super::{Env, Site, gantries};
use crate::amenities::{self, Amenities, Shelter};
use crate::buildings::Footprint;
use crate::geom;
use crate::landcover::{LandCover, class};
use crate::layers;
use crate::roads::{Edge, RoadsExt};
use crate::trees::Crown;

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
            let p = post(&kind).map_or(p, |radius| {
                let back = |setback| self.env.set_back(p, radius, setback);
                back(self.env.setback(p)).or(back(0.6)).unwrap_or(p)
            });
            let z = self.env.grader.surface(p);
            self.put(p, z, facing, kind);
        }
    }
}

/// Radius of a pole that stands behind a curb.
fn post(kind: &PropKind) -> Option<f64> {
    use PropKind::*;
    let curbside = matches!(
        kind,
        StreetLight
            | TrafficSignal
            | PowerPole
            | GuideSign { .. }
            | Flagpole
            | Hydrant
            | StopSign
            | YieldSign
            | SpeedLimit { .. }
            | StreetNameSign { .. }
            | OneWaySign
            | BusShoulderSign
    );
    curbside.then(|| prop_size(kind).map(|s| s.0)).flatten()
}

fn prop(p: DVec2, z: f64, facing: DVec2, kind: PropKind) -> Prop {
    Prop {
        pos: [p.x as f32, p.y as f32, z as f32],
        heading: facing.y.atan2(facing.x) as f32,
        kind,
    }
}

pub fn collect(env: &Env) -> Result<Props> {
    let stages: [fn(&mut Placer) -> Result<()>; 9] = [
        mapped,
        trees,
        intersections,
        crossing_gates,
        street_lamps,
        along_streets,
        sign_bridges,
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

fn hut_sized(f: &Footprint, area: f64) -> bool {
    f.area < area && matches!(f.kind, None | Some(BuildingKind::Shelter))
}

/// Indices of the footprints which bus shelters among `props` stand for, or
/// which RTD has since removed.
pub fn shelters(env: &Env, props: &Props) -> Result<HashSet<usize>> {
    let drawn = props
        .values()
        .flatten()
        .filter(|p| matches!(p.kind, PropKind::BusShelter))
        .map(|p| DVec2::new(p.pos[0].into(), p.pos[1].into()));
    let inventory = amenities::load()?;
    let served = env.input.served.iter().zip(&env.input.feed.network.stops);
    let stops = served.filter_map(|(site, stop)| {
        let site = site.as_ref().filter(|s| s.mode == Mode::Bus)?;
        let known = inventory.get(&stop.id);
        let bare = known.is_some_and(|a| a.shelter == Shelter::Missing);
        Some(GeomWithData::new(site.p.to_array(), bare))
    });
    let stops = RTree::bulk_load(stops.collect());
    let osm = env.input.osm;
    let mapped = osm.ways.iter();
    let mapped = mapped.filter(|w| w.tags.is("amenity", "shelter") && w.closed());
    let removed = mapped.map(|w| geom::centroid(&osm.points(w))).filter(|p| {
        stops
            .nearest_neighbor(p.to_array())
            .is_some_and(|s| s.data && p.distance((*s.geom()).into()) < 15.0)
    });
    let places = drawn.chain(removed).map(|p| p.to_array()).collect();
    let index: RTree<[f64; 2]> = RTree::bulk_load(places);
    let stands = |f: &Footprint| {
        let near = index.nearest_neighbor(f.center.to_array());
        near.is_some_and(|&p| f.center.distance(p.into()) < 2.5)
    };
    let all = env.footprints.iter().enumerate();
    Ok(all
        .filter(|(_, f)| hut_sized(f, 20.0) && stands(f))
        .map(|(i, _)| i)
        .collect())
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
    let mut stops: Vec<(String, Amenities)> = amenities::load()?.into_iter().collect();
    stops.sort_by(|a, b| a.0.cmp(&b.0));
    let measured: Vec<_> = stops.into_iter().flat_map(|s| s.1.furniture).collect();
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
        let known = |(k, q, _): &(PropKind, DVec2, DVec2)| *k == kind && p.distance(*q) < 8.0;
        if !measured.iter().any(known) {
            out.ground(p, to_street(env, p), kind);
        }
    }
    for (kind, p, facing) in measured {
        out.put(p, env.grader.surface(p), facing, kind);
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

/// A tree with a crown as wide as the height suggests.
fn tree(height: f64, conifer: bool) -> PropKind {
    PropKind::Tree {
        height: height as f32,
        conifer,
        crown: (height / slimness(conifer)) as f32,
    }
}

/// Typical height over the radius of the crown.
fn slimness(conifer: bool) -> f64 {
    if conifer { 3.6 } else { 2.35 }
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
        if !taken && !env.on_street(p, -1.0) {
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
    let busway = |e: &Edge| e.attr.class == RoadClass::Busway;
    let mut posts: Vec<Post> = Vec::new();
    for j in &roads.junctions {
        let nodes: Vec<usize> = j.nodes.iter().map(|n| n.ix()).collect();
        let mut arms: Vec<(&Edge, bool)> = Vec::new();
        for &n in &nodes {
            for &e in &roads.nodes[n].edges {
                let e = &roads.edges[e as usize];
                let inside = nodes.contains(&e.attr.from.ix()) && nodes.contains(&e.attr.to.ix());
                if (e.attr.class.street() || busway(e)) && !inside {
                    arms.push((e, e.attr.to.ix() == n));
                }
            }
        }
        if arms.iter().all(|(e, _)| busway(e)) {
            arms.clear();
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
                    posts.push((q, -d, PropKind::TrafficSignal));
                }
                Control::MinorStop | Control::AllWayStop | Control::Yield => {
                    let q = p - d * (cross(d) + 2.5) + r * (half(e) + 1.0);
                    let q = off_pavement(env, q, r);
                    let kind = if c == Control::Yield {
                        PropKind::YieldSign
                    } else {
                        PropKind::StopSign
                    };
                    posts.push((q, -d, kind));
                }
                _ => {}
            }
            // One-way streets leaving the junction.
            let leaves = !at_to && e.attr.lanes.iter().all(|l| l.forward);
            if leaves && !e.attr.link && !busway(e) && e.attr.class != RoadClass::Motorway {
                let go = -d;
                let right = -geom::left(go);
                let q = p + go * (cross(d) + 2.0) + right * (half(e) + 1.0);
                posts.push((off_pavement(env, q, right), right, PropKind::OneWaySign));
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
            posts.push((q, -d, PropKind::StreetNameSign { names }));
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
                    posts.push((q, -d, PropKind::TrafficSignal));
                }
            }
            _ => {}
        }
    }
    for (q, facing, kind) in survey(merge(posts), measured()) {
        out.ground(q, facing, kind);
    }
    Ok(())
}

/// Gates where streets come to a track, on the right of the traffic.
fn crossing_gates(out: &mut Placer) -> Result<()> {
    /// Tracks which lie closer together share the gates.
    const TOGETHER: f64 = 30.0;
    /// Farthest gate from the crossing.
    const FAR: f64 = 25.0;
    /// Junctions closer than this leave no room for a gate in between.
    const CLOSE: f64 = 7.0;
    /// Meters from the side of a train to the mast, which the MUTCD wants 12 ft
    /// from the middle of the track, and to the arm.
    const ROOM: [f64; 2] = [2.2, 1.5];
    /// Least room where a street joins right beside the track.
    const TIGHT: f64 = 0.8;
    /// Height of the middle of an open arm.
    const RAISED: f64 = 5.0;
    let env = out.env;
    let roads = env.input.roads;
    let drivable = |e: u32| {
        let a = &roads.edges[e as usize].attr;
        a.class.drivable() && !a.tunnel
    };
    let track = |n: usize| matches!(roads.nodes[n].control, Control::RailCrossing { .. });
    for (i, n) in roads.nodes.iter().enumerate() {
        if !matches!(n.control, Control::RailCrossing { gated: true }) {
            continue;
        }
        for &first in n.edges.iter().filter(|e| drivable(**e)) {
            let edge = &roads.edges[first as usize];
            let away = edge.attr.from.ix() == i;
            if !edge.attr.lanes.iter().any(|l| l.forward != away) {
                continue;
            }
            // Back along the street, to the next junction.
            let mut line = vec![n.p];
            let mut heights: Vec<f64> = Vec::new();
            // Where each piece begins, and whether the piece leads away.
            let mut pieces: Vec<(f64, u32, bool)> = Vec::new();
            let (mut e, mut at) = (first, i);
            let mut long = 0.0;
            let between = loop {
                let next = &roads.edges[e as usize];
                let forward = next.attr.from.ix() == at;
                let more = next.pts.len() - 1;
                pieces.push((long, e, forward));
                heights.pop();
                if forward {
                    line.extend(&next.pts[1..]);
                    heights.extend(&next.z);
                } else {
                    line.extend(next.pts[..more].iter().rev());
                    heights.extend(next.z.iter().rev());
                }
                at = if forward {
                    next.attr.to
                } else {
                    next.attr.from
                }
                .ix();
                long += geom::length(&next.pts);
                if track(at) {
                    break long < TOGETHER;
                }
                let on = roads.nodes[at].edges.iter().copied();
                let on: Vec<u32> = on.filter(|o| *o != e && drivable(*o)).collect();
                let back = line[line.len() - 1] - line[line.len() - 2];
                let leads = |o: u32| {
                    let e = &roads.edges[o as usize];
                    let (n, away) = (e.pts.len(), e.attr.from.ix() == at);
                    let ahead = if away {
                        e.pts[1] - e.pts[0]
                    } else {
                        e.pts[n - 2] - e.pts[n - 1]
                    };
                    let comes = e.attr.lanes.iter().any(|l| l.forward != away);
                    (
                        ahead.normalize_or_zero().dot(back.normalize_or_zero()),
                        comes,
                    )
                };
                match on[..] {
                    [o] if long < TOGETHER => e = o,
                    // A median begins.
                    [a, b] if long < TOGETHER && leads(a).0.min(leads(b).0) > 0.8 => {
                        match (leads(a).1, leads(b).1) {
                            (true, false) => e = a,
                            (false, true) => e = b,
                            _ => break false,
                        }
                    }
                    // A driveway joins where the gate would stand.
                    _ if long < CLOSE => {
                        let ahead = on.iter().copied().filter(|o| leads(*o).1);
                        let ahead = ahead.max_by(|a, b| leads(*a).0.total_cmp(&leads(*b).0));
                        match ahead.filter(|o| leads(*o).0 > 0.8) {
                            Some(o) => e = o,
                            None => break false,
                        }
                    }
                    _ => break false,
                }
            };
            if between {
                continue;
            }
            let cum = geom::cumulative(&line);
            let room = |p: DVec2, z: f64| env.beside_train(p, z, 8.0).map_or(8.0, |t| t.0);
            let most = FAR.min(long - 1.0);
            let places = (0..).map(|k| 3.0 + 0.5 * f64::from(k));
            let places = places.take_while(|s| *s < most).map(|s| {
                let (p, back) = geom::point_at(&line, &cum, s);
                let right = geom::left(back);
                let piece = pieces.iter().rfind(|q| q.0 <= s).unwrap_or(&pieces[0]);
                let street = &roads.edges[piece.1 as usize].attr;
                let half = street.width() as f64 / 2.0;
                let two_way = street.lanes.iter().any(|l| l.forward == piece.2);
                // Meters from the middle of the street to the arm's end.
                let end = if two_way { 0.4 } else { 0.6 - half };
                // Under a bridge, the surface lies far below the street.
                let level = |p: DVec2| match street.bridge {
                    true => geom::lerp_at(&cum, &heights, s),
                    false => env.grader.surface(p),
                };
                let beside = (0..=8)
                    .map(|k| p + right * (half + 1.0 + 0.5 * f64::from(k)))
                    .find(|q| !env.on_street(*q, 0.2));
                let mast = beside.unwrap_or(p + right * (half + 1.0));
                let z = level(p);
                let tip = p + right * end;
                let arm = (0..=8)
                    .map(|k| room(mast.lerp(tip, f64::from(k) / 8.0), z))
                    .fold(f64::MAX, f64::min);
                // Open arms point up, so a gate under a bridge would reach the
                // trains above.
                let mast_room = room(mast, z).min(room(mast, z + RAISED));
                let spare = (mast_room - ROOM[0]).min(arm - ROOM[1]);
                (spare, mast, back, beside.is_some(), level(mast))
            });
            // Another street may join right behind the crossing.  A mast in the
            // corner, closer to the track, beats one in that street.
            let (beside, inside): (Vec<_>, Vec<_>) =
                places.filter(|q| q.0 > TIGHT - ROOM[1]).partition(|q| q.3);
            let best = [beside, inside].into_iter().find_map(|places| {
                let clear = places.iter().find(|q| q.0 >= 0.0);
                let best = clear.or_else(|| places.iter().max_by(|a, b| a.0.total_cmp(&b.0)));
                best.copied()
            });
            if let Some((_, mast, back, _, z)) = best {
                out.put(mast, z, back, PropKind::CrossingGate);
            }
        }
    }
    Ok(())
}

/// Foot, the way the front faces, and kind.
type Post = (DVec2, DVec2, PropKind);

/// Arms which arrive side by side would each get a post.  Keeps one of a kind
/// for each way, puts the signals of a corner on one pole, and leaves the names
/// to the signals, which carry them.
fn merge(posts: Vec<Post>) -> Vec<Post> {
    const ALIKE: f64 = 6.0;
    const CORNER: f64 = 3.0;
    let grid = |q: DVec2| [(q.x / ALIKE).floor() as i64, (q.y / ALIKE).floor() as i64];
    let mut cells: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    let mut out: Vec<Post> = Vec::new();
    let (names, posts): (Vec<Post>, Vec<Post>) = posts
        .into_iter()
        .partition(|p| matches!(p.2, PropKind::StreetNameSign { .. }));
    let near = |cells: &HashMap<[i64; 2], Vec<usize>>, q: DVec2| -> Vec<usize> {
        let [x, y] = grid(q);
        (x - 1..=x + 1)
            .flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y]))
            .filter_map(|c| cells.get(&c))
            .flatten()
            .copied()
            .collect()
    };
    for (mut q, facing, kind) in posts {
        let around = near(&cells, q);
        let alike = around.iter().any(|&i| {
            let (p, f, k) = &out[i];
            *k == kind && f.dot(facing) > 0.8 && p.distance(q) < ALIKE
        });
        if alike {
            continue;
        }
        if kind == PropKind::TrafficSignal {
            let corner = around
                .iter()
                .map(|&i| &out[i])
                .find(|(p, _, k)| *k == kind && p.distance(q) < CORNER);
            q = corner.map_or(q, |c| c.0);
        }
        cells.entry(grid(q)).or_default().push(out.len());
        out.push((q, facing, kind));
    }
    for (q, facing, kind) in names {
        let signal =
            |&i: &usize| out[i].2 == PropKind::TrafficSignal && out[i].0.distance(q) < ALIKE;
        if !near(&cells, q).iter().any(signal) {
            out.push((q, facing, kind));
        }
    }
    out
}

/// Puts measured poles in place of the guessed ones.  Drops the one-way signs
/// beside them, which hang on the poles there.
fn survey(mut posts: Vec<Post>, poles: &[Pole]) -> Vec<Post> {
    posts.retain(|(q, facing, kind)| {
        !poles.iter().any(|p| match kind {
            PropKind::TrafficSignal => p.at.distance(*q) < p.reach && p.facing.dot(*facing) > 0.8,
            PropKind::OneWaySign => p.at.distance(*q) < 4.0,
            _ => false,
        })
    });
    let signal = |p: &Pole| (p.at, p.facing, PropKind::TrafficSignal);
    posts.extend(poles.iter().map(signal));
    posts
}

/// Steps a post outward, and then along the street, until it clears the pavement
/// and the sides of buses.
fn off_pavement(env: &Env, p: DVec2, out: DVec2) -> DVec2 {
    /// Meters from the middle of a bus.
    const CLEAR: f64 = 1.9;
    let along = geom::left(out);
    [0.0, -3.0, 3.0, -6.0, 6.0]
        .iter()
        .flat_map(|s| (0..8).map(move |k| p + along * *s + out * k as f64))
        .find(|q| !env.on_street(*q, 0.4) && !env.in_view(*q, CLEAR))
        .unwrap_or(p)
}

fn sign_bridges(out: &mut Placer) -> Result<()> {
    for bridge in gantries::load()? {
        let (p, z, facing, kind) = bridge.place(out.env);
        out.put(p, z, facing, kind);
    }
    Ok(())
}

/// Whether a road the other way runs left of the road at `p`, across a median.
fn other_half(env: &Env, p: DVec2, dir: DVec2, half: f64) -> bool {
    /// Widest median.
    const MEDIAN: f64 = 12.0;
    env.streets
        .locate(geom::around(p, half + MEDIAN + 16.0))
        .any(|s| {
            let e = &env.input.roads.edges[s.id as usize].attr;
            let (distance, t) = geom::seg_dist(p, s.a, s.b);
            e.class.street()
                && e.lanes.iter().all(|l| l.forward)
                && (s.b - s.a).normalize_or_zero().dot(dir) < -0.9
                && (s.a.lerp(s.b, t) - p).dot(geom::left(dir)) > 0.0
                && distance < half + MEDIAN + e.width() as f64 / 2.0
        })
}

/// Lamps along streets where OpenStreetMap maps none.
fn street_lamps(out: &mut Placer) -> Result<()> {
    /// Meters between a lamp on a signal's pole and the next one.
    const FROM_SIGNAL: f64 = 18.0;
    let env = out.env;
    let lamps: RTree<[f64; 2]> = RTree::bulk_load(
        env.input
            .osm
            .node_tags
            .iter()
            .filter(|(_, t)| t.is("highway", "street_lamp"))
            .map(|(n, _)| env.input.osm.pos[*n as usize].to_array())
            .collect(),
    );
    let lined = |e: &Edge| {
        let a = &e.attr;
        let open = !a.tunnel && !a.bridge && !a.link;
        open && a.lit && a.class.street() && a.class > RoadClass::Trunk
    };
    // Driveways and crosswalks cut a street into short edges.
    let runs: Vec<&[Edge]> = env
        .input
        .roads
        .edges
        .chunk_by(|a, b| a.way == b.way && a.attr.to == b.attr.from && lined(a) == lined(b))
        .filter(|run| lined(&run[0]))
        .collect();
    let found: Vec<Vec<(DVec2, DVec2)>> = runs
        .par_iter()
        .map(|run| {
            let class = run[0].attr.class;
            let mut ends = vec![0.0];
            let mut signals = Vec::new();
            let cums: Vec<Vec<f64>> = run.iter().map(|e| geom::cumulative(&e.pts)).collect();
            for (e, cum) in run.iter().zip(&cums) {
                let start = ends[ends.len() - 1];
                let end = start + cum[cum.len() - 1];
                let at = [(e.attr.control_from, start), (e.attr.control_to, end)];
                signals.extend(at.iter().filter(|c| c.0 == Control::Signal).map(|c| c.1));
                ends.push(end);
            }
            let total = ends[ends.len() - 1];
            if total <= 30.0 {
                return Vec::new();
            }
            let spacing = match class {
                RoadClass::Residential => 75.0,
                RoadClass::Tertiary => 60.0,
                _ if run[0].attr.width() > 16.0 => 36.0,
                _ => 48.0,
            };
            let n = (total / spacing).round().max(1.0) as usize;
            let place = |k: usize| {
                let s = total * (k as f64 + 0.5) / n as f64;
                if class <= RoadClass::Tertiary
                    && signals.iter().any(|at| (at - s).abs() < FROM_SIGNAL)
                {
                    return None;
                }
                let i = ends.partition_point(|&v| v <= s) - 1;
                let (p, d) = geom::point_at(&run[i].pts, &cums[i], s - ends[i]);
                let half = run[i].attr.width() as f64 / 2.0;
                let right = class == RoadClass::Residential
                    || k.is_multiple_of(2)
                    || other_half(env, p, d, half);
                let dir = if right { -geom::left(d) } else { geom::left(d) };
                let q = p + dir * (half + 0.9);
                let q = off_pavement(env, q, dir);
                let mapped = lamps
                    .nearest_neighbor(q.to_array())
                    .is_some_and(|l| DVec2::from(*l).distance(q) < 45.0);
                (!mapped && env.buildings_near(q, 60.0) > 1 && !env.on_street(q, 0.3))
                    .then_some((q, -dir))
            };
            (0..n).filter_map(place).collect()
        })
        .collect();
    for (p, facing) in found.into_iter().flatten() {
        out.ground(p, facing, PropKind::StreetLight);
    }
    Ok(())
}

fn along_streets(out: &mut Placer) -> Result<()> {
    let env = out.env;
    let roads = env.input.roads;
    let bridges = gantries::load()?;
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
                if !env.on_street(q, 0.3)
                    && !env.on_span(q, env.grader.surface(q))
                    && !bridges.iter().any(|b| b.covers(q, -d))
                {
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
    for &(p, facing) in env.input.shoulder_signs {
        let p = off_pavement(env, p, -geom::left(-facing));
        out.ground(p, facing, PropKind::BusShoulderSign);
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
    let inventory = amenities::load()?;
    let known: Vec<Option<Amenities>> = sites
        .iter()
        .map(|(i, _)| inventory.get(&net.stops[*i].id).cloned())
        .collect();
    let around = |p: DVec2| {
        let mut near: Vec<(f64, usize)> = index
            .locate_within_distance(p.to_array(), 25.0 * 25.0)
            .map(|g| (DVec2::from(*g.geom()).distance(p), g.data))
            .filter(|&(_, k)| sites[k].1.mode == Mode::Bus)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().map(|n| n.1)
    };
    // Volunteers' notes count only at stops which the inventory leaves out.
    let (mut shelter, mut bench) = (HashSet::new(), HashSet::new());
    let mut furniture = Vec::new();
    for (&n, t) in &osm.node_tags {
        let p = osm.pos[n as usize];
        if t.is("amenity", "bench") || t.is("amenity", "waste_basket") {
            furniture.push((p, t.is("amenity", "bench")));
        }
        let stop = t.is("highway", "bus_stop") || t.is("public_transport", "platform");
        let hut = t.is("amenity", "shelter") && t.is("shelter_type", "public_transport");
        if !stop && !hut {
            continue;
        }
        let Some(k) = around(p).next().filter(|&k| known[k].is_none()) else {
            continue;
        };
        // The next stop has a sign for another place.
        let other = t.get("ref").is_some_and(|r| r != net.stops[sites[k].0].id);
        if hut || t.is("shelter", "yes") && !other {
            shelter.insert(k);
        }
        if t.is("bench", "yes") && !other {
            bench.insert(k);
        }
    }
    // Mapped shelters keep their place and face the street.
    let mut standing = HashMap::new();
    for w in &osm.ways {
        if w.tags.is("amenity", "shelter") && w.closed() && w.nodes.len() < 12 {
            let p = geom::centroid(&osm.points(w));
            let k = around(p).find(|&k| {
                known[k]
                    .as_ref()
                    .is_none_or(|a| a.shelter != Shelter::Missing)
            });
            if let Some(k) = k {
                standing.insert(k, p);
            }
        }
    }
    // Unmapped shelters look like sheds in the survey.
    for f in env.footprints.iter().filter(|f| hut_sized(f, 16.0)) {
        let k = around(f.center).find(|&k| {
            known[k]
                .as_ref()
                .is_some_and(|a| a.shelter != Shelter::Missing && a.places.is_empty())
        });
        if let Some(k) = k.filter(|&k| sites[k].1.p.distance(f.center) < 12.0) {
            standing.entry(k).or_insert(f.center);
        }
    }
    for (k, (i, s)) in sites.iter().enumerate() {
        let r = -geom::left(s.dir);
        let stop = &net.stops[*i];
        if s.mode != Mode::Bus {
            // Downtown, a shelter and a ramp fill the leading end.
            let downtown = ["Welton", "California", "Stout", "Downing", "Auraria"];
            let (machine, taps) = if downtown.iter().any(|n| stop.name.contains(n)) {
                (-19.0, [-21.0, -36.0])
            } else {
                (0.0, [-12.0, 12.0])
            };
            for along in taps {
                out.put(
                    s.p + s.dir * along + r * 0.8,
                    s.z,
                    -r,
                    PropKind::FareValidator,
                );
            }
            let at = s.p + s.dir * machine + r * 1.2;
            out.put(at, s.z, -r, PropKind::TicketMachine);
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
        let here = known[k].clone().unwrap_or_else(|| Amenities {
            shelter: if standing.contains_key(&k) || shelter.contains(&k) {
                Shelter::Removable
            } else {
                Shelter::Missing
            },
            bench: bench.contains(&k),
            ..Default::default()
        });
        let roofed = here.shelter == Shelter::Permanent && indoors(s.p);
        if here.shelter != Shelter::Missing && !roofed {
            let mut places = here.places.clone();
            if places.is_empty() {
                places.push(match standing.get(&k) {
                    Some(&p) => (p, -r),
                    None => (s.p - s.dir * 5.0 + r * 1.4, -r),
                });
            }
            for (p, facing) in places {
                out.put(p, s.z, facing, PropKind::BusShelter);
            }
        }
        let mapped = |seat: bool| {
            furniture
                .iter()
                .any(|&(p, bench)| bench == seat && p.distance_squared(s.p) < 64.0)
        };
        // Shelters come with a seat.
        if here.bench && (here.shelter == Shelter::Missing || roofed) && !mapped(true) {
            out.put(s.p - s.dir * 2.5 + r * 0.8, s.z, -r, PropKind::Bench);
        }
        if here.trash && !mapped(false) {
            out.put(s.p - s.dir * 1.1 + r * 0.7, s.z, -r, PropKind::TrashCan);
        }
    }
    Ok(())
}

/// Plants trees where no inventory reaches: yards, woods, and foothills.
pub fn scatter(env: &Env, id: TileId, terrain: &[f32], lines: &[Line], props: &mut Vec<Prop>) {
    let mean = terrain.iter().sum::<f32>() / terrain.len() as f32;
    let (low, high) = terrain
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), z| (l.min(*z), h.max(*z)));
    if mean > 1900.0 || high - low > 120.0 {
        let creek = creeks(lines);
        let aspens = aspens(env, id, &creek);
        let to_creek = |p: DVec2| creek(p, 16.0).map_or(f64::MAX, |c| c.distance(p));
        // Few trees but those along creeks lose their leaves in the mountains.
        let evergreen = |c: &Crown| {
            !aspens(c.center) && (c.evergreen != Some(false) || to_creek(c.center) > 13.0)
        };
        surveyed(env, id, evergreen, props);
        return forest(env, id, terrain, to_creek, aspens, props);
    }
    surveyed(env, id, |c| c.evergreen.unwrap_or(false), props);
    if let Some(cover) = &env.landcover
        && canopy(env, id, cover, props)
    {
        return;
    }
    let o = id.origin();
    let mapped: Vec<DVec2> = trees_of(props).collect();
    let index: RTree<[f64; 2]> = RTree::bulk_load(mapped.iter().map(|p| p.to_array()).collect());
    let crowd = |p: DVec2, r: f64| index.locate_within_distance(p.to_array(), r * r).count();
    let mut add = |p: DVec2, h: f64, c: bool| {
        if TileId::containing(p) == id
            && !env.trees.covers(p)
            && !env.on_street(p, 1.2)
            && !env.in_building(p, 1.5)
        {
            props.push(prop(p, env.grader.surface(p), DVec2::X, tree(h, c)));
        }
    };
    let box_ = rstar::AABB::from_corners(o.to_array(), (o + TILE_SIZE).to_array());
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
            add(
                f.center + DVec2::from_angle(a) * d,
                4.0 + 7.5 * r(61 + k),
                r(51 + k) < 0.22,
            );
        }
    }
    if !env.zones.planted(id) {
        return;
    }
    // Jittered grid over woods and parks.
    const CELL: f64 = 9.0;
    let n = (TILE_SIZE / CELL) as i64;
    for i in 0..n {
        for j in 0..n {
            let (gx, gy) = (id.x as i64 * n + i, id.y as i64 * n + j);
            let r = |s| geom::hash01(gx, gy, s);
            let p = o + DVec2::new(i as f64 + r(1), j as f64 + r(2)) * CELL;
            let (density, evergreen) = match env.zones.cover(p) {
                Some(AreaKind::Forest) => (0.75, 0.25),
                Some(AreaKind::Park | AreaKind::Cemetery) if crowd(p, 25.0) == 0 => (0.09, 0.3),
                _ => continue,
            };
            if r(3) < density {
                add(p, 5.0 + 10.0 * r(4), r(5) < evergreen);
            }
        }
    }
}

/// Moves trunks back from the curbs, and drops trees which have no room.
/// Returns how many it moved and dropped.
pub fn clear_curbs(env: &Env, props: &mut Vec<Prop>) -> [usize; 2] {
    let (all, mut moved) = (props.len(), 0);
    props.retain_mut(|q| {
        let Some((radius, _, ObstacleKind::Tree)) = prop_size(&q.kind) else {
            return true;
        };
        let p = DVec2::new(q.pos[0].into(), q.pos[1].into());
        let Some(to) = env.set_back(p, radius, env.setback(p)) else {
            return false;
        };
        if to != p {
            let z = env.grader.surface(to);
            q.pos = [to.x as f32, to.y as f32, z as f32];
        }
        moved += usize::from(to != p);
        true
    });
    [moved, all - props.len()]
}

/// Meters which a prop needs from the side of a train.
fn room_beside_train(kind: &PropKind) -> Option<f64> {
    use PropKind::*;
    let radius = prop_size(kind)?.0;
    let more = match kind {
        // These stand where the track or the platform puts them.
        CatenaryPole | CrossingGate | SignBridge(_) => return None,
        Tree { crown, .. } => (0.75 * f64::from(*crown)).clamp(1.2, 2.5),
        Bench
        | TrashCan
        | TicketMachine
        | FareValidator
        | Bollard
        | BikeRack
        | BusStopSign { .. }
        | BusShelter
        | PublicArt { .. } => 0.4,
        _ => 0.9,
    };
    Some(radius + more)
}

/// Moves what stands in the way of trains aside, and drops what finds no room.
/// Returns how many it moved and dropped.
pub fn clear_tracks(env: &Env, props: &mut Vec<Prop>) -> [usize; 2] {
    /// Lidar takes wires and masts over a track for crowns.
    const WIRES: f64 = 1.5;
    /// Farthest move of a tree, and of anything else.
    const FAR: [f64; 2] = [3.0, 9.0];
    /// Height of the middle of a street light.
    const LIGHT: f64 = 5.0;
    let (all, mut moved) = (props.len(), 0);
    props.retain_mut(|q| {
        let Some(need) = room_beside_train(&q.kind) else {
            return true;
        };
        let [x, y, z] = q.pos.map(f64::from);
        let p = DVec2::new(x, y);
        // Trains on a bridge pass the upper half of a street light below.
        let up = match q.kind {
            PropKind::StreetLight => LIGHT,
            _ => 0.0,
        };
        let beside = |p| {
            let low = env.beside_train(p, z, need);
            low.or_else(|| env.beside_train(p, z + up, need))
        };
        let Some((room, _)) = beside(p) else {
            return true;
        };
        let tree = matches!(q.kind, PropKind::Tree { .. });
        // Trees in the sidewalks downtown stand close to the trams.
        if tree && env.on_street(p, 6.0) && room > 0.9 {
            return true;
        }
        if tree && room < WIRES {
            return false;
        }
        let radius = prop_size(&q.kind).map_or(0.2, |s| s.0);
        let free = |p: DVec2| {
            beside(p).is_none() && !env.on_street(p, 0.3 + radius) && !env.in_building(p, radius)
        };
        let rings = (1..=(FAR[usize::from(!tree)] / 0.5) as u32).flat_map(|r| {
            (0..16).map(move |k| {
                let turn = f64::from(k) * std::f64::consts::TAU / 16.0;
                DVec2::from_angle(turn) * 0.5 * f64::from(r)
            })
        });
        let Some(to) = rings.map(|by| p + by).find(|q| free(*q)) else {
            return false;
        };
        let rise = env.grader.surface(to) - env.grader.surface(p);
        q.pos = [to.x as f32, to.y as f32, (z + rise) as f32];
        moved += 1;
        true
    });
    [moved, all - props.len()]
}

/// Whether a crown is too thin for a tree, as the edges of roofs and bridges,
/// poles, and wires are.
fn lifeless(env: &Env, c: &Crown) -> bool {
    /// Height over radius of the thinnest trees which stand alone.
    const THIN: f64 = 8.0;
    /// Farthest that crowns which touch lie apart.
    const REACH: f64 = 15.0;
    let thin = |c: &Crown| c.height > THIN * c.radius;
    let roof = || {
        env.buildings_at(c.center, 3.0)
            .any(|f| f.height.is_some_and(|h| h > c.height - 4.0))
    };
    if c.height > 12.0 && c.height > 5.0 * c.radius && roof() {
        return true;
    }
    // Lidar splits a wide crown into pieces, some of them thin.
    let touched = || {
        env.trees
            .within(c.center - REACH, c.center + REACH)
            .any(|o| !thin(o) && o.center.distance(c.center) < o.radius + c.radius + 0.5)
    };
    c.height > 8.0 && thin(c) && !touched()
}

/// Plants the trees which lidar shows, and gives those of the inventories the
/// size that lidar measured.
fn surveyed(env: &Env, id: TileId, evergreen: impl Fn(&Crown) -> bool, props: &mut Vec<Prop>) {
    /// Widest crown.
    const REACH: f64 = 14.0;
    /// Tallest tree which the survey may have missed as a sapling.
    const YOUNG: f32 = 4.5;
    let o = id.origin();
    let crowns = env.trees.within(o - REACH, o + TILE_SIZE + REACH);
    let near: Vec<&Crown> = crowns.filter(|c| !lifeless(env, c)).collect();
    let art: Vec<DVec2> = props
        .iter()
        .filter(|q| matches!(q.kind, PropKind::PublicArt { .. }))
        .map(|q| DVec2::new(q.pos[0].into(), q.pos[1].into()))
        .collect();
    let sculpture = |c: &Crown| c.radius <= 2.5 && art.iter().any(|p| p.distance(c.center) < 2.5);
    let index = RTree::bulk_load(
        near.iter()
            .enumerate()
            .map(|(i, c)| GeomWithData::new(c.center.to_array(), i))
            .collect(),
    );
    let mut listed: Vec<Vec<usize>> = vec![vec![]; near.len()];
    for (k, q) in props.iter_mut().enumerate() {
        let p = DVec2::new(q.pos[0].into(), q.pos[1].into());
        let PropKind::Tree { height, crown, .. } = &mut q.kind else {
            continue;
        };
        if !env.trees.covers(p) {
            continue;
        }
        let under = index
            .locate_within_distance(p.to_array(), REACH * REACH)
            .map(|c| (c.data, p.distance(near[c.data].center)))
            .filter(|&(i, d)| d < (0.9 * near[i].radius).max(2.5))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match under {
            Some((i, _)) => listed[i].push(k),
            None if *height > YOUNG => (*height, *crown) = (YOUNG, YOUNG * *crown / *height),
            None => {}
        }
    }
    for (c, listed) in near.into_iter().zip(listed) {
        let share = c.radius / (listed.len().max(1) as f64).sqrt();
        for &k in &listed {
            if let PropKind::Tree { height, crown, .. } = &mut props[k].kind {
                (*height, *crown) = (c.height as f32, share as f32);
            }
        }
        if listed.is_empty() && TileId::containing(c.center) == id && !sculpture(c) {
            let crown = Crown {
                evergreen: Some(evergreen(c)),
                ..*c
            };
            plant(env, id, &crown, props);
        }
    }
}

/// Centers and radii of the crowns in a tile and just around it, or `None`
/// outside the land cover.  `most` and `gaps` are those of `Window::crowns`.
fn crowns(id: TileId, cover: &LandCover, most: f64, gaps: [f64; 2]) -> Option<Vec<(DVec2, f64)>> {
    /// Meters around the tile, so that crowns across a border come out whole.
    const MARGIN: f64 = 12.0;
    const CELL: f64 = 0.6;
    let side = ((TILE_SIZE + 2.0 * MARGIN) / CELL).ceil() as usize;
    let w = cover.window(id.origin() - MARGIN, CELL, side);
    if w.classes.iter().filter(|c| **c == class::NONE).count() > side * side / 10 {
        return None;
    }
    Some(w.crowns(most, gaps))
}

/// Plants a tree under every crown that the land cover shows and no survey
/// lists.  Returns false outside the land cover.
fn canopy(env: &Env, id: TileId, cover: &LandCover, props: &mut Vec<Prop>) -> bool {
    /// Beyond this distance from traffic, small trees vanish behind houses.
    const SEEN: f64 = 220.0;
    let Some(crowns) = crowns(id, cover, 9.0, [1.05, 0.8]) else {
        return false;
    };
    let listed: RTree<[f64; 2]> = RTree::bulk_load(trees_of(props).map(|p| p.to_array()).collect());
    let index = RTree::bulk_load(crowns.iter().map(|c| c.0.to_array()).collect());
    for &(center, radius) in &crowns {
        if TileId::containing(center) != id
            || env.trees.covers(center)
            || listed
                .locate_within_distance(center.to_array(), (0.8 * radius).max(2.5).powi(2))
                .next()
                .is_some()
            || radius < 2.0 && !env.in_view(center, SEEN)
        {
            continue;
        }
        let r = |s| geom::hash01((center.x * 8.0) as i64, (center.y * 8.0) as i64, s);
        // Pieces of one canopy are of one kind.  Evergreens grow narrow, and
        // rarely spread past 4 m.
        let alone = index
            .locate_within_distance(center.to_array(), (3.0 * radius).powi(2))
            .count()
            == 1;
        let evergreen = alone && radius < 3.6 && r(5) < 0.24;
        let height = (radius * slimness(evergreen) * (0.9 + 0.2 * r(4))).clamp(2.5, 24.0);
        let crown = Crown {
            center,
            radius,
            height,
            evergreen: Some(evergreen),
        };
        plant(env, id, &crown, props);
    }
    true
}

/// Plants one tree, unless streets and buildings leave no room for the trunk.
fn plant(env: &Env, id: TileId, c: &Crown, props: &mut Vec<Prop>) {
    // Crowns hang over streets and roofs, but trunks stand beside them.
    let blocked = |p: DVec2| env.on_street(p, 0.8) || env.in_building(p, 0.8);
    let step = |k: u32| {
        let around = DVec2::from_angle(f64::from(k % 8) * std::f64::consts::FRAC_PI_4);
        c.center + around * (c.radius * 0.45 * f64::from(k / 8))
    };
    let Some(p) = (7..24).map(step).find(|p| !blocked(*p)) else {
        return;
    };
    // Round numbers compress well.
    let p = (p * 16.0).round() / 16.0;
    let z = (env.grader.surface(p) * 32.0).round() / 32.0;
    if TileId::containing(p) != id || env.on_span(p, z) {
        return;
    }
    let quarters = |v: f64| ((v * 4.0).round() / 4.0) as f32;
    let kind = PropKind::Tree {
        height: quarters(c.height),
        conifer: c.evergreen.unwrap_or(false),
        crown: quarters(c.radius),
    };
    props.push(prop(p, z, DVec2::X, kind));
}

fn trees_of(props: &[Prop]) -> impl Iterator<Item = DVec2> {
    props
        .iter()
        .filter(|p| matches!(p.kind, PropKind::Tree { .. }))
        .map(|p| DVec2::new(p.pos[0] as f64, p.pos[1] as f64))
}

/// Finds the closest place on a creek within a distance.
fn creeks(lines: &[Line]) -> impl Fn(DVec2, f64) -> Option<DVec2> {
    let creeks = geom::index(
        lines
            .iter()
            .enumerate()
            .filter(|(_, l)| matches!(l.kind, LineKind::Stream { .. }))
            .map(|(i, l)| {
                let p = l.points.iter();
                let p: Vec<DVec2> = p.map(|p| DVec2::new(p[0] as f64, p[1] as f64)).collect();
                (i as u32, p)
            })
            .collect::<Vec<_>>()
            .iter()
            .map(|(i, p)| (*i, &p[..])),
    );
    move |p: DVec2, reach: f64| {
        creeks
            .locate(geom::around(p, reach))
            .map(|s| s.a.lerp(s.b, geom::seg_dist(p, s.a, s.b).1))
            .filter(|q| q.distance(p) < reach)
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
    }
}

/// Tells which trees are aspens.  These grow in groves, low on the slopes
/// beside creeks and lakes.
fn aspens(
    env: &Env,
    id: TileId,
    creek: impl Fn(DVec2, f64) -> Option<DVec2>,
) -> impl Fn(DVec2) -> bool {
    /// Meters between groves.
    const APART: f64 = 70.0;
    const SHARE: f64 = 0.5;
    const FROM_WATER: f64 = 80.0;
    const ABOVE_WATER: f64 = 25.0;
    /// Lowest elevation of the groves.
    const LEAST: f64 = 2100.0;
    /// Few evergreens stand among the aspens.
    const MIXED: f64 = 0.15;
    let shore = |p: DVec2| {
        let mut around = (1..=4).flat_map(|k| {
            (0..12).map(move |i| {
                let turn = f64::from(i) * std::f64::consts::TAU / 12.0;
                p + DVec2::from_angle(turn) * (f64::from(k) * FROM_WATER / 4.0)
            })
        });
        around.find(|q| env.zones.cover(*q) == Some(AreaKind::Water))
    };
    let lo = (id.origin() / APART).floor().as_i64vec2() - 1;
    let n = (TILE_SIZE / APART).ceil() as i64 + 2;
    let cells = (0..n * n).map(|i| lo + glam::I64Vec2::new(i % n, i / n));
    let groves: Vec<(DVec2, f64)> = cells
        .filter_map(|c| {
            let r = |s| geom::hash01(c.x, c.y, s);
            let p = (c.as_dvec2() + 0.2 + 0.6 * DVec2::new(r(71), r(72))) * APART;
            if r(73) > SHARE {
                return None;
            }
            let water = creek(p, FROM_WATER).or_else(|| shore(p))?;
            let z = env.grader.surface(p);
            let low = z > LEAST && z - env.grader.surface(water) < ABOVE_WATER;
            low.then_some((p, 10.0 + 10.0 * r(74)))
        })
        .collect();
    move |p| {
        let r = geom::hash01((p.x * 8.0) as i64, (p.y * 8.0) as i64, 75);
        r > MIXED && groves.iter().any(|(c, size)| c.distance(p) < *size)
    }
}

/// Covers the hills with the trees of the land cover, or outside that survey,
/// with as many as the canopy survey shows.
fn forest(
    env: &Env,
    id: TileId,
    terrain: &[f32],
    to_creek: impl Fn(DVec2) -> f64,
    aspens: impl Fn(DVec2) -> bool,
    props: &mut Vec<Prop>,
) {
    const CELL: f64 = 5.0;
    /// Roads cut into slopes at least this steep, and keep the trees back.
    const STEEP: f64 = 0.45;
    let o = id.origin();
    let side = terrain.len().isqrt();
    let step = TILE_SIZE / (side - 1) as f64;
    let slope = |p: DVec2| {
        let q = ((p - o) / step)
            .as_uvec2()
            .min(glam::UVec2::splat(side as u32 - 2));
        let at = |x: u32, y: u32| terrain[(q.y + y) as usize * side + (q.x + x) as usize] as f64;
        DVec2::new(at(1, 0) - at(0, 0), at(0, 1) - at(0, 0)) / step
    };
    let mapped: Vec<DVec2> = trees_of(props).collect();
    let closed = |p: DVec2| {
        env.trees.covers(p)
            || matches!(
                env.zones.cover(p),
                Some(AreaKind::Water | AreaKind::Parking | AreaKind::GravelLot | AreaKind::Sport)
            )
            || env.in_building(p, 1.5)
            || mapped.iter().any(|q| q.distance(p) < 3.0)
    };
    let cover = env.landcover.as_ref();
    if let Some(crowns) = cover.and_then(|cover| crowns(id, cover, 4.6, [0.95, 0.55])) {
        for (p, radius) in crowns {
            if TileId::containing(p) != id {
                continue;
            }
            let creek = to_creek(p);
            if creek < 3.5 || closed(p) || env.on_street(p, 1.8) {
                continue;
            }
            let r = |s| geom::hash01((p.x * 8.0) as i64, (p.y * 8.0) as i64, s);
            let leafy = aspens(p) || creek < 13.0 && r(5) < 0.45;
            let height = if leafy {
                2.5 + radius * 2.0
            } else {
                3.0 + radius * (2.6 + 0.9 * r(4))
            };
            let crown = Crown {
                center: p,
                radius,
                height,
                evergreen: Some(!leafy),
            };
            plant(env, id, &crown, props);
        }
        return;
    }
    let n = (TILE_SIZE / CELL).round() as i64;
    let cell = TILE_SIZE / n as f64;
    for i in 0..n {
        for j in 0..n {
            let (gx, gy) = (id.x as i64 * n + i, id.y as i64 * n + j);
            let r = |s| geom::hash01(gx, gy, s);
            let p = o + DVec2::new(i as f64 + r(1), j as f64 + r(2)) * cell;
            let creek = to_creek(p);
            // Willows, cottonwoods, and spruces line the creeks.
            let bank = (4.0..13.0).contains(&creek);
            let shade = env.canopy.at(p).min(0.9);
            let shade = if bank { shade.max(0.25) } else { shade };
            // Crowns overlap, and each covers about half a cell.
            if creek < 4.0 || r(3) > -1.25 * (1.0 - shade).ln() {
                continue;
            }
            let cut = slope(p).length() > STEEP;
            if closed(p) || env.on_street(p, if cut { 8.5 } else { 3.0 }) {
                continue;
            }
            let leafy = aspens(p) || bank && r(5) < 0.6;
            let height = if leafy {
                4.0 + 7.0 * r(4)
            } else {
                // Trees grow taller where they stand close.
                4.5 + (6.5 + 8.0 * shade) * r(4).powf(0.8)
            };
            let crown = Crown {
                center: p,
                radius: height / slimness(!leafy),
                height,
                evergreen: Some(!leafy),
            };
            plant(env, id, &crown, props);
        }
    }
}
