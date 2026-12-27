//! Compiles tiles: graded terrain, buildings, land cover, lines, and props.

mod areas;
mod gantries;
mod grade;
mod props;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use anyhow::Result;
use glam::{DVec2, FloatExt};
use rayon::prelude::*;
use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree, RTreeObject};
use rtd_core::curbs::measured;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::network::{Mode, StopIx};
use rtd_core::pack;
use rtd_core::world::*;
use tracing::info;

use crate::buildings::{self, Footprint, Source};
use crate::busways;
use crate::canopy::Canopy;
use crate::geom::{self, SegIndex};
use crate::groves::Groves;
use crate::gtfs::Feed;
use crate::hop;
use crate::landcover::{LandCover, Window, class};
use crate::osm::Osm;
use crate::rails::Rails;
use crate::roads::{Mask, Roads, RoadsExt};
use crate::roofs::Roofs;
use crate::trees::Trees;
use rtd_world::surface::junction::Corner;
use rtd_world::surface::platform;

pub use areas::kind as area_kind;
pub use grade::Grader;

/// Where a stop's sign stands, and which way its traffic heads.
#[derive(Clone, Copy)]
pub struct Site {
    pub p: DVec2,
    pub z: f64,
    pub dir: DVec2,
    pub mode: Mode,
}

pub struct Inputs<'a> {
    pub sources: &'a Path,
    pub pack_dir: &'a Path,
    pub osm: &'a Osm,
    pub roads: &'a Roads,
    pub corners: &'a [Corner],
    /// Outlines of pavement between the lanes of streets.
    pub paint: Vec<Vec<DVec2>>,
    pub rails: &'a Rails,
    pub feed: &'a Feed,
    pub served: &'a [Option<Site>],
    /// Feet of the signs that warn of buses on the shoulder, and the ways they
    /// face.
    pub shoulder_signs: &'a [(DVec2, DVec2)],
    pub mask: &'a Mask,
    /// Leave tiles outside the mask in place.
    pub partial: bool,
}

type BoxIx = GeomWithData<Rectangle<[f64; 2]>, usize>;

/// Spatial lookups shared by every tile.
struct Env<'a> {
    input: &'a Inputs<'a>,
    grader: &'a Grader<'a>,
    footprints: Vec<Footprint>,
    footprint_ix: RTree<BoxIx>,
    streets: SegIndex,
    /// Rounded corners of the pavement, by their centers.
    corners: RTree<GeomWithData<[f64; 2], usize>>,
    /// Signs of bus stops, and the ways the buses face.
    stops: RTree<GeomWithData<[f64; 2], DVec2>>,
    /// Bridges and tunnels, by their place in the graph.
    spans: SegIndex,
    zones: areas::Zones,
    canopy: Canopy,
    landcover: Option<LandCover>,
    roofs: Roofs,
    trees: Trees,
    groves: Groves,
    /// Paths that buses and trains drive.
    driven: SegIndex,
    /// Every track outside of tunnels.
    tracks: SegIndex,
    /// Paths that buses drive, with the same IDs.
    bused: SegIndex,
}

impl Env<'_> {
    fn on_street(&self, p: DVec2, margin: f64) -> bool {
        let mut near = self.streets.locate(geom::around(p, 16.0 + margin));
        near.any(|s| {
            let half = self.input.roads.edges[s.id as usize].attr.width() as f64 / 2.0;
            geom::seg_dist(p, s.a, s.b).0 < half + margin
        }) || measured().slabs.iter().any(|s| geom::contains(&s.ring, p))
    }

    /// Meters which trunks and poles keep from the curb face.  Most stand 2 ft
    /// back, and stops keep room for the front door and for the bus's corners.
    fn setback(&self, p: DVec2) -> f64 {
        const USUAL: f64 = 0.6;
        const BESIDE_BUS: f64 = 1.0;
        const PAD: f64 = 2.4;
        self.stops
            .locate_within_distance(p.to_array(), 15.0 * 15.0)
            .map(|s| {
                let off = p - DVec2::from(*s.geom());
                let (ahead, right) = (off.dot(s.data), -off.dot(geom::left(s.data)));
                match ahead {
                    _ if !(-3.0..4.0).contains(&right) => USUAL,
                    -2.0..1.0 => PAD,
                    -14.0..2.0 => BESIDE_BUS,
                    _ => USUAL,
                }
            })
            .fold(USUAL, f64::max)
    }

    /// Moves a trunk or pole straight back until `setback` is clear from the
    /// curbs, and `aside` from the middle of any bus in service, or returns
    /// `None` where no room is near.
    fn set_back(&self, p: DVec2, radius: f64, setback: f64, aside: f64) -> Option<DVec2> {
        const FAR: f64 = 2.5;
        const AROUND_CORNER: f64 = 4.5;
        const WIDEST: f64 = 32.0;
        /// Asphalt and gravel past the lanes where there is no curb.
        const EDGE: f64 = 1.4;
        let (mut q, mut far) = (p, FAR);
        for _ in 0..4 {
            let short = self
                .streets
                .locate(geom::around(q, 16.0 + setback + radius))
                .map(|s| {
                    let road = &self.input.roads.edges[s.id as usize].attr;
                    let bare = if road.curb == Some(false) { EDGE } else { 0.0 };
                    let half = f64::from(road.width()) / 2.0 + bare;
                    let (d, t) = geom::seg_dist(q, s.a, s.b);
                    let out = (q - s.a.lerp(s.b, t)).normalize_or(geom::left(s.b - s.a));
                    (half + setback + radius - d, out)
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            let corner = self
                .corners
                .locate_within_distance(q.to_array(), WIDEST * WIDEST)
                .filter_map(|c| {
                    let c = &self.input.corners[c.data];
                    let short = setback + radius - c.clearance(q)?;
                    let inward = (c.center - q).normalize_or_zero();
                    (short > 0.0 && short < c.radius).then_some((short, inward, c.radius))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            // From where the curbs would meet to the middle of the curve.
            if let Some((.., radius)) = corner {
                far = far.max(AROUND_CORNER).max(0.42 * radius + 1.5);
            }
            match short
                .into_iter()
                .chain(corner.map(|c| (c.0, c.1)))
                .chain(self.in_the_way(q, aside))
                .max_by(|a, b| a.0.total_cmp(&b.0))
            {
                Some((by, out)) if by > 0.0 => q += out * (by + 0.02),
                _ if q == p => return Some(p),
                _ => return (q.distance(p) < far && !self.in_building(q, radius)).then_some(q),
            }
        }
        None
    }

    /// Meters that `p` lacks to stand `aside` meters from the paths which pass
    /// at the height of the ground, and the way out.
    fn in_the_way(&self, p: DVec2, aside: f64) -> Option<(f64, DVec2)> {
        /// Paths farther above or below run over a bridge or through a hall.
        const LEVEL: f64 = 4.0;
        let mut ground = None;
        self.bused
            .locate(geom::around(p, aside))
            .filter_map(|s| {
                let (d, t) = geom::seg_dist(p, s.a, s.b);
                if d >= aside {
                    return None;
                }
                let path = &self.input.feed.network.shapes[s.id as usize].path;
                let [a, b] = [0, 1].map(|k| f64::from(path[s.i as usize + k][2]));
                let ground = *ground.get_or_insert_with(|| self.grader.surface(p));
                let out = (p - s.a.lerp(s.b, t)).normalize_or(geom::left(s.b - s.a));
                ((a + (b - a) * t - ground).abs() < LEVEL).then_some((aside - d, out))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Leaves streets out of a window of the land cover, so that they do not
    /// pave the narrow lawns beside them.
    fn hide_streets(&self, w: &mut Window) {
        let half = w.side as f64 * w.cell / 2.0;
        for s in self
            .streets
            .locate(geom::around(w.origin + half, half + 16.0))
        {
            let edge = &self.input.roads.edges[s.id as usize];
            let r = f64::from(edge.attr.width()) / 2.0 + 0.4;
            let pixel = |p: DVec2| (p - w.origin) / w.cell;
            let lo = pixel(s.a.min(s.b) - r).max(DVec2::ZERO).as_uvec2();
            let hi = pixel(s.a.max(s.b) + r).clamp(DVec2::ZERO, DVec2::splat(w.side as f64));
            let hi = hi.as_uvec2();
            for y in lo.y..hi.y {
                for x in lo.x..hi.x {
                    let p = w.origin + (DVec2::new(x.into(), y.into()) + 0.5) * w.cell;
                    if geom::seg_dist(p, s.a, s.b).0 < r {
                        w.classes[y as usize * w.side + x as usize] = class::NONE;
                    }
                }
            }
        }
    }

    /// Whether a tree at `p`, on ground at `z`, would stand in a tunnel or
    /// reach a bridge.
    fn on_span(&self, p: DVec2, z: f64) -> bool {
        const CEILING: f64 = 7.0;
        self.spans.locate(geom::around(p, 16.0)).any(|s| {
            let e = &self.input.roads.edges[s.id as usize];
            let (d, t) = geom::seg_dist(p, s.a, s.b);
            let i = s.i as usize;
            let floor = e.z[i] + (e.z[i + 1] - e.z[i]) * t;
            d < e.attr.width() as f64 / 2.0 + 3.0 && (e.attr.bridge || z < floor + CEILING)
        })
    }

    /// Meters from the side of the closest train to `p`, on ground at `z`, and
    /// the way out from the track.
    fn beside_train(&self, p: DVec2, z: f64, reach: f64) -> Option<(f64, DVec2)> {
        /// Tracks farther up or down run over or under the place.
        const LEVEL: f64 = 3.5;
        const WIDEST: f64 = 1.6;
        self.tracks
            .locate(geom::around(p, reach + WIDEST))
            .filter_map(|s| {
                let e = &self.input.rails.edges[s.id as usize];
                let (d, t) = geom::seg_dist(p, s.a, s.b);
                let i = s.i as usize;
                let rail = e.z[i] + (e.z[i + 1] - e.z[i]) * t;
                let half = match e.attr.kind {
                    RailKind::LightRail => 1.33,
                    _ => WIDEST,
                };
                let side = geom::left(s.b - s.a).normalize_or(DVec2::X);
                let out = (p - s.a.lerp(s.b, t)).normalize_or(side);
                let near = d - half < reach && (z - rail).abs() < LEVEL;
                near.then_some((d - half, out))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Whether an operator passes within `r` of `p`.
    fn in_view(&self, p: DVec2, r: f64) -> bool {
        within(&self.driven, p, r)
    }

    fn in_building(&self, p: DVec2, margin: f64) -> bool {
        self.buildings_at(p, margin).next().is_some()
    }

    /// Buildings over `p`, or closer than `margin`.
    fn buildings_at(&self, p: DVec2, margin: f64) -> impl Iterator<Item = &Footprint> {
        self.footprint_ix
            .locate_in_envelope_intersecting(geom::around(p, margin))
            .map(move |b| &self.footprints[b.data])
            .filter(move |f| {
                geom::contains(&f.outer, p)
                    || (margin > 0.0
                        && (0..f.outer.len()).any(|i| {
                            let j = (i + 1) % f.outer.len();
                            geom::seg_dist(p, f.outer[i], f.outer[j]).0 < margin
                        }))
            })
    }

    fn buildings_near(&self, p: DVec2, r: f64) -> usize {
        self.footprint_ix
            .locate_in_envelope_intersecting(geom::around(p, r))
            .take(3)
            .count()
    }
}

/// Puts stops on the ground beside the paths that serve them.
pub fn place_stops(
    feed: &mut Feed,
    paths: &[Vec<DVec2>],
    roads: &Roads,
    grader: &Grader,
    unserved: &[StopIx],
) -> Vec<Option<Site>> {
    let mut raised: HashMap<usize, f64> = HashMap::new();
    let mut sites: Vec<Option<Site>> = vec![None; feed.network.stops.len()];
    for pat in &feed.network.patterns {
        let shape = &feed.network.shapes[pat.shape.ix()];
        let mode = feed.network.routes[pat.route.ix()].mode;
        let flat = &paths[pat.shape.ix()];
        let cum: Vec<f64> = shape.dist.iter().map(|d| *d as f64).collect();
        let zs: Vec<f64> = shape.path.iter().map(|p| p[2] as f64).collect();
        for s in &pat.stops {
            if sites[s.stop.ix()].is_some() || raised.contains_key(&s.stop.ix()) {
                continue;
            }
            let at = s.dist as f64;
            let (q, d) = geom::point_at(flat, &cum, at);
            let r = -geom::left(d);
            let off = feed.stop_pos[s.stop.ix()] - q;
            if off.length() > 60.0 {
                continue;
            }
            // A station platform stands right beside the bus lane.
            let leg = shape.legs.iter().find(|l| f64::from(l.end) >= at);
            let platform = leg
                .and_then(|l| l.edge)
                .is_some_and(|e| busways::platform(&roads.edges[e as usize].attr));
            if platform {
                feed.stop_pos[s.stop.ix()] = q;
                // The station model brings its furniture, so no site for a sign.
                raised.insert(s.stop.ix(), geom::lerp_at(&cum, &zs, at) + platform::BUS);
                continue;
            }
            let side = off.dot(r);
            let (min, max) = if mode == Mode::Bus {
                (1.95, 6.0)
            } else {
                (2.6, 6.0)
            };
            let lateral = if side < -2.0 {
                side.max(-12.0)
            } else {
                side.clamp(min, max)
            };
            sites[s.stop.ix()] = Some(Site {
                p: q + r * lateral + d * off.dot(d).clamp(-3.0, 3.0),
                z: geom::lerp_at(&cum, &zs, at)
                    + match mode {
                        Mode::Bus => 0.15,
                        Mode::LightRail => platform::LIGHT_RAIL,
                        Mode::CommuterRail => platform::COMMUTER_RAIL,
                    },
                dir: d,
                mode,
            });
        }
    }
    for s in unserved {
        let place = hop::beside_street(roads, feed.stop_pos[s.ix()]);
        sites[s.ix()] = place.map(|(p, z, dir)| Site {
            p,
            z: z + 0.15,
            dir,
            mode: Mode::Bus,
        });
    }
    // A gate without service still belongs to the busway beside it, which may
    // run below the ground.
    let busways = geom::index(
        roads
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.attr.class == RoadClass::Busway)
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let beside = |p: DVec2| {
        busways
            .locate(geom::around(p, 15.0))
            .map(|s| (s, geom::seg_dist(p, s.a, s.b)))
            .filter(|(_, (d, _))| *d < 15.0)
            .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
            .map(|(s, (_, t))| {
                let z = &roads.edges[s.id as usize].z;
                z[s.i as usize] + (z[s.i as usize + 1] - z[s.i as usize]) * t + 0.15
            })
    };
    let mut children: HashMap<usize, (f64, f64)> = HashMap::new();
    for (i, s) in feed.network.stops.iter_mut().enumerate() {
        let p = feed.stop_pos[i];
        let z = sites[i]
            .map(|s| s.z)
            .or_else(|| raised.get(&i).copied())
            .or_else(|| beside(p))
            .unwrap_or_else(|| grader.surface(p));
        s.pos = [p.x as f32, p.y as f32, z as f32];
        if let (Some(p), Some(_)) = (s.parent, sites[i]) {
            let c = children.entry(p.ix()).or_default();
            *c = (c.0 + z, c.1 + 1.0);
        }
    }
    for (p, (z, n)) in children {
        feed.network.stops[p].pos[2] = (z / n) as f32;
    }
    sites
}

fn within(lines: &SegIndex, p: DVec2, r: f64) -> bool {
    lines
        .locate(geom::around(p, r))
        .any(|s| geom::seg_dist(p, s.a, s.b).0 < r)
}

/// Samples across a tile for the ground cover.
const COVER_SIDE: usize = COVER_CELLS * 4;
/// Samples around a tile, so that neighbors agree on the blocks they share.
const COVER_MARGIN: usize = 40;

/// Index of the paths which vehicles in service follow.
fn driven(feed: &Feed, modes: &[Mode]) -> SegIndex {
    let net = &feed.network;
    let patterns = net.patterns.iter();
    let kept: HashSet<usize> = patterns
        .filter(|p| modes.contains(&net.routes[p.route.ix()].mode))
        .map(|p| p.shape.ix())
        .collect();
    let paths: Vec<Vec<DVec2>> = net
        .shapes
        .iter()
        .map(|s| {
            let p = s.path.iter();
            p.map(|p| DVec2::new(p[0] as f64, p[1] as f64)).collect()
        })
        .collect();
    let paths = paths.iter().enumerate();
    let paths = paths.filter(|(i, _)| kept.contains(i));
    geom::index(paths.map(|(i, p)| (i as u32, &p[..])))
}

fn f2(p: DVec2) -> [f32; 2] {
    [p.x as f32, p.y as f32]
}

pub fn build(input: &Inputs, grader: &Grader) -> Result<()> {
    let streets = geom::index(
        input
            .roads
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.attr.class.drivable() && !e.attr.tunnel && !e.attr.bridge)
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let spans = geom::index(
        input
            .roads
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.attr.tunnel || e.attr.bridge)
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let half = |id: u32| input.roads.edges[id as usize].attr.width() as f64 / 2.0;
    let tracks = geom::index(
        input
            .rails
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.attr.tunnel)
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let mut footprints = buildings::merge(input.osm, input.sources, input.mask, |p, class| {
        streets.locate(geom::around(p, 1.0)).any(|s| {
            geom::seg_dist(p, s.a, s.b).0 < half(s.id).min(3.0)
                && class(input.roads.edges[s.id as usize].attr.class)
        })
    })?;
    let cut = clear_buildings(input, grader, &tracks, &mut footprints);
    info!("tracks: {cut} buildings cut back");
    let footprint_ix = RTree::bulk_load(
        footprints
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let e = f.envelope();
                BoxIx::new(Rectangle::from_corners(e.lower(), e.upper()), i)
            })
            .collect(),
    );
    let bused = driven(input.feed, &[Mode::Bus]);
    let driven = driven(
        input.feed,
        &[Mode::Bus, Mode::LightRail, Mode::CommuterRail],
    );
    let stops = input.served.iter().flatten();
    let stops = stops
        .filter(|s| s.mode == Mode::Bus)
        .map(|s| GeomWithData::new(s.p.to_array(), s.dir))
        .collect();
    let in_view = |p: DVec2, r: f64| within(&driven, p, r);
    let zones = areas::Zones::new(input, grader, in_view, &footprints, &streets)?;
    let env = Env {
        input,
        grader,
        footprints,
        footprint_ix,
        streets,
        corners: RTree::bulk_load(
            input
                .corners
                .iter()
                .enumerate()
                .map(|(i, c)| GeomWithData::new(c.center.to_array(), i))
                .collect(),
        ),
        stops: RTree::bulk_load(stops),
        spans,
        zones,
        canopy: Canopy::open(input.sources)?,
        landcover: LandCover::open(input.sources)?,
        roofs: Roofs::load(input.sources)?,
        trees: Trees::load(input.sources)?,
        groves: Groves::load()?,
        driven,
        tracks,
        bused,
    };
    info!("{} areas", env.zones.len());

    let mut ids: Vec<TileId> = input.mask.iter().copied().collect();
    ids.sort();
    let mut building_of: HashMap<TileId, Vec<usize>> = HashMap::new();
    for (i, f) in env.footprints.iter().enumerate() {
        building_of
            .entry(TileId::containing(f.center))
            .or_default()
            .push(i);
    }
    let mut roads_of: HashMap<TileId, Vec<EdgeIx>> = HashMap::new();
    for (i, e) in input.roads.edges.iter().enumerate() {
        roads_of
            .entry(TileId::containing(e.pts[0]))
            .or_default()
            .push(EdgeIx(i as u32));
    }
    let mut rails_of: HashMap<TileId, Vec<RailEdgeIx>> = HashMap::new();
    for (i, e) in input.rails.edges.iter().enumerate() {
        rails_of
            .entry(TileId::containing(e.pts[0]))
            .or_default()
            .push(RailEdgeIx(i as u32));
    }
    let mut lines_of = areas::lines(input, grader)?;
    let mut props_of = props::collect(&env)?;
    let shelters = props::shelters(&env, &props_of)?;
    info!("{} bus shelters left out of the buildings", shelters.len());
    for list in building_of.values_mut() {
        list.retain(|i| !shelters.contains(i));
    }
    let mut holes_of: HashMap<TileId, Vec<Polygon>> = HashMap::new();
    for h in grader.holes() {
        let c = h.outer[0];
        let id = TileId::containing(DVec2::new(c[0] as f64, c[1] as f64));
        holes_of.entry(id).or_default().push(h);
    }

    let dir = input.pack_dir.join("tiles");
    fs::create_dir_all(&dir)?;
    if !input.partial {
        for f in fs::read_dir(&dir)? {
            let f = f?.path();
            let stale = f.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
                let mut it = s.split('_').map(str::parse);
                match (it.next(), it.next()) {
                    (Some(Ok(x)), Some(Ok(y))) => !input.mask.contains(&TileId { x, y }),
                    _ => false,
                }
            });
            if stale {
                fs::remove_file(f)?;
            }
        }
    }
    let jobs: Vec<_> = ids
        .into_iter()
        .map(|id| {
            (
                id,
                building_of.remove(&id).unwrap_or_default(),
                roads_of.remove(&id).unwrap_or_default(),
                rails_of.remove(&id).unwrap_or_default(),
                lines_of.remove(&id).unwrap_or_default(),
                props_of.remove(&id).unwrap_or_default(),
                holes_of.remove(&id).unwrap_or_default(),
            )
        })
        .collect();
    let data_dir = input.pack_dir.parent().unwrap_or(input.pack_dir);
    let [moved, dropped] = [(); 2].map(|()| AtomicUsize::new(0));
    let [aside, gone] = [(); 2].map(|()| AtomicUsize::new(0));
    jobs.into_par_iter().try_for_each(
        |(id, buildings, roads, rails, lines, mut props, holes)| {
            let n = TERRAIN_CELLS as i32;
            let cell = TILE_SIZE / TERRAIN_CELLS as f64;
            let terrain: Vec<f32> = (0..=n)
                .flat_map(|j| (0..=n).map(move |i| (i, j)))
                .map(|(i, j)| {
                    let z = grader.graded(id.origin() + DVec2::new(i as f64, j as f64) * cell);
                    ((z * 64.0).round() / 64.0) as f32
                })
                .collect();
            props::scatter(&env, id, &terrain, &lines, &mut props);
            let [m, d] = props::clear_curbs(&env, &mut props);
            moved.fetch_add(m, Relaxed);
            dropped.fetch_add(d, Relaxed);
            let [m, d] = props::clear_tracks(&env, &mut props);
            aside.fetch_add(m, Relaxed);
            gone.fetch_add(d, Relaxed);
            let cover = env.landcover.as_ref().map_or(vec![], |l| {
                let cell = TILE_SIZE / COVER_SIDE as f64;
                let origin = id.origin() - COVER_MARGIN as f64 * cell;
                let mut w = l.window(origin, cell, COVER_SIDE + 2 * COVER_MARGIN);
                env.hide_streets(&mut w);
                w.pave_blocks();
                w.inside(COVER_MARGIN).cover()
            });
            let buildings = buildings
                .into_iter()
                .map(|i| pack_building(&env, &env.footprints[i]))
                .collect();
            let tile = Tile {
                id,
                terrain,
                holes,
                roads,
                rails,
                buildings,
                areas: env.zones.clip(id),
                lines,
                props,
                cover,
            };
            pack::save(&pack::tile_path(data_dir, id), &tile)
        },
    )?;
    info!("curbs: {moved:?} trees moved back, and {dropped:?} without room dropped");
    info!("tracks: {aside:?} props moved aside, and {gone:?} without room dropped");
    Ok(())
}

/// Cuts buildings which reach into the space of trains back, unless the track
/// runs inside.  Returns how many it cut.
fn clear_buildings(
    input: &Inputs,
    grader: &Grader,
    tracks: &SegIndex,
    footprints: &mut [Footprint],
) -> usize {
    /// Room for eaves, sills, and gutters beside the train.
    const GAP: f64 = 0.5;
    /// Farthest from a track that a train reaches.
    const REACH: f64 = 3.5;
    const TRAIN: f64 = 4.2;
    /// Least share left of a building whose corner is on the track.
    const CLIPPED: f64 = 0.9;
    footprints
        .par_iter_mut()
        .filter_map(|f| {
            let (lo, hi) = geom::bounds(f.outer.iter().copied());
            let area = AABB::from_corners((lo - REACH).to_array(), (hi + REACH).to_array());
            tracks.locate(area).next()?;
            let ring = || f.outer.iter().zip(f.outer.iter().cycle().skip(1));
            let inside = input.rails.edges.iter().any(|e| {
                e.pts.windows(2).any(|w| {
                    let near = w[0].max(w[1]).cmpge(lo).all() && w[0].min(w[1]).cmple(hi).all();
                    near && (geom::contains(&f.outer, w[0])
                        || ring().any(|(a, b)| geom::seg_cross(w[0], w[1], *a, *b).is_some()))
                })
            });
            let ground = grader.graded(f.center);
            let roof = ground + f.height.unwrap_or(4.0);
            let meet = |rail: f64, _| rail + TRAIN > ground && rail < roof;
            let parts =
                areas::beside_tracks(input, f.outer.clone(), f.holes.clone(), [GAP, 4.0], meet);
            let size = |p: &areas::Shape| geom::signed_area(&p.0).abs();
            let (outer, holes) = parts
                .into_iter()
                .max_by(|a, b| size(a).total_cmp(&size(b)))?;
            let whole = geom::signed_area(&f.outer).abs();
            let area = geom::signed_area(&outer).abs();
            // Tracks lead into sheds, but only clip the corners of others.
            if inside && area < CLIPPED * whole {
                return None;
            }
            let cut = outer != f.outer;
            f.area = area;
            (f.outer, f.holes) = (outer, holes);
            cut.then_some(())
        })
        .count()
}

fn pack_building(env: &Env, f: &Footprint) -> Building {
    let (kind, height, levels, mut roof) = buildings::finish(f, env.zones.at(f.center));
    // The photos of the roofs predate houses rebuilt after a fire.
    let seen = env
        .roofs
        .at(f.center)
        .filter(|_| f.source != Source::Rebuilt);
    if let Some(r) = seen
        && f.roof.is_none()
    {
        roof = r.shape(kind, roof);
    }
    // The ground as drawn, from the corners of the terrain cell.
    let cell = TILE_SIZE / TERRAIN_CELLS as f64;
    let ground: Vec<f64> = f
        .outer
        .iter()
        .map(|p| {
            let (q, t) = ((*p / cell).floor(), (*p / cell).fract_gl());
            let z = |x, y| env.grader.graded((q + DVec2::new(x, y)) * cell);
            let (a, b) = (
                z(0.0, 0.0).lerp(z(1.0, 0.0), t.x),
                z(0.0, 1.0).lerp(z(1.0, 1.0), t.x),
            );
            a.lerp(b, t.y)
        })
        .collect();
    let low = ground.iter().copied().fold(f64::MAX, f64::min);
    let mean = ground.iter().sum::<f64>() / ground.len() as f64;
    Building {
        footprint: Polygon {
            outer: f.outer.iter().map(|p| f2(*p)).collect(),
            holes: f
                .holes
                .iter()
                .map(|h| h.iter().map(|p| f2(*p)).collect())
                .collect(),
        },
        base: low as f32,
        height: (height + mean - low) as f32,
        min_height: if f.min_height > 0.0 {
            (f.min_height + mean - low) as f32
        } else {
            0.0
        },
        levels,
        kind,
        roof,
        color: f.color,
        roof_color: f.roof_color.or(seen.map(|r| r.color)),
        name: f.name.clone(),
    }
}
