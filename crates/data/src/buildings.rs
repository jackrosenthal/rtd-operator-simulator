//! Merges building footprints.  DRCOG's survey of spring 2024 settles what
//! stands, how tall, and in what shape.  OpenStreetMap adds names, uses, colors,
//! towers modeled in parts, and what was built since.  Microsoft's outlines
//! fill the edges that DRCOG did not survey.

use std::path::Path;

use anyhow::{Context, Result};
use geo::algorithm::buffer::{BufferStyle, LineJoin};
use geo::{Area, BooleanOps, Buffer};
use glam::DVec2;
use rayon::prelude::*;
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree, RTreeObject};
use rtd_core::geo::TileId;
use rtd_core::world::{AreaKind, BuildingKind, RoadClass, Roof};
use serde::Deserialize;

use crate::imagery::project::US_FOOT;
use crate::osm::{Osm, Tags};
use crate::roads::Mask;
use crate::{drcog, geom, layers};

/// Ways and relations with higher numbers were drawn after DRCOG's photos.
const NEW_WAY: i64 = 1_265_000_000;
const NEW_RELATION: i64 = 17_400_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// Drawn since DRCOG's photos.
    OsmNew,
    Osm,
    Drcog,
    Microsoft,
    /// Drawn by hand.
    Photo,
    /// Old outline of a house which fire destroyed and newer photos show
    /// rebuilt.
    Rebuilt,
}

#[derive(Clone)]
pub struct Footprint {
    pub source: Source,
    pub outer: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
    pub center: DVec2,
    pub area: f64,
    pub height: Option<f64>,
    pub min_height: f64,
    pub levels: Option<u8>,
    pub kind: Option<BuildingKind>,
    pub roof: Option<Roof>,
    pub color: Option<[u8; 3]>,
    pub roof_color: Option<[u8; 3]>,
    pub name: Option<String>,
}

impl RTreeObject for Footprint {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        let lo = self.outer.iter().copied().reduce(DVec2::min).unwrap();
        let hi = self.outer.iter().copied().reduce(DVec2::max).unwrap();
        AABB::from_corners(lo.to_array(), hi.to_array())
    }
}

fn footprint(mut outer: Vec<DVec2>, mut holes: Vec<Vec<DVec2>>) -> Option<Footprint> {
    let tidy = |r: &mut Vec<DVec2>, ccw: bool| {
        r.dedup_by(|a, b| a.distance(*b) < 0.05);
        if r.len() > 1 && r[0].distance(r[r.len() - 1]) < 0.05 {
            r.pop();
        }
        if r.len() >= 3 && (geom::signed_area(r) > 0.0) != ccw {
            r.reverse();
        }
    };
    tidy(&mut outer, true);
    holes.iter_mut().for_each(|h| tidy(h, false));
    holes.retain(|h| h.len() >= 3);
    if outer.len() < 3 {
        return None;
    }
    let area = geom::signed_area(&outer).abs();
    if area < 4.0 {
        return None;
    }
    Some(Footprint {
        source: Source::Osm,
        center: geom::centroid(&outer),
        area,
        outer,
        holes,
        height: None,
        min_height: 0.0,
        levels: None,
        kind: None,
        roof: None,
        color: None,
        roof_color: None,
        name: None,
    })
}

pub fn osm_kind(t: &Tags) -> Option<BuildingKind> {
    use BuildingKind::*;
    let b = t.get("building").or_else(|| t.get("building:part"))?;
    // Mappers tag some post offices as warehouses.
    if t.is("amenity", "post_office") {
        return Some(Civic);
    }
    if t.is("amenity", "toilets") {
        return Some(Civic);
    }
    let kind = match b {
        "house" | "detached" | "semidetached_house" | "terrace" | "bungalow" | "static_caravan"
        | "cabin" | "farm" | "townhouse" => House,
        "garage" | "garages" | "carport" | "shed" => Garage,
        "apartments" | "dormitory" => Apartments,
        "retail" | "supermarket" | "kiosk" | "restaurant" | "commercial" => Retail,
        "office" => Office,
        "industrial" | "warehouse" | "manufacture" | "hangar" | "service" | "barn"
        | "greenhouse" => Industrial,
        "civic" | "public" | "government" | "museum" | "library" | "fire_station" | "stadium" => {
            Civic
        }
        "school" | "university" | "college" | "kindergarten" => School,
        "church" | "cathedral" | "chapel" | "temple" | "mosque" | "synagogue" | "religious" => {
            Church
        }
        "hospital" | "clinic" => Hospital,
        "hotel" => Hotel,
        "parking" => Parking,
        "train_station" | "transportation" => Station,
        "roof" => Shelter,
        _ => Other,
    };
    if kind != Other {
        return Some(kind);
    }
    match (
        t.get("amenity"),
        t.get("shop"),
        t.get("tourism"),
        t.get("office"),
    ) {
        (Some("school" | "university" | "college" | "kindergarten"), ..) => Some(School),
        (Some("place_of_worship"), ..) => Some(Church),
        (Some("shelter"), ..) => Some(Shelter),
        (Some("bicycle_parking"), ..) => {
            let walled = matches!(
                t.get("bicycle_parking"),
                Some("building" | "shed" | "lockers")
            );
            let locked = t.is("access", "permit");
            Some(if walled || locked { Civic } else { Shelter })
        }
        (Some("hospital" | "clinic"), ..) => Some(Hospital),
        (Some("parking"), ..) => Some(Parking),
        (
            Some("townhall" | "library" | "courthouse" | "police" | "fire_station" | "theatre"),
            ..,
        ) => Some(Civic),
        (Some(_), ..) | (_, Some(_), ..) => Some(Retail),
        (_, _, Some("hotel" | "motel"), _) => Some(Hotel),
        (_, _, Some("museum"), _) => Some(Civic),
        (.., Some(_)) => Some(Office),
        _ => None,
    }
}

fn color(t: &Tags) -> Option<[u8; 3]> {
    let v = t
        .get("building:colour")
        .or_else(|| t.get("building:color"))?;
    if let Some(hex) = v.strip_prefix('#') {
        let n = u32::from_str_radix(hex, 16).ok()?;
        return (hex.len() == 6).then_some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    }
    Some(match v {
        "white" => [235, 235, 230],
        "gray" | "grey" => [140, 140, 140],
        "black" => [40, 40, 42],
        "brown" => [115, 82, 60],
        "red" => [150, 60, 48],
        "beige" | "tan" => [208, 190, 160],
        "yellow" => [215, 190, 110],
        "blue" => [70, 95, 135],
        "green" => [80, 110, 85],
        _ => return None,
    })
}

/// Whole buildings, and buildings modeled in parts.
fn from_osm(osm: &Osm, mask: &Mask) -> (Vec<Footprint>, Vec<Footprint>) {
    let near = |p: DVec2| mask.contains(&TileId::containing(p));
    type Tagged<'a> = (Vec<DVec2>, Vec<Vec<DVec2>>, &'a Tags, bool);
    let mut shapes: Vec<Tagged> = Vec::new();
    for w in &osm.ways {
        let building = w.tags.get("building").is_some_and(|v| v != "no");
        if (building || w.tags.has("building:part")) && w.closed() {
            let p = osm.points(w);
            if near(p[0]) {
                shapes.push((p, vec![], &w.tags, w.id > NEW_WAY));
            }
        }
    }
    for r in &osm.relations {
        if r.tags.has("building") || r.tags.has("building:part") {
            let (outer, inner) = osm.rings(r);
            for o in outer {
                if near(o[0]) {
                    let holes = inner
                        .iter()
                        .filter(|h| geom::contains(&o, h[0]))
                        .cloned()
                        .collect();
                    shapes.push((o, holes, &r.tags, r.id > NEW_RELATION));
                }
            }
        }
    }
    let (mut whole, mut parts) = (Vec::new(), Vec::new());
    for (outer, holes, t, new) in shapes {
        let Some(mut f) = footprint(outer, holes) else {
            continue;
        };
        if new {
            f.source = Source::OsmNew;
        }
        f.levels = t.num("building:levels").map(|l| l.clamp(1.0, 80.0) as u8);
        f.height = t
            .num("height")
            .or_else(|| t.num("building:height"))
            .filter(|h| (1.5..400.0).contains(h));
        f.min_height = t
            .num("min_height")
            .or_else(|| t.num("building:min_level").map(|l| l * 3.3))
            .unwrap_or(0.0);
        f.kind = osm_kind(t);
        f.roof = t.get("roof:shape").map(|r| match r {
            "flat" => Roof::Flat,
            "gabled" | "half-hipped" | "gambrel" | "saltbox" => Roof::Gabled,
            "hipped" | "pyramidal" | "mansard" => Roof::Hipped,
            "dome" | "onion" | "round" => Roof::Dome,
            _ => Roof::Other,
        });
        f.color = color(t);
        f.name = t.get("name").map(str::to_owned);
        if t.is("building:part", "no") || !t.has("building:part") {
            whole.push(f);
        } else {
            parts.push(f);
        }
    }
    // Parts replace their outline when they cover most of it.
    let index = RTree::bulk_load(whole);
    #[derive(Default)]
    struct Cover {
        area: f64,
        /// Covered from the ground up.
        grounded: f64,
        /// Lowest underside of the parts above the ground.
        underside: Option<f64>,
    }
    let mut covered: std::collections::HashMap<[u64; 2], Cover> = std::collections::HashMap::new();
    let key = |f: &Footprint| [f.center.x.to_bits(), f.center.y.to_bits()];
    let owner = |p: &Footprint| {
        index
            .locate_in_envelope_intersecting(geom::around(p.center, 0.01))
            .filter(|w| w.area > p.area * 0.9 && geom::contains(&w.outer, p.center))
            .min_by(|a, b| a.area.total_cmp(&b.area))
    };
    for p in &parts {
        if let Some(w) = owner(p) {
            let c = covered.entry(key(w)).or_default();
            c.area += p.area;
            if p.min_height < 3.0 {
                c.grounded += p.area;
            } else if p.area > 0.1 * w.area {
                c.underside = Some(c.underside.map_or(p.min_height, |z| z.min(p.min_height)));
            }
        }
    }
    let replaced = |w: &Footprint| covered.get(&key(w)).is_some_and(|c| c.area > 0.6 * w.area);
    // Where only the roof is mapped in parts, the outline is the walls below.
    let walls = |w: &Footprint| {
        let c = covered.get(&key(w)).filter(|c| c.grounded < 0.3 * w.area)?;
        let top = c.underside?;
        Some(Footprint {
            height: Some(top),
            levels: w.levels.map(|l| l.min((top / 3.0) as u8)),
            ..w.clone()
        })
    };
    let mut out: Vec<Footprint> = Vec::new();
    for mut p in parts {
        if let Some(w) = owner(&p)
            && replaced(w)
        {
            p.kind = p.kind.or(w.kind);
            p.name = p.name.or_else(|| w.name.clone());
            p.height = p.height.or(w.height);
            out.push(p);
        }
    }
    let bodies = out.len();
    out.extend(index.iter().filter(|w| replaced(w)).filter_map(walls));
    tracing::info!(
        "{} buildings under roofs mapped in parts",
        out.len() - bodies
    );
    let whole = index.into_iter().filter(|w| !replaced(w)).collect();
    (whole, out)
}

fn shape(f: &Footprint, o: DVec2) -> geo::Polygon {
    let ring = |r: &[DVec2]| {
        let p = r.iter().chain(r.first()).map(|p| *p - o);
        geo::LineString::new(p.map(|p| geo::Coord { x: p.x, y: p.y }).collect())
    };
    geo::Polygon::new(ring(&f.outer), f.holes.iter().map(|h| ring(h)).collect())
}

/// Square meters under both.
fn shared(a: &Footprint, b: &Footprint) -> f64 {
    let o = a.center;
    shape(a, o).intersection(&shape(b, o)).unsigned_area()
}

type Index = RTree<GeomWithData<Rectangle<[f64; 2]>, usize>>;

fn index(list: &[Footprint]) -> Index {
    let boxes = list.iter().enumerate().map(|(i, f)| {
        let e = f.envelope();
        GeomWithData::new(Rectangle::from_corners(e.lower(), e.upper()), i)
    });
    RTree::bulk_load(boxes.collect())
}

/// Which of `list` each of `of` overlaps, and by how much.
fn overlaps(of: &[Footprint], list: &[Footprint], index: &Index) -> Vec<Vec<(usize, f64)>> {
    of.par_iter()
        .map(|f| {
            index
                .locate_in_envelope_intersecting(f.envelope())
                .map(|b| (b.data, shared(f, &list[b.data])))
                .filter(|(_, a)| *a > 1.0)
                .collect()
        })
        .collect()
}

/// Structures of DRCOG's survey, and bare foundations.
fn from_drcog(
    sources: &Path,
    near: impl Fn(DVec2) -> bool + Sync,
) -> Result<(Vec<Footprint>, Vec<Footprint>)> {
    use BuildingKind::*;
    let shapes = drcog::read(sources, drcog::BUILDINGS, near)?;
    let (ruins, standing): (Vec<_>, Vec<_>) = shapes
        .into_par_iter()
        .filter_map(|mut s| {
            let holes = s.rings.split_off(1);
            let mut b = footprint(s.rings.pop()?, holes)?;
            b.source = Source::Drcog;
            let height = s.attributes.height.map(|h| h * US_FOOT);
            b.height = height.filter(|h| *h > 1.5);
            let kind = s.attributes.building.as_deref().unwrap_or("");
            b.kind = match kind {
                "Residential" if b.area > 450.0 => Some(Apartments),
                "Residential" => Some(House),
                "Garage/Shed" => Some(Garage),
                "Industrial" => Some(Industrial),
                "Public" => Some(Civic),
                "Medical" => Some(Hospital),
                "Parking Structure" => Some(Parking),
                "Commercial" if b.height.is_some_and(|h| h > 14.0) => Some(Office),
                "Tank" => Some(Tank),
                _ => None,
            };
            // Playhouses and bins cost as much to draw as houses.
            (b.area > 12.0).then_some((kind == "Foundation/Ruin", b))
        })
        .partition(|(ruin, _)| *ruin);
    let shapes = |list: Vec<(bool, Footprint)>| list.into_iter().map(|b| b.1).collect();
    Ok((shapes(standing), shapes(ruins)))
}

/// Outlines of houses which OpenStreetMap says fire destroyed.
fn destroyed(osm: &Osm, mask: &Mask) -> Vec<Footprint> {
    osm.ways
        .iter()
        .filter(|w| w.closed() && w.tags.is("destroyed:building", "house"))
        .filter(|w| !w.tags.has("building"))
        .map(|w| osm.points(w))
        .filter(|p| mask.contains(&TileId::containing(p[0])))
        .filter_map(|p| footprint(p, vec![]))
        .collect()
}

/// Houses for the lots at `lots` where no survey shows the new building.
/// `old` lists outlines on the lots, the best first.
fn rebuild(lots: &[DVec2], old: Vec<Footprint>, all: &[Footprint]) -> Vec<Footprint> {
    let ix = index(all);
    let mut out: Vec<Footprint> = Vec::new();
    for f in old {
        if !lots.iter().any(|p| geom::contains(&f.outer, *p)) {
            continue;
        }
        let taken = |o: &Footprint| shared(&f, o) > 0.15 * f.area.min(o.area);
        let built = ix
            .locate_in_envelope_intersecting(f.envelope())
            .any(|o| taken(&all[o.data]));
        if !built && !out.iter().any(taken) {
            out.push(Footprint {
                source: Source::Rebuilt,
                kind: Some(BuildingKind::House),
                ..f
            });
        }
    }
    out
}

/// Counts for the log.
#[derive(Default)]
struct Tally {
    replaced: usize,
    kept: usize,
    new: usize,
    gone: usize,
}

fn home(kind: Option<BuildingKind>) -> bool {
    use BuildingKind::*;
    matches!(kind, Some(House | Apartments | Garage | Shelter))
}

/// What is left of a building beside some of its units, the largest first.
fn without<'a>(b: &Footprint, units: impl Iterator<Item = &'a Footprint>) -> Vec<Footprint> {
    /// Half the width, in meters, of strips to leave out.  The sources
    /// disagree by about a meter.
    const THIN: f64 = 1.0;
    /// Smallest piece to keep, in square meters.
    const SMALL: f64 = 20.0;
    let o = b.center;
    let start = geo::MultiPolygon::new(vec![shape(b, o)]);
    let rest = units.fold(start, |rest, u| rest.difference(&shape(u, o)));
    let by = |d| BufferStyle::new(d).line_join(LineJoin::Miter(1.0));
    let rest = rest
        .buffer_with_style(by(-THIN))
        .buffer_with_style(by(THIN));
    let ring = |r: &geo::LineString| {
        r.coords()
            .map(|c| DVec2::new(c.x, c.y) + o)
            .collect::<Vec<_>>()
    };
    let mut out: Vec<Footprint> = rest
        .iter()
        .filter_map(|p| footprint(ring(p.exterior()), p.interiors().iter().map(ring).collect()))
        .filter(|f| f.area > SMALL)
        .map(|f| Footprint {
            outer: f.outer,
            holes: f.holes,
            center: f.center,
            area: f.area,
            ..b.clone()
        })
        .collect();
    out.sort_by(|a, b| b.area.total_cmp(&a.area));
    out.iter_mut().skip(1).for_each(|f| f.name = None);
    out
}

/// Gives DRCOG's shapes the tags of OpenStreetMap, and keeps what each knows
/// better.
fn join(
    whole: Vec<Footprint>,
    parts: Vec<Footprint>,
    mut survey: Vec<Footprint>,
    standing: &[DVec2],
) -> (Vec<Footprint>, Tally) {
    let mut tally = Tally::default();
    let ix = index(&survey);
    let surveyed = |p: DVec2| {
        ix.locate_in_envelope_intersecting(geom::around(p, 150.0))
            .next()
            .is_some()
    };
    // Square meters of each surveyed shape under a building kept from
    // OpenStreetMap.
    let mut taken = vec![0.0; survey.len()];
    let mut out = Vec::new();
    for (mut p, over) in std::iter::zip(parts.clone(), overlaps(&parts, &survey, &ix)) {
        for &(j, a) in &over {
            taken[j] += a;
        }
        let best = over.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((j, _)) = best {
            p.height = p.height.or(survey[*j].height);
        }
        out.push(p);
    }
    let over = overlaps(&whole, &survey, &ix);
    let mut largest = vec![0.0; survey.len()];
    let mut tags: Vec<Option<usize>> = vec![None; survey.len()];
    let mut units = Vec::new();
    for (i, (w, over)) in whole.iter().zip(&over).enumerate() {
        let covered: f64 = over.iter().map(|o| o.1).sum();
        if covered < 0.15 * w.area {
            let small = w.area < 40.0 || w.kind == Some(BuildingKind::Shelter);
            if w.source == Source::OsmNew {
                tally.new += 1;
            } else if surveyed(w.center)
                && !small
                && !standing.iter().any(|p| p.distance(w.center) < 5.0)
            {
                tally.gone += 1;
                let (lat, lon) = rtd_core::geo::unproject(w.center);
                tracing::debug!(
                    "gone by 2024: {lat:.5},{lon:.5} {:.0} m² {:?}",
                    w.area,
                    w.name
                );
                continue;
            } else {
                tally.kept += 1;
            }
            out.push(w.clone());
            continue;
        }
        // One of several units under a roof traced as one.
        let unit = over
            .iter()
            .find(|(j, a)| *a > 0.6 * w.area && survey[*j].area > 1.8 * w.area);
        if let Some(&(j, a)) = unit
            && w.min_height < 1.0
        {
            taken[j] += a;
            units.push((w, j));
            continue;
        }
        if w.min_height > 1.0 {
            out.push(w.clone());
            tally.kept += 1;
            continue;
        }
        tally.replaced += 1;
        for &(j, a) in over {
            if a > largest[j] && a > 0.3 * survey[j].area {
                largest[j] = a;
                tags[j] = Some(i);
            }
        }
    }
    let mut cuts: Vec<Vec<usize>> = vec![vec![]; survey.len()];
    for (w, j) in units {
        let s = &survey[j];
        let mapped = taken[j] >= 0.5 * s.area;
        // Photos show the old outline of a house since replaced or extended.
        if !mapped && home(s.kind) && (w.kind.is_none() || home(w.kind)) {
            tally.replaced += 1;
            continue;
        }
        let mut w = w.clone();
        if mapped || w.kind != Some(BuildingKind::Shelter) {
            w.height = s.height;
        }
        if !mapped {
            cuts[j].push(out.len());
        }
        out.push(w);
        tally.kept += 1;
    }
    for (j, tag) in tags.into_iter().enumerate() {
        let Some(i) = tag else {
            continue;
        };
        let w = &whole[i];
        let main = over[i].iter().all(|o| o.1 <= largest[j]);
        let alone = over[i].iter().filter(|o| o.1 > 0.05 * w.area).count() == 1;
        let s = &mut survey[j];
        s.kind = w.kind.or(s.kind);
        s.color = w.color;
        s.roof = w.roof.filter(|_| alone);
        s.levels = w.levels.filter(|_| alone);
        if main {
            s.name.clone_from(&w.name);
        }
    }
    let free: Vec<Footprint> = survey
        .into_iter()
        .zip(taken)
        .zip(cuts)
        .filter(|((s, t), _)| *t < 0.5 * s.area)
        .flat_map(|((s, _), cuts)| match cuts.is_empty() {
            true => vec![s],
            false => without(&s, cuts.iter().map(|&k| &out[k])),
        })
        .collect();
    out.extend(free);
    (out, tally)
}

#[derive(Deserialize)]
struct Standing {
    at: Vec<[f64; 2]>,
}

#[derive(Deserialize)]
struct Gone {
    outline: Vec<[f64; 2]>,
    place: String,
}

#[derive(Deserialize)]
struct Moved {
    place: String,
    outline: Vec<[f64; 2]>,
    by: [f64; 2],
}

#[derive(Deserialize)]
struct Walkway {
    place: String,
    outline: Vec<[f64; 2]>,
    from: f64,
    to: f64,
}

#[derive(Deserialize)]
struct Added {
    place: String,
    outlines: Vec<Vec<[f64; 2]>>,
    kind: BuildingKind,
    height: f64,
    name: Option<String>,
}

#[derive(Deserialize)]
struct Rebuilt {
    at: Vec<[f64; 2]>,
}

/// What newer photos show, from `assets/scenery/buildings.toml`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Corrections {
    standing: Vec<Standing>,
    gone: Vec<Gone>,
    moved: Vec<Moved>,
    walkway: Vec<Walkway>,
    building: Vec<Added>,
    rebuilt: Vec<Rebuilt>,
}

fn world(p: &[f64; 2]) -> DVec2 {
    rtd_core::geo::project(p[0], p[1])
}

impl Corrections {
    fn read() -> Result<Self> {
        toml::from_str(include_str!("../../../assets/scenery/buildings.toml"))
            .context("assets/scenery/buildings.toml")
    }

    fn apply(self, all: &mut Vec<Footprint>) {
        for g in &self.gone {
            let area: Vec<DVec2> = g.outline.iter().map(world).collect();
            let n = all.len();
            all.retain(|f| !geom::contains(&area, f.center));
            if all.len() == n {
                tracing::warn!("no building to remove at {}", g.place);
            }
        }
        for m in &self.moved {
            let area: Vec<DVec2> = m.outline.iter().map(world).collect();
            let by = DVec2::from(m.by);
            let mut found = false;
            for f in all.iter_mut().filter(|f| geom::contains(&area, f.center)) {
                found = true;
                f.center += by;
                let rings = f.holes.iter_mut().chain([&mut f.outer]);
                rings.flatten().for_each(|p| *p += by);
            }
            if !found {
                tracing::warn!("no building to move at {}", m.place);
            }
        }
        for w in &self.walkway {
            let area: Vec<DVec2> = w.outline.iter().map(world).collect();
            let mut found = false;
            for f in all.iter_mut().filter(|f| geom::contains(&area, f.center)) {
                found = true;
                (f.min_height, f.height, f.levels) = (w.from, Some(w.to), Some(1));
            }
            if !found {
                tracing::warn!("no walkway at {}", w.place);
            }
        }
        for a in &self.building {
            for o in &a.outlines {
                let Some(mut f) = footprint(o.iter().map(world).collect(), vec![]) else {
                    tracing::warn!("bad outline of {}", a.place);
                    continue;
                };
                f.source = Source::Photo;
                f.kind = Some(a.kind);
                f.height = Some(a.height);
                f.name.clone_from(&a.name);
                all.retain(|o| {
                    o.center.distance(f.center) > 400.0 || shared(o, &f) < 0.3 * o.area.min(f.area)
                });
                all.push(f);
            }
        }
    }
}

/// `on_road` tells whether a point lies in a way of a class for which the
/// function returns true.
pub fn merge(
    osm: &Osm,
    sources: &Path,
    mask: &Mask,
    on_road: impl Fn(DVec2, fn(RoadClass) -> bool) -> bool + Sync,
) -> Result<Vec<Footprint>> {
    let near = |p: DVec2| mask.contains(&TileId::containing(p));
    let ((whole, parts), (survey, ms)) = rayon::join(
        || from_osm(osm, mask),
        || {
            rayon::join(
                || from_drcog(sources, near),
                || layers::ms_buildings(sources, near),
            )
        },
    );
    let (mut survey, ruins) = survey?;
    let n = survey.len();
    // Footbridges, gantries, and canopies.
    survey.retain(|s| s.area > 1500.0 || !on_road(s.center, |c| c < RoadClass::Service));
    let over = n - survey.len();
    let counts = (whole.len() + parts.len(), survey.len());
    let fixes = Corrections::read()?;
    let standing: Vec<DVec2> = fixes
        .standing
        .iter()
        .flat_map(|s| &s.at)
        .map(world)
        .collect();
    let lots: Vec<DVec2> = fixes
        .rebuilt
        .iter()
        .flat_map(|r| &r.at)
        .map(world)
        .collect();
    let old: Vec<Footprint> = ruins
        .into_iter()
        .chain(
            whole
                .iter()
                .filter(|w| w.kind == Some(BuildingKind::House))
                .filter(|w| lots.iter().any(|p| geom::contains(&w.outer, *p)))
                .cloned(),
        )
        .chain(destroyed(osm, mask))
        .collect();
    let (mut all, tally) = join(whole, parts, survey, &standing);
    let ix = index(&all);
    let ms: Vec<Footprint> = ms?
        .into_par_iter()
        .filter_map(|(mut parts, h)| {
            let holes = parts.split_off(1);
            let mut b = footprint(parts.pop()?, holes)?;
            b.source = Source::Microsoft;
            b.height = h;
            let clear = ix
                .locate_in_envelope_intersecting(geom::around(b.center, 150.0))
                .all(|o| all[o.data].source != Source::Drcog)
                && !ix
                    .locate_in_envelope_intersecting(b.envelope())
                    .any(|o| shared(&b, &all[o.data]) > 1.0);
            (clear && !on_road(b.center, |_| true)).then_some(b)
        })
        .collect();
    let microsoft = ms.len();
    all.extend(ms);
    let fixed = (fixes.building.len(), fixes.gone.len());
    fixes.apply(&mut all);
    let rebuilt = rebuild(&lots, old, &all);
    let refilled = rebuilt.len();
    all.extend(rebuilt);
    tracing::info!(
        "buildings: {} from OpenStreetMap, {} from DRCOG; {} took DRCOG's shape, {} new and {} \
         others kept, {} gone by 2024; {microsoft} from Microsoft, {over} over streets left out, {} added and \
         {} removed by hand, {refilled} rebuilt after fires, {} in all",
        counts.0,
        counts.1,
        tally.replaced,
        tally.new,
        tally.kept,
        tally.gone,
        fixed.0,
        fixed.1,
        all.len()
    );
    Ok(all)
}

/// Kind, height, levels, and roof for a footprint, from its tags and the
/// surrounding land use.
pub fn finish(f: &Footprint, zone: Option<AreaKind>) -> (BuildingKind, f64, u8, Roof) {
    use BuildingKind::*;
    let r = |salt| geom::hash01(f.center.x as i64, f.center.y as i64, salt);
    let kind = f.kind.unwrap_or_else(|| match zone {
        Some(AreaKind::Commercial) if f.height.is_some_and(|h| h > 14.0) => Office,
        Some(AreaKind::Commercial) => Retail,
        Some(AreaKind::Industrial | AreaKind::Railway | AreaKind::Airfield) => Industrial,
        _ if f.area < 65.0 => Garage,
        _ if f.area < 420.0 && f.height.is_none_or(|h| h < 12.0) => House,
        Some(AreaKind::Residential) => Apartments,
        _ if f.area > 4000.0 => Industrial,
        _ => Retail,
    });
    // Mapped as houses, but too big for one.
    let kind = match kind {
        House if f.area > 900.0 => Apartments,
        Retail if f.height.is_some_and(|h| h > 12.0) => Office,
        _ => kind,
    };
    let height = f
        .height
        .or_else(|| {
            f.levels
                .map(|l| l as f64 * 3.3 + if kind == House { 1.8 } else { 0.8 })
        })
        .unwrap_or_else(|| match kind {
            House if f.area > 160.0 && r(1) < 0.45 => 5.0,
            House => 5.0 + 2.8 * r(2).round(),
            Garage => 3.4,
            Apartments => 8.0 + 3.3 * (r(3) * 2.0).round(),
            Office => 8.5 + 3.6 * (r(3) * 2.0).round(),
            Industrial => 8.5,
            Civic if f.area < 70.0 => 4.0,
            School | Civic | Hospital => 8.0,
            Church => 10.0,
            Hotel => 13.0,
            Parking => 10.0,
            Tank => 9.0,
            Shelter => 4.2,
            _ => 5.5,
        })
        .max(f.min_height + 0.5);
    let levels = f.levels.unwrap_or_else(|| {
        let story = match kind {
            House | Apartments | Hotel => 3.0,
            Industrial | Retail | Church => 4.8,
            _ => 3.7,
        };
        let eaves = if kind == House { height - 1.6 } else { height };
        (eaves / story).round().clamp(1.0, 90.0) as u8
    });
    let roof = f.roof.unwrap_or(match kind {
        House if f.outer.len() > 14 || r(4) < 0.35 => Roof::Hipped,
        House | Church => Roof::Gabled,
        Garage if f.area < 90.0 => Roof::Gabled,
        Apartments if height < 11.0 && r(4) < 0.5 => Roof::Hipped,
        _ => Roof::Flat,
    });
    (kind, height, levels, roof)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: f64, y: f64, w: f64, h: f64, kind: Option<BuildingKind>) -> Footprint {
        let corners = [(0., 0.), (w, 0.), (w, h), (0., h)];
        let ring = corners.map(|(u, v)| DVec2::new(x + u, y + v));
        Footprint {
            kind,
            ..footprint(ring.into(), vec![]).unwrap()
        }
    }

    #[test]
    fn units_are_cut_out_of_shops_but_not_out_of_houses() {
        // Drawn half a meter off along the outer walls.
        let unit = block(0.5, 0.5, 12.0, 20.0, None);
        let joined = |kind| {
            let survey = vec![block(0.0, 0.0, 40.0, 20.0, kind)];
            join(vec![unit.clone()], vec![], survey, &[]).0
        };
        let shops = joined(None);
        assert_eq!(shops.len(), 2);
        assert!((shops[1].area - 27.5 * 20.0).abs() < 1.0);
        assert!(shared(&shops[0], &shops[1]) < 1.0);
        let houses = joined(Some(BuildingKind::House));
        assert_eq!(houses.len(), 1);
        assert_eq!(houses[0].area, 800.0);
    }

    #[test]
    fn rebuilds_only_listed_lots_which_are_empty() {
        let square = |x: f64, y: f64, w: f64| {
            let corners = [(0., 0.), (w, 0.), (w, w), (0., w)];
            footprint(
                corners.map(|(u, v)| DVec2::new(x + u, y + v)).into(),
                vec![],
            )
            .unwrap()
        };
        let lots = [DVec2::new(6.0, 6.0), DVec2::new(36.0, 6.0)];
        let standing = [square(0.0, 0.0, 12.0)];
        let old = vec![
            square(2.0, 2.0, 12.0),
            square(30.0, 0.0, 12.0),
            // Another outline of the same lot, and a lot still bare.
            square(31.0, 1.0, 12.0),
            square(60.0, 0.0, 12.0),
        ];
        let new = rebuild(&lots, old, &standing);
        assert_eq!(new.len(), 1);
        assert!(new[0].center.distance(DVec2::new(36.0, 6.0)) < 1e-6);
    }
}
