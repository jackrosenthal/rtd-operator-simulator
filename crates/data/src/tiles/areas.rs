//! Land cover, station platforms, and barrier lines.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use geo::{Area as _, BooleanOps, Coord, Intersects, LineString, MultiPolygon, Simplify};
use glam::DVec2;
use rayon::prelude::*;
use rstar::RTree;
use rstar::primitives::Rectangle;
use rtd_core::geo::{TILE_SIZE, TileId, project};
use rtd_core::underpasses;
use rtd_core::world::*;
use serde::Deserialize;
use tracing::info;

mod roadways;

use super::{BoxIx, Grader, Inputs, f2, grade};
use crate::bends::in_mountains;
use crate::buildings::{Footprint, Source};
use crate::geom::{self, SegIndex};
use crate::osm::Tags;
use crate::{drcog, layers};
use rtd_world::surface::platform;

/// Lowest ground in the foothills, in meters.
const MOUNTAINS: f64 = 1900.0;
/// The same at Boulder, above the last paved lots of the city.
const CANYON: f64 = 1685.0;

struct Zone {
    outer: Vec<DVec2>,
    holes: Vec<Vec<DVec2>>,
    kind: AreaKind,
    base: Option<f64>,
    size: f64,
}

pub struct Zones {
    list: Vec<Zone>,
    index: RTree<BoxIx>,
}

pub fn kind(t: &Tags) -> Option<AreaKind> {
    use AreaKind::*;
    if t.is("railway", "platform") || t.is("public_transport", "platform") {
        return Some(Platform);
    }
    if t.has("building") {
        return None;
    }
    let basin = t.is("water", "basin") || t.is("landuse", "basin");
    if basin || t.is("natural", "water") || t.has("water") || t.is("waterway", "riverbank") {
        // Detention basins and seasonal ponds are dry grass most of the year.
        let dry = basin && !t.is("basin", "retention") || t.is("intermittent", "yes");
        return Some(if dry { Grass } else { Water });
    }
    match t.get("leisure") {
        Some("park" | "garden" | "dog_park" | "playground" | "common") => return Some(Park),
        Some("golf_course") => return Some(Grass),
        Some("pitch" | "track") => return Some(Sport),
        // Covered for the season, and mostly behind fences.
        Some("swimming_pool") => return Some(Plaza),
        Some("nature_reserve") => return Some(Scrub),
        _ => {}
    }
    match t.get("natural") {
        Some("wood") => return Some(Forest),
        Some("scrub" | "heath" | "shrubbery") => return Some(Scrub),
        Some("grassland" | "wetland") => return Some(Grass),
        _ => {}
    }
    match t.get("amenity") {
        Some("parking") if !matches!(t.get("parking"), Some("underground" | "multi-storey")) => {
            return Some(Parking);
        }
        Some("grave_yard") => return Some(Cemetery),
        Some("school" | "college" | "university") => return Some(Grass),
        _ => {}
    }
    match t.get("aeroway") {
        Some("aerodrome") => return Some(Airfield),
        Some("apron" | "runway" | "taxiway" | "taxilane") => return Some(Driveway),
        _ => {}
    }
    // The bridge's deck carries the pavement, high above the ground.
    if t.is("bridge", "yes") {
        return None;
    }
    if t.is("area", "yes") && t.has("highway") || t.is("place", "square") || t.has("area:highway") {
        return Some(Plaza);
    }
    match t.get("landuse") {
        Some("grass" | "village_green" | "meadow" | "flowerbed") => Some(Grass),
        Some("recreation_ground") => Some(Park),
        Some("forest") => Some(Forest),
        Some("farmland" | "farmyard" | "orchard") => Some(Farmland),
        Some("reservoir") => Some(Water),
        Some("residential") => Some(Residential),
        Some("commercial" | "retail") => Some(Commercial),
        Some("industrial" | "quarry" | "landfill") => Some(Industrial),
        Some("railway") => Some(Railway),
        Some("construction" | "brownfield") => Some(Construction),
        Some("cemetery") => Some(Cemetery),
        _ => None,
    }
}

/// Usual width of something which the map draws as a line down the middle.
fn strip_width(t: &Tags) -> Option<f64> {
    match t.get("aeroway") {
        Some("runway") => Some(45.0),
        Some("taxiway") => Some(23.0),
        Some("taxilane") => Some(15.0),
        Some(_) => None,
        None => (kind(t) == Some(AreaKind::Platform)).then_some(4.0),
    }
}

/// Pavement seen in photos, from `assets/scenery/pavement.toml`.
#[derive(Deserialize)]
struct Seen {
    apron: Vec<Apron>,
}

#[derive(Deserialize)]
struct Apron {
    outline: Vec<[f64; 2]>,
    islands: Vec<Vec<[f64; 2]>>,
}

impl Zones {
    /// `in_view` tells whether an operator passes within a distance.
    pub fn new(
        input: &Inputs,
        grader: &Grader,
        in_view: impl Fn(DVec2, f64) -> bool + Sync,
        footprints: &[Footprint],
        streets: &SegIndex,
    ) -> Result<Self> {
        let osm = input.osm;
        let mut list: Vec<Zone> = Vec::new();
        let mut paved = paved(input, in_view)?;
        let mut roadways = roadways::find(input, &mut paved);
        roadways.extend(input.paint.iter().map(|p| (p.clone(), vec![])));
        let drives = driveways(input, footprints, streets, &paved);
        paved.extend(drives);
        let surveyed = RTree::bulk_load(
            paved
                .iter()
                .filter(|z| z.kind == AreaKind::Parking)
                .map(|z| Rectangle::from_corners(z.bounds.0.to_array(), z.bounds.1.to_array()))
                .collect(),
        );
        // DRCOG's photos are newer, and show the islands.
        let retraced = |p: &[DVec2]| {
            let c = geom::centroid(p);
            surveyed
                .locate_in_envelope_intersecting(geom::around(c, 12.0))
                .next()
                .is_some()
        };
        let aisles: Vec<DVec2> = (input.roads.edges.iter())
            .filter(|e| e.attr.class == RoadClass::ParkingAisle)
            .filter(|e| matches!(e.attr.surface, Surface::Asphalt | Surface::Concrete))
            .map(|e| e.pts[e.pts.len() / 2])
            .collect();
        // Aerials show that most lots without a tag are gravel in the mountains,
        // and paved elsewhere.
        let lot = |k: AreaKind, t: &Tags, p: &[DVec2]| {
            if k != AreaKind::Parking {
                return k;
            }
            let loose = match t.get("surface") {
                Some(
                    "unpaved" | "gravel" | "fine_gravel" | "compacted" | "dirt" | "ground"
                    | "earth" | "sand" | "grass" | "pebblestone",
                ) => true,
                Some(_) => false,
                None => {
                    let c = geom::centroid(p);
                    let low = if in_mountains(c) { CANYON } else { MOUNTAINS };
                    grader.graded(c) > low && !aisles.iter().any(|a| geom::contains(p, *a))
                }
            };
            if loose { AreaKind::GravelLot } else { k }
        };
        let mut push = |outer: Vec<DVec2>, holes: Vec<Vec<DVec2>>, kind: AreaKind, t: &Tags| {
            let size = geom::signed_area(&outer).abs();
            if outer.len() < 3
                || size < 6.0
                || !touches(input, &outer)
                || kind.lot() && retraced(&outer)
            {
                return;
            }
            let base = match kind {
                AreaKind::Water => water_level(grader, &outer, t),
                AreaKind::Platform => platform_level(input, &outer, t),
                _ => None,
            };
            let parts = match (kind, base) {
                (AreaKind::Platform, Some(top)) => {
                    let level = |rail: f64, step: f64| (rail + step - top).abs() < 1.5;
                    let mut parts = beside_tracks(input, outer, holes, [0.07, 10.0], level);
                    // Trains stop beside edges, not beside the short pieces
                    // which the cut leaves.
                    for (outer, _) in &mut parts {
                        outer.extend(outer.first().copied());
                        *outer = thin(outer, 0.02);
                    }
                    parts
                }
                _ => vec![(outer, holes)],
            };
            list.extend(parts.into_iter().map(|(outer, holes)| Zone {
                outer,
                holes,
                kind,
                base,
                size,
            }));
        };
        for w in &osm.ways {
            let Some(k) = kind(&w.tags) else {
                continue;
            };
            let mut p = osm.points(w);
            // Taxiways may close a loop around grass.
            let area =
                !w.tags.has("aeroway") || w.tags.is("area", "yes") || k == AreaKind::Airfield;
            if w.closed() && (area || w.tags.is("aeroway", "apron")) {
                p.pop();
                let k = lot(k, &w.tags, &p);
                push(p, vec![], k, &w.tags);
            } else if let Some(width) = strip_width(&w.tags) {
                let half = w.tags.num("width").unwrap_or(width) / 2.0;
                let s = grade::strip(&p, half);
                let outer = s.outer.iter().map(|p| DVec2::new(p[0] as f64, p[1] as f64));
                push(outer.collect(), vec![], k, &w.tags);
            }
        }
        for r in &osm.relations {
            let Some(k) = kind(&r.tags) else {
                continue;
            };
            let (outer, inner) = osm.rings(r);
            for o in outer {
                let holes = inner
                    .iter()
                    .filter(|h| geom::contains(&o, h[0]))
                    .cloned()
                    .collect();
                let k = lot(k, &r.tags, &o);
                push(o, holes, k, &r.tags);
            }
        }
        let seen: Seen = toml::from_str(include_str!("../../../../assets/scenery/pavement.toml"))
            .context("assets/scenery/pavement.toml")?;
        let world = |ring: &Vec<[f64; 2]>| ring.iter().map(|p| project(p[0], p[1])).collect();
        for a in &seen.apron {
            let holes = a.islands.iter().map(world).collect();
            push(
                world(&a.outline),
                holes,
                AreaKind::Driveway,
                &Tags::default(),
            );
        }
        list.extend(paved.into_iter().map(|z| Zone {
            size: geom::signed_area(&z.outer).abs(),
            outer: z.outer,
            holes: z.holes,
            kind: z.kind,
            base: None,
        }));
        list.extend(roadways.into_iter().map(|(outer, holes)| Zone {
            size: geom::signed_area(&outer).abs(),
            outer,
            holes,
            kind: AreaKind::Roadway,
            base: None,
        }));
        // Painted in order, so that small areas cover large ones.
        list.sort_by(|a, b| b.size.total_cmp(&a.size));
        let index = RTree::bulk_load(
            list.iter()
                .enumerate()
                .map(|(i, z)| {
                    let lo = z.outer.iter().copied().reduce(DVec2::min).unwrap();
                    let hi = z.outer.iter().copied().reduce(DVec2::max).unwrap();
                    BoxIx::new(Rectangle::from_corners(lo.to_array(), hi.to_array()), i)
                })
                .collect(),
        );
        Ok(Self { list, index })
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Land use at a point: the smallest area that says something about
    /// buildings.
    pub fn at(&self, p: DVec2) -> Option<AreaKind> {
        use AreaKind::*;
        self.containing(p)
            .filter(|z| {
                matches!(
                    z.kind,
                    Residential | Commercial | Industrial | Railway | Airfield
                )
            })
            .min_by(|a, b| a.size.total_cmp(&b.size))
            .map(|z| z.kind)
    }

    /// The topmost area at a point.
    pub fn cover(&self, p: DVec2) -> Option<AreaKind> {
        self.containing(p)
            .min_by(|a, b| a.size.total_cmp(&b.size))
            .map(|z| z.kind)
    }

    fn containing(&self, p: DVec2) -> impl Iterator<Item = &Zone> {
        self.index
            .locate_in_envelope_intersecting(geom::around(p, 0.1))
            .map(|b| &self.list[b.data])
            .filter(move |z| {
                geom::contains(&z.outer, p) && !z.holes.iter().any(|h| geom::contains(h, p))
            })
    }

    /// Areas cut to a tile.
    pub fn clip(&self, id: TileId) -> Vec<Area> {
        let (lo, hi) = (id.origin(), id.origin() + TILE_SIZE);
        let mut hits: Vec<usize> = self
            .index
            .locate_in_envelope_intersecting(rstar::AABB::from_corners(
                (lo - PAST).to_array(),
                (hi + PAST).to_array(),
            ))
            .map(|b| b.data)
            .collect();
        hits.sort();
        let ring = |r: &[DVec2]| {
            LineString::new(
                r.iter()
                    .chain(r.first())
                    .map(|p| Coord {
                        x: p.x - lo.x,
                        y: p.y - lo.y,
                    })
                    .collect(),
            )
        };
        let mut out = Vec::new();
        for i in hits {
            let z = &self.list[i];
            // Curbs follow the edge, which must not run along the tile's side.
            let past = if z.kind == AreaKind::Roadway {
                PAST
            } else {
                0.0
            };
            let frame = geo::Rect::new((-past, -past), (TILE_SIZE + past, TILE_SIZE + past));
            let frame = frame.to_polygon();
            let shape =
                geo::Polygon::new(ring(&z.outer), z.holes.iter().map(|h| ring(h)).collect());
            let inside = z
                .outer
                .iter()
                .all(|p| p.cmpge(lo).all() && p.cmple(hi).all());
            let parts = if inside {
                MultiPolygon::new(vec![shape])
            } else {
                shape.intersection(&frame)
            };
            for p in parts {
                let pack = |l: &LineString, ccw: bool| -> Vec<[f32; 2]> {
                    let mut v: Vec<DVec2> = l.0.iter().map(|c| DVec2::new(c.x, c.y) + lo).collect();
                    v.pop();
                    v.dedup_by(|a, b| a.distance(*b) < 0.05);
                    if v.len() >= 3 && (geom::signed_area(&v) > 0.0) != ccw {
                        v.reverse();
                    }
                    v.into_iter().map(f2).collect()
                };
                let outer = pack(p.exterior(), true);
                if outer.len() < 3 {
                    continue;
                }
                out.push(Area {
                    shape: Polygon {
                        outer,
                        holes: p
                            .interiors()
                            .iter()
                            .map(|h| pack(h, false))
                            .filter(|h| h.len() >= 3)
                            .collect(),
                    },
                    kind: z.kind,
                    base: z.base.map(|b| b as f32),
                });
            }
        }
        out
    }

    /// Wooded areas and parks touching a tile, for planting.
    pub fn planted(&self, id: TileId) -> bool {
        let (lo, hi) = (id.origin(), id.origin() + TILE_SIZE);
        self.index
            .locate_in_envelope_intersecting(rstar::AABB::from_corners(
                lo.to_array(),
                hi.to_array(),
            ))
            .any(|b| {
                matches!(
                    self.list[b.data].kind,
                    AreaKind::Forest | AreaKind::Park | AreaKind::Cemetery
                )
            })
    }
}

/// Meters which a roadway reaches past the tile.
const PAST: f64 = 24.0;

fn for_buses(t: &Tags) -> bool {
    let rail = ["train", "light_rail", "tram", "subway"];
    t.is("bus", "yes") && !t.is("railway", "platform") && !rail.iter().any(|k| t.is(k, "yes"))
}

struct Paved {
    outer: Vec<DVec2>,
    holes: Vec<Vec<DVec2>>,
    kind: AreaKind,
    bounds: (DVec2, DVec2),
}

impl Paved {
    fn new(outer: Vec<DVec2>, holes: Vec<Vec<DVec2>>, kind: AreaKind) -> Self {
        Self {
            bounds: geom::bounds(outer.iter().copied()),
            outer,
            holes,
            kind,
        }
    }
}

/// Lots and driveways from DRCOG's survey.
fn paved(input: &Inputs, in_view: impl Fn(DVec2, f64) -> bool + Sync) -> Result<Vec<Paved>> {
    /// Beyond this distance, houses hide the driveways.
    const SEEN: f64 = 90.0;
    let near = |p: DVec2| input.mask.contains(&TileId::containing(p));
    let (lots, drives) = rayon::join(
        || drcog::read(input.sources, drcog::PARKING, near),
        || {
            drcog::read(input.sources, drcog::DRIVEWAYS, |p| {
                near(p) && in_view(p, SEEN)
            })
        },
    );
    let shapes = |list: Vec<drcog::Shape>, kind: AreaKind, slack: f64| {
        list.into_par_iter()
            // Islands, which show as holes in the lots, too.
            .filter(|s| s.attributes.surface.as_deref() != Some("Pervious"))
            .filter_map(move |mut s| {
                s.rings.retain_mut(|r| {
                    *r = thin(r, slack);
                    r.len() >= 3 && geom::signed_area(r).abs() > 4.0
                });
                let holes = s.rings.split_off(1.min(s.rings.len()));
                let outer = s.rings.pop()?;
                Some(Paved::new(outer, holes, kind))
            })
    };
    let lots = shapes(lots?, AreaKind::Parking, 0.3);
    Ok(lots
        .chain(shapes(drives?, AreaKind::Driveway, 0.2))
        .collect())
}

/// Driveways of houses rebuilt since the survey.
fn driveways(
    input: &Inputs,
    footprints: &[Footprint],
    streets: &SegIndex,
    paved: &[Paved],
) -> Vec<Paved> {
    let houses = footprints.iter().filter(|f| f.source == Source::Rebuilt);
    houses
        .filter_map(|h| {
            let near: Vec<Street> = streets
                .locate(geom::around(h.center, 70.0))
                .filter_map(|s| {
                    let e = &input.roads.edges[s.id as usize].attr;
                    (e.class <= RoadClass::Residential).then(|| Street {
                        a: s.a,
                        b: s.b,
                        half: e.width() as f64 / 2.0,
                    })
                })
                .collect();
            let old = |p: DVec2| -> bool {
                paved.iter().any(|z| {
                    z.kind == AreaKind::Driveway
                        && p.cmpge(z.bounds.0 - 3.0).all()
                        && p.cmple(z.bounds.1 + 3.0).all()
                        && geom::contains(&z.outer, p)
                })
            };
            let right = geom::hash01(h.center.x as i64, h.center.y as i64, 7) < 0.5;
            let [new, other] = [right, !right].map(|side| driveway(&h.outer, &near, side));
            // Some lots kept the driveway through the fire.
            let along = |r: &Vec<DVec2>, t: f64| r[0].midpoint(r[3]).lerp(r[1].midpoint(r[2]), t);
            let kept = [&new, &other]
                .into_iter()
                .flatten()
                .any(|r| [0.2, 0.6].iter().any(|t| old(along(r, *t))));
            let ring = new.filter(|_| !kept)?;
            let middle = along(&ring, 0.5);
            let blocked = footprints
                .iter()
                .any(|f| f.center.distance(middle) < 40.0 && geom::contains(&f.outer, middle));
            (!blocked).then(|| Paved::new(ring, vec![], AreaKind::Driveway))
        })
        .collect()
}

struct Street {
    a: DVec2,
    b: DVec2,
    /// Meters from the center line to the curb.
    half: f64,
}

/// Driveway from the wall of a counterclockwise footprint which faces a street
/// to the curb, at the left or the right end of the wall as seen from the
/// street.  The first and the last corner lie on the wall.
fn driveway(house: &[DVec2], streets: &[Street], right: bool) -> Option<Vec<DVec2>> {
    /// Meters from a house to a street which the house faces.
    const REACH: f64 = 45.0;
    let nearest = |p: DVec2| {
        streets
            .iter()
            .map(|s| {
                let (d, t) = geom::seg_dist(p, s.a, s.b);
                (d, s.a.lerp(s.b, t), s)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|n| n.0 < REACH)
    };
    // The front as `rtd-procgen` picks it, where the garage goes.
    let (a, b, out) = (0..house.len())
        .filter_map(|i| {
            let (a, b) = (house[i], house[(i + 1) % house.len()]);
            let out = -geom::left((b - a).normalize_or_zero());
            let middle = a.midpoint(b);
            let (distance, p, s) = nearest(middle)?;
            let faces = (p - middle).normalize_or_zero().dot(out) > 0.6;
            let score = a.distance(b).min(25.0) * 2.0 - (distance - s.half);
            (faces && a.distance(b) > 5.0).then_some((score, (a, b, out)))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    let len = a.distance(b);
    let along = (b - a) / len;
    let width = if len > 11.0 { 4.9 } else { 3.0 };
    let from_end = width / 2.0 + 0.5;
    let foot = a + along * if right { len - from_end } else { from_end };
    let ahead = streets.iter().filter_map(|s| {
        let (t, _) = geom::seg_cross(foot, foot + out * REACH, s.a, s.b)?;
        let across = geom::left((s.b - s.a).normalize_or_zero()).dot(out).abs();
        Some(t * REACH - s.half / across.max(0.5))
    });
    // At the end of a street, no lane lies straight ahead.
    let length = ahead
        .min_by(f64::total_cmp)
        .or_else(|| nearest(foot).map(|(d, _, s)| d - s.half))?;
    let (side, end) = (along * width / 2.0, foot + out * length);
    (length > 1.0).then(|| vec![foot - side, end - side, end + side, foot + side])
}

/// Drops the points of a closed ring which lie within `slack` of the rest.
fn thin(ring: &[DVec2], slack: f64) -> Vec<DVec2> {
    let line = LineString::new(ring.iter().map(|p| Coord { x: p.x, y: p.y }).collect());
    let mut out: Vec<DVec2> = line
        .simplify(slack)
        .0
        .iter()
        .map(|c| DVec2::new(c.x, c.y))
        .collect();
    if out.len() > 1 && out[0].distance(out[out.len() - 1]) < 0.05 {
        out.pop();
    }
    out
}

fn touches(input: &Inputs, ring: &[DVec2]) -> bool {
    let lo = TileId::containing(ring.iter().copied().reduce(DVec2::min).unwrap());
    let hi = TileId::containing(ring.iter().copied().reduce(DVec2::max).unwrap());
    (hi.x - lo.x).max(hi.y - lo.y) > 8
        || (lo.x..=hi.x).any(|x| (lo.y..=hi.y).any(|y| input.mask.contains(&TileId { x, y })))
}

/// Flat level for a lake or a pool; rivers follow the terrain.
fn water_level(grader: &Grader, ring: &[DVec2], t: &Tags) -> Option<f64> {
    if t.is("water", "reservoir") || t.is("landuse", "reservoir") {
        // The shore falls away at the dam, so look at the water instead.
        let c = geom::centroid(ring);
        let inside = [0.2, 0.4, 0.6].into_iter().flat_map(|k| {
            ring.iter()
                .map(move |p| c.lerp(*p, k))
                .filter(|p| geom::contains(ring, *p))
        });
        let mut z: Vec<f64> = inside.map(|p| grader.graded(p)).collect();
        z.sort_by(f64::total_cmp);
        if let Some(z) = z.get(z.len() / 2) {
            return Some(z - 0.1);
        }
    }
    let z: Vec<f64> = ring.iter().map(|p| grader.graded(*p)).collect();
    let lo = z.iter().copied().fold(f64::MAX, f64::min);
    let mean = z.iter().sum::<f64>() / z.len() as f64;
    (mean - lo < 1.2).then_some(lo - 0.1)
}

pub(super) type Shape = (Vec<DVec2>, Vec<Vec<DVec2>>);

/// Cuts a shape back to `gap` meters from the sides of the trains on tracks
/// which `meet` the shape, given the height of the rails and the step from the
/// rails up to a platform.  Drops pieces smaller than `least` square meters.
pub(super) fn beside_tracks(
    input: &Inputs,
    outer: Vec<DVec2>,
    holes: Vec<Vec<DVec2>>,
    [gap, least]: [f64; 2],
    meet: impl Fn(f64, f64) -> bool,
) -> Vec<Shape> {
    /// Tightest curve with a platform.
    const TIGHTEST: f64 = 1.0 / 60.0;
    let (lo, hi) = geom::bounds(outer.iter().copied());
    let near = |p: &DVec2| p.cmpge(lo - 60.0).all() && p.cmple(hi + 60.0).all();
    let ring = |r: &[DVec2]| {
        let close = r.iter().chain(r.first());
        LineString::new(
            close
                .map(|p| Coord {
                    x: p.x - lo.x,
                    y: p.y - lo.y,
                })
                .collect(),
        )
    };
    let whole = geo::Polygon::new(ring(&outer), holes.iter().map(|h| ring(h)).collect());
    let mut left = MultiPolygon::new(vec![whole]);
    let mut cut = false;
    for e in &input.rails.edges {
        if e.attr.kind == RailKind::Freight || !e.pts.iter().any(near) {
            continue;
        }
        // Half of the width, and how far the cars reach out in a curve of 1 m.
        let (half, reach, step) = match e.attr.kind {
            RailKind::LightRail => (1.33, 24.0, platform::LIGHT_RAIL),
            _ => (1.6, 41.0, platform::COMMUTER_RAIL),
        };
        let bend = |i: usize| {
            if i == 0 || i + 1 == e.pts.len() {
                return 0.0;
            }
            let (a, b) = (e.pts[i] - e.pts[i - 1], e.pts[i + 1] - e.pts[i]);
            let turn = a.angle_to(b).abs();
            (turn / ((a.length() + b.length()) / 2.0).max(1.0)).min(TIGHTEST)
        };
        for (i, w) in e.pts.windows(2).enumerate() {
            if !meet((e.z[i] + e.z[i + 1]) / 2.0, step) {
                continue;
            }
            let side = half + gap + reach * bend(i).max(bend(i + 1));
            if w[0].max(w[1]).cmplt(lo - side).any() || w[0].min(w[1]).cmpgt(hi + side).any() {
                continue;
            }
            let ahead = (w[1] - w[0]).normalize_or_zero() * 0.2;
            let strip = grade::strip(&[w[0] - ahead, w[1] + ahead], side);
            let strip: Vec<DVec2> = strip
                .outer
                .iter()
                .map(|p| DVec2::new(p[0].into(), p[1].into()))
                .collect();
            let strip = geo::Polygon::new(ring(&strip), vec![]);
            if left.intersects(&strip) {
                left = left.difference(&strip);
                cut = true;
            }
        }
    }
    if !cut {
        return vec![(outer, holes)];
    }
    let back = |l: &LineString| -> Vec<DVec2> {
        let mut v: Vec<DVec2> = l.0.iter().map(|c| DVec2::new(c.x, c.y) + lo).collect();
        v.pop();
        v
    };
    left.iter()
        .filter(|p| p.unsigned_area() > least)
        .map(|p| (back(p.exterior()), p.interiors().iter().map(back).collect()))
        .collect()
}

/// Platform height above the nearest track, or beside a road off the ground.
/// Platforms for buses rise a curb above the pavement instead.
fn platform_level(input: &Inputs, ring: &[DVec2], t: &Tags) -> Option<f64> {
    if for_buses(t) && t.num("layer").unwrap_or(0.0) == 0.0 {
        return None;
    }
    let c = geom::centroid(ring);
    let layer = t.num("layer").unwrap_or(0.0);
    let nearest = |pts: &[DVec2], z: &[f64]| {
        pts.windows(2)
            .enumerate()
            .map(|(i, w)| {
                let (d, t) = geom::seg_dist(c, w[0], w[1]);
                (d, z[i] + (z[i + 1] - z[i]) * t)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap()
    };
    let near = |p: &[DVec2]| p.iter().any(|q| q.distance(c) < 60.0);
    let rail = input
        .rails
        .edges
        .iter()
        .filter(|e| near(&e.pts) && e.attr.kind != RailKind::Freight)
        .map(|e| {
            let (d, z) = nearest(&e.pts, &e.z);
            let step = if e.attr.kind == RailKind::LightRail {
                platform::LIGHT_RAIL
            } else {
                platform::COMMUTER_RAIL
            };
            (d, z + step)
        })
        .filter(|(d, _)| *d < 14.0)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, z)) = rail {
        return Some(z);
    }
    if layer == 0.0 {
        return None;
    }
    input
        .roads
        .edges
        .iter()
        .filter(|e| e.attr.layer as f64 == layer && near(&e.pts))
        .map(|e| nearest(&e.pts, &e.z))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, z)| z + 0.15)
}

/// Feet of a sound wall of unknown height.
const SOUND_WALL: u8 = 12;

/// Sound walls beside state highways which OpenStreetMap lacks.
fn sound_walls(sources: &Path, known: &SegIndex) -> Result<Vec<(Vec<DVec2>, LineKind)>> {
    let mut out = Vec::new();
    for f in layers::read(sources, "cdot-sound-walls")? {
        let feet = f.text("item_53").trim().parse::<f64>().ok();
        let kind = LineKind::SoundWall {
            feet: feet.map_or(SOUND_WALL, |h| h.clamp(5.0, 30.0) as u8),
            wood: f.text("item_43a") == "Wood",
        };
        let fresh = |l: &Vec<DVec2>| {
            let doubled = l.iter().filter(|p| super::within(known, **p, 20.0)).count();
            l.len() > 1 && doubled * 2 < l.len()
        };
        out.extend(f.parts.into_iter().filter(fresh).map(|l| (l, kind)));
    }
    Ok(out)
}

/// Whether a line runs along one of `others` nearly all the way.
fn doubles(line: &[DVec2], others: &SegIndex) -> bool {
    let cum = geom::cumulative(line);
    let n = (cum[cum.len() - 1] / 5.0).ceil() as usize + 1;
    let near = (0..=n)
        .map(|i| geom::point_at(line, &cum, cum[cum.len() - 1] * i as f64 / n as f64).0)
        .filter(|&p| super::within(others, p, 3.0))
        .count();
    near * 5 >= (n + 1) * 4
}

/// Outlines of the measured courts at underpasses.
fn courts() -> SegIndex {
    let courts = underpasses::measured().iter().flat_map(|u| &u.courts);
    let rings: Vec<Vec<DVec2>> = courts
        .map(|c| c.ring.iter().chain(c.ring.first()).copied().collect())
        .collect();
    geom::index(rings.iter().map(|r| (0, &r[..])))
}

/// Whether a line of the map is a wall or a railing of a measured court, which has
/// a model.
fn surrounds(courts: &SegIndex, line: &[DVec2]) -> bool {
    line.iter().all(|p| super::within(courts, *p, 5.0))
}

pub fn lines(input: &Inputs, grader: &Grader) -> Result<HashMap<TileId, Vec<Line>>> {
    let mut found: Vec<(Vec<DVec2>, LineKind)> = Vec::new();
    for w in &input.osm.ways {
        let t = &w.tags;
        let kind = match t.get("barrier") {
            Some("fence") => LineKind::Fence,
            Some("wall") if t.is("wall", "noise_barrier") => {
                let height = t.get("height").and_then(|h| h.parse::<f64>().ok());
                LineKind::SoundWall {
                    feet: height.map_or(SOUND_WALL, |h| (h / 0.3048) as u8),
                    wood: t.is("material", "wood"),
                }
            }
            Some("wall" | "jersey_barrier" | "city_wall") => LineKind::Wall,
            Some("retaining_wall") => LineKind::RetainingWall,
            Some("guard_rail") => LineKind::GuardRail,
            Some("hedge") => LineKind::Hedge,
            _ => match (t.get("power"), t.get("waterway")) {
                (Some("line" | "minor_line"), _) => LineKind::PowerLine,
                (_, Some(k @ ("stream" | "ditch" | "drain" | "canal" | "river")))
                    if !t.has("tunnel") =>
                {
                    let seasonal = ["intermittent", "seasonal"];
                    LineKind::Stream {
                        // Irrigation ends in October, but this canal fills
                        // Standley Lake from November to March.
                        dry: matches!(k, "ditch" | "drain" | "canal")
                            && !t.is("name", "Croke Canal")
                            || seasonal.iter().any(|s| t.get(s).is_some_and(|v| v != "no")),
                    }
                }
                _ => continue,
            },
        };
        // Decks bring railings, which would land on the street below.
        if t.has("barrier") && t.num("layer").is_some_and(|l| l > 0.0) {
            continue;
        }
        found.push((input.osm.points(w), kind));
    }
    let courts = courts();
    found.retain(|(l, k)| {
        use LineKind::*;
        !matches!(k, Fence | Wall | RetainingWall | GuardRail) || !surrounds(&courts, l)
    });
    let known = found
        .iter()
        .filter(|(_, k)| matches!(k, LineKind::SoundWall { .. }));
    let known = geom::index(known.map(|(l, _)| (0, &l[..])));
    let walls = sound_walls(input.sources, &known)?;
    info!("{} sound walls added", walls.len());
    let added = geom::index(walls.iter().map(|(l, _)| (0, &l[..])));
    found.retain(|(l, k)| *k != LineKind::Wall || !doubles(l, &added));
    found.extend(walls);
    let mut out: HashMap<TileId, Vec<Line>> = HashMap::new();
    for (p, kind) in found {
        let mut run: Vec<[f32; 3]> = Vec::new();
        let mut at: Option<TileId> = None;
        let mut flush = |at: Option<TileId>, run: &mut Vec<[f32; 3]>| {
            if let Some(id) = at
                && run.len() > 1
                && input.mask.contains(&id)
            {
                out.entry(id).or_default().push(Line {
                    points: std::mem::take(run),
                    kind,
                });
            }
            run.clear();
        };
        // Spans between towers stay whole; other lines follow the ground.
        let step = if kind == LineKind::PowerLine {
            1e9
        } else {
            8.0
        };
        for s in p.windows(2) {
            let n = (s[0].distance(s[1]) / step).ceil().max(1.0) as usize;
            for k in 0..n {
                let (a, b) = (
                    s[0].lerp(s[1], k as f64 / n as f64),
                    s[0].lerp(s[1], (k + 1) as f64 / n as f64),
                );
                let id = TileId::containing(a);
                let v = |p: DVec2| [p.x as f32, p.y as f32, grader.graded(p) as f32];
                if at != Some(id) {
                    flush(at, &mut run);
                    at = Some(id);
                }
                if !input.mask.contains(&id) {
                    continue;
                }
                if run.is_empty() {
                    run.push(v(a));
                }
                run.push(v(b));
            }
        }
        flush(at, &mut run);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn driveway_leads_from_the_front_to_the_curb() {
        let house: Vec<DVec2> = [(0., 0.), (14., 0.), (14., 10.), (0., 10.)]
            .map(DVec2::from)
            .into();
        let street = |a: (f64, f64), b: (f64, f64)| Street {
            a: a.into(),
            b: b.into(),
            half: 4.0,
        };
        let front = street((-50., -14.), (60., -14.));
        let behind = street((-50., 40.), (60., 40.));
        let ring = driveway(&house, &[front, behind], true).unwrap();
        let (lo, hi) = geom::bounds(ring.into_iter());
        assert!((lo.y + 10.0).abs() < 1e-9 && hi.y.abs() < 1e-9);
        assert!(lo.x > 7.0 && hi.x < 14.0);
        assert!(driveway(&house, &[street((-50., -90.), (60., -90.))], true).is_none());
    }
}
