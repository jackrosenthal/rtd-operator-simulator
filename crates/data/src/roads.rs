//! Builds the road graph from OpenStreetMap ways.

use std::collections::{HashMap, HashSet};

use glam::DVec2;
use rayon::prelude::*;
use rstar::RTree;
use rtd_core::geo::TileId;
use rtd_core::world::*;
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::build::ungated;
use crate::geom::{self, SegIndex};
use crate::osm::{Osm, Restriction, Tags, Way};

pub type Mask = HashSet<TileId>;

#[derive(Serialize, Deserialize)]
pub struct Edge {
    pub attr: RoadEdge,
    pub pts: Vec<DVec2>,
    pub z: Vec<f64>,
    pub way: i64,
    /// Guide sign text, from `destination` tags.
    pub destination: Option<String>,
    pub exit: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Node {
    pub osm: u32,
    pub p: DVec2,
    pub z: f64,
    pub control: Control,
    pub junction: Option<JunctionIx>,
    pub crosswalk: bool,
    pub edges: Vec<u32>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Roads {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub names: Vec<String>,
    pub junctions: Vec<Junction>,
    /// Turn restrictions, each `via` one of `nodes`.
    pub restrictions: Vec<Restriction>,
}

impl Roads {
    /// The turns between edges which the restrictions forbid.
    pub fn bans(&self) -> Vec<TurnBan> {
        let mut out = Vec::new();
        for r in &self.restrictions {
            let node = NodeIx(r.via);
            let at = |way: Option<i64>, leaves: bool| -> Vec<u32> {
                let mut found = self.nodes[node.ix()].edges.clone();
                found.retain(|&e| {
                    let e = &self.edges[e as usize];
                    let open = |forward| e.attr.lanes.iter().any(|l| l.forward == forward);
                    e.attr.class.drivable()
                        && way.is_none_or(|w| e.way == w)
                        && (if leaves { e.attr.from } else { e.attr.to } == node && open(true)
                            || if leaves { e.attr.to } else { e.attr.from } == node && open(false))
                });
                found.dedup();
                found
            };
            // Where a way passes straight through the node, the way does not
            // tell which side the restriction means.
            let (&[from], &[to]) = (&at(Some(r.from), false)[..], &at(Some(r.to), true)[..]) else {
                continue;
            };
            let to = if r.only {
                let mut others = at(None, true);
                others.retain(|&e| e != to && e != from);
                others
            } else {
                vec![to]
            };
            out.extend(to.into_iter().map(|to| TurnBan {
                from: EdgeIx(from),
                via: node,
                to: EdgeIx(to),
                buses_exempt: r.buses_exempt,
            }));
        }
        out.sort_unstable();
        out.dedup_by_key(|b| (b.from, b.via, b.to));
        out
    }
}

impl RoadsExt for RoadClass {
    fn drivable(self) -> bool {
        self <= RoadClass::Busway
    }
    fn street(self) -> bool {
        self <= RoadClass::Residential
    }
}

pub trait RoadsExt {
    /// Open to some motor traffic.
    fn drivable(self) -> bool;
    /// A public street, not a driveway or an alley.
    fn street(self) -> bool;
}

fn yes(v: Option<&str>) -> bool {
    matches!(v, Some("yes" | "designated" | "permissive"))
}

/// Whether the map names a sign for buses only.
fn signed(t: &Tags) -> bool {
    ["name", "description"].iter().any(|k| {
        let v = t.get(k).unwrap_or_default().to_lowercase();
        v.contains("bus only") || v.contains("buses only")
    })
}

/// Whether a road is closed to general traffic, but not to buses.
fn buses_only(t: &Tags) -> bool {
    let says = signed(t);
    let bus = says || yes(t.get("bus")) || yes(t.get("psv")) || t.is("access", "bus");
    let closed = matches!(t.get("access"), Some("no" | "private" | "bus"))
        || matches!(t.get("motor_vehicle"), Some("no" | "private"))
        || matches!(t.get("motorcar"), Some("no"));
    let permit = t.is("access", "permit") || t.is("motor_vehicle", "permit");
    bus && (closed || says && permit)
}

/// Whether a road which is closed to most lets some cars in, e.g., carpools,
/// or taxis at the airport.
fn some_cars(t: &Tags) -> bool {
    t.is("hov", "designated") || t.is("rideshare", "yes") || t.is("motor_vehicle", "customers")
}

pub fn classify(t: &Tags) -> Option<(RoadClass, bool)> {
    use RoadClass::*;
    let hw = t.get("highway")?;
    if t.is("area", "yes") || t.is("indoor", "yes") {
        return None;
    }
    let bus = yes(t.get("bus")) || yes(t.get("psv"));
    let (class, link) = match hw {
        "motorway" => (Motorway, false),
        "motorway_link" => (Motorway, true),
        "trunk" => (Trunk, false),
        "trunk_link" => (Trunk, true),
        "primary" => (Primary, false),
        "primary_link" => (Primary, true),
        "secondary" => (Secondary, false),
        "secondary_link" => (Secondary, true),
        "tertiary" => (Tertiary, false),
        "tertiary_link" => (Tertiary, true),
        "unclassified" | "residential" | "living_street" | "road" => (Residential, false),
        "busway" | "bus_guideway" => (Busway, false),
        "service" => match t.get("service") {
            Some("alley") => (Alley, false),
            Some("parking_aisle" | "drive-through") => (ParkingAisle, false),
            _ => (Service, false),
        },
        "track" => (Service, false),
        "pedestrian" => (if bus { Busway } else { Pedestrian }, false),
        "cycleway" => (Cycleway, false),
        "footway" | "path" | "steps" => (Footway, false),
        _ => return None,
    };
    if buses_only(t) && class.drivable() && class >= Tertiary {
        return Some((Busway, link));
    }
    Some((class, link))
}

fn turn_flags(s: &str) -> u8 {
    s.split(';').fold(0, |f, t| {
        f | match t.trim() {
            "left" | "slight_left" | "sharp_left" => TURN_LEFT,
            "through" | "merge_to_left" | "merge_to_right" => TURN_THROUGH,
            "right" | "slight_right" | "sharp_right" => TURN_RIGHT,
            "reverse" => TURN_UTURN,
            _ => 0,
        }
    })
}

fn side_parking(t: &Tags, side: &str, default: bool) -> Option<f32> {
    let v = [
        format!("parking:{side}"),
        "parking:both".into(),
        format!("parking:lane:{side}"),
        "parking:lane:both".into(),
    ]
    .iter()
    .find_map(|k| t.get(k));
    let angled = [
        format!("parking:{side}:orientation"),
        "parking:both:orientation".into(),
    ]
    .iter()
    .find_map(|k| t.get(k));
    match (v, angled) {
        (Some("no" | "no_parking" | "no_stopping" | "separate" | "fire_lane"), _) => None,
        (Some("perpendicular" | "diagonal"), _) => Some(5.0),
        (Some(_), Some("perpendicular" | "diagonal")) => Some(5.0),
        (Some(_), _) => Some(2.3),
        (None, _) => default.then_some(2.1),
    }
}

/// A bike lane on one side of a street.
struct Bikes {
    width: f32,
    /// Whether parking stands between the lane and traffic.
    protected: bool,
    /// Whether a barrier in a painted buffer does.
    barrier: bool,
}

fn side_bike(t: &Tags, side: &str) -> Option<Bikes> {
    let v = t
        .get(&format!("cycleway:{side}"))
        .or_else(|| t.get("cycleway:both"))
        .or_else(|| t.get("cycleway"))?;
    let buffered = t.has(&format!("cycleway:{side}:buffer")) || t.has("cycleway:both:buffer");
    let barrier = t.is(&format!("cycleway:{side}:buffer"), "yes") && v != "lane";
    let bikes = |protected| Bikes {
        width: if buffered { 2.1 } else { 1.5 },
        protected,
        barrier,
    };
    match v {
        "lane" => Some(bikes(false)),
        "track" => Some(bikes(true)),
        "separate" if barrier => Some(bikes(true)),
        _ => None,
    }
}

/// Lanes for one direction, left to right as their drivers see them.
fn direction_lanes(t: &Tags, n: usize, suffix: &str, width: f32, forward: bool) -> Vec<Lane> {
    let list = |key: &str| -> Option<Vec<&str>> {
        t.get(&format!("{key}{suffix}"))
            .map(|v| v.split('|').collect())
    };
    let turns = list("turn:lanes");
    let n = turns.as_ref().map_or(n, |l| l.len()).clamp(1, 9);
    let fits = |keys: &[&str]| {
        let l = keys.iter().find_map(|k| list(k))?;
        (l.len() == n).then_some(l)
    };
    let bus = fits(&["bus:lanes", "psv:lanes"]);
    let hov = fits(&["hov:lanes"]);
    let bike = fits(&["bicycle:lanes", "cycleway:lanes"]);
    let general = fits(&["access:lanes", "vehicle:lanes", "motor_vehicle:lanes"]);
    let bus_count = ["lanes:bus", "lanes:psv"]
        .iter()
        .find_map(|k| t.get(&format!("{k}{suffix}"))?.parse::<usize>().ok())
        .unwrap_or_else(|| {
            let side = if forward {
                "busway:right"
            } else {
                "busway:left"
            };
            usize::from(t.is(side, "lane") || t.is("busway", "lane") || t.is("busway:both", "lane"))
        });
    let all_hov = t.is("hov", "designated");
    (0..n)
        .map(|i| {
            let closed = general.as_ref().is_some_and(|l| l[i] == "no");
            let kind = if bus.as_ref().is_some_and(|l| l[i] == "designated")
                || (bus.is_none() && i + bus_count >= n && n > 1)
            {
                LaneKind::Bus
            } else if closed && bike.as_ref().is_some_and(|l| yes(Some(l[i]))) {
                LaneKind::Bike
            } else if all_hov || hov.as_ref().is_some_and(|l| l[i] == "designated") {
                LaneKind::Express
            } else {
                LaneKind::Drive
            };
            let turns = turns.as_ref().map_or(0, |l| turn_flags(l[i]));
            Lane {
                kind,
                forward,
                width: match kind {
                    LaneKind::Bike => 1.5,
                    LaneKind::Bus => 3.6,
                    _ if turns & (TURN_LEFT | TURN_RIGHT) != 0 && turns & TURN_THROUGH == 0 => {
                        width.min(3.2)
                    }
                    _ => width,
                },
                turns,
            }
        })
        .collect()
}

/// Tag for the lanes of ways which `realigned-ways.toml` measures.
pub const LANE_WIDTH: &str = "rtd-sim:lane_width";
/// The same for ways whose lanes differ, as [`crate::lanes::parse`] reads them.
pub const LANES: &str = "rtd-sim:lanes";

pub fn lanes(t: &Tags, class: RoadClass, link: bool, oneway: bool) -> Vec<Lane> {
    let mut lanes = shares(t, class, link, oneway);
    // Bus ramps keep the shape, the speed, and the paint of a ramp.
    if class < RoadClass::Tertiary && buses_only(t) && (signed(t) || !some_cars(t)) {
        let open = |l: &&mut Lane| matches!(l.kind, LaneKind::Drive | LaneKind::Express);
        lanes
            .iter_mut()
            .filter(open)
            .for_each(|l| l.kind = LaneKind::Bus);
    }
    lanes
}

fn shares(t: &Tags, class: RoadClass, link: bool, oneway: bool) -> Vec<Lane> {
    use RoadClass::*;
    if let Some(lanes) = t.get(LANES).and_then(|l| crate::lanes::parse(l).ok()) {
        return lanes;
    }
    let flat = |kind, forward, width| Lane {
        kind,
        forward,
        width,
        turns: 0,
    };
    if !class.drivable() {
        let w = t
            .num("width")
            // Boulder's paths have a width of 10, which means feet.
            .map(|w| match class {
                Pedestrian => w,
                _ if (8.0..16.0).contains(&w) => w * 0.3048,
                _ => w,
            })
            .unwrap_or(match class {
                Cycleway => 3.0,
                Pedestrian => 6.0,
                _ => 1.8,
            })
            .clamp(1.0, 25.0);
        return vec![flat(LaneKind::Drive, true, w as f32)];
    }
    let width = match class {
        Motorway => 3.66,
        Trunk if !link => 3.6,
        Trunk | Primary | Secondary => 3.4,
        Tertiary => 3.3,
        Residential => 3.0,
        Busway => 3.6,
        ParkingAisle => 3.2,
        Service => 3.0,
        _ => 2.3,
    };
    let width = t.num(LANE_WIDTH).map_or(width, |w| w as f32);
    let num = |k: &str| t.get(k).and_then(|v| v.parse::<usize>().ok());
    let tagged = num("lanes");
    if oneway {
        // `lanes` may count both halves of a divided street.
        let half = num("lanes:forward").filter(|_| !t.has("turn:lanes"));
        let suffix = if half.is_some() { ":forward" } else { "" };
        let n = half.or(tagged).unwrap_or(match class {
            Motorway | Trunk | Primary if !link => 2,
            _ => 1,
        });
        let wide = if n == 1 && link { 4.2 } else { width };
        let mut out = direction_lanes(t, n, suffix, wide, true);
        let quiet = class == Residential && !link && !t.is("junction", "roundabout");
        if class == Motorway || (class == Trunk && t.is("expressway", "yes")) {
            out.insert(0, flat(LaneKind::Shoulder, true, 1.2));
            out.push(flat(LaneKind::Shoulder, true, if link { 2.0 } else { 3.0 }));
        } else if class == Busway && t.is("indoor", "highway") {
            // The gates of Union Station's bus concourse stand beside the way
            // through.
            out.push(flat(LaneKind::Parking, true, 3.4));
        } else if class <= Residential {
            if let Some(w) = side_parking(t, "left", quiet) {
                out.insert(0, flat(LaneKind::Parking, true, w));
            }
            let bike = side_bike(t, "right");
            let park = side_parking(t, "right", quiet);
            push_side(&mut out, bike, park, true);
            if t.is("cycleway:left", "lane") || t.is("cycleway:left", "track") {
                out.insert(0, flat(LaneKind::Bike, true, 1.8));
            }
        }
        return out;
    }

    let both = num("lanes:both_ways")
        .unwrap_or(usize::from(t.has("turn:lanes:both_ways")))
        .min(1);
    let (f, b) = (num("lanes:forward"), num("lanes:backward"));
    let default = match class {
        Primary | Trunk => 4,
        _ => 2,
    };
    let total = tagged
        .unwrap_or(f.unwrap_or(1) + b.unwrap_or(1) + both)
        .max(1);
    let total = if tagged.is_none() && f.is_none() && b.is_none() {
        default
    } else {
        total
    };
    let (mut nf, mut nb, mut center) = match (f, b) {
        (Some(f), Some(b)) => (f, b, both),
        (Some(f), None) => (f, total.saturating_sub(f + both).max(1), both),
        (None, Some(b)) => (total.saturating_sub(b + both).max(1), b, both),
        (None, None) => {
            let rest = total - both.min(total - 1);
            if rest % 2 == 1 && rest >= 3 && both == 0 {
                (rest / 2, rest / 2, 1)
            } else {
                (rest.div_ceil(2), (rest / 2).max(1), both)
            }
        }
    };
    nf = nf.clamp(1, 8);
    nb = nb.clamp(1, 8);
    center = center.min(1);
    // A single-lane two-way street still carries both directions.
    let width = match (tagged, class) {
        (Some(1), Service | Residential) => 2.2,
        (None, Service) if t.is("service", "driveway") => 1.8,
        _ => width,
    };
    let mut fwd = direction_lanes(t, nf, ":forward", width, true);
    let mut back = direction_lanes(t, nb, ":backward", width, false);
    if class <= Residential {
        let quiet = class == Residential;
        let (br, bl) = (side_bike(t, "right"), side_bike(t, "left"));
        let (pr, pl) = (
            side_parking(t, "right", quiet),
            side_parking(t, "left", quiet),
        );
        push_side(&mut fwd, br, pr, true);
        push_side(&mut back, bl, pl, false);
        if t.is("shoulder", "yes") || t.is("shoulder", "both") {
            fwd.push(flat(LaneKind::Shoulder, true, 1.8));
            back.push(flat(LaneKind::Shoulder, false, 1.8));
        }
    }
    if class == Motorway && !link && t.is("oneway", "reversible") {
        // Barriers stand on both sides, with the wide shoulder on the right of
        // the way as drawn.
        fwd.push(flat(LaneKind::Shoulder, true, 3.0));
        back.push(flat(LaneKind::Shoulder, false, 1.2));
    }
    let mut out: Vec<Lane> = back.into_iter().rev().collect();
    if center == 1 {
        out.push(Lane {
            kind: LaneKind::CenterTurn,
            forward: true,
            width: 3.3,
            turns: TURN_LEFT,
        });
    }
    out.extend(fwd);
    out
}

fn push_side(out: &mut Vec<Lane>, bike: Option<Bikes>, park: Option<f32>, forward: bool) {
    let lane = |kind, width| Lane {
        kind,
        forward,
        width,
        turns: 0,
    };
    let park = park.map(|w| lane(LaneKind::Parking, w));
    let Some(bikes) = bike else {
        out.extend(park);
        return;
    };
    let path = lane(LaneKind::Bike, bikes.width);
    if bikes.protected {
        out.extend(park);
        out.extend(bikes.barrier.then(|| lane(LaneKind::Shoulder, 1.8)));
        out.push(path);
    } else {
        out.push(path);
        out.extend(park);
    }
}

pub fn speed_limit(t: &Tags, class: RoadClass, link: bool) -> f32 {
    use RoadClass::*;
    const MPH: f32 = 0.44704;
    if let Some(v) = t.get("maxspeed") {
        if let Some(mph) = v
            .strip_suffix("mph")
            .and_then(|v| v.trim().parse::<f32>().ok())
        {
            return mph * MPH;
        }
        if let Ok(kmh) = v.trim().parse::<f32>() {
            return kmh / 3.6;
        }
    }
    MPH * match (class, link) {
        (Motorway, false) => 65.0,
        (Motorway, true) => 45.0,
        (Trunk, false) => 45.0,
        (Trunk, true) | (Primary, false) => 35.0,
        (Primary, true) | (Secondary, _) => 35.0,
        (Tertiary, _) => 30.0,
        (Residential, _) => 25.0,
        (Service | Alley | Busway, _) => 15.0,
        (ParkingAisle, _) => 10.0,
        _ => 10.0,
    }
}

fn surface(t: &Tags, class: RoadClass) -> Surface {
    // Crossings which only the color of the pavement shows.
    if class == RoadClass::Footway && t.is("crossing:markings", "surface") {
        return Surface::Pavers;
    }
    match t.get("surface") {
        Some(s) if s.starts_with("concrete") => Surface::Concrete,
        Some(
            "paving_stones" | "sett" | "cobblestone" | "bricks" | "brick" | "unhewn_cobblestone",
        ) => Surface::Pavers,
        Some("gravel" | "fine_gravel" | "compacted" | "pebblestone" | "unpaved") => Surface::Gravel,
        Some("dirt" | "ground" | "earth" | "sand" | "mud" | "grass" | "woodchips") => Surface::Dirt,
        Some(_) => Surface::Asphalt,
        None if t.is("highway", "track") => Surface::Dirt,
        None if t.is("highway", "path") => Surface::Dirt,
        None if class == RoadClass::Footway => Surface::Concrete,
        None => Surface::Asphalt,
    }
}

pub struct Level {
    pub bridge: bool,
    pub tunnel: bool,
    pub layer: i8,
}

pub fn level(t: &Tags) -> Level {
    let bridge = t.get("bridge").is_some_and(|v| v != "no");
    // Mappers call a street-level way through a building a tunnel, too, e.g.,
    // the busway of Downtown Boulder Station.
    let street_level = t.is("level", "0") && !t.has("layer");
    let tunnel = !street_level
        && matches!(
            t.get("tunnel"),
            Some("yes" | "covered" | "avalanche_protector")
        );
    let layer = t
        .get("layer")
        .and_then(|v| v.parse::<i8>().ok())
        .unwrap_or(i8::from(bridge) - i8::from(tunnel));
    // A passage at street level, whatever the mapper's layer says.
    let layer = match t.is("tunnel", "building_passage") {
        true => layer.max(0),
        false => layer,
    };
    Level {
        bridge,
        tunnel,
        layer,
    }
}

struct Names {
    list: Vec<String>,
    ix: HashMap<String, u32>,
}

impl Names {
    fn intern(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.ix.get(s) {
            return i;
        }
        let i = self.list.len() as u32;
        self.list.push(s.to_owned());
        self.ix.insert(s.to_owned(), i);
        i
    }
}

/// Outlines of the buildings in OpenStreetMap.
pub struct Buildings {
    rings: Vec<Vec<DVec2>>,
    boxes: SegIndex,
}

impl Buildings {
    pub fn new(osm: &Osm) -> Self {
        let indoor = |t: &Tags| t.has("building") && !t.is("building", "roof");
        let mut rings: Vec<Vec<DVec2>> = osm
            .ways
            .iter()
            .filter(|w| w.closed() && indoor(&w.tags))
            .map(|w| osm.points(w))
            .collect();
        for r in osm.relations.iter().filter(|r| indoor(&r.tags)) {
            rings.extend(osm.rings(r).0);
        }
        let boxes: Vec<[DVec2; 2]> = rings
            .iter()
            .map(|r| geom::bounds(r.iter().copied()).into())
            .collect();
        let boxes = geom::index(boxes.iter().enumerate().map(|(i, b)| (i as u32, &b[..])));
        Self { rings, boxes }
    }

    /// Number of the building at a point.
    pub fn at(&self, p: DVec2) -> Option<u32> {
        self.boxes
            .locate(geom::around(p, 0.0))
            .map(|s| s.id)
            .find(|&i| geom::contains(&self.rings[i as usize], p))
    }
}

/// Aisles and ramps on other floors of a garage, sorted by way ID.  The terrain
/// would rise to meet the floors above and block the ground floor, where buses
/// drive, e.g., at Nine Mile.  Aisles which pass over tracks are upstairs even
/// where the map gives no layer, e.g., at Jeffco Government Center.
fn garage_floors(osm: &Osm) -> Vec<i64> {
    let buildings = Buildings::new(osm);
    let tracks: Vec<Vec<DVec2>> = osm
        .ways
        .iter()
        .filter(|w| matches!(w.tags.get("railway"), Some("rail" | "light_rail" | "tram")))
        .map(|w| osm.points(w))
        .collect();
    let track_index = geom::index(tracks.iter().enumerate().map(|(i, p)| (i as u32, &p[..])));
    let over_tracks = |p: &[DVec2]| {
        p.windows(2).any(|w| {
            track_index
                .locate(geom::around((w[0] + w[1]) / 2.0, w[0].distance(w[1]) / 2.0))
                .any(|s| geom::seg_cross(w[0], w[1], s.a, s.b).is_some())
        })
    };
    let aisles: Vec<(&Way, u32, bool)> = osm
        .ways
        .par_iter()
        .filter(|w| w.tags.is("highway", "service") && !w.tags.has("bus") && !level(&w.tags).bridge)
        .filter_map(|w| {
            let p = osm.points(w);
            let inside: Vec<u32> = p.iter().filter_map(|p| buildings.at(*p)).collect();
            let aisle = w.tags.is("service", "parking_aisle");
            (inside.len() * 2 > p.len()).then(|| (w, inside[0], aisle && over_tracks(&p)))
        })
        .collect();
    let above: HashSet<u32> = aisles.iter().filter(|a| a.2).map(|a| a.1).collect();
    let mut out: Vec<i64> = aisles
        .iter()
        .filter(|(w, b, _)| {
            level(&w.tags).layer != 0 || w.tags.is("service", "parking_aisle") && above.contains(b)
        })
        .map(|a| a.0.id)
        .collect();
    out.sort();
    info!("{} aisles on other floors of garages left out", out.len());
    out
}

pub fn build(osm: &Osm, mask: &Mask, near: &Mask, signals: &[DVec2]) -> Roads {
    let floors = garage_floors(osm);
    let keep = |w: &Way, class: RoadClass| {
        let m = if class.drivable() && class != RoadClass::ParkingAisle {
            mask
        } else {
            near
        };
        w.nodes
            .iter()
            .any(|&n| m.contains(&TileId::containing(osm.pos[n as usize])))
    };
    let ways: Vec<(&Way, RoadClass, bool)> = osm
        .ways
        .par_iter()
        .filter_map(|w| {
            let (class, link) = classify(&w.tags)?;
            if floors.binary_search(&w.id).is_ok() {
                return None;
            }
            keep(w, class).then_some((w, class, link))
        })
        .collect();

    let mut uses = vec![0u8; osm.pos.len()];
    for (w, class, _) in &ways {
        for &n in &w.nodes {
            uses[n as usize] = uses[n as usize].saturating_add(1);
        }
        for n in [w.nodes[0], *w.nodes.last().unwrap()] {
            uses[n as usize] = uses[n as usize].max(2);
        }
        if class.drivable() {
            for &n in &w.nodes {
                if osm.node_tags.get(&n).is_some_and(|t| {
                    t.is("highway", "crossing")
                        || t.is("highway", "traffic_signals")
                        || t.is("railway", "level_crossing")
                }) {
                    uses[n as usize] = uses[n as usize].max(2);
                }
            }
        }
    }

    let mut r = Roads::default();
    let mut names = Names {
        list: vec![],
        ix: HashMap::new(),
    };
    let mut node_ix: HashMap<u32, u32> = HashMap::new();
    // Stop signs, yield signs, and signals ahead of the junction, as (edge,
    // facing traffic along the edge, control).
    let mut approach: Vec<(u32, bool, Control, f64)> = Vec::new();
    for (w, class, link) in ways {
        let t = &w.tags;
        let oneway_tag = t.get("oneway");
        let reversed = oneway_tag == Some("-1");
        let oneway = class.drivable()
            && (matches!(oneway_tag, Some("yes" | "-1" | "true" | "1"))
                || (oneway_tag.is_none()
                    && ((class == RoadClass::Motorway)
                        || matches!(t.get("junction"), Some("roundabout" | "circular")))));
        let lane_list = lanes(t, class, link, oneway);
        let lv = level(t);
        let mut node_list = w.nodes.clone();
        if reversed {
            node_list.reverse();
        }
        let sidewalk = |side: &str| {
            let v = t
                .get(&format!("sidewalk:{side}"))
                .or_else(|| t.get("sidewalk:both"));
            match (v, t.get("sidewalk")) {
                (Some("yes"), _) | (_, Some("both")) => Some(true),
                (Some(_), _) | (_, Some("no" | "none" | "separate")) => Some(false),
                (_, Some(s @ ("left" | "right"))) => Some(s == side),
                _ => None,
            }
        };
        let attr = RoadEdge {
            from: NodeIx(0),
            to: NodeIx(0),
            points: vec![],
            control_from: Control::None,
            control_to: Control::None,
            class,
            link,
            name: t.get("name").map(|n| names.intern(n)),
            ref_: t.get("ref").map(|n| names.intern(n)),
            speed_limit: speed_limit(t, class, link),
            lanes: lane_list,
            sidewalk_left: sidewalk("left").unwrap_or(false),
            sidewalk_right: sidewalk("right").unwrap_or(false),
            curb: None,
            bridge: lv.bridge,
            tunnel: lv.tunnel,
            layer: lv.layer,
            surface: surface(t, class),
            lit: t.is("lit", "yes") || (class.street() && !t.is("lit", "no")),
            traced: None,
        };
        let untagged = |side| sidewalk(side).is_none();
        let guess = [untagged("left"), untagged("right")];
        let destination = [t.get("destination:ref"), t.get("destination")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
            .replace(';', "\n");
        let mut start = 0;
        for i in 1..node_list.len() {
            if uses[node_list[i] as usize] < 2 && i + 1 != node_list.len() {
                continue;
            }
            let mut run = node_list[start..=i].to_vec();
            start = i;
            run.dedup();
            if run.len() < 2 {
                continue;
            }
            let e = r.edges.len() as u32;
            let mut node = |n: u32| {
                *node_ix.entry(n).or_insert_with(|| {
                    r.nodes.push(Node {
                        osm: n,
                        p: osm.pos[n as usize],
                        z: 0.0,
                        control: Control::None,
                        junction: None,
                        crosswalk: false,
                        edges: vec![],
                    });
                    r.nodes.len() as u32 - 1
                })
            };
            let (from, to) = (node(run[0]), node(run[run.len() - 1]));
            r.nodes[from as usize].edges.push(e);
            if from != to {
                r.nodes[to as usize].edges.push(e);
            }
            let pts: Vec<DVec2> = run.iter().map(|&n| osm.pos[n as usize]).collect();
            for (k, n) in run.iter().enumerate().take(run.len() - 1).skip(1) {
                let Some(nt) = osm.node_tags.get(n) else {
                    continue;
                };
                let control = match nt.get("highway") {
                    Some("stop") => Control::MinorStop,
                    Some("give_way") => Control::Yield,
                    _ => continue,
                };
                let dir = nt.get("direction").or_else(|| nt.get("stop:direction"));
                let along = geom::length(&pts[..=k]);
                let total = geom::length(&pts);
                let forward = match dir {
                    _ if oneway => true,
                    Some("forward") => !reversed,
                    Some("backward") => reversed,
                    _ => along > total / 2.0,
                };
                let left = if forward { total - along } else { along };
                approach.push((e, forward, control, left));
            }
            let mut attr = attr.clone();
            (attr.from, attr.to) = (NodeIx(from), NodeIx(to));
            // Remember untagged sidewalks as set; `resolve_sidewalks` clears
            // the ones without room or with a mapped footway.
            if class.street() && !link && !lv.bridge && !lv.tunnel && class > RoadClass::Trunk {
                attr.sidewalk_left |= guess[0];
                attr.sidewalk_right |= guess[1];
            }
            r.edges.push(Edge {
                attr,
                pts,
                z: vec![],
                way: w.id,
                destination: Some(destination.clone()).filter(|d| !d.is_empty()),
                exit: t.get("junction:ref").map(str::to_owned),
            });
        }
    }
    r.names = names.list;
    r.restrictions = osm
        .restrictions
        .iter()
        .filter_map(|t| {
            let via = *node_ix.get(&t.via)?;
            Some(Restriction { via, ..t.clone() })
        })
        .collect();
    resolve_sidewalks(&mut r, osm);
    junctions(&mut r, osm, approach, signals);
    r
}

/// Removes assumed sidewalks where a footway is mapped alongside, or where
/// the surroundings are rural.
fn resolve_sidewalks(r: &mut Roads, osm: &Osm) {
    let walks: SegIndex = geom::index(
        r.edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.attr.class == RoadClass::Footway)
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let houses: RTree<[f64; 2]> = RTree::bulk_load(
        osm.ways
            .iter()
            .filter(|w| w.tags.has("building"))
            .map(|w| osm.pos[w.nodes[0] as usize].to_array())
            .collect(),
    );
    r.edges.par_iter_mut().for_each(|e| {
        if !e.attr.sidewalk_left && !e.attr.sidewalk_right {
            return;
        }
        let cum = geom::cumulative(&e.pts);
        let total = *cum.last().unwrap();
        let samples = [0.25, 0.5, 0.75].map(|f| geom::point_at(&e.pts, &cum, total * f));
        let urban = houses
            .locate_within_distance(samples[1].0.to_array(), 70.0 * 70.0)
            .take(2)
            .count()
            == 2;
        let half = e.attr.width() as f64 / 2.0;
        let mapped = |sign: f64| {
            samples
                .iter()
                .filter(|(p, d)| {
                    let side = geom::left(*d) * sign;
                    let q = *p + side * (half + 3.0);
                    walks.locate(geom::around(q, 5.0)).any(|s| {
                        geom::seg_dist(q, s.a, s.b).0 < 5.0
                            && (s.b - s.a).normalize_or_zero().dot(*d).abs() > 0.85
                    })
                })
                .count()
                >= 2
        };
        e.attr.sidewalk_left &= urban && !mapped(1.0);
        e.attr.sidewalk_right &= urban && !mapped(-1.0);
    });
}

/// Halves of a divided street leave the undivided part in line with that part,
/// instead of at the angle at which mappers draw the fork.
pub fn round_forks(r: &mut Roads) {
    /// Meters over which a half finds the way.
    const REACH: f64 = 28.0;
    let same = |r: &Roads, n: usize, e: u32| -> Vec<u32> {
        let name = r.edges[e as usize].attr.name;
        let others = r.nodes[n].edges.iter().copied();
        let on = |&o: &u32| {
            let a = &r.edges[o as usize].attr;
            o != e && a.class.street() && !a.link && a.name == name && a.from != a.to
        };
        others.filter(on).collect()
    };
    let one_way = |r: &Roads, e: u32| {
        let lanes = &r.edges[e as usize].attr.lanes;
        lanes.iter().all(|l| l.forward == lanes[0].forward)
    };
    let mut new: Vec<(u32, Vec<DVec2>)> = Vec::new();
    for n in 0..r.nodes.len() {
        for &e in &r.nodes[n].edges {
            let a = &r.edges[e as usize].attr;
            let named = a.name.is_some() && a.class.street() && !a.link && a.from != a.to;
            if !named || !one_way(r, e) {
                continue;
            }
            let around = same(r, n, e);
            let [x, y] = around[..] else { continue };
            let (whole, half) = if one_way(r, y) { (x, y) } else { (y, x) };
            if one_way(r, whole) || !one_way(r, half) {
                continue;
            }
            let node = n as u32;
            let start = -heading_from(&r.edges[whole as usize], node);
            let mine = heading_from(&r.edges[e as usize], node);
            let other = heading_from(&r.edges[half as usize], node);
            // Straight on already, or a square instead of a fork.
            if start.dot(mine) > 0.996 || start.dot(mine) < 0.5 || start.dot(other) < 0.5 {
                continue;
            }
            let mut pts = r.edges[e as usize].pts.clone();
            let flip = a.from.0 != node;
            if flip {
                pts.reverse();
            }
            let cum = geom::cumulative(&pts);
            let total = cum[cum.len() - 1];
            let (reach, (to, end)) = if total > REACH + 2.0 {
                (REACH, geom::point_at(&pts, &cum, REACH))
            } else {
                let far = if flip { a.from.0 } else { a.to.0 };
                let on = same(r, far as usize, e);
                let last = pts[pts.len() - 1];
                let end = match on[..] {
                    [o] => heading_from(&r.edges[o as usize], far),
                    _ => geom::point_at(&pts, &cum, total).1,
                };
                (total, (last, end))
            };
            let chord = pts[0].distance(to);
            let steps = (chord / 2.0).ceil().max(3.0);
            let mut line: Vec<DVec2> = (0..=steps as usize)
                .map(|k| {
                    let s = k as f64 / steps;
                    let (s2, s3) = (s * s, s * s * s);
                    pts[0] * (2.0 * s3 - 3.0 * s2 + 1.0)
                        + start * chord * (s3 - 2.0 * s2 + s)
                        + to * (3.0 * s2 - 2.0 * s3)
                        + end * chord * (s3 - s2)
                })
                .collect();
            line.extend(
                pts.iter()
                    .zip(&cum)
                    .filter(|p| *p.1 > reach + 0.5)
                    .map(|p| *p.0),
            );
            if flip {
                line.reverse();
            }
            new.push((e, line));
        }
    }
    for (e, line) in new {
        r.edges[e as usize].pts = line;
    }
}

/// Unit vector leaving `node` along the edge.
pub fn heading_from(e: &Edge, node: u32) -> DVec2 {
    let p = &e.pts;
    let ahead = |a: DVec2, it: &mut dyn Iterator<Item = &DVec2>| {
        let mut last = a;
        for q in it {
            last = *q;
            if q.distance(a) > 8.0 {
                break;
            }
        }
        (last - a).normalize_or(DVec2::X)
    };
    if e.attr.from.0 == node {
        ahead(p[0], &mut p.iter().skip(1))
    } else {
        ahead(p[p.len() - 1], &mut p.iter().rev().skip(1))
    }
}

fn junctions(
    r: &mut Roads,
    osm: &Osm,
    approach: Vec<(u32, bool, Control, f64)>,
    city_signals: &[DVec2],
) {
    let bus = |r: &Roads, e: u32| r.edges[e as usize].attr.class == RoadClass::Busway;
    // Street arms at a node, ignoring driveways and paths.  A busway counts
    // where it crosses a street, e.g., along 16th Street.
    let arms = |r: &Roads, n: usize| -> Vec<u32> {
        let edges = &r.nodes[n].edges;
        let street = |e: u32| r.edges[e as usize].attr.class.street();
        let count = |f: &dyn Fn(u32) -> bool| edges.iter().filter(|e| f(**e)).count();
        let crossed = count(&street) >= 2 && count(&|e| bus(r, e)) >= 2;
        let edges = edges.iter().copied();
        edges
            .filter(|&e| street(e) || crossed && bus(r, e))
            .collect()
    };
    // Where busways meet away from streets, e.g., below Union Station.
    let busways = |r: &Roads, n: usize| -> Vec<u32> {
        let edges = r.nodes[n].edges.iter().copied();
        let ways: Vec<u32> = edges.filter(|&e| bus(r, e)).collect();
        if ways.len() >= 3 && arms(r, n).is_empty() {
            ways
        } else {
            vec![]
        }
    };
    let is_junction: Vec<bool> = (0..r.nodes.len())
        .map(|n| arms(r, n).len() >= 3 || !busways(r, n).is_empty())
        .collect();

    // Cluster nodes of one intersection between divided roads.
    let mut parent: Vec<u32> = (0..r.nodes.len() as u32).collect();
    fn root(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    let cross_names = |r: &Roads, n: usize, skip: Option<u32>| -> HashSet<u32> {
        arms(r, n)
            .iter()
            .filter_map(|&e| r.edges[e as usize].attr.name)
            .filter(|n| Some(*n) != skip)
            .collect()
    };
    // Follows short street edges through degree-two nodes, e.g., crossings, to
    // the next junction.
    let neighbor = |r: &Roads, start: usize, e0: u32, limit: f64| -> Option<usize> {
        let (mut n, mut e, mut len) = (start, e0, 0.0);
        loop {
            let edge = &r.edges[e as usize];
            len += geom::length(&edge.pts);
            n = if edge.attr.from.ix() == n {
                edge.attr.to.ix()
            } else {
                edge.attr.from.ix()
            };
            if len > limit || n == start {
                return None;
            }
            if is_junction[n] {
                return Some(n);
            }
            e = *arms(r, n).iter().find(|&&x| x != e)?;
        }
    };
    for start in (0..r.nodes.len()).filter(|&n| is_junction[n]) {
        for e0 in arms(r, start) {
            let link = r.edges[e0 as usize].attr.link;
            let Some(n) = neighbor(r, start, e0, if link { 25.0 } else { 45.0 }) else {
                continue;
            };
            let own = r.edges[e0 as usize].attr.name;
            let (a, b) = (cross_names(r, start, own), cross_names(r, n, own));
            // A shared cross street, split into two carriageways.
            if link || a.intersection(&b).next().is_some() {
                let (x, y) = (root(&mut parent, start as u32), root(&mut parent, n as u32));
                parent[x as usize] = y;
            }
        }
    }
    let mut groups: HashMap<u32, Vec<u32>> = HashMap::new();
    for n in (0..r.nodes.len()).filter(|&n| is_junction[n]) {
        groups
            .entry(root(&mut parent, n as u32))
            .or_default()
            .push(n as u32);
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort();
    let mut group_of: HashMap<u32, usize> = HashMap::new();
    for (i, g) in groups.iter().enumerate() {
        for &n in g {
            group_of.insert(n, i);
        }
    }

    let rings: HashSet<i64> = osm
        .ways
        .iter()
        .filter(|w| matches!(w.tags.get("junction"), Some("roundabout" | "circular")))
        .map(|w| w.id)
        .collect();
    let round: Vec<bool> = groups
        .iter()
        .map(|g| {
            let mut edges = g.iter().flat_map(|&n| &r.nodes[n as usize].edges);
            edges.any(|&e| rings.contains(&r.edges[e as usize].way))
        })
        .collect();

    // Some crossings have tags on the path only.
    let bare = |t: &Tags| {
        matches!(t.get("crossing"), Some("unmarked" | "no")) || t.is("crossing:markings", "no")
    };
    let unmarked: HashSet<u32> = osm
        .ways
        .iter()
        .filter(|w| w.tags.is("footway", "crossing") || w.tags.is("cycleway", "crossing"))
        .filter(|w| bare(&w.tags))
        .flat_map(|w| w.nodes.iter().copied())
        .collect();

    // Signals: on the junction itself, on an approach, or midblock.
    let mut signal = vec![false; groups.len()];
    let mut midblock = Vec::new();
    for n in 0..r.nodes.len() {
        let Some(t) = osm.node_tags.get(&r.nodes[n].osm) else {
            continue;
        };
        let tagged = t.has("crossing") || t.has("crossing:markings");
        r.nodes[n].crosswalk = t.is("highway", "crossing")
            && !bare(t)
            && (tagged || !unmarked.contains(&r.nodes[n].osm));
        if t.is("railway", "level_crossing") {
            let gated = match t.get("crossing:barrier") {
                Some(b) => b != "no",
                None => !t.is("crossing:light", "traffic_signals") && !ungated(r.nodes[n].p),
            };
            r.nodes[n].control = Control::RailCrossing { gated };
            continue;
        }
        let is_signal = t.is("highway", "traffic_signals");
        let crossing_signal = t.is("highway", "crossing") && t.is("crossing", "traffic_signals");
        if !is_signal && !crossing_signal {
            continue;
        }
        if let Some(&g) = group_of.get(&(n as u32)) {
            signal[g] = true;
            continue;
        }
        // Walk outward through street edges to the nearest junction.
        let mut best: Option<(f64, usize)> = None;
        for e0 in arms(r, n) {
            let (mut at, mut e, mut len) = (n, e0, 0.0);
            for _ in 0..6 {
                let edge = &r.edges[e as usize];
                len += geom::length(&edge.pts);
                at = if edge.attr.from.ix() == at {
                    edge.attr.to.ix()
                } else {
                    edge.attr.from.ix()
                };
                if len > 60.0 {
                    break;
                }
                if let Some(&g) = group_of.get(&(at as u32)) {
                    if best.is_none_or(|b| len < b.0) {
                        best = Some((len, g));
                    }
                    break;
                }
                match arms(r, at).iter().find(|&&x| x != e) {
                    Some(&x) => e = x,
                    None => break,
                }
            }
        }
        match best {
            // A signal on the way into a roundabout is for people who cross.
            Some((_, g)) if !round[g] => signal[g] |= is_signal,
            _ => midblock.push(n),
        }
    }
    for n in midblock {
        if !arms(r, n).is_empty() {
            r.nodes[n].control = Control::Signal;
        }
    }

    // Signals the city lists, but OpenStreetMap lacks.
    let centers: RTree<rstar::primitives::GeomWithData<[f64; 2], usize>> = RTree::bulk_load(
        group_of
            .iter()
            .map(|(&n, &g)| {
                rstar::primitives::GeomWithData::new(r.nodes[n as usize].p.to_array(), g)
            })
            .collect(),
    );
    for s in city_signals {
        if let Some(c) = centers.nearest_neighbor(s.to_array())
            && DVec2::from(*c.geom()).distance(*s) < 30.0
            && !round[c.data]
        {
            signal[c.data] = true;
        }
    }

    // Signals this close together run as one: no queue fits between them.
    const ONE: f64 = 36.0;
    // A busway which crosses a street that close to a signal shares the signal.
    let shares: Vec<usize> = group_of
        .iter()
        .filter(|&(&n, &g)| {
            let arms = arms(r, n as usize);
            let next = |&e: &u32| neighbor(r, n as usize, e, ONE);
            !signal[g]
                && arms.iter().any(|&e| bus(r, e))
                && arms
                    .iter()
                    .filter_map(next)
                    .any(|k| signal[group_of[&(k as u32)]])
        })
        .map(|(_, &g)| g)
        .collect();
    for g in shares {
        signal[g] = true;
    }
    let mut joined: Vec<u32> = (0..groups.len() as u32).collect();
    for (&n, &g) in group_of.iter().filter(|(_, g)| signal[**g]) {
        for e in arms(r, n as usize) {
            let next = neighbor(r, n as usize, e, ONE).map(|k| group_of[&(k as u32)]);
            if let Some(h) = next.filter(|&h| h != g && signal[h]) {
                let (x, y) = (root(&mut joined, g as u32), root(&mut joined, h as u32));
                joined[x.max(y) as usize] = x.min(y);
            }
        }
    }
    for g in (0..groups.len()).rev() {
        let whole = root(&mut joined, g as u32) as usize;
        if whole != g {
            let nodes = std::mem::take(&mut groups[g]);
            groups[whole].extend(nodes);
        }
    }

    // Stop and yield signs belong to the edge end they face.
    let mut signed: HashMap<(u32, bool), Control> = HashMap::new();
    for (e, forward, control, left) in approach {
        if left < 40.0 {
            signed.insert((e, forward), control);
        }
    }
    let set = |r: &mut Roads, e: u32, n: u32, c: Control| {
        let a = &mut r.edges[e as usize].attr;
        if a.to.0 == n {
            a.control_to = c;
        }
        if a.from.0 == n {
            a.control_from = c;
        }
    };
    for (g, nodes) in groups.iter().enumerate().filter(|g| !g.1.is_empty()) {
        let inside = |e: &RoadEdge| nodes.contains(&e.from.0) && nodes.contains(&e.to.0);
        let mut arrivals: Vec<(u32, u32)> = Vec::new();
        // Busways which end here, and which only a signal or a stop on every
        // arm controls.
        let mut buses: Vec<(u32, u32)> = Vec::new();
        for &n in nodes {
            let arms = arms(r, n as usize);
            for &e in &r.nodes[n as usize].edges {
                let a = &r.edges[e as usize].attr;
                let arrives = a.to.0 == n || a.lanes.iter().any(|l| !l.forward);
                if inside(a) || !arrives {
                    continue;
                }
                if arms.contains(&e) {
                    arrivals.push((e, n));
                } else if bus(r, e) && !arms.is_empty() {
                    buses.push((e, n));
                }
            }
        }
        let node_tag = |r: &Roads, n: u32| osm.node_tags.get(&r.nodes[n as usize].osm);
        let control = if signal[g] {
            for &(e, n) in arrivals.iter().chain(&buses) {
                set(r, e, n, Control::Signal);
            }
            Control::Signal
        } else if round[g] {
            for &(e, n) in arrivals.iter().chain(&buses) {
                let edge = &r.edges[e as usize];
                let sign = signed.get(&(e, edge.attr.to.0 == n));
                if !rings.contains(&edge.way) {
                    set(r, e, n, *sign.unwrap_or(&Control::Yield));
                }
            }
            Control::Yield
        } else {
            let all_way = nodes.iter().any(|&n| {
                node_tag(r, n).is_some_and(|t| t.is("highway", "stop") && !t.is("stop", "minor"))
            });
            let mut n_signed = 0;
            for &(e, n) in &arrivals {
                let forward = r.edges[e as usize].attr.to.0 == n;
                if let Some(&c) = signed.get(&(e, forward)) {
                    set(r, e, n, c);
                    n_signed += 1;
                }
            }
            let circle = nodes.iter().any(|&n| {
                r.nodes[n as usize].edges.iter().any(|&e| {
                    let a = &r.edges[e as usize].attr;
                    a.from == a.to || r.edges[e as usize].pts.len() > 40 && a.link
                })
            });
            if all_way || (n_signed >= 3 && n_signed == arrivals.len()) {
                for &(e, n) in arrivals.iter().chain(&buses) {
                    set(r, e, n, Control::AllWayStop);
                }
                Control::AllWayStop
            } else if n_signed > 0 {
                Control::MinorStop
            } else if circle {
                Control::Yield
            } else {
                infer_stops(r, &arrivals, &set)
            }
        };
        let center =
            nodes.iter().map(|&n| r.nodes[n as usize].p).sum::<DVec2>() / nodes.len() as f64;
        let ix = JunctionIx(r.junctions.len() as u32);
        for &n in nodes {
            let node = &mut r.nodes[n as usize];
            node.junction = Some(ix);
            if !matches!(node.control, Control::RailCrossing { .. }) {
                node.control = control;
            }
        }
        r.junctions.push(Junction {
            center: [center.x as f32, center.y as f32, 0.0],
            control,
            nodes: nodes.iter().map(|&n| NodeIx(n)).collect(),
        });
    }
    for n in 0..r.nodes.len() {
        if r.nodes[n].crosswalk && r.nodes[n].control == Control::None && !arms(r, n).is_empty() {
            r.nodes[n].control = Control::Crossing;
        }
        if r.nodes[n].control == Control::Signal && r.nodes[n].junction.is_none() {
            for e in arms(r, n) {
                set(r, e, n as u32, Control::Signal);
            }
        }
        if let c @ Control::RailCrossing { .. } = r.nodes[n].control {
            for e in r.nodes[n].edges.clone() {
                set(r, e, n as u32, c);
            }
        }
    }
}

/// Picks which approaches stop where no sign is mapped: the lesser street, or
/// the stem of a T.
fn infer_stops(
    r: &mut Roads,
    arrivals: &[(u32, u32)],
    set: &impl Fn(&mut Roads, u32, u32, Control),
) -> Control {
    if arrivals
        .iter()
        .any(|&(e, _)| r.edges[e as usize].attr.class == RoadClass::Motorway)
    {
        return Control::None;
    }
    // Roads which join side by side merge.
    let heads: Vec<DVec2> = arrivals
        .iter()
        .map(|&(e, n)| heading_from(&r.edges[e as usize], n))
        .collect();
    if heads.len() > 1 && heads.iter().all(|h| h.dot(heads[0]) > 0.8) {
        return Control::None;
    }
    let class = |r: &Roads, e: u32| r.edges[e as usize].attr.class;
    let best = arrivals.iter().map(|&(e, _)| class(r, e)).min();
    let worst = arrivals.iter().map(|&(e, _)| class(r, e)).max();
    let minor: Vec<(u32, u32)> = if best != worst {
        arrivals
            .iter()
            .copied()
            .filter(|&(e, _)| Some(class(r, e)) != best)
            .collect()
    } else {
        let straight = |&(e, n): &(u32, u32)| {
            let d = heading_from(&r.edges[e as usize], n);
            arrivals
                .iter()
                .any(|&(f, m)| f != e && heading_from(&r.edges[f as usize], m).dot(d) < -0.8)
        };
        let stem: Vec<_> = arrivals.iter().copied().filter(|a| !straight(a)).collect();
        if !stem.is_empty() || arrivals.len() < 4 {
            stem
        } else {
            // Stop one of two equal streets, the same street all along.
            let key = |e: u32| {
                r.edges[e as usize]
                    .attr
                    .name
                    .map_or(0.0, |n| geom::hash01(n as i64, 0, 7))
            };
            let low = arrivals.iter().map(|&(e, _)| key(e)).fold(2.0, f64::min);
            arrivals
                .iter()
                .copied()
                .filter(|&(e, _)| key(e) == low)
                .collect()
        }
    };
    if minor.is_empty() || minor.len() == arrivals.len() {
        return Control::None;
    }
    for (e, n) in minor {
        set(r, e, n, Control::MinorStop);
    }
    Control::MinorStop
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_ramps_carry_buses_alone() {
        let kinds = |tags: &[(&str, &str)]| {
            let t = Tags(tags.iter().map(|&(k, v)| (k.into(), v.into())).collect());
            let (class, link) = classify(&t).unwrap();
            let mut lanes = lanes(&t, class, link, true);
            lanes.retain(|l| l.kind != LaneKind::Shoulder);
            (class, lanes.iter().map(|l| l.kind).collect::<Vec<_>>())
        };
        let ramp = ("highway", "motorway_link");
        let bus = ("bus", "designated");
        let closed = ("motor_vehicle", "no");
        let ramp_for = |kind| (RoadClass::Motorway, vec![kind]);
        assert_eq!(kinds(&[ramp, bus, closed]), ramp_for(LaneKind::Bus));
        let carpool = ("hov", "designated");
        assert_eq!(
            kinds(&[ramp, bus, closed, carpool]),
            ramp_for(LaneKind::Express)
        );
        let sign = ("description", "RTD Buses Only");
        let permit = ("motor_vehicle", "permit");
        assert_eq!(
            kinds(&[ramp, carpool, sign, permit]),
            ramp_for(LaneKind::Bus)
        );
        // Cars reach the garage of Table Mesa Station on such a street.
        let street = ("highway", "unclassified");
        let named = ("name", "RTD Buses Only");
        assert_eq!(kinds(&[street, named, bus]).0, RoadClass::Residential);
        assert_eq!(kinds(&[street, named, closed]).0, RoadClass::Busway);
    }
}
