//! RTD's stops and stations: signs, shelters, platforms, and gates.

mod airport;
pub(crate) mod boulder;
mod canopies;
mod civic;
mod commuter;
mod concourse;
pub(crate) mod freeride;
pub(crate) mod garages;
mod grates;
mod high_block;
pub(crate) mod junction;
mod landing_roof;
mod lynx;
pub(crate) mod mccaslin;
pub(crate) mod mccaslin_lots;
mod platforms;
pub(crate) mod plaza;
mod signs;
mod stops;
pub(crate) mod table_mesa;
mod towers;
pub(crate) mod union;
mod us36;

use std::collections::{BTreeSet, HashMap, HashSet};

use geo::{LineString, Simplify};
use glam::{Vec2, Vec3};
use rtd_core::network::{Mode, Network};
use rtd_core::world::{
    AreaKind, Building, Prop, PropKind, RailSpeedSign, RoadClass, RoadEdge, Tile,
};
use rtd_world::surface::{Ground, TileSurface};
use rtd_world::{Fixed, Obstacle, ObstacleKind};
use serde::Deserialize;

use crate::clocks::{Digits, Style};
use crate::kit::{Frame, bounding_box, contains, edge_distance, rgb, ring, segment};
use crate::palette::{Lamp, Palette};
use crate::props::{Item, Site};
use crate::streets::{Streets, Track};
pub(crate) use concourse::door_leaf;
pub(crate) use stops::title;
pub(crate) use us36::wall;

/// What riders and signs need to know of every stop.
#[derive(Default)]
pub struct Service {
    stops: HashMap<String, Stop>,
    /// Ids of rail stops, by 256 m cell.
    rail: HashMap<(i32, i32), Vec<String>>,
    /// Pieces of the paths of buses, by 256 m cell.
    buses: HashMap<(i32, i32), Vec<[Vec3; 2]>>,
    /// Limits to post beside the tracks.
    pub limits: Vec<RailSpeedSign>,
    /// Canopies of commuter rail platforms.
    canopies: Vec<commuter::Canopy>,
}

#[derive(Clone, Debug)]
pub(crate) struct Stop {
    pub id: String,
    pub name: String,
    /// The feed's description, e.g., `Vehicles Travelling West`.
    pub desc: String,
    pub gate: Option<String>,
    pub pos: Vec3,
    pub mode: Mode,
    /// Routes that call here, with a headsign and a color, in the order that
    /// signs list them.
    pub routes: Vec<Call>,
    pub block: Option<Block>,
}

/// A high block of `assets/service/high_blocks.toml`, which explains the fields.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Block {
    stop: String,
    heading: f32,
    pub ramp: f32,
    #[serde(default)]
    pub turns: bool,
    #[serde(default)]
    pub behind: bool,
    #[serde(default = "covered")]
    pub roof: bool,
    #[serde(default)]
    pub canopies: Vec<Canopy>,
    #[serde(default)]
    pub towers: Vec<Tower>,
    pub stairs: Option<[f32; 2]>,
}

/// An elevator tower of a high block's list.
#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Tower {
    pub along: f32,
    #[serde(default)]
    pub out: f32,
}

/// A large canopy of a high block's list.
#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Canopy {
    pub along: [f32; 2],
    pub out: Option<f32>,
    pub wide: Option<f32>,
    pub across: Option<f32>,
}

fn covered() -> bool {
    true
}

#[derive(Deserialize)]
struct Blocks {
    block: Vec<Block>,
}

impl Stop {
    /// The way that vehicles travel, from the list of high blocks, or else from
    /// the feed's description, which has some stations backward.
    pub fn travel(&self) -> Option<Vec2> {
        if let Some(b) = &self.block {
            return Some(Vec2::from_angle((90.0 - b.heading).to_radians()));
        }
        let way = self.desc.rsplit(' ').next()?;
        let has = |w: &str| f32::from(u8::from(way.to_lowercase().contains(w)));
        Vec2::new(has("east") - has("west"), has("north") - has("south")).try_normalize()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Call {
    pub route: String,
    /// Places that the route joins, e.g., `Lafayette / Boulder`.
    pub places: String,
    pub headsign: String,
    pub color: [u8; 3],
    pub text: [u8; 3],
}

impl Service {
    pub fn new(net: &Network) -> Self {
        let blocks: Blocks =
            rtd_core::assets::load("service/high_blocks.toml").expect("shipped blocks are valid");
        let mut blocks: HashMap<String, Block> = (blocks.block.into_iter())
            .map(|b| (b.stop.clone(), b))
            .collect();
        let mut stops: Vec<Stop> = net
            .stops
            .iter()
            .map(|s| Stop {
                id: s.id.clone(),
                name: s.name.clone(),
                desc: s.desc.clone(),
                gate: s.gate.clone(),
                pos: Vec3::from(s.pos),
                mode: Mode::Bus,
                routes: Vec::new(),
                block: blocks.remove(&s.id),
            })
            .collect();
        for p in &net.patterns {
            let route = &net.routes[p.route.ix()];
            for (i, call) in p.stops.iter().enumerate() {
                let s = &mut stops[call.stop.ix()];
                s.mode = route.mode;
                // Riders do not board where the trip ends.
                if i + 1 == p.stops.len() && p.stops.len() > 1 {
                    continue;
                }
                if !s.routes.iter().any(|c| c.route == route.short_name) {
                    s.routes.push(Call {
                        route: route.short_name.clone(),
                        places: route.long_name.clone(),
                        headsign: p.headsign.clone(),
                        color: route.color,
                        text: route.text_color,
                    });
                }
            }
        }
        let mut out = Self {
            canopies: commuter::list(),
            ..Self::default()
        };
        for mut s in stops {
            s.routes.sort_by_cached_key(|c| order(&c.route));
            if s.mode != Mode::Bus {
                out.rail
                    .entry(cell(s.pos.truncate()))
                    .or_default()
                    .push(s.id.clone());
            }
            out.stops.insert(s.id.clone(), s);
        }
        let buses = net.patterns.iter();
        let buses = buses.filter(|p| net.routes[p.route.ix()].mode == Mode::Bus);
        let shapes: BTreeSet<usize> = buses.map(|p| p.shape.ix()).collect();
        // Many routes share streets.
        let mut seen = HashSet::new();
        for i in shapes {
            /// Meters by which a piece may miss the path, across and in height.
            const MISS: [f32; 2] = [0.1, 1.0];
            let path = &net.shapes[i].path;
            let plan = LineString::from_iter(path.iter().map(|p| (p[0], p[1])));
            let mut gone = 0.0;
            let heights = path.iter().enumerate().map(|(i, p)| {
                let last = Vec3::from(path[i.saturating_sub(1)]);
                gone += last.distance(Vec3::from(*p));
                (gone, p[2])
            });
            let heights = LineString::from_iter(heights);
            let kept: BTreeSet<usize> = [plan.simplify_idx(MISS[0]), heights.simplify_idx(MISS[1])]
                .into_iter()
                .flatten()
                .collect();
            let kept: Vec<Vec3> = kept.into_iter().map(|i| path[i].into()).collect();
            for w in kept.windows(2) {
                let piece = [w[0], w[1]];
                if !seen.insert(piece.map(|p| (p * 10.0).round().as_ivec3())) {
                    continue;
                }
                let [a, b] = piece.map(Vec3::truncate);
                for c in cells(a.min(b), a.max(b)) {
                    out.buses.entry(c).or_default().push(piece);
                }
            }
        }
        out
    }

    /// Meters from `p` to the middle of the closest bus which passes, up to
    /// `reach`.
    pub(crate) fn bus(&self, p: Vec3, reach: f32) -> f32 {
        self.buses(p, reach).map(Vec2::length).fold(reach, f32::min)
    }

    /// Ways from `p` to the pieces of the paths of buses within `reach`.  Buses
    /// on a bridge over `p` or on a street below do not count.
    pub(crate) fn buses(&self, p: Vec3, reach: f32) -> impl Iterator<Item = Vec2> {
        /// Meters from one level to the next.
        const LEVEL: f32 = 4.0;
        let (p, z) = (p.truncate(), p.z);
        cells(p - reach, p + reach)
            .filter_map(move |c| self.buses.get(&c))
            .flatten()
            .filter_map(move |[a, b]| {
                let (far, t) = segment(p, a.truncate(), b.truncate());
                let q = a.lerp(*b, t);
                (far < reach && (q.z - z).abs() < LEVEL).then_some(q.truncate() - p)
            })
    }

    pub(crate) fn stop(&self, id: &str) -> Option<&Stop> {
        self.stops.get(id)
    }

    pub(crate) fn stops(&self) -> impl Iterator<Item = &Stop> {
        self.stops.values()
    }

    /// Rail stops within `reach` meters, at most 256, nearest first.
    pub(crate) fn rail(&self, p: Vec2, reach: f32) -> Vec<&Stop> {
        let c = cell(p);
        let mut out: Vec<&Stop> = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y)))
            .filter_map(|c| self.rail.get(&c))
            .flatten()
            .map(|id| &self.stops[id])
            .filter(|s| s.pos.truncate().distance(p) < reach)
            .collect();
        out.sort_by(|a, b| {
            let d = |s: &Stop| s.pos.truncate().distance(p);
            d(a).total_cmp(&d(b))
        });
        out
    }
}

fn cell(p: Vec2) -> (i32, i32) {
    let c = (p / 256.0).floor();
    (c.x as i32, c.y as i32)
}

/// The cells which a box meets.
fn cells(lo: Vec2, hi: Vec2) -> impl Iterator<Item = (i32, i32)> {
    let (lo, hi) = (cell(lo), cell(hi));
    (lo.0..=hi.0).flat_map(move |x| (lo.1..=hi.1).map(move |y| (x, y)))
}

/// Numbered routes first, in numeric order, and then letters.
fn order(route: &str) -> (bool, u32, String) {
    let digits: String = route.chars().take_while(char::is_ascii_digit).collect();
    (
        digits.is_empty(),
        digits.parse().unwrap_or(0),
        route.to_owned(),
    )
}

/// Station name without the direction, gate, or track.
pub(crate) fn short_name(name: &str) -> String {
    let mut s = name;
    for cut in [" Gate ", " Track ", " Station", " ["] {
        if let Some(i) = s.find(cut) {
            s = &s[..i];
        }
    }
    s.replace(" / ", " & ").trim().to_owned()
}

/// Whether a station's model takes the place of a building.
pub fn replaces(tile: &Tile, streets: &Streets, b: &Building) -> bool {
    if union::replaces(b)
        || civic::replaces(b)
        || garages::replaces(b)
        || plaza::covers(b)
        || boulder::covers(b)
        || freeride::replaces(b)
        || table_mesa::covers(b)
        || mccaslin_lots::covers(b)
    {
        return true;
    }
    if shelter(tile, b).is_some() || canopy(tile, b).is_some() {
        return true;
    }
    // Scans show canopies as low buildings.
    if b.height >= 9.0 || b.name.is_some() {
        return false;
    }
    let mut platforms = tile.areas.iter().filter(|a| a.kind == AreaKind::Platform);
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    platforms.any(|a| {
        let r = ring(&a.shape.outer);
        contains(&r, c) || edge_distance(&r, c) < 2.0
    }) || between_tracks(streets, c, b.base)
}

/// Whether a point lies between two tracks, i.e., on a platform which may
/// belong to the next tile.
fn between_tracks(streets: &Streets, p: Vec2, z: f32) -> bool {
    let mut tracks = streets.tracks(p, 8.0);
    tracks.retain(|t| (t.point.z - z).abs() < 3.0);
    let side = |t: &Track| t.point.truncate() - p;
    tracks.iter().enumerate().any(|(i, a)| {
        let across = |b: &Track| side(a).dot(side(b)) < 0.0 && a.dir.dot(b.dir).abs() > 0.98;
        tracks[i + 1..].iter().any(across)
    })
}

/// Building that is really a bus shelter.
struct Mapped {
    center: Vec2,
    axis: Vec2,
    half: Vec2,
    /// Elevation of the stop, which may stand on a bridge.
    z: f32,
}

/// The bus stop closest to `p` in the tile: meters, and the elevation.
fn stop_by(tile: &Tile, p: Vec2, reach: f32) -> Option<(f32, f32)> {
    tile.props
        .iter()
        .filter(|s| matches!(s.kind, PropKind::BusStopSign { .. }))
        .map(|s| (Vec2::new(s.pos[0], s.pos[1]).distance(p), s.pos[2]))
        .filter(|s| s.0 < reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// A canopy of a US 36 station which scans show as a building, with the count
/// of bays.
fn canopy(tile: &Tile, b: &Building) -> Option<(Mapped, u8)> {
    if !(3.6..5.6).contains(&b.height) || b.footprint.outer.len() > 8 {
        return None;
    }
    let (center, axis, half) = bounding_box(&ring(&b.footprint.outer));
    let along_us_36 = center.x < -4000.0 && center.y > 10_000.0;
    if !along_us_36 || !(1.4..1.8).contains(&half.y) || table_mesa::covers(b) {
        return None;
    }
    let bays = match half.x {
        4.0..4.6 => 2,
        8.5..9.2 => 5,
        _ => return None,
    };
    let z = stop_by(tile, center, 27.0)?.1;
    let c = Mapped {
        center,
        axis,
        half,
        z,
    };
    Some((c, bays))
}

/// Whether a building beside a bus stop is a roof on posts, by the outline.
pub(crate) fn open_roof(tile: &Tile, b: &Building) -> bool {
    use rtd_core::world::BuildingKind::{Civic, Garage, Retail};
    if !matches!(b.kind, Civic | Garage | Retail) || b.name.is_some() || b.height > 6.6 {
        return false;
    }
    let (center, _, half) = bounding_box(&ring(&b.footprint.outer));
    (4.4..6.7).contains(&half.x)
        && (1.4..2.2).contains(&half.y)
        && stop_by(tile, center, 26.0).is_some()
}

fn shelter(tile: &Tile, b: &Building) -> Option<Mapped> {
    if b.height > 6.0 || b.footprint.outer.len() > 16 {
        return None;
    }
    let (center, axis, half) = bounding_box(&ring(&b.footprint.outer));
    let within =
        |x: [f32; 2], y: [f32; 2]| (x[0]..x[1]).contains(&half.x) && (y[0]..y[1]).contains(&half.y);
    // Long shelters also come in pairs, and the common size stands apart from
    // the sign at times.
    // No shed is as tall and thin as the shelters of the rail stations.
    let tall = b.height > 4.2;
    let reach = if tall || half.x > 3.6 || within([1.6, 1.9], [0.6, 0.75]) {
        26.0
    } else {
        14.0
    };
    let stop = stop_by(tile, center, reach);
    // The 15L's model stands at closed stops too.
    let known = !tall && within([4.2, 4.9], [0.9, 1.25]);
    let deep = !tall && within([2.1, 2.6], [1.35, 1.65]) && stop.is_some_and(|s| s.0 < 10.0);
    (known || deep || within([1.2, 6.0], [0.4, 1.35]) && stop.is_some()).then(|| Mapped {
        center,
        axis,
        half,
        z: stop.map_or(b.base, |s| s.1),
    })
}

/// The part of a building above a station's hall, when one is below.
pub(crate) fn above(b: &Building) -> Option<Building> {
    airport::above(b)
}

/// Whether a building stands on a hall's roof instead of the ground.
pub(crate) fn raised(b: &Building) -> bool {
    airport::raised(b)
}

/// Share of the sky which the ground at `p` sees, when a hall stands above.
pub(crate) fn sky(p: Vec3) -> Option<u8> {
    let halls = [airport::sky, civic::sky, garages::sky];
    halls.iter().find_map(|sky| sky(p))
}

/// Whether the curb at `p` has yellow paint.
pub(crate) fn yellow_curb(p: Vec3) -> bool {
    civic::yellow(p)
}

/// Share of the sky `deep` meters inside a hall, which falls to `least`.
fn dim(deep: f32, least: f32) -> u8 {
    let k = (deep / 14.0).clamp(0.0, 1.0);
    (200.0 + (least - 200.0) * k) as u8
}

/// Whether the map has a street lamp where a hall's roof is.
pub(crate) fn roofed(p: &Prop) -> bool {
    matches!(p.kind, PropKind::StreetLight) && (airport::inside(p) || civic::inside(p))
}

/// Meters from `middle` toward `out` to the top of a road's curb, and the elevation
/// there.
fn curb(surface: &TileSurface, middle: Vec2, out: Vec2, z: f32) -> Option<(f32, f32)> {
    (14..70).map(|i| i as f32 * 0.1).find_map(|x| {
        let hit = surface.at((middle + out * x).as_dvec2(), z.into(), 1.5)?;
        let road = matches!(
            hit.ground,
            Ground::Road(_) | Ground::Gutter | Ground::CurbFace
        );
        (!road).then_some((x, hit.z as f32))
    })
}

/// Whether a road runs below a station on a concrete slab, between concrete walls
/// which no rain has stained.
pub(crate) fn poured(e: &RoadEdge) -> bool {
    e.tunnel
        && e.class == RoadClass::Busway
        && e.points
            .iter()
            .any(|p| union::around(Vec2::new(p[0], p[1])))
}

/// Whether a station's hall opens onto the tunnel road at `p`.
pub(crate) fn opens(p: Vec2) -> bool {
    union::opens(p) || junction::opens(p)
}

/// Whether a station's floor takes the place of a triangle of the tunnel road.
pub(crate) fn floors(corners: [Vec2; 3], world: Vec2) -> bool {
    corners.iter().all(|c| opens(c + world))
}

/// Walls and columns of the halls and stations, and high blocks with the ways
/// up.
pub(crate) fn solids(
    tile: &Tile,
    surface: &TileSurface,
    streets: &Streets,
    service: &Service,
) -> Fixed {
    let mut out = union::solids(tile.id);
    out.extend(junction::solids(tile.id));
    out.extend(civic::solids(tile.id));
    out.extend(boulder::solids(tile.id));
    out.extend(airport::solids(tile.id));
    out.extend(grates::solids(tile.id, surface));
    out.extend(garages::solids(tile.id));
    let decks = surface.decks.iter();
    out.extend(decks.flat_map(|d| platforms::solids(tile, d, streets, service)));
    out.extend(mccaslin::solids(tile.id, surface));
    out.extend(mccaslin_lots::solids(tile.id, |p, near| {
        let hit = surface.at(p.as_dvec2(), near.into(), 4.0);
        hit.map_or(near, |h| h.z as f32)
    }));
    let on_deck = |d| {
        let ramps = platforms::ramps(d, streets, service, surface);
        ramps.into_iter().map(move |r| r.walk(Some(d)))
    };
    let beside = freeride::ramps(tile.id, streets, surface);
    let ramps = surface.decks.iter().flat_map(on_deck);
    let ramps = ramps.chain(beside.into_iter().map(|r| r.walk(None)));
    let (ramps, bodies): (Vec<_>, Vec<_>) = ramps.unzip();
    out.extend(bodies.into_iter().flatten());
    Fixed { solids: out, ramps }
}

/// A wall between two points, or a column where both agree.
fn solid(a: Vec2, b: Vec2, radius: f32, z: [f32; 2]) -> Obstacle {
    Obstacle {
        a: a.as_dvec2(),
        b: b.as_dvec2(),
        radius: radius.into(),
        z: (z[0].into(), z[1].into()),
        kind: ObstacleKind::Barrier,
    }
}

/// Where street furniture stands, when a bus hall lies below the street.
pub(crate) fn street(at: Vec3) -> Vec3 {
    union::street(at)
}

pub(crate) fn build(s: &mut Site) {
    let tile = s.input.tile;
    for d in &s.input.surface.decks {
        platforms::platform(s, d);
    }
    stops::canopies(s);
    for p in tile.props.iter().filter(|p| !junction::replaces(p)) {
        match &p.kind {
            // Photos show no pole by the canopy.
            PropKind::BusStopSign { .. } if freeride::inside(p) => {}
            PropKind::BusStopSign { .. } | PropKind::BusShelter
                if civic::inside(p) || airport::inside(p) => {}
            PropKind::BusStopSign { stop } => {
                let at = match mccaslin::flag(stop).or_else(|| mccaslin_lots::flag(stop)) {
                    Some(q) => s.stand([q.x, q.y, p.pos[2]]),
                    None => s.clear(p.pos, 0.0),
                };
                stops::sign(s, at, p.heading, stop);
            }
            // Union Station's hall has seats of another kind.
            PropKind::BusShelter
                if freeride::clears(p)
                    || table_mesa::replaces(p)
                    || mccaslin_lots::replaces(p)
                    || crate::props::grounds::shelters(p) => {}
            PropKind::BusShelter
                if union::opens(Vec2::new(p.pos[0], p.pos[1])) || union::below(p.pos.into()) => {}
            PropKind::BusShelter
                if s.roofs
                    .iter()
                    .any(|r| r.covers(Vec2::new(p.pos[0], p.pos[1]), 0.0)) => {}
            PropKind::BusShelter => {
                let at = s.clear(p.pos, 1.0);
                stops::shelter(s, at, p.heading);
            }
            PropKind::TicketMachine if freeride::inside(p) => {
                let at = s.stand(p.pos);
                s.add(Item::TicketMachine, at, p.heading);
            }
            PropKind::TicketMachine => {
                let at = s.stand(p.pos);
                equipment(s, Item::TicketMachine, at, p.heading);
            }
            PropKind::FareValidator => {
                let at = s.stand(p.pos);
                equipment(s, Item::Validator, at, p.heading);
            }
            _ => {}
        }
    }
    stops::mapped(s);
    lynx::build(s);
    union::build(s);
    plaza::build(s);
    civic::build(s);
    freeride::build(s);
    garages::build(s);
    junction::build(s);
    airport::build(s);
    boulder::build(s);
    table_mesa::build(s);
    mccaslin::build(s);
    mccaslin_lots::build(s);
    grates::build(s);
}

/// Stands a machine on the closest platform, clear of the edge and of ramps.
fn equipment(s: &mut Site, item: Item, at: Vec3, heading: f32) {
    let q = at.truncate();
    let near = s
        .input
        .surface
        .decks
        .iter()
        .map(|d| (edge_distance(&d.outline, q), d))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, deck)) = near.filter(|n| n.0 < 12.0) else {
        s.add(item, at, heading);
        return;
    };
    let (center, axis, half) = bounding_box(&deck.outline);
    let along = (q - center)
        .dot(axis)
        .clamp(1.5 - half.x, (half.x - 1.5).max(1.5 - half.x));
    let p = center + axis * along;
    let ramps = platforms::ramps(deck, s.streets, s.service, s.input.surface);
    let p = ramps
        .iter()
        .find_map(|r| r.beside(p))
        .and_then(|to| to.into_iter().find(|q| contains(&deck.outline, *q)))
        .unwrap_or(p);
    let z = deck.height(p.as_dvec2()) as f32;
    let h = axis.y.atan2(axis.x);
    s.add(item, p.extend(z), h);
}

/// Clock with red digits in a black case.  The frame is at the middle of the
/// back.
fn red_clock(site: &mut Site, f: &Frame) {
    let p = &site.lib.palette;
    let black = p.painted(rgb(0x141416));
    let digits = red_digits(p);
    site.near
        .bar(black, f, -0.34, 0.34, -0.15, 0.15, 0.0, 0.09, 0);
    site.clock(vec![f.moved(0.0, 0.0, 0.094)], Style::Digits(digits));
}

pub(crate) fn red_digits(p: &Palette) -> Digits {
    Digits {
        places: [-0.225, -0.085, 0.085, 0.225],
        size: [0.095, 0.17],
        slant: 0.02,
        stroke: 0.02,
        colon: true,
        on: p.lamp(Lamp::SignalRed).into(),
    }
}
