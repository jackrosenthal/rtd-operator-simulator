//! Lists small raised islands in the finished pavement, and whether DRCOG's
//! survey of 2024 has an island there.  Also lists false corners: thin raised
//! ground which stands on surveyed pavement, but belongs to a corner or a
//! median.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use glam::DVec2;
use rayon::prelude::*;
use rtd_core::curbs::measured;
use rtd_core::geo::{self, TILE_SIZE};
use rtd_core::network::{Mode, Network};
use rtd_core::pack;
use rtd_core::world::{AreaKind, EdgeIx, LaneKind, RoadClass, RoadEdge, RoadGraph, Tile};
use rtd_world::surface::ribbon::{minor, platform};
use rtd_world::surface::{Ground, Level, Sheet, SurfaceBuilder, TileSurface};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::geom::{self, SegIndex};
use crate::pavement::{self, Shapes};

/// Meters from a bus's path within which a bus passes an island.
const PASSED: f64 = 12.0;
/// Meters within which an outline shapes an island.
const TOUCH: f64 = 0.6;
/// Points of each piece to look up in the survey.
const SAMPLES: usize = 12;
/// Largest hole, in square meters, of the surveyed pavement which is an island
/// instead of a block.
const HOLE: f64 = 3000.0;

/// Widest raised ground, in meters, which counts as thin.
const THIN: f64 = 4.0;
/// Meters between the places along a curb to measure.
const STEP: f64 = 0.5;
/// Meters from one place of a false corner to the next.
const NEXT: f64 = 2.0;
/// Smallest false corner in square meters.
const LEAST: f64 = 1.0;

/// A place where raised ground is thin.
struct Thin {
    at: DVec2,
    /// Share of the ground's area.
    area: f64,
    road: Option<EdgeIx>,
}

/// Connected raised ground in one tile.
struct Piece {
    area: f64,
    curbed: bool,
    /// Reaches the edge of the ground, e.g., of a deck.
    open: bool,
    /// Middles of the largest triangles, and their areas.
    at: Vec<(DVec2, f64)>,
    /// Roads around the piece.
    roads: FxHashSet<EdgeIx>,
    apron: bool,
    measured: bool,
    sides: Vec<Side>,
}

/// Where a piece meets the side of a tile.
struct Side {
    /// Sheet, axis, and place of the side.
    key: (u32, u8, i32, i32),
    from: f32,
    to: f32,
}

fn root(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

fn join(parent: &mut [u32], a: u32, b: u32) {
    let (a, b) = (root(parent, a), root(parent, b));
    parent[a.max(b) as usize] = a.min(b);
}

fn level(g: Ground) -> bool {
    matches!(g, Ground::Road(_) | Ground::Gutter | Ground::TrackSlab)
}

/// The side of the tile along which both points lie.
fn side(id: geo::TileId, part: u32, a: [f32; 2], b: [f32; 2]) -> Option<Side> {
    let size = TILE_SIZE as f32;
    let (axis, far) = [(0, 0.0), (0, size), (1, 0.0), (1, size)]
        .into_iter()
        .find(|&(axis, at)| a[axis] == at && b[axis] == at)?;
    let id = [id.x, id.y];
    let (p, q) = (a[1 - axis], b[1 - axis]);
    Some(Side {
        key: (
            part,
            axis as u8,
            id[axis] + i32::from(far > 0.0),
            id[1 - axis],
        ),
        from: p.min(q),
        to: p.max(q),
    })
}

fn pieces(tile: &Tile, sheet: &Sheet, most: f64) -> Vec<Piece> {
    let origin = tile.id.origin();
    let flat = |v: u32| {
        let p = sheet.positions[v as usize];
        [p.x, p.y]
    };
    let world = |v: u32| {
        let p = flat(v).map(f64::from);
        origin + DVec2::from(p)
    };
    let mut across: FxHashMap<[u32; 2], [u32; 2]> = FxHashMap::default();
    for (i, t) in sheet.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            let pair = across.entry([a.min(b), a.max(b)]).or_insert([u32::MAX; 2]);
            pair[usize::from(pair[0] != u32::MAX)] = i as u32;
        }
    }
    let raised = |i: u32| !level(sheet.triangles[i as usize].ground);
    let mut parent: Vec<u32> = (0..sheet.triangles.len() as u32).collect();
    for &[a, b] in across.values() {
        if b != u32::MAX && raised(a) && raised(b) {
            join(&mut parent, a, b);
        }
    }
    let mut out: FxHashMap<u32, (Piece, Vec<u32>)> = FxHashMap::default();
    for (i, t) in sheet.triangles.iter().enumerate() {
        if level(t.ground) {
            continue;
        }
        let (p, corners) = out.entry(root(&mut parent, i as u32)).or_insert_with(|| {
            let piece = Piece {
                area: 0.0,
                curbed: false,
                open: false,
                at: vec![],
                roads: FxHashSet::default(),
                apron: false,
                measured: false,
                sides: vec![],
            };
            (piece, vec![])
        });
        let [a, b, c] = t.v.map(world);
        let area = (b - a).perp_dot(c - a) / 2.0;
        p.area += area;
        p.curbed |= matches!(t.ground, Ground::CurbFace | Ground::CurbTop);
        if p.area <= most {
            p.at.push(((a + b + c) / 3.0, area));
            corners.extend(t.v);
        }
    }
    for (&[a, b], &[i, j]) in &across {
        let ends = [i, j].map(|i| (i != u32::MAX).then_some(i));
        let up = ends.into_iter().flatten().find(|&i| raised(i));
        let Some(up) = up else { continue };
        let Some((p, _)) = out.get_mut(&root(&mut parent, up)) else {
            continue;
        };
        if j == u32::MAX {
            match side(tile.id, sheet.part, flat(a), flat(b)) {
                Some(s) => p.sides.push(s),
                None => p.open = true,
            }
        } else if let Some(&down) = [i, j].iter().find(|&&i| !raised(i)) {
            p.roads.extend(sheet.triangles[down as usize].edge);
        }
    }
    let ring = |r: &Vec<[f32; 2]>| -> Vec<DVec2> {
        let mut r: Vec<DVec2> = r.iter().map(|p| DVec2::from(p.map(f64::from))).collect();
        r.extend(r.first().copied());
        r
    };
    let aprons: Vec<Vec<DVec2>> = tile
        .areas
        .iter()
        .filter(|a| a.kind == AreaKind::Roadway)
        .flat_map(|a| std::iter::once(&a.shape.outer).chain(&a.shape.holes))
        .map(ring)
        .collect();
    let touches = |line: &[DVec2], corners: &[u32]| {
        line.windows(2).any(|w| {
            corners
                .iter()
                .any(|&v| geom::seg_dist(world(v), w[0], w[1]).0 < TOUCH)
        })
    };
    out.into_values()
        .map(|(mut p, corners)| {
            if p.area > most {
                p.at.clear();
            } else {
                p.apron = aprons.iter().any(|r| touches(r, &corners));
                p.measured = measured().curbs.iter().any(|c| touches(&c.line, &corners));
                p.at.sort_by(|a, b| b.1.total_cmp(&a.1));
                p.at.truncate(SAMPLES);
            }
            p
        })
        .collect()
}

/// Measures across the raised ground from every curb.
fn thin(tile: &Tile, sheet: &Sheet) -> Vec<Thin> {
    let origin = tile.id.origin();
    let world = |v: u32| {
        let p = sheet.positions[v as usize];
        origin + DVec2::new(p.x.into(), p.y.into())
    };
    let mut roads: FxHashMap<[u32; 2], Option<EdgeIx>> = FxHashMap::default();
    for t in sheet.triangles.iter().filter(|t| level(t.ground)) {
        for k in 0..3 {
            roads.insert([t.v[k], t.v[(k + 1) % 3]], t.edge);
        }
    }
    // Raised ground lies to the left.
    let rims: Vec<([DVec2; 2], Option<EdgeIx>)> = sheet
        .triangles
        .iter()
        .filter(|t| !level(t.ground))
        .flat_map(|t| (0..3).map(|k| [t.v[k], t.v[(k + 1) % 3]]))
        .filter_map(|[a, b]| Some(([world(a), world(b)], *roads.get(&[b, a])?)))
        .collect();
    let index = geom::index(rims.iter().map(|r| (0, &r.0[..])));
    let mut out = vec![];
    for &([a, b], road) in &rims {
        let along = b - a;
        let across = geom::left(along.normalize_or_zero());
        let n = (along.length() / STEP).ceil().max(1.0);
        for k in 0..n as usize {
            let from = a + along * ((k as f64 + 0.5) / n) + across * 0.02;
            let to = from + across * THIN;
            let (lo, hi) = (from.min(to), from.max(to));
            let far = index
                .locate(rstar::AABB::from_corners(lo.to_array(), hi.to_array()))
                .filter_map(|s| geom::seg_cross(from, to, s.a, s.b))
                .map(|(t, _)| t * THIN)
                .fold(f64::MAX, f64::min);
            if far < THIN {
                out.push(Thin {
                    at: from + across * far / 2.0,
                    // The curb across from here measures the same ground.
                    area: far / 2.0 * along.length() / n,
                    road,
                });
            }
        }
    }
    out
}

/// Joins places which lie close together.
fn corners(mut thin: Vec<Thin>) -> Vec<Vec<Thin>> {
    let cell = |p: DVec2| (p / NEXT).floor().as_ivec2();
    let mut cells: FxHashMap<glam::IVec2, Vec<u32>> = FxHashMap::default();
    for (i, t) in thin.iter().enumerate() {
        cells.entry(cell(t.at)).or_default().push(i as u32);
    }
    let mut parent: Vec<u32> = (0..thin.len() as u32).collect();
    for (i, t) in thin.iter().enumerate() {
        for d in (-1..=1).flat_map(|y| (-1..=1).map(move |x| glam::IVec2::new(x, y))) {
            for &j in cells.get(&(cell(t.at) + d)).into_iter().flatten() {
                if thin[j as usize].at.distance(t.at) < NEXT {
                    join(&mut parent, i as u32, j);
                }
            }
        }
    }
    let mut out: BTreeMap<u32, Vec<Thin>> = BTreeMap::new();
    for i in (0..thin.len()).rev() {
        let t = thin.pop().expect("one for each number");
        out.entry(root(&mut parent, i as u32)).or_default().push(t);
    }
    out.into_values().collect()
}

/// Rings, whether they bound a median, and the corners of a box around them.
type Outline<'a> = (&'a [Vec<DVec2>], bool, DVec2, DVec2);

struct Survey<'a> {
    shapes: Vec<Outline<'a>>,
}

/// What the survey has at an island.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Found {
    Island,
    /// Beside the pavement, e.g., the sidewalk at a corner.
    Beside,
    Pavement,
    /// No pavement nearby.
    Unsurveyed,
}

impl<'a> Survey<'a> {
    fn new(shapes: &'a Shapes) -> Self {
        let shapes = shapes
            .par_iter()
            .map(|(rings, median)| {
                let (lo, hi) = geom::bounds(rings.iter().flatten().copied());
                (&rings[..], *median, lo, hi)
            })
            .collect();
        Self { shapes }
    }

    fn at(near: &[&Outline], p: DVec2) -> Option<Found> {
        let (mut paved, mut hole) = (false, f64::MAX);
        for (rings, median, _, _) in near {
            let holding = rings.iter().filter(|r| geom::contains(r, p));
            let (n, least) = holding.fold((0, f64::MAX), |(n, least), r| {
                (n + 1, least.min(geom::signed_area(r).abs()))
            });
            if *median && n % 2 == 1 {
                return Some(Found::Island);
            }
            paved |= n % 2 == 1;
            if n > 0 && n % 2 == 0 {
                hole = hole.min(least);
            }
        }
        match (paved, hole < HOLE) {
            (true, _) => Some(Found::Pavement),
            (_, true) => Some(Found::Island),
            _ => None,
        }
    }

    /// Whether an island lies so close that lanes may miss the real place.
    fn missed(near: &[&Outline], p: DVec2) -> bool {
        const MISS: [f64; 3] = [1.0, 2.5, 4.0];
        let turn = |k: i32| DVec2::from_angle(f64::from(k) * std::f64::consts::TAU / 8.0);
        let mut around = (0..8).flat_map(|k| MISS.map(|r| p + turn(k) * r));
        around.any(|q| Self::at(near, q) == Some(Found::Island))
    }

    /// Shapes within `around` meters of the points.
    fn near(&self, at: impl Iterator<Item = DVec2>, around: f64) -> Vec<&Outline<'a>> {
        let (lo, hi) = geom::bounds(at);
        let (lo, hi) = (lo - around, hi + around);
        let near = self.shapes.iter();
        near.filter(|s| s.2.cmple(hi).all() && s.3.cmpge(lo).all())
            .collect()
    }

    fn find(&self, at: &[(DVec2, f64)]) -> Found {
        const AROUND: f64 = 15.0;
        let near = self.near(at.iter().map(|p| p.0), AROUND);
        let mut shares: BTreeMap<Option<Found>, f64> = BTreeMap::new();
        for &(p, area) in at {
            *shares.entry(Self::at(&near, p)).or_default() += area;
        }
        let best = shares.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
        best.and_then(|b| b.0).unwrap_or_else(|| {
            let turn = |k: i32| DVec2::from_angle(f64::from(k) * std::f64::consts::TAU / 12.0);
            let around = (0..12).flat_map(|k| [6.0, AROUND].map(|r| at[0].0 + turn(k) * r));
            let mut around = around.map(|p| Self::at(&near, p));
            if around.any(|f| f.is_some()) {
                Found::Beside
            } else {
                Found::Unsurveyed
            }
        })
    }
}

/// Gaps between the lanes of streets where the survey shows only paint.
/// Streets in `rebuilt` have changed since.
pub fn painted(surface: &SurfaceBuilder, outlines: &Shapes, rebuilt: &SegIndex) -> Vec<Vec<DVec2>> {
    /// Largest gap to pave, in square meters.
    const MOST: f64 = 300.0;
    /// Largest share of a gap's outline which may have a surveyed island close.
    const SHARE: f64 = 0.3;
    /// Meters from a rebuilt street.
    const NEW: f64 = 20.0;
    let survey = Survey::new(outlines);
    let paint = |gap: &Vec<DVec2>| {
        let ring = || gap.iter().zip(gap.iter().cycle().skip(1));
        let spots: Vec<(DVec2, f64)> = ring()
            .flat_map(|(&a, &b)| {
                let n = a.distance(b).ceil().max(1.0) as usize;
                let inside = geom::left((b - a).normalize_or_zero()) * 0.2;
                (0..n).map(move |k| {
                    let t = (k as f64 + 0.5) / n as f64;
                    (a.lerp(b, t) + inside, a.distance(b) / n as f64)
                })
            })
            .collect();
        let new = |p: DVec2| {
            let mut near = rebuilt.locate(geom::around(p, NEW));
            near.any(|s| geom::seg_dist(p, s.a, s.b).0 < NEW)
        };
        if survey.find(&spots) != Found::Pavement || spots.iter().any(|s| new(s.0)) {
            return false;
        }
        let near = survey.near(spots.iter().map(|s| s.0), 5.0);
        let missed = spots.iter().filter(|s| Survey::missed(&near, s.0));
        let missed = missed.count();
        (missed as f64) < SHARE * spots.len() as f64
    };
    let gaps = tiles(&surface.roads)
        .into_par_iter()
        .flat_map_iter(|t| surface.gaps(t, MOST));
    gaps.filter(paint).collect()
}

/// Tiles with streets.
fn tiles(g: &RoadGraph) -> Vec<geo::TileId> {
    let points = g.edges.iter().flat_map(|e| &e.points);
    let mut tiles: Vec<geo::TileId> = points
        .map(|p| geo::TileId::containing(DVec2::new(p[0].into(), p[1].into())))
        .collect();
    tiles.sort_by_key(|t| (t.x, t.y));
    tiles.dedup();
    tiles
}

/// What makes an island: a platform or a median in the lane list, a measured
/// curb, a bus's turn, a driveway, or only a gap between streets.
fn cause(g: &RoadGraph, p: &Piece) -> &'static str {
    let edges = || p.roads.iter().map(|e| &g.edges[e.ix()]);
    if edges().any(|e| platform(e).is_some()) {
        "platform"
    } else if p.measured {
        "measured"
    } else if edges().any(|e| e.lanes.iter().any(|l| l.kind == LaneKind::Median)) {
        "median"
    } else if p.apron {
        "apron"
    } else if edges().any(|e| minor(e.class)) {
        "driveway"
    } else {
        "gap"
    }
}

/// Joins the pieces which meet at the sides of tiles.
fn whole(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut parent: Vec<u32> = (0..pieces.len() as u32).collect();
    let mut meets: FxHashMap<_, Vec<(f32, f32, u32)>> = FxHashMap::default();
    for (i, p) in pieces.iter().enumerate() {
        for s in &p.sides {
            meets
                .entry(s.key)
                .or_default()
                .push((s.from, s.to, i as u32));
        }
    }
    for list in meets.values_mut() {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (k, a) in list.iter().enumerate() {
            for b in list[k + 1..].iter().take_while(|b| b.0 < a.1) {
                join(&mut parent, a.2, b.2);
            }
        }
    }
    let mut out: BTreeMap<u32, Piece> = BTreeMap::new();
    for (i, p) in pieces.into_iter().enumerate() {
        match out.entry(root(&mut parent, i as u32)) {
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(p);
            }
            std::collections::btree_map::Entry::Occupied(mut o) => {
                let o = o.get_mut();
                o.area += p.area;
                o.curbed |= p.curbed;
                o.open |= p.open;
                o.apron |= p.apron;
                o.measured |= p.measured;
                o.at.extend(p.at);
                o.roads.extend(p.roads);
            }
        }
    }
    out.into_values().collect()
}

/// Writes every island of up to `most` square meters to `out`, and prints how
/// many there are of each kind.
pub fn report(data: &Path, most: f64, out: &Path) -> Result<()> {
    let folder = data.join("pack");
    let graph: Arc<RoadGraph> = Arc::new(pack::load(&folder.join("roads.bin"))?);
    let network: Network = pack::load(&folder.join("network.bin"))?;
    let builder = SurfaceBuilder::new(
        graph.clone(),
        Arc::new(pack::load(&folder.join("rails.bin"))?),
    )
    .with_stored(data);
    let files = std::fs::read_dir(folder.join("tiles"))
        .context("the pack has no tiles")?
        .map(|f| Ok(f?.path()))
        .collect::<Result<Vec<_>>>()?;
    let found = files
        .par_iter()
        .map(|f| -> Result<_> {
            let tile: Tile = pack::load(f)?;
            let surface: TileSurface = builder.build(&tile);
            let sheets = || surface.sheets.iter();
            let pieces: Vec<Piece> = sheets().flat_map(|s| pieces(&tile, s, most)).collect();
            let base = sheets().filter(|s| s.level == Level::Base);
            let thin: Vec<Thin> = base.flat_map(|s| thin(&tile, s)).collect();
            Ok((pieces, thin))
        })
        .collect::<Result<Vec<_>>>()?;
    let (pieces, thin): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let mut islands = whole(pieces.into_iter().flatten().collect());
    islands.retain(|p| p.curbed && !p.open && p.area <= most && !p.at.is_empty());

    let mut driven: Vec<usize> = network
        .patterns
        .iter()
        .filter(|p| network.routes[p.route.ix()].mode == Mode::Bus)
        .map(|p| p.shape.ix())
        .collect();
    driven.sort();
    driven.dedup();
    let paths: Vec<Vec<DVec2>> = driven
        .iter()
        .map(|&i| {
            let path = network.shapes[i].path.iter();
            path.map(|p| DVec2::new(p[0].into(), p[1].into())).collect()
        })
        .collect();
    let paths: SegIndex = geom::index(paths.iter().map(|p| (0, &p[..])));
    let bus = |at: &[(DVec2, f64)]| {
        at.iter().any(|&(q, _)| {
            paths
                .locate(geom::around(q, PASSED))
                .any(|s| geom::seg_dist(q, s.a, s.b).0 < PASSED)
        })
    };
    let shapes = pavement::load(data)?;
    let survey = Survey::new(&shapes);
    let mut rows: Vec<(bool, Found, &'static str, &Piece)> = islands
        .par_iter()
        .map(|p| (bus(&p.at), survey.find(&p.at), cause(&graph, p), p))
        .collect();
    rows.sort_by(|a, b| {
        let place = |p: &Piece| (p.at[0].0.x, p.at[0].0.y);
        (b.0, b.1, a.2)
            .cmp(&(a.0, a.1, b.2))
            .then(place(a.3).partial_cmp(&place(b.3)).unwrap())
    });

    // False corners are not small islands, which have rows of their own.
    let held: FxHashSet<[i32; 2]> = islands
        .iter()
        .flat_map(|p| p.at.iter().map(|q| q.0.floor().as_ivec2().to_array()))
        .collect();
    let thin = thin.into_iter().flatten().collect();
    let mut false_corners: Vec<(Vec<Thin>, bool)> = corners(thin)
        .into_par_iter()
        .filter_map(|c| {
            let near = survey.near(c.iter().map(|t| t.at), 5.0);
            let on = |p: DVec2| Survey::at(&near, p) == Some(Found::Pavement);
            // Neither source is exact.
            let sure = |p: DVec2| {
                let ways = [DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y];
                on(p) && ways.iter().all(|w| on(p + w * 0.7))
            };
            let c: Vec<Thin> = c.into_iter().filter(|t| sure(t.at)).collect();
            let missed = c.iter().any(|t| Survey::missed(&near, t.at));
            (c.iter().map(|t| t.area).sum::<f64>() >= LEAST).then_some((c, missed))
        })
        .collect();
    false_corners.retain(|(c, _)| {
        !c.iter()
            .any(|t| held.contains(&t.at.floor().as_ivec2().to_array()))
    });

    let mut table = String::from("lat\tlon\tm2\tsurvey\tcause\tbus\tstreets\n");
    let mut counts: BTreeMap<(&str, Found), [usize; 2]> = BTreeMap::new();
    let mut thin_counts: BTreeMap<&str, [usize; 2]> = BTreeMap::new();
    for (bus, found, cause, p) in rows {
        counts.entry((cause, found)).or_default()[usize::from(bus)] += 1;
        let (lat, lon) = geo::unproject(p.at[0].0);
        let mut names: Vec<&str> = p
            .roads
            .iter()
            .filter_map(|e| graph.edges[e.ix()].name)
            .map(|n| &graph.names[n as usize][..])
            .collect();
        names.sort();
        names.dedup();
        writeln!(
            table,
            "{lat:.6}\t{lon:.6}\t{:.1}\t{found:?}\t{cause}\t{}\t{}",
            p.area,
            if bus { "yes" } else { "no" },
            names.join(", ")
        )?;
    }
    for (c, missed) in &false_corners {
        let area: f64 = c.iter().map(|t| t.area).sum();
        let at = c[c.len() / 2].at;
        let passed = bus(&c.iter().map(|t| (t.at, t.area)).collect::<Vec<_>>());
        let edges = || {
            c.iter()
                .filter_map(|t| t.road)
                .map(|e| &graph.edges[e.ix()])
        };
        let one_way = |e: &RoadEdge| e.lanes.iter().all(|l| l.forward);
        let name = edges().next().and_then(|e| e.name);
        let several = edges().any(|e| !std::ptr::eq(e, edges().next().unwrap_or(e)));
        let cause = if edges().any(|e| platform(e).is_some()) {
            "platform"
        } else if edges().any(|e| e.lanes.iter().any(|l| l.kind == LaneKind::Median)) {
            "median"
        } else if *missed {
            "beside an island"
        } else if edges().any(|e| minor(e.class)) {
            "drive"
        } else if edges().any(|e| e.link || e.class == RoadClass::Motorway) {
            "ramp"
        } else if several && edges().all(|e| one_way(e) && e.name == name) {
            "between carriageways"
        } else {
            "corner"
        };
        let mut names: Vec<&str> = edges()
            .filter_map(|e| e.name)
            .map(|n| &graph.names[n as usize][..])
            .collect();
        names.sort();
        names.dedup();
        let (lat, lon) = geo::unproject(at);
        thin_counts.entry(cause).or_default()[usize::from(passed)] += 1;
        writeln!(
            table,
            "{lat:.6}\t{lon:.6}\t{area:.1}\tPavement\tthin {cause}\t{}\t{}",
            if passed { "yes" } else { "no" },
            names.join(", ")
        )?;
    }
    std::fs::write(out, table).with_context(|| format!("writing {}", out.display()))?;
    println!("cause\tsurvey\tby buses\telsewhere");
    for ((cause, found), [other, bus]) in counts {
        println!("{cause}\t{found:?}\t{bus}\t{other}");
    }
    for (cause, n) in thin_counts {
        println!("thin {cause}\tPavement\t{}\t{}", n[1], n[0]);
    }
    Ok(())
}
