//! The finished ground: pavement, curbs, sidewalks, track beds, decks, and
//! terrain, as one triangle mesh per tile.  `rtd-procgen` draws the triangles,
//! and ground queries read the same ones, so wheels meet what the player sees.

mod arrange;
mod build;
mod code;
pub mod cover;
mod creek;
pub mod crosswalk;
pub mod cut;
mod field;
pub mod freeride;
pub mod halls;
pub mod junction;
mod lay;
mod links;
pub mod paved;
mod plan;
pub mod platform;
mod query;
mod relief;
pub mod ribbon;
mod stored;
pub mod ways;
mod yards;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use glam::{DVec2, Vec3};
use rtd_core::curbs::{Curb, Slab, measured};
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::{AreaKind, EdgeIx, Horizon, RailEdgeIx, RailGraph, RoadGraph, Surface, Tile};
use rustc_hash::FxHashMap;

pub use build::GUTTER;
pub use creek::{Creek, DEPTH as CREEK_DEPTH, creeks};
pub use field::{BALLAST, CROWN, CURB, elevation};

pub use query::Hit;
pub use relief::{Relief, SIDE as RELIEF_SIDE};

/// What the ground is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Ground {
    Road(Surface),
    /// Concrete pan between the pavement and the curb.
    Gutter,
    CurbFace,
    CurbTop,
    /// Upright side of a cut, e.g., the approach to a tunnel.
    Wall,
    Sidewalk,
    /// Unit pavers where people walk, as along 16th Street.
    Paving,
    /// Paved trail or bike path.
    Path,
    /// Unpaved footpath.
    Trail,
    /// Sloped walk from a crosswalk up to the sidewalk.
    CurbRamp,
    Tactile,
    /// Raised median, or a traffic island.
    Median {
        planted: bool,
    },
    /// Concrete slab at a bus stop.
    BusPad,
    /// Slab or panels around rails, level with the rail heads.
    TrackSlab,
    Ballast,
    /// Unpaved strip beside a road without a curb.
    Shoulder,
    Platform,
    /// Open land, by land use; `None` where the map does not say.
    Land(Option<AreaKind>),
}

impl Ground {
    /// Whether this is part of a road, up to the top of the curb.
    pub fn street(self) -> bool {
        matches!(
            self,
            Ground::Road(_) | Ground::Gutter | Ground::CurbFace | Ground::CurbTop
        )
    }
}

/// One sheet of connected ground.  A tile has a base sheet, plus sheets for
/// bridge decks, tunnels, and walkways over or under the base.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// Meters from the tile's southwest corner; `z` is absolute.
    pub positions: Vec<Vec3>,
    pub triangles: Vec<Triangle>,
    pub level: Level,
    /// Bridge or tunnel that the sheet belongs to, and 0 for the base; see
    /// [`SurfaceBuilder::part`].
    pub part: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Base,
    Bridge,
    Tunnel,
}

#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    /// Counterclockwise from above.
    pub v: [u32; 3],
    pub ground: Ground,
    /// Road the triangle belongs to.
    pub edge: Option<EdgeIx>,
}

#[derive(Clone, Debug)]
pub struct TileSurface {
    pub id: TileId,
    pub sheets: Vec<Sheet>,
    /// The same sheets without curbs, gutters, and ramps, to draw in the
    /// distance.
    pub coarse: Vec<Sheet>,
    /// Whether a survey shaped the land, so that cliffs and ledges are real.
    pub surveyed: bool,
    /// Rail platforms, which stand on the ground and have no sheet.
    pub decks: Vec<platform::Deck>,
    raised: Vec<platform::Raised>,
    grid: query::Grid,
}

/// Whether a measured outline reaches the tile at `origin`.
fn reaches(origin: DVec2, points: &[DVec2]) -> bool {
    let (lo, hi) = (origin - build::MARGIN, origin + TILE_SIZE + build::MARGIN);
    points
        .iter()
        .any(|p| p.cmpge(lo).all() && p.cmple(hi).all())
}

/// Measured curbs which shape the tile at `origin`.
fn curbs_near(origin: DVec2) -> impl Iterator<Item = &'static Curb> {
    let curbs = measured().curbs.iter();
    curbs.filter(move |c| reaches(origin, &c.line))
}

fn slabs_near(origin: DVec2) -> impl Iterator<Item = &'static Slab> {
    let slabs = measured().slabs.iter();
    slabs.filter(move |s| reaches(origin, &s.ring))
}

/// Lookups shared by every tile's build.
pub struct SurfaceBuilder {
    pub roads: Arc<RoadGraph>,
    pub rails: Arc<RailGraph>,
    horizon: Option<Arc<Horizon>>,
    road_index: Index,
    rail_index: Index,
    /// 0 for the base sheet, else the bridge or tunnel that holds the edge.
    road_group: Vec<u32>,
    rail_group: Vec<u32>,
    group_level: Vec<Level>,
    arms: Vec<OnceLock<Vec<junction::Arm>>>,
    curbs: Vec<bool>,
    poured: OnceLock<links::Poured>,
    sunken: cut::Sunken,
    /// Where the pack with finished surfaces lies.
    stored: Option<PathBuf>,
}

impl SurfaceBuilder {
    pub fn new(roads: Arc<RoadGraph>, rails: Arc<RailGraph>) -> Self {
        let mut group_level = vec![Level::Base];
        let level = |bridge: bool, tunnel: bool| match (bridge, tunnel) {
            (true, _) => Level::Bridge,
            (_, true) => Level::Tunnel,
            _ => Level::Base,
        };
        let road_index = Index::new(roads.edges.iter().map(|e| &e.points[..]));
        let road_group = groups(
            roads.nodes.len(),
            &stacked(&roads, &road_index),
            roads.edges.iter().map(|e| {
                // Footbridges stand apart from road bridges.
                let class = u8::from(ribbon::drivable(e.class));
                (e.from.0, e.to.0, level(e.bridge, e.tunnel), class)
            }),
            &mut group_level,
        );
        let rail_group = groups(
            rails.nodes.len(),
            &FxHashMap::default(),
            rails
                .edges
                .iter()
                .map(|e| (e.from.0, e.to.0, level(e.bridge, e.tunnel), 0)),
            &mut group_level,
        );
        let (road_index, curbs) = std::thread::scope(|s| {
            let curbs = s.spawn(|| curbs(&roads));
            let index = Index::new(roads.edges.iter().map(|e| &e.points[..]));
            (index, curbs.join().expect("a loader thread panicked"))
        });
        let sunken = cut::Sunken::new(&roads, |lo, hi| road_index.within(lo, hi));
        Self {
            sunken,
            road_index,
            rail_index: Index::new(rails.edges.iter().map(|e| &e.points[..])),
            road_group,
            rail_group,
            group_level,
            horizon: None,
            stored: None,
            curbs,
            poured: OnceLock::new(),
            arms: roads.junctions.iter().map(|_| OnceLock::new()).collect(),
            roads,
            rails,
        }
    }

    /// Knows which roads the hills shade, for [`SurfaceBuilder::cover`].
    pub fn with_horizon(self, horizon: Arc<Horizon>) -> Self {
        Self {
            horizon: Some(horizon),
            ..self
        }
    }

    /// Reads the surface from the pack, or lays out the tile, which takes far
    /// longer.  Runs on any thread.  Deterministic, and seamless with the
    /// neighbors.
    pub fn build(&self, tile: &Tile) -> TileSurface {
        let surface = self.stored(tile).unwrap_or_else(|| {
            let (sheets, coarse) = build::sheets(self, tile, None);
            TileSurface::new(tile.id, sheets, coarse)
        });
        let surface = yards::level_halls(self.lay_walk(surface));
        TileSurface {
            decks: self.decks(tile),
            raised: self.raised(tile),
            ..surface
        }
    }

    /// Outlines, in world meters, of the raised ground of up to `most` square
    /// meters which the streets of a tile enclose.
    pub fn gaps(&self, tile: TileId, most: f64) -> Vec<Vec<DVec2>> {
        build::gaps(self, tile, most)
    }

    /// How the edge's lanes and pavement change along the way.
    pub fn drift(&self, edge: EdgeIx) -> ribbon::Drift {
        ribbon::Drift::new(&self.roads, edge).with_curbs(&self.roads, edge, &self.curbs)
    }

    /// A path on a bridge or in a tunnel.  Beside a road on the same kind of
    /// structure, the path lies level with the road's sidewalk.
    pub fn path(&self, edge: EdgeIx, origin: DVec2) -> ribbon::Ribbon {
        const STEP: f64 = 4.0;
        let g = &*self.roads;
        let r = ribbon::Ribbon::new(g, edge, origin, &ribbon::Drift::default(), |_| false);
        let e = &g.edges[edge.ix()];
        let reach = |q: DVec2| (q + origin - 30.0, q + origin + 30.0);
        let (lo, hi) =
            r.p.iter()
                .map(|&q| reach(q))
                .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |a, b| {
                    (a.0.min(b.0), a.1.max(b.1))
                });
        let roads: Vec<&rtd_core::world::RoadEdge> = self
            .road_index
            .within(lo, hi)
            .into_iter()
            .map(|i| &g.edges[i as usize])
            .filter(|o| ribbon::drivable(o.class) && (o.bridge, o.tunnel) == (e.bridge, e.tunnel))
            .collect();
        let level = |q: DVec2, z: f64, dir: DVec2| {
            let (mut gap, mut top) = (f64::MAX, z);
            for o in &roads {
                for w in o.points.windows(2) {
                    let (a, b) = (ribbon::xy(w[0]) - origin, ribbon::xy(w[1]) - origin);
                    let d = b - a;
                    let t = ((q - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                    let half = o.width() as f64 / 2.0;
                    let past = q.distance(a + d * t) - half;
                    let road = w[0][2] as f64 + (w[1][2] - w[0][2]) as f64 * t;
                    let beside = d.normalize_or_zero().dot(dir).abs() > 0.9 && past > -0.5;
                    if beside && past < gap && (road - z).abs() < 5.0 {
                        (gap, top) = (past, road - CROWN * half + CURB);
                    }
                }
            }
            let k = (1.0 - (gap - 4.0) / 4.0).clamp(0.0, 1.0);
            z + (top - z) * k
        };
        let mut out = ribbon::Ribbon {
            p: vec![],
            z: vec![],
            s: vec![],
            n: vec![],
            half: vec![],
            aside: vec![],
            bank: vec![],
            trench: vec![],
            curbed: false,
            minor: true,
            rank: u8::MAX,
            ..r
        };
        for i in 1..r.p.len() {
            let (a, b) = (r.p[i - 1], r.p[i]);
            let k = (a.distance(b) / STEP).ceil().max(1.0) as usize;
            let last = usize::from(i + 1 == r.p.len());
            for j in 0..k + last {
                let t = j as f64 / k as f64;
                let q = a.lerp(b, t);
                let z = r.z[i - 1] + (r.z[i] - r.z[i - 1]) * t;
                out.z.push(level(q, z, (b - a).normalize_or_zero()));
                out.p.push(q);
                out.s.push(r.s[i - 1] + (r.s[i] - r.s[i - 1]) * t);
                out.half.push(r.half[i - 1]);
                out.aside.push(0.0);
                out.bank.push(0.0);
                out.trench.push(false);
            }
        }
        out.n = ribbon::normals(&out.p);
        out
    }

    /// The [`Sheet::part`] that carries a road.
    pub fn part(&self, edge: EdgeIx) -> u32 {
        self.road_group[edge.ix()]
    }

    /// The [`Sheet::part`] that carries a track.
    pub fn rail_part(&self, edge: RailEdgeIx) -> u32 {
        self.rail_group[edge.ix()]
    }

    /// Tracks with a point within the box of world coordinates, in order.
    pub fn rails_within(&self, lo: DVec2, hi: DVec2) -> Vec<RailEdgeIx> {
        self.rail_index
            .within(lo, hi)
            .into_iter()
            .map(RailEdgeIx)
            .collect()
    }

    /// Edges with a point within the box of world coordinates, in order.
    pub fn edges_within(&self, lo: DVec2, hi: DVec2) -> Vec<EdgeIx> {
        self.road_index
            .within(lo, hi)
            .into_iter()
            .map(EdgeIx)
            .collect()
    }
}

/// Which edges have curbs.
fn curbs(g: &RoadGraph) -> Vec<bool> {
    let cell = |p: [f32; 3]| (ribbon::xy(p) / INDEX_CELL).floor().as_ivec2();
    let mut meets: FxHashMap<glam::IVec2, u32> = FxHashMap::default();
    for n in &g.nodes {
        let streets = |e: &&EdgeIx| ribbon::street(g.edges[e.ix()].class);
        if n.edges.iter().filter(streets).count() > 2 {
            *meets.entry(cell(n.pos)).or_default() += 1;
        }
    }
    let built_up = |e: &rtd_core::world::RoadEdge| {
        let c = cell(e.points[e.points.len() / 2]);
        let around = (-2..=2).flat_map(|y| (-2..=2).map(move |x| glam::IVec2::new(x, y)));
        around.filter_map(|d| meets.get(&(c + d))).sum::<u32>() >= 8
    };
    g.edges
        .iter()
        .map(|e| ribbon::curbed(e, built_up(e)))
        .collect()
}

/// Bridges which pass over each other, by edge, e.g., the ramps of one
/// interchange.
fn stacked(g: &RoadGraph, index: &Index) -> FxHashMap<u32, Vec<u32>> {
    /// Least height between the decks, in meters.
    const APART: f64 = 2.5;
    let mut out: FxHashMap<u32, Vec<u32>> = FxHashMap::default();
    let deck = |e: &rtd_core::world::RoadEdge| e.bridge && ribbon::drivable(e.class);
    for (i, a) in g.edges.iter().enumerate().filter(|(_, e)| deck(e)) {
        let pts = a.points.iter().map(|p| ribbon::xy(*p));
        let (lo, hi) = pts.fold((DVec2::MAX, DVec2::MIN), |b, p| (b.0.min(p), b.1.max(p)));
        for j in index.within(lo, hi).into_iter().filter(|j| *j > i as u32) {
            let b = &g.edges[j as usize];
            let meet = [a.from, a.to].iter().any(|n| [b.from, b.to].contains(n));
            if !deck(b) || meet {
                continue;
            }
            let over = a.points.windows(2).any(|u| {
                b.points.windows(2).any(|v| {
                    let [p, q] = [u[0], v[0]].map(ribbon::xy);
                    let (d, e) = (ribbon::xy(u[1]) - p, ribbon::xy(v[1]) - q);
                    let det = d.perp_dot(e);
                    let (t, k) = ((q - p).perp_dot(e) / det, (q - p).perp_dot(d) / det);
                    let z = |w: &[[f32; 3]], t: f64| {
                        f64::from(w[0][2]) + f64::from(w[1][2] - w[0][2]) * t
                    };
                    det.abs() > 1e-9
                        && (0.0..=1.0).contains(&t)
                        && (0.0..=1.0).contains(&k)
                        && (z(u, t) - z(v, k)).abs() > APART
                })
            });
            if over {
                out.entry(i as u32).or_default().push(j);
                out.entry(j).or_default().push(i as u32);
            }
        }
    }
    out
}

/// Numbers connected runs of bridge or tunnel edges, from
/// `(from, to, level, class)`.  Edges which are `stacked` get different numbers.
fn groups(
    nodes: usize,
    stacked: &FxHashMap<u32, Vec<u32>>,
    edges: impl Iterator<Item = (u32, u32, Level, u8)> + Clone,
    levels: &mut Vec<Level>,
) -> Vec<u32> {
    fn root(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    let mut parent: Vec<u32> = (0..edges.clone().count() as u32).collect();
    let mut members: Vec<Vec<u32>> = (0..parent.len() as u32).map(|i| vec![i]).collect();
    let mut meets: BTreeMap<(u32, bool, u8), Vec<u32>> = BTreeMap::new();
    for (i, (a, b, level, class)) in edges.clone().enumerate() {
        debug_assert!((a.max(b) as usize) < nodes);
        if level == Level::Base {
            continue;
        }
        for n in [a, b] {
            let at = meets.entry((n, level == Level::Bridge, class)).or_default();
            at.push(i as u32);
        }
    }
    // Forks stay whole, so that runs part where one road goes on.
    let mut meets: Vec<Vec<u32>> = meets.into_values().collect();
    meets.sort_by_key(|m| std::cmp::Reverse(m.len()));
    for (i, j) in meets.iter().flat_map(|m| m.iter().map(|j| (m[0], *j))) {
        let (x, y) = (root(&mut parent, i), root(&mut parent, j));
        if x == y {
            continue;
        }
        let (x, y) = if members[x as usize].len() < members[y as usize].len() {
            (x, y)
        } else {
            (y, x)
        };
        let over = members[x as usize].iter().filter_map(|e| stacked.get(e));
        if over.flatten().any(|&o| root(&mut parent, o) == y) {
            continue;
        }
        parent[x as usize] = y;
        let moved = std::mem::take(&mut members[x as usize]);
        members[y as usize].extend(moved);
    }
    let mut number: FxHashMap<u32, u32> = FxHashMap::default();
    edges
        .enumerate()
        .map(|(i, (_, _, level, _))| {
            if level == Level::Base {
                return 0;
            }
            let r = root(&mut parent, i as u32);
            *number.entry(r).or_insert_with(|| {
                levels.push(level);
                levels.len() as u32 - 1
            })
        })
        .collect()
}

/// Polylines by 128 m cell.
struct Index {
    cells: FxHashMap<(i32, i32), Vec<u32>>,
}

const INDEX_CELL: f64 = 128.0;

impl Index {
    fn new<'a>(lines: impl Iterator<Item = &'a [[f32; 3]]>) -> Self {
        let mut cells: FxHashMap<(i32, i32), Vec<u32>> = FxHashMap::default();
        for (i, p) in lines.enumerate() {
            for w in p.windows(2) {
                let (a, b) = (ribbon::xy(w[0]), ribbon::xy(w[1]));
                let (lo, hi) = Self::span(a.min(b), a.max(b));
                for y in lo.1..=hi.1 {
                    for x in lo.0..=hi.0 {
                        let c = cells.entry((x, y)).or_default();
                        if c.last() != Some(&(i as u32)) {
                            c.push(i as u32);
                        }
                    }
                }
            }
        }
        Self { cells }
    }

    fn span(lo: DVec2, hi: DVec2) -> ((i32, i32), (i32, i32)) {
        let f = |p: DVec2| {
            let c = (p / INDEX_CELL).floor();
            (c.x as i32, c.y as i32)
        };
        (f(lo), f(hi))
    }

    fn within(&self, lo: DVec2, hi: DVec2) -> Vec<u32> {
        let (a, b) = Self::span(lo, hi);
        let mut out: Vec<u32> = (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).filter_map(move |x| self.cells.get(&(x, y))))
            .flatten()
            .copied()
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

impl TileSurface {
    pub fn new(id: TileId, sheets: Vec<Sheet>, coarse: Vec<Sheet>) -> Self {
        let grid = query::Grid::new(&sheets);
        Self {
            id,
            sheets,
            coarse,
            surveyed: false,
            decks: Vec::new(),
            raised: Vec::new(),
            grid,
        }
    }

    /// Ground under the world point `p` closest to the height `near`, at most
    /// `reach` above it.  Pass the height of the feet or the wheel to pick the
    /// right level at a bridge.
    pub fn at(&self, p: DVec2, near: f64, reach: f64) -> Option<Hit> {
        let mut ground = self.below_decks(p, near, reach);
        if let Some(h) = &mut ground
            && h.level == Level::Base
            && !matches!(h.ground, Ground::Road(_) | Ground::Gutter)
        {
            h.z += self.raised.iter().map(|r| r.lift(p)).fold(0.0, f64::max);
        }
        let gap = |z: f64| (z - near).abs();
        let deck = self
            .decks
            .iter()
            .filter(|d| d.holds(p))
            .map(|d| (d.height(p), d.grade()))
            .filter(|(z, _)| *z <= near + reach)
            .min_by(|a, b| gap(a.0).total_cmp(&gap(b.0)));
        match (deck, ground) {
            (Some((z, _)), Some(g)) if gap(g.z) < gap(z) => Some(g),
            (Some((z, grade)), _) => Some(Hit {
                z,
                normal: (-grade).extend(1.0).normalize().as_vec3(),
                ground: Ground::Platform,
                level: Level::Base,
                edge: None,
            }),
            (None, g) => g,
        }
    }

    /// Like [`TileSurface::at`], without the rail platforms.
    pub fn below_decks(&self, p: DVec2, near: f64, reach: f64) -> Option<Hit> {
        let at = |p: DVec2| {
            self.grid.at(
                &self.sheets,
                (p - self.id.origin()).as_vec2(),
                near as f32,
                reach as f32,
            )
        };
        let tunnel = |g: &Hit| g.level == Level::Tunnel;
        let mapped = at(p);
        if let Some(z) = halls::lincoln_walk(p).filter(|z| *z <= near + reach)
            && !mapped.as_ref().is_some_and(|g| g.ground.street())
        {
            return Some(Hit {
                z,
                normal: Vec3::Z,
                ground: Ground::Sidewalk,
                level: Level::Base,
                edge: None,
            });
        }
        if mapped.as_ref().is_none_or(tunnel)
            && let Some(q) = halls::BUS_LEVELS.iter().find_map(|l| l.lane(p))
        {
            return at(q).filter(tunnel).or(mapped);
        }
        let floor = halls::BUS_LEVELS.iter().find_map(|l| l.at(p));
        let Some(floor) = floor.filter(|f| f.z <= near + reach) else {
            return mapped;
        };
        match mapped {
            Some(g) if tunnel(&g) => Some(Hit {
                edge: g.edge,
                ..floor
            }),
            Some(g) if (g.z - near).abs() < (floor.z - near).abs() => Some(g),
            _ => Some(floor),
        }
    }
}
