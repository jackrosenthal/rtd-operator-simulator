//! Meshes of the finished ground, from the same triangles that ground queries
//! read.

use std::borrow::Cow;

use glam::{DVec2, IVec2, IVec3, UVec2, Vec2, Vec3};
use meshopt::{SimplifyOptions, simplify_with_attributes_and_locks_decoder};
use petgraph::unionfind::UnionFind;
use rtd_core::geo::{self, TILE_SIZE};
use rtd_core::world::{
    AreaKind, Building, BuildingKind, COVER_CELLS, EdgeIx, Lane, LaneKind, NodeIx, PropKind,
    RoadClass, RoadEdge, RoadGraph, Surface, Tile,
};
use rtd_render::{Lod, MaterialId, MeshData, Section, UNDERLAY};
use rtd_world::surface::halls::lincoln_walk;
use rtd_world::surface::ribbon::{Drift, continuation, length, street, xy};
use rtd_world::surface::{GUTTER, Ground, Level, Sheet, SurfaceBuilder, Triangle};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::buildings::district::{District, district, in_boulder};
use crate::chunks::{self, Chunks};
use crate::cliffs::{self, Cliffs, Corner, Stones};
use crate::drape::Drape;
use crate::facades::Detail;
use crate::kit::{self, contains, ring};
use crate::landmarks::depot_plaza;
use crate::markings::{self, Painter};
use crate::noise::value;
use crate::paint::{GroundMaterials, VERGE_SHADE};
use crate::props::grounds;
use crate::stations::{self, freeride, garages, junction, mccaslin, mccaslin_lots, plaza, union};
use crate::streets::Streets;
use crate::yards::Yards;
use crate::{
    Placed, TileInput, curbs, mall, median, parking, rail, rocks, seams, structures, wear,
};

/// Surfaces that shade smoothly into each other.
#[derive(Clone, Copy)]
enum Smooth {
    Road,
    Face,
    Top,
}

/// Blocks built up with offices, shops, and apartments, where the ground
/// between buildings is paved.
pub struct Urban {
    cells: Vec<f32>,
    /// Buildings in a wider circle.
    settled: Vec<u16>,
    streets: Streets,
}

const URBAN: usize = 32;

/// Lushness, 0 to 1, where the survey shows only pavement.
const SPARSE: f32 = 0.4;

impl Urban {
    pub fn new(buildings: &[Building], surface: &SurfaceBuilder, origin: DVec2) -> Self {
        let mut cells = vec![0.0f32; URBAN * URBAN];
        let mut settled = vec![0u16; URBAN * URBAN];
        let cell = 512.0 / URBAN as f64;
        for b in buildings {
            if let Some(p) = b.footprint.outer.first() {
                let c = ((DVec2::new(p[0] as f64, p[1] as f64) - origin) / cell).as_ivec2();
                for y in -4..=4 {
                    for x in -4..=4 {
                        let q = c + glam::IVec2::new(x, y);
                        if q.min_element() >= 0 && q.max_element() < URBAN as i32 {
                            settled[q.y as usize * URBAN + q.x as usize] += 1;
                        }
                    }
                }
            }
            let dense = b.height > 11.0
                || matches!(
                    b.kind,
                    BuildingKind::Retail | BuildingKind::Office | BuildingKind::Hotel
                );
            if !dense || matches!(b.kind, BuildingKind::House | BuildingKind::Garage) {
                continue;
            }
            for p in &b.footprint.outer {
                let q = (DVec2::new(p[0] as f64, p[1] as f64) - origin) / cell;
                for y in -1..=1 {
                    for x in -1..=1 {
                        let c = (q + DVec2::new(x as f64, y as f64) * 0.6).floor();
                        if c.cmpge(DVec2::ZERO).all() && c.cmplt(DVec2::splat(URBAN as f64)).all() {
                            cells[c.y as usize * URBAN + c.x as usize] += b.height.min(40.0);
                        }
                    }
                }
            }
        }
        Self {
            cells,
            settled,
            streets: Streets::around(surface, origin),
        }
    }

    fn cell(p: Vec2) -> usize {
        let c = (p / (512.0 / URBAN as f32))
            .floor()
            .clamp(Vec2::ZERO, Vec2::splat(URBAN as f32 - 1.0));
        c.y as usize * URBAN + c.x as usize
    }

    pub fn at(&self, p: Vec2) -> bool {
        self.cells[Self::cell(p)] > 16.0
    }

    pub fn settled(&self, p: Vec2) -> bool {
        self.settled[Self::cell(p)] > 5
    }

    /// Whether the closest road to `p`, in the world, is for vehicles alone, so
    /// that no one walks on the land beside the road.
    fn beside_highway(&self, roads: &RoadGraph, p: Vec2) -> bool {
        let hit = self.streets.nearest(p, 30.0, |_| true);
        hit.is_some_and(|h| {
            let e = &roads.edges[h.edge.ix()];
            e.class == RoadClass::Motorway || e.link && e.class <= RoadClass::Tertiary
        })
    }

    /// Whether crews plant the median at `p`, in the world, instead of leaving a
    /// strip of open land beside a ramp, a busway, or the drive of a lot.
    fn planted(&self, roads: &RoadGraph, p: Vec2) -> bool {
        let hit = self.streets.nearest(p, 12.0, |_| true);
        hit.is_none_or(|h| h.class <= RoadClass::Residential && !self.beside_highway(roads, p))
    }
}

/// Rotation from the world to the prevailing street grid, in whole degrees so
/// that neighboring tiles agree.
fn grid(input: &TileInput) -> DVec2 {
    let mut sum = DVec2::ZERO;
    for e in &input.tile.roads {
        let e = &input.roads.edges[e.ix()];
        if !street(e.class) || e.class == RoadClass::Motorway {
            continue;
        }
        for w in e.points.windows(2) {
            let d = xy(w[1]) - xy(w[0]);
            // Four times the angle brings the grid's directions together.
            sum += DVec2::from_angle(4.0 * d.to_angle()) * d.length();
        }
    }
    let angle = (sum.to_angle() / 4.0).to_degrees().round().to_radians();
    DVec2::from_angle(-angle)
}

/// What decides the look of a tile's ground.
struct Setting<'a> {
    urban: &'a Urban,
    /// Paved medians.
    strips: &'a [median::Strip],
    /// Rock and forest floor of the mountains.
    cliffs: Option<&'a Cliffs>,
    mall: Option<&'a mall::Street>,
}

/// What an end of a road meets.
#[derive(Clone, Copy)]
struct End {
    /// Whether the same lanes go on.
    same: bool,
    /// Meters from the end to the place where streets meet, and from there to
    /// where the crosswalk ends.
    crossing: Option<(f64, f64)>,
}

/// Farthest from the end of a road that a crossing changes the lanes.
const CROSSING: f64 = 40.0;

/// Follows the road `ix` past `node` to where streets meet.
fn crossing(b: &SurfaceBuilder, ix: EdgeIx, node: NodeIx) -> Option<(f64, f64)> {
    let g = &b.roads;
    let (mut e, mut at, mut gone) = (ix, node, 0.0);
    while gone < CROSSING {
        if let Some(j) = g.nodes[at.ix()].junction {
            let mut arms = b.arms(j).iter();
            let arm = arms.find(|a| a.chain.first().is_some_and(|c| c.0 == e));
            let past = arm.map_or(0.0, |a| {
                let walk = a.crosswalk.map_or(0.0, |_| a.clear());
                a.trim.max(walk) + 1.0
            });
            return Some((gone, past));
        }
        let Some(next) = continuation(g, e, at) else {
            return Some((gone, 0.0));
        };
        let r = &g.edges[next.ix()];
        gone += length(r);
        at = if r.from == at { r.to } else { r.from };
        e = next;
    }
    None
}

/// A road with what the texture of the pavement needs to know.
pub struct Way<'a> {
    edge: &'a RoadEdge,
    line: Line,
    /// The same without small bends, for the joints of the walks beside.
    walk: Line,
    drift: Drift,
    ends: [End; 2],
    slabs: f64,
}

impl<'a> Way<'a> {
    pub fn new(b: &'a SurfaceBuilder, ix: EdgeIx) -> Self {
        let g = &b.roads;
        let edge = &g.edges[ix.ix()];
        let drift = b.drift(ix);
        let traveled = |e: &RoadEdge, drift: &Drift, s: f64| -> Vec<f64> {
            (0..e.lanes.len())
                .filter(|&i| travel(e.lanes[i].kind))
                .map(|i| e.lane_offset(i) as f64 + drift.lane(i, s))
                .collect()
        };
        let ends = [(edge.from, true), (edge.to, false)].map(|(node, start)| {
            let crossing = crossing(b, ix, node);
            let Some(other) = continuation(g, ix, node) else {
                return End {
                    same: true,
                    crossing,
                };
            };
            let next = &g.edges[other.ix()];
            let onward = if start { next.to } else { next.from } == node;
            let [here, there] = if start {
                [0.0, length(next)]
            } else {
                [length(edge), 0.0]
            };
            let mine = traveled(edge, &drift, here);
            let theirs = traveled(next, &b.drift(other), there);
            let near = |(a, b): (&f64, &f64)| (a - b).abs() < 0.3;
            let same = onward && mine.len() == theirs.len() && mine.iter().zip(&theirs).all(near);
            End { same, crossing }
        });
        Self {
            edge,
            line: Line::new(&edge.points),
            walk: Line::new(&straightened(&edge.points)),
            drift,
            ends,
            slabs: slabs_from(g, ix),
        }
    }

    /// Number of lanes with traffic, plus how distinct the paths of tires are,
    /// up to 0.95, and the place across the road, where whole numbers are the
    /// middles of those lanes.
    pub fn lanes(&self, at: DVec2) -> Vec2 {
        let q = self.line.follow(at);
        let (mut count, mut sum, mut first, mut last) = (0.0, 0.0, 0.0, 0.0);
        for (i, l) in self.edge.lanes.iter().enumerate() {
            if travel(l.kind) {
                last = self.edge.lane_offset(i) as f64 + self.drift.lane(i, q.x);
                if count == 0.0 {
                    first = last;
                }
                count += 1.0;
                sum += last;
            }
        }
        if count == 0.0 {
            return Vec2::ZERO;
        }
        let apart = if count == 1.0 {
            3.5
        } else {
            f64::max((last - first) / (count - 1.0), 2.5)
        };
        let across = (-q.y - sum / count) / apart + (count - 1.0) / 2.0;
        let calm = |end: End, near: f64| {
            let joint = if end.same { 1.0 } else { near / 9.0 };
            // Tires cross in every direction where streets meet.
            let crossed = |(gone, past): (f64, f64)| {
                // Half faded where the crossing begins, however wide.
                (near + gone - (past - 4.5).max(7.0)) / 9.0
            };
            let crossed = end.crossing.map_or(1.0, crossed);
            joint.min(crossed).clamp(0.0, 1.0)
        };
        let [from, to] = self.ends;
        // Cars cross a lot in every direction, and leave no paths.
        let distinct = match self.edge.class {
            RoadClass::Service | RoadClass::ParkingAisle => 0.0,
            _ => calm(from, q.x).min(calm(to, self.line.length - q.x)),
        };
        Vec2::new((count + 0.05 + 0.9 * distinct) as f32, across as f32)
    }

    /// Like [`Way::lanes`], with 16 times the step where cars park on the left,
    /// and 128 times that on the right, added to the number of lanes.
    fn asphalt(&self, at: DVec2) -> Vec2 {
        let lanes = self.lanes(at);
        if lanes.x == 0.0 {
            return lanes;
        }
        let all = &self.edge.lanes;
        let left = parked(all.iter().rev());
        let right = parked(all.iter());
        lanes + Vec2::X * (16.0 * f32::from(left) + 128.0 * f32::from(right))
    }
}

/// Leaves out the points which the map puts a few centimeters beside a straight
/// road.
fn straightened(road: &[[f32; 3]]) -> Vec<[f32; 3]> {
    use ::geo::{LineString, Simplify};
    let line: LineString<f64> = road
        .iter()
        .map(|p| (f64::from(p[0]), f64::from(p[1])))
        .collect();
    let kept = line.simplify(0.3);
    kept.coords()
        .map(|p| [p.x as f32, p.y as f32, 0.0])
        .collect()
}

/// Meters between the joints across a concrete road.
pub const SLAB: f64 = 4.6;

/// Where slabs on the road `ix` begin, in meters, so that they go on from the
/// road before.
pub fn slabs_from(g: &RoadGraph, ix: EdgeIx) -> f64 {
    // Whole slabs, which keep numbers small.
    const REPEAT: f64 = 1024.0 * SLAB;
    let mut start = 0.0;
    let mut at = ix;
    for _ in 0..500 {
        let node = g.edges[at.ix()].from;
        let Some(before) = continuation(g, at, node).filter(|&e| e != ix) else {
            break;
        };
        let e = &g.edges[before.ix()];
        if e.to != node || e.surface != Surface::Concrete {
            break;
        }
        start += length(e);
        at = before;
    }
    start.rem_euclid(REPEAT)
}

/// Meters which one lane takes across the texture of concrete.
const LANE: f32 = 3.5;

/// Lanes of a concrete road, as [`Way::lanes`] counts them, for the shader:
/// eights are the count, and the rest is how distinct the paths of tires are.
fn poured_alpha(lanes: f32) -> u8 {
    let count = lanes.floor();
    let distinct = ((lanes - count - 0.05) / 0.9).clamp(0.0, 1.0);
    (count.min(15.0) * 8.0 + (distinct * 7.0).round()) as u8
}

/// Steps of 0.6 m from the last lane with traffic to parked cars beyond, from 1
/// to 7, or 0 where no cars park.
fn parked<'a>(lanes: impl Iterator<Item = &'a Lane>) -> u8 {
    let (mut step, mut beyond) = (0, 0.0);
    for l in lanes {
        if travel(l.kind) {
            (step, beyond) = (0, 0.0);
            continue;
        }
        if l.kind == LaneKind::Parking && step == 0 {
            step = ((beyond / 0.6_f32).round() as u8 + 1).min(7);
        }
        beyond += l.width;
    }
    step
}

fn travel(kind: LaneKind) -> bool {
    matches!(kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

struct Line {
    pieces: Vec<Piece>,
    length: f64,
}

struct Piece {
    a: DVec2,
    z: DVec2,
    dir: DVec2,
    long: f64,
    /// Meters along the road.
    start: f64,
}

impl Line {
    fn new(road: &[[f32; 3]]) -> Self {
        let mut length = 0.0;
        let pieces = road.windows(2).map(|w| {
            let (a, z) = (xy(w[0]), xy(w[1]));
            let (long, start) = (a.distance(z), length);
            length += long;
            let dir = (z - a).normalize_or(DVec2::X);
            Piece {
                a,
                z,
                dir,
                long,
                start,
            }
        });
        Self {
            pieces: pieces.collect(),
            length,
        }
    }

    /// Meters along a road and to the left, for a spot beside the road.  Joints
    /// across a walk spread out evenly around a bend.
    fn follow(&self, p: DVec2) -> DVec2 {
        let last = self.pieces.len().saturating_sub(1);
        let (mut near, mut best) = (f64::INFINITY, DVec2::ZERO);
        for (i, w) in self.pieces.iter().enumerate() {
            let along = (p - w.a).dot(w.dir);
            let mut gap = p.distance(w.a + w.dir * along.clamp(0.0, w.long));
            if gap >= near {
                continue;
            }
            // Meters from the line which halves the angle to the next piece.
            let past = |from: DVec2, other: usize| {
                let half = w.dir + self.pieces[other].dir;
                (p - from).dot(half) / half.dot(w.dir).max(0.1)
            };
            let before = past(w.a, i.saturating_sub(1));
            let after = -past(w.z, (i + 1).min(last));
            if i > 0 {
                gap += (-before).max(0.0);
            }
            if i < last {
                gap += (-after).max(0.0);
            }
            if gap < near {
                let share = before / (before + after).max(w.long * 0.2).max(1e-6);
                near = gap;
                best = DVec2::new(w.start + share * w.long, w.dir.perp_dot(p - w.a));
            }
        }
        best
    }
}

/// Appends the sheet's triangles.  With `rims`, which receives the edges
/// of grass, outlines are fine, and cliffs break into blocks.
fn mesh(
    out: &mut MeshData,
    input: &TileInput,
    b: &SurfaceBuilder,
    sheet: &Sheet,
    setting: &Setting,
    m: &GroundMaterials,
    rims: Option<&mut MeshData>,
) {
    let Setting {
        urban,
        strips,
        cliffs,
        mall,
    } = *setting;
    let fine = rims.is_some();
    let origin = input.tile.id.origin();
    let mut normals = vec![[Vec3::ZERO; 3]; sheet.positions.len()];
    let smooth = |g: Ground| match g {
        Ground::Road(_) | Ground::Gutter | Ground::BusPad | Ground::TrackSlab => Smooth::Road,
        Ground::CurbFace | Ground::Wall => Smooth::Face,
        _ => Smooth::Top,
    };
    for t in &sheet.triangles {
        let [a, b, c] = t.v.map(|i| sheet.positions[i as usize]);
        let n = (b - a).cross(c - a);
        for i in t.v {
            normals[i as usize][smooth(t.ground) as usize] += n;
        }
    }
    let (positions, pieces) = cut(input.tile, sheet, &b.roads, &mut normals, urban, fine);
    let grid = grid(input);
    let tile = input.tile;
    let shade = Shade::new(tile);
    let beside_track = |p: Vec2| {
        let near = urban.streets.tracks(p + origin.as_vec2(), 6.0);
        near.iter().any(|t| {
            let e = &b.rails.edges[t.edge.ix()];
            !(e.in_street || e.bridge || e.tunnel)
        })
    };
    // A hillside beside a platform stops at the deck instead of covering it.
    let decks: Vec<(Vec<Vec2>, f32)> = input
        .tile
        .areas
        .iter()
        .filter(|a| a.kind == AreaKind::Platform)
        .filter_map(|a| {
            let outline = ring(&a.shape.outer).into_iter();
            Some((outline.map(|p| p - origin.as_vec2()).collect(), a.base?))
        })
        .collect();
    let lowered = |mut p: Vec3| {
        for (outline, top) in &decks {
            if (0.0..4.0).contains(&(p.z - top)) && contains(outline, p.truncate()) {
                p.z = top - 0.03;
            }
        }
        p
    };
    let mut groups: Vec<(MaterialId, Vec<u32>)> = Vec::new();
    let mut slot: HashMap<MaterialId, usize> = HashMap::default();
    let mut push = |groups: &mut Vec<(MaterialId, Vec<u32>)>, material, v: &[u32]| {
        if v.is_empty() {
            return;
        }
        let g = *slot.entry(material).or_insert_with(|| {
            groups.push((material, Vec::new()));
            groups.len() - 1
        });
        groups[g].1.extend(v);
    };
    let mut ways: HashMap<EdgeIx, Way> = HashMap::default();
    // Triangles side by side ask for the same street.
    let mut found: HashMap<IVec2, Option<(EdgeIx, Vec2)>> = HashMap::default();
    let mut street_by = |p: Vec2| {
        *found
            .entry((p / 2.0).round().as_ivec2())
            .or_insert_with(|| {
                let hit = urban.streets.nearest(p + origin.as_vec2(), 25.0, |_| true);
                hit.map(|h| (h.edge, h.dir))
            })
    };
    // Edges of grass and of pavement.
    let mut soft = Vec::new();
    let mut firm = HashSet::default();
    let mut lots = HashSet::default();
    let hard = [
        m.sidewalk,
        m.slabs,
        m.concrete_road,
        m.curb,
        m.yard,
        m.lot,
        m.pavers,
        m.station,
        m.banded,
    ];
    let hard = [&hard[..], &m.mall.granite()].concat();
    let middle = |t: &Triangle, positions: &[Vec3]| {
        let sum: Vec2 = t.v.iter().map(|&i| positions[i as usize].truncate()).sum();
        sum / 3.0
    };
    let styled = |t: &Triangle, cover: Cover, positions: &[Vec3]| {
        let center = middle(t, positions);
        let mut ground = t.ground;
        if sheet.part == 0
            && matches!(ground, Ground::Land(_) | Ground::Shoulder)
            && let Some(s) = strips.iter().find(|s| s.covers(center))
        {
            ground = Ground::Road(s.surface);
        }
        let (mut material, mut look) = style(ground, center, urban, m);
        let poured = |e: EdgeIx| crate::stations::poured(&b.roads.edges[e.ix()]);
        if look == Look::Asphalt && t.edge.is_some_and(poured) {
            (material, look) = (m.concrete_road, Look::Street);
        }
        if matches!(ground, Ground::CurbFace | Ground::CurbTop) {
            let p = positions[t.v[0] as usize] + origin.as_vec2().extend(0.0);
            if crate::stations::yellow_curb(p) {
                material = m.yellow_curb;
            }
        }
        let paved = ground == Ground::Median { planted: false };
        if paved && in_boulder((origin + center.as_dvec2()).as_vec2()) {
            material = m.island;
        }
        if t.edge.is_some_and(|e| freeway(&b.roads, e)) || ground != t.ground {
            (material, look) = match look {
                Look::Asphalt => (m.highway, Look::FastAsphalt),
                Look::Street => (material, Look::FastConcrete),
                l => (material, l),
            };
        }
        if ground == Ground::TrackSlab && rebuilt(origin + center.as_dvec2()) {
            material = m.new_slab;
        }
        if look == Look::Asphalt && cliffs.is_some() {
            material = m.highway;
            let major = |e: EdgeIx| b.roads.edges[e.ix()].class < RoadClass::Secondary;
            if t.edge.is_some_and(major) {
                look = Look::MountainAsphalt;
            }
        }
        if ground == Ground::Shoulder {
            if cliffs.is_some() {
                (material, look) = (m.scree, Look::Grit);
            } else if cover == Cover::Lush {
                (material, look) = (m.grass, Look::GreenVerge);
            }
        }
        if matches!(ground, Ground::Land(_)) && crate::landmarks::lawn(origin + center.as_dvec2()) {
            (material, look) = (m.grass, Look::Lawn);
        } else if let Ground::Land(kind) = ground
            && let Some(share) = tile.cover_at(center.x, center.y)
        {
            let thin = share < 0.2;
            let walked = || {
                let p = center + origin.as_vec2();
                !urban.beside_highway(&b.roads, p) && !mccaslin_lots::open(p)
            };
            // Riprap and gutters count as pavement in the survey, too.
            let settled = urban.settled(center) && (cover != Cover::Paved || walked());
            let built = (urban.at(center), settled);
            if cover == Cover::Paved && beside_track(center) {
                // The survey takes ballast for pavement.
                (material, look) = (m.gravel, Look::Plain);
            } else if let Some(s) = grown(kind, thin, cover, built, m) {
                (material, look) = s;
            }
            // The stations' sidewalks reach the street.
            if material == m.concrete_road && rebuilt(origin + center.as_dvec2()) {
                material = m.sidewalk;
            }
        }
        let open = matches!(
            ground,
            Ground::Land(_) | Ground::Shoulder | Ground::Median { .. }
        );
        if open && mccaslin::bed(origin + center.as_dvec2()) {
            (material, look) = (m.gravel, Look::Grit);
        }
        if cliffs.is_none() {
            return (material, look);
        }
        let settled = urban.settled(center);
        // The survey counts crowns as lush, but needles lie below them.
        let green = matches!(look, Look::Turf | Look::Field | Look::Lawn);
        if matches!(look, Look::Dry | Look::Prairie) || green && !settled {
            return (m.forest, Look::Dry);
        }
        if material == m.gravel && matches!(ground, Ground::Land(_)) {
            return (m.scree, Look::Trail);
        }
        // Maps call hiking trails footways.
        if !settled && matches!(ground, Ground::Sidewalk | Ground::Path | Ground::Trail) {
            // Trees hide the trails which climb the slopes.
            let q = t.v.map(|i| positions[i as usize]);
            let up = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Z).z;
            (material, look) = if up > 0.95 {
                (m.scree, Look::Trail)
            } else {
                (m.forest, Look::Dry)
            };
        }
        (material, look)
    };
    let styles: Vec<(MaterialId, Look)> = pieces
        .iter()
        .map(|(t, cover)| styled(t, *cover, &positions))
        .collect();
    let outlined = cliffs.map(|cliffs| {
        let wild: Vec<bool> = pieces
            .iter()
            .zip(&styles)
            .map(|((t, _), style)| matches!(t.ground, Ground::Land(_)) && style.1 == Look::Dry)
            .collect();
        outline(
            cliffs,
            origin,
            &positions,
            &pieces,
            &wild,
            &shade,
            &mut normals,
            fine,
        )
    });
    let (positions, pieces) = match &outlined {
        Some(o) => (&o.positions[..], &o.pieces[..]),
        None => (&positions[..], &pieces[..]),
    };
    let rock = |k: usize| outlined.as_ref().is_some_and(|o| o.rock[k]);
    let touching = |rocky: bool| -> HashSet<u32> {
        let some = pieces.iter().enumerate().filter(|(k, _)| rock(*k) == rocky);
        some.flat_map(|(_, (t, _))| t.v).collect()
    };
    let edge = match cliffs {
        Some(_) => touching(false),
        None => HashSet::default(),
    };
    // Chips lie at the foot of the rock.
    let foot: HashSet<u32> = touching(true).intersection(&edge).copied().collect();
    let rockiness = |i: u32| rockiness(normals[i as usize][Smooth::Top as usize]);
    let places = places(positions);
    let place = |i: u32| places[i as usize];
    let mut pavement = vec![false; places.len()];
    for t in &sheet.triangles {
        if matches!(t.ground, Ground::Road(_) | Ground::Gutter) {
            for i in t.v {
                pavement[place(i) as usize] = true;
            }
        }
    }
    let faces = pieces.iter().filter(|p| p.0.ground == Ground::CurbFace);
    let below: HashSet<u32> = faces.flat_map(|p| p.0.v.map(place)).collect();
    let mut made = Made::new(positions.len());
    let mut stones = Stones::default();
    let dress = |k: usize, t: &Triangle| {
        let center = middle(t, positions);
        let whole = outlined.as_ref().map_or(k, |o| o.from[k]);
        let (mut material, mut look) = styles[whole];
        let open = cliffs.is_none() && matches!(look, Look::Prairie | Look::Dry);
        if open && t.v.iter().any(|&i| rockiness(i) > 0.0) {
            (material, look) = (m.slope, Look::Slope);
        }
        if [m.pavers, m.sidewalk, m.tactile].contains(&material)
            && let Some(mall) = mall
        {
            let corners =
                t.v.map(|i| origin + positions[i as usize].truncate().as_dvec2());
            if let Some(granite) = mall.granite(corners, t.ground, &m.mall) {
                (material, look) = (granite, Look::Street);
            }
        }
        let outdoors = sheet.level != Level::Tunnel;
        if outdoors && material == m.sidewalk && plaza::paved(origin + center.as_dvec2()) {
            material = m.station;
        }
        let walk = material == m.sidewalk
            || material == m.slabs
            || material == m.concrete_road && matches!(t.ground, Ground::Path | Ground::Land(_));
        if outdoors && walk && union::paved(origin + center.as_dvec2()) {
            material = m.banded;
        }
        (material, look)
    };
    let mut dressed: Vec<(MaterialId, Look)> = pieces
        .iter()
        .enumerate()
        .map(|(k, (t, _))| dress(k, t))
        .collect();
    pave_islands(pieces, positions, &places, &mut dressed, &hard);
    if fine {
        trim_walks(pieces, positions, &places, &mut dressed, m.slabs);
    }
    let wild = cliffs.map(|_| {
        let looks = dressed.iter().enumerate();
        let wild = looks.filter(|(k, d)| d.1.wild() && !rock(*k));
        let wild = wild.map(|(k, d)| (d.1, pieces[k].0.v));
        Wild::new(
            &wild.collect::<Vec<_>>(),
            positions,
            &places,
            &pavement,
            &foot,
            &normals,
        )
    });
    for (k, ((t, _), &(mut material, look))) in pieces.iter().zip(&dressed).enumerate() {
        if t.ground == Ground::Platform {
            continue;
        }
        let corners = t.v.map(|i| positions[i as usize].truncate());
        if sheet.level == Level::Tunnel && stations::floors(corners, origin.as_vec2()) {
            continue;
        }
        if sheet.part == 0
            && !t.ground.street()
            && corners
                .iter()
                .any(|c| lincoln_walk(origin + c.as_dvec2()).is_some())
        {
            continue;
        }
        if sheet.part == 0
            && (junction::opened(corners, origin.as_vec2())
                || junction::slopes(t.v.map(|i| positions[i as usize]), origin.as_vec2())
                || depot_plaza::hides(corners.map(|c| origin + c.as_dvec2())))
        {
            continue;
        }
        if let Some(cliffs) = cliffs.filter(|_| rock(k)) {
            let corners = t.v.map(|i| {
                let p = positions[i as usize];
                let inside = Vec2::splat(TILE_SIZE as f32 - 0.1);
                let border = p.truncate().cmple(Vec2::splat(0.1)) | p.truncate().cmpge(inside);
                Corner {
                    p,
                    n: normals[i as usize][Smooth::Top as usize].normalize_or(Vec3::Z),
                    free: f32::from(!border.any() && !edge.contains(&i)),
                    dark: if edge.contains(&i) {
                        0.5
                    } else {
                        0.25 * shade.at(p.truncate())
                    },
                }
            });
            let v = cliffs.lay(out, origin, corners, fine, &mut stones);
            push(&mut groups, m.cliff, &v.rock);
            for i in v.rubble.iter().map(|&i| i as usize) {
                let p = out.positions[i].truncate();
                out.uvs[i] = p;
                out.colors[i] = foot_soil(origin + p.as_dvec2());
            }
            push(&mut groups, m.scree, &v.rubble);
            continue;
        }
        let center = middle(t, positions);
        let wild = wild.as_ref().filter(|_| look.wild());
        if let Some(wild) = wild {
            let bare = t.v.iter().any(|&i| wild.bare(place(i)));
            // From afar, one material saves draws.
            material = if bare && fine { m.scree } else { m.forest };
        }
        // No crew mows the edges in the mountains.
        if fine && cliffs.is_none() {
            let sides = [0, 1, 2].map(|k| [t.v[k], t.v[(k + 1) % 3]]);
            if matches!(
                look,
                Look::Lawn | Look::Turf | Look::Field | Look::Dry | Look::Prairie
            ) {
                let [a, b, c] = t.v.map(|i| positions[i as usize].truncate());
                let double = (b - a).perp_dot(c - a);
                for s in sides {
                    let [p, q] = s.map(|i| positions[i as usize].truncate());
                    soft.push((s, double / p.distance(q).max(0.01), material, look));
                }
            } else if hard.contains(&material) {
                firm.extend(sides.map(|s| s.map(place)));
                if look == Look::Lot {
                    lots.extend(sides.map(|s| s.map(place)));
                }
            }
        }
        // Joints run along and across the street.
        let jointed = [m.sidewalk, m.concrete_road, m.slabs].contains(&material);
        let paved = [m.asphalt, m.highway].contains(&material);
        let street = match t.ground {
            Ground::Road(_) if jointed || paved => t.edge,
            Ground::Sidewalk | Ground::CurbRamp | Ground::Land(_) if jointed => {
                // Streets along the grid share its joints, which then line up
                // around corners.
                let skewed = |d: Vec2| grid.rotate(d.as_dvec2()).abs().min_element() > 0.03;
                street_by(center).filter(|s| skewed(s.1)).map(|s| s.0)
            }
            _ if material == m.curb => street_by(center).map(|s| s.0),
            _ => None,
        };
        let way = street.map(|e| &*ways.entry(e).or_insert_with(|| Way::new(b, e)));
        let class = smooth(t.ground);
        let key = (material, look, street);
        let poured = matches!(t.ground, Ground::Road(_)) && material == m.concrete_road;
        let gutter = t.ground == Ground::Gutter && material == m.curb;
        let v = t.v.map(|i| {
            if let Some(k) = made.get(i, key) {
                return k;
            }
            let p = lowered(positions[i as usize]);
            let n = match wild {
                Some(wild) => wild.normal(place(i)),
                None => normals[i as usize][class as usize].normalize_or(Vec3::Z),
            };
            let at = origin + p.truncate().as_dvec2();
            let uv = if paved {
                way.map_or(Vec2::ZERO, |w| w.asphalt(at))
            } else if let Some(w) = way {
                let walk = matches!(t.ground, Ground::Sidewalk | Ground::CurbRamp);
                let q = if walk { &w.walk } else { &w.line }.follow(at);
                let slabs = (w.slabs + q.x) as f32;
                let q = q.as_vec2();
                if poured {
                    Vec2::new(slabs, w.lanes(at).y * LANE)
                } else if material == m.curb {
                    // On up the face.
                    Vec2::new(q.x, q.y.abs() + p.z)
                } else {
                    q
                }
            } else if jointed || material == m.curb {
                // A whole number of repeats keeps numbers small.
                const WHOLE: f64 = 12.0;
                let start = (grid.rotate(origin) / WHOLE).floor() * WHOLE;
                (grid.rotate(at) - start).as_vec2()
            } else if let Some(uv) = mall.and_then(|s| s.uv(at, material, &m.mall)) {
                uv
            } else if material == m.station {
                plaza::uv(at)
            } else if material == m.banded {
                union::uv(at)
            } else {
                p.truncate()
            };
            let uv = if gutter {
                let foot = below.contains(&place(i));
                Vec2::new(uv.x, if foot { 0.0 } else { -GUTTER as f32 })
            } else {
                uv
            };
            let k = out.vertex(p, n, uv);
            made.add(i, key, k);
            if let (Some(wild), Some(cliffs)) = (wild, cliffs) {
                out.occlusion[k as usize] = cliffs::sky(n);
                let road = cliffs.road(p.truncate());
                let grown = || turf(tile, Look::Dry, origin, p.truncate());
                let color = &mut out.colors[k as usize];
                *color = wild.color(place(i), at, road, grown);
                let open = 1.0 - ((road - VERGE) / 10.0).clamp(0.0, 1.0);
                let litter = if wild.met[place(i) as usize] {
                    1.0
                } else {
                    0.2
                };
                shade.fall(color, p.truncate(), open, litter);
                return k;
            }
            out.colors[k as usize] = match look {
                Look::Slope => slope(at, rockiness(i)),
                // Bare soil fades out before rock begins.
                Look::Prairie => {
                    let [r, g, b, a] = tint(look, at);
                    let keep = ((n.z - 0.9) / 0.06).clamp(0.0, 1.0);
                    [r, g, b, 255 - ((255 - a) as f32 * keep) as u8]
                }
                Look::Lawn | Look::Turf | Look::Field | Look::Dry => {
                    turf(tile, look, origin, p.truncate())
                }
                Look::Verge | Look::GreenVerge => {
                    let inner = pavement[place(i) as usize];
                    let [r, g, b, a] = if look == Look::GreenVerge {
                        turf(tile, Look::Field, origin, p.truncate())
                    } else {
                        let [r, g, b, a] = tint(Look::Dry, at);
                        let [r, g, b] = [r, g, b].map(|v| (v as f32 * VERGE_SHADE) as u8);
                        [r, g, b, a]
                    };
                    [r, g, b, if inner { 0 } else { a }]
                }
                // Darker than old city streets in photos.
                Look::Asphalt if cliffs.is_some() => {
                    let [r, g, b, a] = tint(look, at).map(f32::from);
                    [r * 0.82, g * 0.81, b * 0.79, a].map(|v| v as u8)
                }
                _ if material == m.curb => {
                    let [r, g, b, _] = tint(look, at);
                    [r, g, b, if gutter { kit::GUTTER } else { kit::CURB }]
                }
                _ if poured => {
                    let lanes = way.map_or(0.0, |w| w.lanes(at).x);
                    let [r, g, b, _] = tint(look, at);
                    [r, g, b, poured_alpha(lanes)]
                }
                _ => tint(look, at),
            };
            if matches!(look, Look::Slope | Look::Prairie | Look::Dry) {
                // Rock lies over grass on a slope.
                let litter = if look == Look::Slope { 1.0 } else { 0.2 };
                shade.fall(&mut out.colors[k as usize], p.truncate(), 0.0, litter);
            }
            k
        });
        push(&mut groups, material, &v);
    }
    let mut edges: HashMap<MaterialId, Vec<u32>> = HashMap::default();
    let mut empty = MeshData::new();
    let rims = rims.unwrap_or(&mut empty);
    for (side, wide, material, look) in soft {
        let [a, z] = side.map(place);
        if wide > 0.1 && firm.contains(&[z, a]) {
            let line = side.map(|i| lowered(positions[i as usize]));
            let middle = line[0].midpoint(line[1]).truncate();
            if grounds::covers(origin + middle.as_dvec2()) {
                continue;
            }
            let broken = lots.contains(&[z, a]);
            // Soil shows only between dry grass.
            let (material, look) = if broken {
                (m.prairie, Look::Dry)
            } else {
                (material, look)
            };
            let color = |p: Vec2| match look {
                Look::Lawn | Look::Turf | Look::Field | Look::Dry => turf(tile, look, origin, p),
                _ => tint(look, origin + p.as_dvec2()),
            };
            let list = rim(rims, line, wide, origin, broken, color);
            edges.entry(material).or_default().extend(list);
        }
    }
    for (material, idx) in edges {
        rims.triangles(material, &idx);
    }
    for (material, idx) in groups {
        out.triangles(material, &idx);
    }
}

/// How a corner of a triangle looks, and the street whose joints it follows.
type Key = (MaterialId, Look, Option<EdgeIx>);

/// Vertices made so far, in a chain for each position.
struct Made {
    first: Vec<u32>,
    chain: Vec<(Key, u32, u32)>,
}

impl Made {
    const END: u32 = u32::MAX;

    fn new(positions: usize) -> Self {
        Self {
            first: vec![Self::END; positions],
            chain: Vec::with_capacity(positions),
        }
    }

    fn get(&self, position: u32, key: Key) -> Option<u32> {
        let mut at = self.first[position as usize];
        while let Some((k, vertex, next)) = self.chain.get(at as usize) {
            if *k == key {
                return Some(*vertex);
            }
            at = *next;
        }
        None
    }

    fn add(&mut self, position: u32, key: Key, vertex: u32) {
        let first = &mut self.first[position as usize];
        self.chain.push((key, vertex, *first));
        *first = self.chain.len() as u32 - 1;
    }
}

/// Open land cut where rock begins.
struct Outline {
    /// With the new corners at the end.
    positions: Vec<Vec3>,
    pieces: Vec<(Triangle, Cover)>,
    /// Whether each piece is rock.
    rock: Vec<bool>,
    /// The piece before the cuts, for each piece.
    from: Vec<usize>,
}

/// Tells rock from soil among the `wild` pieces, and cuts them along a ragged
/// line where rock begins if `fine`.  Rock ends before any other kind of ground.
#[allow(clippy::too_many_arguments)]
fn outline(
    cliffs: &Cliffs,
    origin: DVec2,
    positions: &[Vec3],
    pieces: &[(Triangle, Cover)],
    wild: &[bool],
    shade: &Shade,
    normals: &mut Vec<[Vec3; 3]>,
    fine: bool,
) -> Outline {
    let held: HashSet<u32> = pieces
        .iter()
        .zip(wild)
        .filter(|(_, wild)| !**wild)
        .flat_map(|((t, _), _)| t.v)
        .collect();
    // The bank which a road cuts is often one triangle high, and the rounded
    // normals hide how steep the triangle is.
    let mut upright: Vec<f32> = normals
        .iter()
        .map(|n| n[Smooth::Top as usize].normalize_or(Vec3::Z).z)
        .collect();
    let smooth = upright.clone();
    for ((t, _), _) in pieces.iter().zip(wild).filter(|p| *p.1) {
        let [a, b, c] = t.v.map(|i| positions[i as usize]);
        let steep = (b - a).cross(c - a).normalize_or(Vec3::Z).z.abs();
        for i in t.v.map(|i| i as usize) {
            // Tiles see one side alone of what stands on their border.
            let p = positions[i].truncate();
            let border = p.min_element() < 0.1 || p.max_element() > TILE_SIZE as f32 - 0.1;
            let near = (1.5 - cliffs.road(p) / 24.0).clamp(0.0, 1.0);
            if steep < smooth[i] && !border {
                let bank = smooth[i] + (steep - smooth[i]) * 0.9 * near;
                upright[i] = upright[i].min(bank);
            }
        }
    }
    let mut cutter = Cutter {
        positions: positions.to_vec(),
        upright,
        normals,
        made: HashMap::default(),
        halved: HashMap::default(),
        known: HashMap::default(),
    };
    let mut levels: HashMap<u32, f32> = HashMap::default();
    let mut level = |i: u32, cutter: &Cutter| {
        *levels.entry(i).or_insert_with(|| {
            let p = cutter.positions[i as usize].truncate();
            let upright = cutter.upright[i as usize];
            let bare = cliffs.bare(origin, p, upright, shade.at(p));
            if held.contains(&i) {
                bare.min(-0.01)
            } else {
                bare
            }
        })
    };
    // The choice depends on the edge alone, so that neighbors fit together.
    let mut split = |a: u32, b: u32, cutter: &Cutter| {
        let [p, q] = [a, b].map(|i| cutter.positions[i as usize]);
        let step = 2.4 + cliffs.road((p + q).truncate() * 0.5) / 12.0;
        p.distance(q) > step
            && cutter.halvings(a, b) < MOST
            && !(held.contains(&a) && held.contains(&b))
            && (level(a, cutter) > 0.0) != (level(b, cutter) > 0.0)
    };
    let mut small: Vec<(Triangle, Cover, bool, usize)> = Vec::with_capacity(pieces.len());
    for (k, ((t, cover), wild)) in pieces.iter().zip(wild).enumerate() {
        if *wild && fine {
            let halves = halve(&mut cutter, *t, &mut split);
            small.extend(halves.into_iter().map(|t| (t, *cover, true, k)));
        } else {
            small.push((*t, *cover, *wild, k));
        }
    }
    cutter.made.clear();
    let mut out = Outline {
        positions: Vec::new(),
        pieces: Vec::with_capacity(small.len()),
        rock: Vec::with_capacity(small.len()),
        from: Vec::with_capacity(small.len()),
    };
    let mut parts = Vec::new();
    for (t, cover, wild, from) in small {
        let levels = wild.then(|| t.v.map(|i| level(i, &cutter)));
        match levels {
            Some(levels) if fine => cutter.cut(&t, levels, &mut parts),
            // Whole triangles do from afar.
            Some(levels) => parts.push((t, levels.iter().sum::<f32>() > 0.0)),
            None => parts.push((t, false)),
        }
        for (t, rock) in parts.drain(..) {
            out.pieces.push((t, cover));
            out.rock.push(rock);
            out.from.push(from);
        }
    }
    out.positions = cutter.positions;
    out
}

/// Needles, scrub, and shade under the conifers of a mountain tile, so that a
/// forest seen from afar has no bright ground between the trees.
struct Shade {
    /// Share of the ground below crowns.
    cells: Vec<f32>,
}

const SHADES: usize = 32;

/// Meters from a mountain road's middle where dry grass and grit replace the
/// needles of the forest.
const VERGE: f32 = 12.0;

impl Shade {
    fn new(tile: &Tile) -> Self {
        let cell = TILE_SIZE as f32 / SHADES as f32;
        let origin = tile.id.origin().as_vec2();
        let mut cells = vec![0.0f32; SHADES * SHADES];
        if district(origin + TILE_SIZE as f32 / 2.0) == District::Foothills {
            for p in &tile.props {
                let PropKind::Tree { height, .. } = p.kind else {
                    continue;
                };
                let q = (Vec2::new(p.pos[0], p.pos[1]) - origin) / cell;
                let q = q.clamp(Vec2::ZERO, Vec2::splat(SHADES as f32 - 1.0));
                let crown = 0.25 * height;
                cells[q.y as usize * SHADES + q.x as usize] +=
                    std::f32::consts::PI * crown * crown / (cell * cell);
            }
        }
        Self { cells }
    }

    fn at(&self, p: Vec2) -> f32 {
        let q = p / (TILE_SIZE as f32 / SHADES as f32) - 0.5;
        let (c, f) = (q.floor(), q - q.floor());
        let get = |x: f32, y: f32| {
            let q = (c + Vec2::new(x, y)).clamp(Vec2::ZERO, Vec2::splat(SHADES as f32 - 1.0));
            self.cells[q.y as usize * SHADES + q.x as usize].min(1.0)
        };
        let low = get(0.0, 0.0) + (get(1.0, 0.0) - get(0.0, 0.0)) * f.x;
        let high = get(0.0, 1.0) + (get(1.0, 1.0) - get(0.0, 1.0)) * f.x;
        low + (high - low) * f.y
    }

    /// Darkens the ground below crowns, except for the `open` share.  From
    /// far away, needles and shade fill the gaps between the trees.  `litter`
    /// is the share of the first surface which needles leave in sight.
    fn fall(&self, color: &mut [u8; 4], p: Vec2, open: f32, litter: f32) {
        let k = (self.at(p) * 2.0).min(1.0) * (1.0 - open);
        for (c, dark) in color.iter_mut().zip([0.62, 0.67, 0.58, litter]) {
            *c = (f32::from(*c) * (1.0 + (dark - 1.0) * k)) as u8;
        }
    }
}

/// A number for the place of each position.  Kinds of ground have separate
/// vertices at the same places.
pub(crate) fn places(positions: &[Vec3]) -> Vec<u32> {
    let mut found: HashMap<IVec3, u32> =
        HashMap::with_capacity_and_hasher(positions.len(), Default::default());
    let number = |p: &Vec3| {
        let next = found.len() as u32;
        *found.entry((p * 100.0).round().as_ivec3()).or_insert(next)
    };
    positions.iter().map(number).collect()
}

/// Lets small patches of soil in paved land take the paving around them.  The
/// survey and the outlines of blocks leave such scraps, which look like holes.
fn pave_islands(
    pieces: &[(Triangle, Cover)],
    positions: &[Vec3],
    places: &[u32],
    dressed: &mut [(MaterialId, Look)],
    hard: &[MaterialId],
) {
    /// Square meters of the largest scrap.
    const SCRAP: f32 = 10.0;
    let place = |i: u32| places[i as usize];
    let wild = |look: Look| {
        use Look::*;
        matches!(
            look,
            Lawn | Turf | Dry | Prairie | Verge | GreenVerge | Slope
        )
    };
    let inside = |i: u32| {
        let p = positions[i as usize].truncate();
        p.min_element() > 0.01 && p.max_element() < TILE_SIZE as f32 - 0.01
    };
    // Strips of lawn before homes are small, too, but meant.
    let scrap = |k: usize| {
        let t = &pieces[k].0;
        let open = matches!(
            t.ground,
            Ground::Land(None | Some(AreaKind::Commercial | AreaKind::Industrial))
        );
        open && dressed[k].1 != Look::Lawn && t.v.iter().all(|&i| inside(i))
    };
    // A list of the corners at each place: the first, and the next after each.
    // Corner `c` belongs to triangle `c / 3`.
    const END: usize = usize::MAX;
    let mut heads = vec![END; places.len()];
    let mut links = vec![END; pieces.len() * 3];
    for (k, (t, _)) in pieces.iter().enumerate() {
        if wild(dressed[k].1) {
            for (c, i) in t.v.into_iter().enumerate() {
                let head = &mut heads[place(i) as usize];
                links[k * 3 + c] = std::mem::replace(head, k * 3 + c);
            }
        }
    }
    let mut seen = vec![false; pieces.len()];
    let mut scraps: Vec<Vec<usize>> = Vec::new();
    for first in 0..pieces.len() {
        if seen[first] || !wild(dressed[first].1) {
            continue;
        }
        seen[first] = true;
        let mut patch = vec![first];
        let (mut next, mut area, mut loose) = (0, 0.0, true);
        while let Some(&k) = patch.get(next) {
            next += 1;
            let t = &pieces[k].0;
            let [a, b, c] = t.v.map(|i| positions[i as usize].truncate());
            area += (b - a).perp_dot(c - a).abs() / 2.0;
            loose &= scrap(k);
            for i in t.v {
                let mut c = heads[place(i) as usize];
                while c != END {
                    if !std::mem::replace(&mut seen[c / 3], true) {
                        patch.push(c / 3);
                    }
                    c = links[c];
                }
            }
        }
        if loose && area < SCRAP {
            scraps.push(patch);
        }
    }
    let edges: HashSet<u32> = scraps
        .iter()
        .flatten()
        .flat_map(|&k| pieces[k].0.v.map(place))
        .collect();
    let mut paving: HashMap<u32, (MaterialId, Look)> = HashMap::default();
    for ((t, _), d) in pieces.iter().zip(dressed.iter()) {
        if matches!(t.ground, Ground::Land(_)) && hard.contains(&d.0) {
            let corners = t.v.map(place).into_iter().filter(|p| edges.contains(p));
            paving.extend(corners.map(|p| (p, *d)));
        }
    }
    for patch in &scraps {
        let mut corners = patch.iter().flat_map(|&k| pieces[k].0.v);
        if let Some(d) = corners.find_map(|i| paving.get(&place(i)).copied()) {
            for &k in patch {
                dressed[k] = d;
            }
        }
    }
}

/// Gives small scraps of walks and medians amid open land the kind of the land.
/// The layout leaves such scraps where streets meet at odd angles, and they look
/// like holes in a lawn.
fn absorbed(sheets: &[Sheet]) -> Cow<'_, [Sheet]> {
    let found: Vec<_> = sheets.iter().map(scraps).collect();
    if found.iter().all(Vec::is_empty) {
        return Cow::Borrowed(sheets);
    }
    let mut out = sheets.to_vec();
    for (sheet, found) in out.iter_mut().zip(found) {
        for (k, land) in found {
            sheet.triangles[k].ground = land;
        }
    }
    Cow::Owned(out)
}

/// Triangles of the scraps in a sheet, with the land around each.
fn scraps(sheet: &Sheet) -> Vec<(usize, Ground)> {
    /// Square meters of the largest scrap.
    const LARGEST: f32 = 6.0;
    /// Meters along the sides of the squares which hold a scrap.
    const SQUARE: f32 = 8.0;
    const ACROSS: usize = (TILE_SIZE as f32 / SQUARE) as usize + 1;
    if sheet.level != Level::Base {
        return Vec::new();
    }
    let open = |g| match g {
        Ground::Land(None) => true,
        Ground::Land(Some(k)) => {
            use AreaKind::*;
            !matches!(
                k,
                Water | Plaza | Parking | GravelLot | Platform | Roadway | Driveway
            )
        }
        _ => false,
    };
    let laid = |g| matches!(g, Ground::Sidewalk | Ground::Path | Ground::Median { .. });
    let at = |i: u32| sheet.positions[i as usize];
    let square = |p: Vec3| {
        let q = (p.truncate() / SQUARE).as_uvec2();
        let q = q.min(UVec2::splat(ACROSS as u32 - 1));
        q.y as usize * ACROSS + q.x as usize
    };
    // Kinds of ground have separate corners at the same places.
    let place = |p: Vec3| (p * 100.0).round().as_ivec3();
    let mut groups = UnionFind::<u32>::new(sheet.positions.len());
    let pieces = || sheet.triangles.iter().enumerate();
    for (_, t) in pieces().filter(|(_, t)| laid(t.ground)) {
        groups.union(t.v[0], t.v[1]);
        groups.union(t.v[0], t.v[2]);
    }
    let sizes = |groups: &UnionFind<u32>, some: &[usize]| {
        let mut sizes: HashMap<u32, f32> = HashMap::default();
        for &k in some {
            let v = sheet.triangles[k].v;
            let [a, b, c] = v.map(|i| at(i).truncate());
            *sizes.entry(groups.find(v[0])).or_default() += (b - a).perp_dot(c - a).abs() / 2.0;
        }
        sizes
    };
    let all: Vec<usize> = pieces()
        .filter(|(_, t)| laid(t.ground))
        .map(|(k, _)| k)
        .collect();
    let first = sizes(&groups, &all);
    let small = |groups: &UnionFind<u32>, sizes: &HashMap<u32, f32>, k: usize| {
        sizes[&groups.find(sheet.triangles[k].v[0])] < LARGEST
    };
    let some: Vec<usize> = (all.into_iter())
        .filter(|&k| small(&groups, &first, k))
        .collect();
    if some.is_empty() {
        return Vec::new();
    }
    let mut taken = vec![false; sheet.triangles.len()];
    let mut squares = vec![false; ACROSS * ACROSS];
    let mut corners: HashMap<IVec3, u32> = HashMap::default();
    for &k in &some {
        taken[k] = true;
        for i in sheet.triangles[k].v {
            squares[square(at(i))] = true;
            groups.union(*corners.entry(place(at(i))).or_insert(i), i);
        }
    }
    // What lies around each scrap: one kind of land, or something else.
    let mut around: HashMap<u32, Option<Ground>> = HashMap::default();
    for (_, t) in pieces().filter(|(k, _)| !taken[*k]) {
        for p in t.v.map(at) {
            if !squares[square(p)] {
                continue;
            }
            if let Some(&i) = corners.get(&place(p)) {
                let land = open(t.ground).then_some(t.ground);
                let known = around.entry(groups.find(i)).or_insert(land);
                *known = known.and(land);
            }
        }
    }
    // The rest of a piece at the edge of the tile lies in the neighbor.
    for &i in corners.values() {
        let p = at(i).truncate();
        if p.min_element() < 0.01 || p.max_element() > TILE_SIZE as f32 - 0.01 {
            around.insert(groups.find(i), None);
        }
    }
    let last = sizes(&groups, &some);
    (some.into_iter())
        .filter(|&k| small(&groups, &last, k))
        .filter_map(|k| {
            let land = around.get(&groups.find(sheet.triangles[k].v[0]))?;
            land.map(|g| (k, g))
        })
        .collect()
}

/// Lets narrow scraps of paving between a walk and a lawn take the lawn's
/// cover.  The survey sees a walk a meter or two beside the mapped place, or
/// wider, and the rest shows as another gray with a ragged edge.  Lone scraps
/// amid grass take the grass, too.
fn trim_walks(
    pieces: &[(Triangle, Cover)],
    positions: &[Vec3],
    places: &[u32],
    dressed: &mut [(MaterialId, Look)],
    slabs: MaterialId,
) {
    /// Mean width of the widest scrap, in meters.
    const NARROW: f32 = 1.8;
    /// Share of the outline along something other than lawn.  Less marks a
    /// path across the lawn.
    const BESIDE: f32 = 0.3;
    /// Square meters of the largest lone scrap.
    const LONE: f32 = 8.0;
    let place = |i: u32| places[i as usize];
    let sides = |k: usize| {
        let v = pieces[k].0.v;
        [0, 1, 2].map(|i| {
            let (a, b) = (v[i], v[(i + 1) % 3]);
            let (p, q) = (place(a), place(b));
            let long = positions[a as usize].distance(positions[b as usize]);
            ([p.min(q), p.max(q)], long)
        })
    };
    let paved = |k: usize| pieces[k].1 == Cover::Paved && dressed[k] == (slabs, Look::Worn);
    let mut touched = vec![false; places.len()];
    let mut owners: HashMap<[u32; 2], [usize; 2]> = HashMap::default();
    let list: Vec<usize> = (0..pieces.len()).filter(|&k| paved(k)).collect();
    for &k in &list {
        for (side, _) in sides(k) {
            let pair = owners.entry(side).or_insert([k; 2]);
            pair[1] = k;
            touched[side[0] as usize] = true;
            touched[side[1] as usize] = true;
        }
    }
    let mut lawns: HashMap<[u32; 2], (MaterialId, Look)> = HashMap::default();
    for (k, d) in dressed.iter().enumerate() {
        use Look::*;
        if matches!(d.1, Lawn | Turf | Dry | Prairie | Verge | GreenVerge) {
            for (side, _) in sides(k) {
                if side.iter().all(|&p| touched[p as usize]) {
                    lawns.insert(side, *d);
                }
            }
        }
    }
    let mut seen: HashSet<usize> = HashSet::default();
    for &first in &list {
        if !seen.insert(first) {
            continue;
        }
        let mut patch = vec![first];
        let (mut next, mut area, mut round, mut green) = (0, 0.0, 0.0, 0.0);
        let mut lawn = None;
        while let Some(&k) = patch.get(next) {
            next += 1;
            let [a, b, c] = pieces[k].0.v.map(|i| positions[i as usize].truncate());
            area += (b - a).perp_dot(c - a).abs() / 2.0;
            for (side, long) in sides(k) {
                let [a, b] = owners[&side];
                let other = if a == k { b } else { a };
                if other != k {
                    if seen.insert(other) {
                        patch.push(other);
                    }
                    continue;
                }
                round += long;
                if let Some(d) = lawns.get(&side) {
                    green += long;
                    lawn = Some(*d);
                }
            }
        }
        let beside = area < NARROW * round / 2.0 && round - green > BESIDE * round;
        let lone = area < LONE && round - green < 0.01 * round;
        if (beside || lone)
            && let Some(d) = lawn
        {
            for k in patch {
                dressed[k] = d;
            }
        }
    }
}

/// Grass which stands higher than the pavement beside `line` and hangs over
/// the edge a little.  The grass lies to the left, and is `wide` there.  Soil
/// spreads over the crumbled edge of `broken` pavement.
fn rim(
    out: &mut MeshData,
    [a, z]: [Vec3; 2],
    wide: f32,
    origin: DVec2,
    broken: bool,
    color: impl Fn(Vec2) -> [u8; 4],
) -> Vec<u32> {
    // Meters between changes along the edge.
    let step = if broken { 1.0 } else { 3.0 };
    let into = Vec3::Z.cross(z - a).normalize_or_zero();
    let count = ((z - a).length() / step).round().max(1.0);
    let mut indices = Vec::new();
    let mut last: Option<[u32; 3]> = None;
    for k in 0..=count as u32 {
        let at = a.lerp(z, k as f32 / count);
        let world = origin + at.truncate().as_dvec2();
        let high = 0.03 + 0.04 * value(world, 2.7, 33);
        let crumbled = if broken && k > 0 && k < count as u32 {
            let bad = value(world, 7.0, 36);
            bad * (value(world, 1.3, 37) - 0.25).max(0.0)
        } else {
            0.0
        };
        let over = 0.01 + 0.06 * value(world, 1.9, 34) + 0.8 * crumbled;
        let deep = (0.2 + 0.25 * value(world, 4.1, 35)).min(wide * 0.9);
        let color = color(at.truncate());
        let now = [
            (at - into * over, Vec3::Z - into * 0.35),
            (at + into * 0.05 + Vec3::Z * high, Vec3::Z - into * 0.15),
            (at + into * deep - Vec3::Z * 0.004, Vec3::Z + into * 0.1),
        ]
        .map(|(p, n)| {
            let i = out.vertex(p, n.normalize(), p.truncate());
            out.colors[i as usize] = color;
            i
        });
        if broken {
            out.colors[now[0] as usize][3] = 0;
        }
        if let Some(l) = last {
            for k in 0..2 {
                indices.extend([l[k], now[k], now[k + 1], l[k], now[k + 1], l[k + 1]]);
            }
        }
        last = Some(now);
    }
    indices
}

/// How the vertex color varies.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Look {
    Plain,
    /// Crumbled pink granite on the shoulder of a mountain road.
    Grit,
    /// The same on a trail or a pullout.
    Trail,
    Asphalt,
    /// Asphalt of a freeway, laid at once and resurfaced often.
    FastAsphalt,
    /// Asphalt of a mountain highway, which crews pave again before frost opens
    /// many cracks.
    MountainAsphalt,
    Lot,
    Concrete,
    /// Old concrete of lots and yards.
    Worn,
    /// Concrete which traffic turned gray.
    Street,
    /// Concrete of a freeway.
    FastConcrete,
    /// Dirt collects in the gutter.
    Gutter,
    Lawn,
    Prairie,
    /// Lawn as watered as the survey shows.
    Turf,
    /// Green grass which only rain waters, with straw between.
    Field,
    /// Dry grass as thin as the survey shows.
    Dry,
    /// Weeds between pavement and dry grass, or a lawn.
    Verge,
    GreenVerge,
    /// Wild land that turns to rock where steep.
    Slope,
}

impl Look {
    /// Whether [`Wild`] colors this ground in the mountains.
    fn wild(self) -> bool {
        matches!(self, Look::Grit | Look::Trail | Look::Dry)
    }
}

/// How much ground with this normal turns to rock.
fn rockiness(n: Vec3) -> f32 {
    ((0.9 - n.normalize_or(Vec3::Z).z) / 0.16).clamp(0.0, 1.0)
}

/// Ground in the mountains, whose color depends on the place alone, so that
/// shoulders, trails, and the forest floor blend instead of meeting at an edge.
/// Each list has one entry for each of the [`places`].
struct Wild {
    /// Share of scrub over bare soil, of 255, on shoulders and trails, and below
    /// rock.
    soil: Vec<Option<u8>>,
    foot: Vec<bool>,
    /// Corners of the triangles which show soil, and the border of the tile, since
    /// the neighbor may show soil there.
    met: Vec<bool>,
    normals: Vec<Vec3>,
}

impl Wild {
    fn new(
        wild: &[(Look, [u32; 3])],
        positions: &[Vec3],
        places: &[u32],
        pavement: &[bool],
        foot: &HashSet<u32>,
        sums: &[[Vec3; 3]],
    ) -> Self {
        let count = places.len();
        let mut out = Self {
            soil: vec![None; count],
            foot: vec![false; count],
            met: vec![false; count],
            normals: vec![Vec3::ZERO; count],
        };
        for &i in foot {
            let at = places[i as usize] as usize;
            (out.soil[at], out.foot[at]) = (Some(0), true);
        }
        let mut seen = vec![false; count];
        for &(look, v) in wild {
            for i in v.map(|i| i as usize) {
                let at = places[i] as usize;
                if !std::mem::replace(&mut seen[i], true) {
                    out.normals[at] += sums[i][Smooth::Top as usize];
                }
                let share = match look {
                    _ if pavement[at] => 0,
                    // Weeds come up through the gravel.
                    Look::Grit => 50,
                    Look::Trail => 25,
                    _ => continue,
                };
                out.soil[at] = Some(out.soil[at].map_or(share, |s| s.min(share)));
            }
        }
        for (_, v) in wild {
            let bare = v.iter().any(|&i| out.bare(places[i as usize]));
            for i in v.map(|i| i as usize) {
                let [x, y, _] = positions[i].to_array();
                let border = x.min(y) < 0.1 || x.max(y) > TILE_SIZE as f32 - 0.1;
                out.met[places[i] as usize] |= bare || border;
            }
        }
        out
    }

    fn normal(&self, place: u32) -> Vec3 {
        self.normals[place as usize].normalize_or(Vec3::Z)
    }

    fn bare(&self, place: u32) -> bool {
        self.soil[place as usize].is_some() || rockiness(self.normal(place)) > 0.0
    }

    /// The color of a place, which is `at` in the world and `road` meters from a
    /// road.  Away from soil, the ground looks `grown`.
    fn color(&self, place: u32, at: DVec2, road: f32, grown: impl Fn() -> [u8; 4]) -> [u8; 4] {
        if let Some(share) = self.soil[place as usize] {
            if self.foot[place as usize] {
                return foot_soil(at);
            }
            let [r, g, b, _] = tint(Look::Grit, at);
            return [r, g, b, share];
        }
        // The forest floor beside shows a different soil.
        let mut out = if self.met[place as usize] {
            slope(at, rockiness(self.normal(place)))
        } else {
            grown()
        };
        // Dry grass beside the road, and darker litter beyond.
        let dark = if road <= VERGE {
            [0.88, 0.86, 0.76]
        } else {
            [0.64, 0.64, 0.60]
        };
        for (c, dark) in out.iter_mut().zip(dark) {
            *c = (f32::from(*c) * dark) as u8;
        }
        out
    }
}

/// Bare soil at the foot of rock.
fn foot_soil(at: DVec2) -> [u8; 4] {
    let [r, g, b, _] = tint(Look::Grit, at).map(|v| (f32::from(v) * 0.86) as u8);
    [r, g, b, 0]
}

/// Share of pavement around a spot, by the survey, and how lush the rest is.
fn around(tile: &Tile, p: Vec2) -> (f32, Option<f32>) {
    let cell = TILE_SIZE as f32 / COVER_CELLS as f32;
    let q = p / cell - 0.5;
    let (c, f) = (q.floor(), q - q.floor());
    let (mut paved, mut open, mut lush) = (0.0, 0.0, 0.0);
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let at = (c + Vec2::new(x + 0.5, y + 0.5)) * cell;
        let share = (1.0 - (f.x - x).abs()) * (1.0 - (f.y - y).abs());
        match tile.cover_at(at.x, at.y) {
            Some(0.0) => paved += share,
            Some(v) => {
                open += share;
                lush += share * v;
            }
            None => {}
        }
    }
    (paved, (open > 0.0).then(|| lush / open))
}

/// Color of grass which grows as the survey shows.
fn turf(tile: &Tile, look: Look, origin: DVec2, p: Vec2) -> [u8; 4] {
    let [r, g, b, a] = tint(look, origin + p.as_dvec2());
    let (paved, lush) = around(tile, p);
    let v = lush.unwrap_or(if look == Look::Lawn { 1.0 } else { SPARSE });
    // All looks meet in dry grass.
    let keep = match look {
        Look::Lawn | Look::Turf => v * 2.0 - 1.0,
        Look::Field => v * 1.25 - 0.5,
        // Soil here is tan, much lighter than the dirt texture.
        _ => 0.8 + v * 0.4,
    };
    // Feet and tires wear the grass thin beside pavement.
    let keep = keep * (1.0 - 1.6 * (paved - 0.2).clamp(0.0, 0.5));
    [r, g, b, (a as f32 * keep.clamp(0.0, 1.0)) as u8]
}

/// Share of pavement by the survey, whose outlines curve around the corners
/// of the cells.
fn paved(tile: &Tile, p: Vec2) -> f32 {
    let cell = TILE_SIZE as f32 / COVER_CELLS as f32;
    let c = (p / cell).floor();
    let f = p / cell - c - 0.5;
    let near = |f: f32| {
        [
            0.5 * (0.5 - f).powi(2),
            0.75 - f * f,
            0.5 * (0.5 + f).powi(2),
        ]
    };
    let index = |c: f32, k: usize| (c as i32 + k as i32 - 1).clamp(0, COVER_CELLS as i32 - 1);
    let columns = [0, 1, 2].map(|k| index(c.x, k) as usize);
    let across = near(f.x);
    let mut share = 0.0;
    for (y, v) in near(f.y).into_iter().enumerate() {
        let row = index(c.y, y) as usize * COVER_CELLS;
        for (column, u) in columns.into_iter().zip(across) {
            if tile.cover.get(row + column) == Some(&0) {
                share += u * v;
            }
        }
    }
    share
}

/// Share of pavement beside a spot where the map says only that land is open.
pub fn paved_land(tile: &Tile, ground: Ground, p: Vec2) -> f32 {
    match ground {
        Ground::Land(kind) if surveyed(kind) => paved(tile, p),
        _ => 0.0,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cover {
    Paved,
    Lush,
    Dry,
}

/// Corners made where open land changes from one cover to another.
struct Cutter<'a> {
    positions: Vec<Vec3>,
    /// How upright the land is for rock, or empty where no rock can show.
    upright: Vec<f32>,
    normals: &'a mut Vec<[Vec3; 3]>,
    made: HashMap<(u32, u32), u32>,
    /// How many times sides were halved to make a corner.
    halved: HashMap<u32, u8>,
    /// Whether the outline of pavement crosses a side.
    known: HashMap<(u32, u32), bool>,
}

impl Cutter<'_> {
    /// Cuts a triangle where the level between the corners passes 0.  Returns
    /// the pieces, with whether each lies above.
    fn cut(&mut self, t: &Triangle, level: [f32; 3], out: &mut Vec<(Triangle, bool)>) {
        let above = level.map(|l| l > 0.0);
        let odd = |&k: &usize| above[k] != above[(k + 1) % 3] && above[k] != above[(k + 2) % 3];
        let Some(k) = (0..3).find(odd) else {
            out.push((*t, above[0]));
            return;
        };
        let (l, r) = ((k + 1) % 3, (k + 2) % 3);
        let [p, q] = [l, r].map(|o| {
            let (a, b) = if t.v[k] < t.v[o] { (k, o) } else { (o, k) };
            self.between(t.v[a], t.v[b], level[a] / (level[a] - level[b]))
        });
        for (v, side) in [
            ([t.v[k], p, q], k),
            ([p, t.v[l], t.v[r]], l),
            ([p, t.v[r], q], l),
        ] {
            out.push((Triangle { v, ..*t }, above[side]));
        }
    }

    fn halvings(&self, i: u32, j: u32) -> u8 {
        let of = |i| self.halved.get(&i).copied().unwrap_or(0);
        of(i).max(of(j))
    }

    fn middle(&mut self, a: u32, b: u32) -> u32 {
        let m = self.between(a.min(b), a.max(b), 0.5);
        self.halved.insert(m, self.halvings(a, b) + 1);
        m
    }

    fn between(&mut self, i: u32, j: u32, s: f32) -> u32 {
        *self.made.entry((i, j)).or_insert_with(|| {
            let [a, b] = [i, j].map(|i| self.normals[i as usize]);
            let n = [0, 1, 2].map(|k| {
                let [a, b] = [a, b].map(|n| n[k].normalize_or(Vec3::Z));
                a.lerp(b, s)
            });
            let new = self.positions.len() as u32;
            let p = self.positions[i as usize].lerp(self.positions[j as usize], s);
            let ends = [i, j].map(|i| self.upright.get(i as usize).copied());
            if let [Some(a), Some(b)] = ends {
                self.upright.push(a + (b - a) * s);
            }
            self.positions.push(p);
            self.normals.push(n);
            new
        })
    }
}

/// Enough to halve 500 m down to 3 m.  Without a limit, a thin triangle would
/// never end where its longest side just misses the outline.
const MOST: u8 = 8;

/// Halves the sides which `split`, and then those of the pieces.
fn halve(
    cutter: &mut Cutter,
    t: Triangle,
    split: &mut impl FnMut(u32, u32, &Cutter) -> bool,
) -> Vec<Triangle> {
    let (mut left, mut out) = (vec![t], Vec::new());
    while let Some(t) = left.pop() {
        let sides = [0, 1, 2].map(|k| [t.v[k], t.v[(k + 1) % 3], t.v[(k + 2) % 3]]);
        let long = |s: &[u32; 3]| {
            cutter.positions[s[0] as usize].distance(cutter.positions[s[1] as usize])
        };
        let side = sides
            .iter()
            .filter(|s| split(s[0], s[1], cutter))
            .max_by(|a, b| long(a).total_cmp(&long(b)));
        let Some(&[a, b, c]) = side else {
            out.push(t);
            continue;
        };
        let m = cutter.middle(a, b);
        left.extend([[a, m, c], [m, b, c]].map(|v| Triangle { v, ..t }));
    }
    out
}

/// Splits a triangle until its sides are `short` along the edges of pavement.
/// Triangles which share a side split that side alike.
fn refine(
    cutter: &mut Cutter,
    t: Triangle,
    level: &impl Fn(Vec2) -> f32,
    short: &impl Fn(Vec2) -> f32,
    verge: &mut HashSet<u32>,
    out: &mut Vec<Triangle>,
) {
    /// Meters between two looks at the survey.
    const LOOK: f32 = 2.0;
    /// Level within which the outline may wander.
    const EDGE: f32 = 0.12;
    let mut left = vec![t];
    while let Some(t) = left.pop() {
        let mut best: Option<(f32, usize)> = None;
        for k in 0..3 {
            let (i, j) = (t.v[k], t.v[(k + 1) % 3]);
            let (i, j) = (i.min(j), i.max(j));
            let [a, b] = [i, j].map(|v| cutter.positions[v as usize].truncate());
            let long = a.distance(b);
            if long < short((a + b) / 2.0)
                || best.is_some_and(|b| b.0 >= long)
                || cutter.halvings(i, j) >= MOST
            {
                continue;
            }
            let crossed = *cutter.known.entry((i, j)).or_insert_with(|| {
                let count = (long / LOOK).ceil();
                let mut looks = (0..=count as u32).map(|s| level(a.lerp(b, s as f32 / count)));
                let first = looks.next().unwrap_or_default();
                first.abs() < EDGE || looks.any(|l| l.abs() < EDGE || (l > 0.0) != (first > 0.0))
            });
            if crossed {
                best = Some((long, k));
            }
        }
        let Some((_, k)) = best else {
            out.push(t);
            continue;
        };
        let [a, b, c] = [0, 1, 2].map(|o| t.v[(k + o) % 3]);
        let m = cutter.middle(a, b);
        if verge.contains(&a) && verge.contains(&b) {
            verge.insert(m);
        }
        left.push(Triangle { v: [a, m, c], ..t });
        left.push(Triangle { v: [m, b, c], ..t });
    }
}

/// Cuts open land where the survey's cover changes, and freeways between roads
/// side by side.  Returns the positions, with the new corners at the end, and
/// the triangles.  Only `fine` outlines
/// of pavement are ragged, and less so in town, where crews lay and mow edges.
fn cut(
    tile: &Tile,
    sheet: &Sheet,
    roads: &RoadGraph,
    normals: &mut Vec<[Vec3; 3]>,
    urban: &Urban,
    fine: bool,
) -> (Vec<Vec3>, Vec<(Triangle, Cover)>) {
    // The survey's cells straddle the edges of roads without curbs.
    let mut verge: HashSet<u32> = sheet
        .triangles
        .iter()
        .filter(|t| t.ground == Ground::Shoulder)
        .flat_map(|t| t.v)
        .collect();
    let mut cutter = Cutter {
        positions: sheet.positions.clone(),
        upright: Vec::new(),
        normals,
        made: HashMap::default(),
        halved: HashMap::default(),
        known: HashMap::default(),
    };
    let mut out = Vec::with_capacity(sheet.triangles.len());
    let mut open = Vec::new();
    let mut pieces = Vec::new();
    let mut land = Vec::new();
    let built = |p: Vec2| urban.at(p) || urban.settled(p);
    let paved = |p: Vec2| paved(tile, p) - 0.5;
    // Meters of a side which stays whole.
    let short = |p: Vec2| if built(p) { 6.0 } else { 3.0 };
    let mut abreast = Abreast::new(roads, &urban.streets, tile.id.origin());
    for t in &sheet.triangles {
        let mut t = *t;
        let at = |i: u32| tile.id.origin() + sheet.positions[i as usize].truncate().as_dvec2();
        if t.ground == Ground::Wall && grounds::faces(t.v.map(at)) {
            continue;
        }
        if t.ground == (Ground::Median { planted: true }) {
            let sum: Vec2 = (t.v.iter())
                .map(|&i| sheet.positions[i as usize].truncate())
                .sum();
            if !urban.planted(roads, sum / 3.0 + tile.id.origin().as_vec2()) {
                // Dry grass, where the survey does not show green.
                t.ground = Ground::Land(Some(AreaKind::Scrub));
            }
        }
        let t = &t;
        if fine && abreast.fast(t) {
            abreast.part(&mut cutter, *t, &mut out);
        } else if t.ground == Ground::Shoulder {
            open.push(*t);
        } else if !matches!(t.ground, Ground::Land(k) if surveyed(k)) {
            out.push((*t, Cover::Dry));
        } else if fine {
            refine(&mut cutter, *t, &paved, &short, &mut verge, &mut land);
        } else {
            land.push(*t);
        }
    }
    cutter.made.clear();
    let origin = tile.id.origin();
    let mut levels: HashMap<u32, f32> = HashMap::default();
    for t in &land {
        let level = t.v.map(|i| {
            if verge.contains(&i) {
                return -0.5;
            }
            *levels.entry(i).or_insert_with(|| {
                let p = cutter.positions[i as usize].truncate();
                let (size, wide) = if built(p) { (0.12, 6.0) } else { (0.45, 2.6) };
                let ragged = if fine {
                    size * (value(origin + p.as_dvec2(), wide, 21) - 0.5)
                } else {
                    0.0
                };
                paved(p) + ragged
            })
        });
        cutter.cut(t, level, &mut pieces);
        for (t, paved) in pieces.drain(..) {
            if paved {
                out.push((t, Cover::Paved));
            } else {
                open.push(t);
            }
        }
    }
    cutter.made.clear();
    levels.clear();
    for t in open {
        let spots = t.v.map(|i| cutter.positions[i as usize].truncate());
        if t.ground != Ground::Shoulder && built(spots.iter().sum::<Vec2>() / 3.0) {
            out.push((t, Cover::Dry));
            continue;
        }
        let level = t.v.map(|i| {
            *levels.entry(i).or_insert_with(|| {
                let p = cutter.positions[i as usize].truncate();
                around(tile, p).1.unwrap_or(SPARSE) - 0.5
            })
        });
        cutter.cut(&t, level, &mut pieces);
        out.extend(pieces.drain(..).map(|(t, lush)| {
            let cover = if lush { Cover::Lush } else { Cover::Dry };
            (t, cover)
        }));
    }
    (cutter.positions, out)
}

/// Whether a road has the pavement of a freeway.  Ramps have the pavement of
/// the street where they begin or end.
pub fn freeway(roads: &RoadGraph, e: EdgeIx) -> bool {
    let road = &roads.edges[e.ix()];
    let street = |o: &EdgeIx| {
        let class = roads.edges[o.ix()].class;
        *o != e && class <= RoadClass::Tertiary && class != RoadClass::Motorway
    };
    let ends = [road.from, road.to].into_iter();
    let mut others = ends.flat_map(|n| &roads.nodes[n.ix()].edges);
    road.class == RoadClass::Motorway && !(road.link && others.any(street))
}

/// Freeway roads side by side, e.g., express lanes beside the other lanes.
struct Abreast<'a> {
    roads: &'a RoadGraph,
    streets: &'a Streets,
    origin: DVec2,
    lines: HashMap<EdgeIx, Line>,
    /// The nearest road at each corner, and the direction of that road.
    nearest: HashMap<u32, Option<(EdgeIx, Vec2)>>,
}

impl<'a> Abreast<'a> {
    fn new(roads: &'a RoadGraph, streets: &'a Streets, origin: DVec2) -> Self {
        Self {
            roads,
            streets,
            origin,
            lines: HashMap::default(),
            nearest: HashMap::default(),
        }
    }

    fn fast(&self, t: &Triangle) -> bool {
        let class = |e: EdgeIx| self.roads.edges[e.ix()].class;
        matches!(t.ground, Ground::Road(_)) && t.edge.map(class) == Some(RoadClass::Motorway)
    }

    /// Meters to the right or left edge of a road, negative on the road.
    fn beyond(&mut self, e: EdgeIx, p: Vec2) -> f32 {
        let road = &self.roads.edges[e.ix()];
        let line = self.lines.entry(e);
        let line = line.or_insert_with(|| Line::new(&road.points));
        let aside = line.follow(self.origin + p.as_dvec2()).y;
        aside.abs() as f32 - road.width() / 2.0
    }

    /// Cuts `t` so that each piece shows the lanes of the road beneath.
    fn part(&mut self, cutter: &mut Cutter, t: Triangle, out: &mut Vec<(Triangle, Cover)>) {
        // Three roads side by side need two cuts.
        const CUTS: u32 = 2;
        const NEARER: f32 = 0.1;
        let mut left = vec![(t, 0)];
        let mut pieces = Vec::new();
        while let Some((t, cuts)) = left.pop() {
            let mut other = None;
            if let Some(mine) = t.edge.filter(|_| cuts < CUTS) {
                let spots = t.v.map(|i| cutter.positions[i as usize].truncate());
                for (i, p) in t.v.into_iter().zip(spots) {
                    let at = p + self.origin.as_vec2();
                    let near = *self.nearest.entry(i).or_insert_with(|| {
                        let fast = |c| c == RoadClass::Motorway;
                        let hit = self.streets.nearest(at, 25.0, fast);
                        hit.map(|h| (h.edge, h.dir))
                    });
                    let Some((e, dir)) = near.filter(|n| n.0 != mine) else {
                        continue;
                    };
                    let level = spots.map(|p| self.beyond(mine, p) - self.beyond(e, p));
                    let along = |e: EdgeIx| {
                        let p = &self.roads.edges[e.ix()].points;
                        (xy(p[p.len() - 1]) - xy(p[0]))
                            .normalize_or_zero()
                            .as_vec2()
                    };
                    if level.iter().any(|&l| l > NEARER) && along(mine).dot(dir) > 0.9 {
                        other = Some((mine, e, level));
                        break;
                    }
                }
            }
            let Some((mine, theirs, level)) = other else {
                out.push((t, Cover::Dry));
                continue;
            };
            cutter.cut(&t, level, &mut pieces);
            left.extend(pieces.drain(..).map(|(t, beyond)| {
                let edge = Some(if beyond { theirs } else { mine });
                (Triangle { edge, ..t }, cuts + 1)
            }));
        }
    }
}

/// Whether the survey says more about the ground than the kind of area does.
fn surveyed(kind: Option<AreaKind>) -> bool {
    use AreaKind::*;
    !matches!(
        kind,
        Some(Water | Parking | GravelLot | Plaza | Platform | Driveway | Forest | Sport)
    )
}

/// Look of open ground where a survey tells what covers the spot.  `built`
/// tells whether the spot is urban, and whether buildings are near.
fn grown(
    kind: Option<AreaKind>,
    thin: bool,
    cover: Cover,
    (urban, settled): (bool, bool),
    m: &GroundMaterials,
) -> Option<(MaterialId, Look)> {
    use AreaKind::*;
    if !surveyed(kind) {
        return None;
    }
    if cover == Cover::Paved {
        return Some(match kind {
            _ if urban => (m.slabs, Look::Worn),
            Some(Commercial | Industrial | Railway | Airfield) => (m.yard, Look::Lot),
            Some(Residential) => (m.slabs, Look::Concrete),
            None if settled => (m.slabs, Look::Worn),
            // Mostly riprap and gutters beside highways.
            None => (m.prairie, Look::Dry),
            _ => return None,
        });
    }
    Some(match kind {
        None | Some(Grass) if cover == Cover::Lush && !urban && !settled => (m.grass, Look::Field),
        _ if cover == Cover::Lush => (m.grass, Look::Turf),
        Some(Railway | Industrial) if thin => (m.gravel, Look::Plain),
        // Lawns turn dry gradually.
        _ if urban || settled => (m.grass, Look::Turf),
        _ => (m.prairie, Look::Dry),
    })
}

/// Whether the Downtown Rail Reconstruction Project laid new track here: on
/// Stout and California Streets from 14th to 19th, on 19th between them, and
/// along Colfax Avenue from 7th to Kalamath Street.
fn rebuilt(p: DVec2) -> bool {
    const LINES: [[(f64, f64); 2]; 5] = [
        [(39.74304, -104.99485), (39.74788, -104.98855)],
        [(39.74402, -104.99566), (39.74887, -104.98934)],
        [(39.74788, -104.98855), (39.74887, -104.98934)],
        [(39.74038, -105.00680), (39.74025, -105.00280)],
        [(39.74025, -105.00280), (39.74046, -105.00050)],
    ];
    LINES.iter().any(|l| {
        let [a, b] = l.map(|(lat, lon)| geo::project(lat, lon));
        let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        p.distance(a.lerp(b, t)) < 25.0
    })
}

fn style(g: Ground, p: Vec2, urban: &Urban, m: &GroundMaterials) -> (MaterialId, Look) {
    use AreaKind::*;
    match g {
        Ground::Road(Surface::Asphalt) => (m.asphalt, Look::Asphalt),
        Ground::Road(Surface::Concrete) => (m.concrete_road, Look::Street),
        Ground::Road(Surface::Pavers) => (m.pavers, Look::Plain),
        Ground::Road(Surface::Gravel) => (m.gravel, Look::Plain),
        Ground::Road(Surface::Dirt) => (m.dirt, Look::Plain),
        Ground::Gutter => (m.curb, Look::Gutter),
        Ground::CurbFace | Ground::CurbTop => (m.curb, Look::Concrete),
        Ground::Wall => (m.wall, Look::Concrete),
        Ground::Sidewalk | Ground::CurbRamp => (m.sidewalk, Look::Concrete),
        Ground::Paving => (m.pavers, Look::Concrete),
        Ground::Path => (m.concrete_road, Look::Concrete),
        Ground::Trail => (m.gravel, Look::Plain),
        Ground::Tactile => (m.tactile, Look::Plain),
        Ground::Median { planted: false } => (m.sidewalk, Look::Concrete),
        Ground::Median { planted: true } => (m.mulch, Look::Plain),
        Ground::BusPad => (m.concrete_road, Look::Street),
        Ground::TrackSlab => (m.slab, Look::Gutter),
        Ground::Ballast => (m.ballast, Look::Plain),
        Ground::Shoulder => (m.verge, Look::Verge),
        Ground::Platform => (m.sidewalk, Look::Concrete),
        Ground::Land(kind) => match kind {
            Some(Water) => (m.water, Look::Plain),
            Some(Parking) => (m.lot, Look::Lot),
            Some(GravelLot) => (m.gravel, Look::Plain),
            Some(Roadway) => (m.asphalt, Look::Asphalt),
            Some(Plaza) => (m.sidewalk, Look::Concrete),
            Some(Driveway) => (m.concrete_road, Look::Concrete),
            Some(Cemetery | Sport) => (m.grass, Look::Lawn),
            Some(Grass | Park) if urban.settled(p) => (m.grass, Look::Lawn),
            Some(Grass | Park) => (m.prairie, Look::Prairie),
            Some(Forest) => (m.forest, Look::Prairie),
            Some(Scrub | Farmland | Airfield) => (m.prairie, Look::Prairie),
            Some(Construction | Railway) => (m.dirt, Look::Prairie),
            Some(Industrial) if !urban.at(p) => (m.gravel, Look::Plain),
            _ if urban.at(p) => (m.sidewalk, Look::Concrete),
            Some(Residential | Commercial) => (m.grass, Look::Lawn),
            Some(Industrial) => (m.gravel, Look::Plain),
            Some(Platform) => (m.sidewalk, Look::Concrete),
            None if urban.settled(p) => (m.grass, Look::Lawn),
            None => (m.prairie, Look::Prairie),
        },
    }
}

/// Color between dry grass and rock.
fn slope(p: DVec2, rock: f32) -> [u8; 4] {
    let patchy = 0.6 * value(p, 26.0, 15) + 0.4 * value(p, 9.0, 16);
    let rock = (rock * 1.5 + (patchy - 0.5) * 1.4 * (rock * 4.0).min(1.0)).clamp(0.0, 1.0);
    let k = 0.84 + 0.16 * value(p, 40.0, 17);
    [k, k, k, 1.0 - rock].map(|v| (v * 255.0) as u8)
}

fn tint(look: Look, p: DVec2) -> [u8; 4] {
    let shade = |lo: f32, hi: f32, t: f32| ((lo + (hi - lo) * t) * 255.0) as u8;
    let grey = |v: u8, a: u8| [v, v, v, a];
    match look {
        Look::Plain => [255; 4],
        Look::Grit | Look::Trail => [240, 230, 198, 255],
        Look::Asphalt => {
            let age = 0.6 * value(p, 140.0, 1) + 0.4 * value(p, 17.0, 2);
            grey(shade(0.84, 1.0, value(p, 45.0, 3)), shade(1.0, 0.1, age))
        }
        Look::FastAsphalt => {
            let k = 0.8 + 0.07 * value(p, 90.0, 3);
            let [r, g, b] = [1.0, 0.985, 0.965].map(|c| (c * k * 255.0) as u8);
            [r, g, b, 255]
        }
        Look::MountainAsphalt => {
            let k = 0.86 + 0.08 * value(p, 90.0, 3);
            let [r, g, b] = [0.95, 1.0, 0.985].map(|c| (c * k * 255.0) as u8);
            [r, g, b, 250]
        }
        Look::Lot => {
            let age = 0.5 * value(p, 60.0, 4) + 0.5 * value(p, 9.0, 5);
            grey(shade(0.8, 0.98, value(p, 25.0, 6)), shade(0.7, 0.0, age))
        }
        Look::Concrete => grey(shade(0.86, 1.0, value(p, 11.0, 7)), 255),
        Look::Worn => {
            let k = 0.8 + 0.12 * value(p, 23.0, 15) + 0.05 * value(p, 5.0, 16);
            grey((k * 255.0) as u8, 255)
        }
        Look::Street => {
            let k = 0.92 + 0.08 * value(p, 11.0, 7);
            let [r, g, b] = [1.0, 0.995, 0.985].map(|c| (c * k * 255.0) as u8);
            [r, g, b, 255]
        }
        Look::FastConcrete => {
            let k = 0.93 + 0.07 * value(p, 37.0, 7);
            let [r, g, b] = [0.97, 0.98, 0.985].map(|c| (c * k * 255.0) as u8);
            [r, g, b, 255]
        }
        Look::Gutter => grey(shade(0.7, 0.92, value(p, 6.0, 8)), 255),
        Look::Lawn | Look::Turf | Look::Field | Look::GreenVerge => {
            let dry = 0.55 * value(p, 38.0, 9) + 0.45 * value(p, 7.0, 10);
            grey(shade(0.85, 1.0, value(p, 13.0, 11)), shade(1.0, 0.25, dry))
        }
        Look::Prairie | Look::Dry | Look::Verge => {
            let bare = 0.5 * value(p, 24.0, 12) + 0.5 * value(p, 5.0, 13);
            grey(shade(0.86, 1.0, value(p, 60.0, 14)), shade(1.0, 0.3, bare))
        }
        Look::Slope => [255; 4],
    }
}

/// Meters within which the pavement has curbs, gutters, and wear.
pub const FINE: f32 = 130.0;
/// Meters within which grass hangs over the pavement.
const RIMS: f32 = 60.0;
/// Meters from which the farthest level stands for tracks, rocks, and the like.
pub const LOCAL: f32 = rocks::REACH[1];

/// Meters at which blocks of stalls and tracks change to the next level.
const BLOCKS: [f32; 3] = [45.0, FINE, 600.0];

/// Everything at ground level for one tile, without levels which never show at
/// the distance of `finest`.
pub fn build(
    input: &TileInput,
    builder: &SurfaceBuilder,
    m: &GroundMaterials,
    finest: Detail,
) -> Vec<Placed> {
    let origin = input.tile.id.origin();
    let urban = Urban::new(&input.tile.buildings, builder, origin);
    let plan = markings::Plan::new(builder, origin);
    let yards = Yards::new(input.tile, builder, &plan.edges);
    let strips = median::strips(builder, &plan.edges, origin);
    let taken: Vec<DVec2> = plan
        .crosswalks
        .iter()
        .map(|c| c.middle() - origin)
        .collect();
    let cliffs = Cliffs::new(input, builder);
    let mall = mall::Street::near(builder, origin);
    let setting = Setting {
        urban: &urban,
        strips: &strips,
        cliffs: cliffs.as_ref(),
        mall: mall.as_ref(),
    };
    let shown = |s: &&Sheet| !plaza::footbridge(s, origin);
    let dress = |out: &mut MeshData, sheets: &[Sheet], full: bool| {
        for s in sheets.iter().filter(shown) {
            let drape = Drape::new(s);
            if s.part == 0 {
                freeride::paving::lay(&drape, out, builder, origin, full, m);
                grounds::lay(&drape, out, origin, m, false);
                garages::lay(&drape, out, origin, full, m);
            }
            if full {
                seams::build(out, s, input.tile, m);
                wear::build(
                    out,
                    builder,
                    &input.tile.props,
                    &drape,
                    s.part,
                    &plan,
                    origin,
                    &yards,
                    m,
                );
                if s.part == 0 {
                    if let Some(mall) = &mall {
                        mall.warn(&drape, out, builder, origin, m);
                    }
                    rocks::gullies(out, input.tile, &drape, m);
                    yards.wear(out, builder, input.tile, &drape, &plan.edges, m);
                }
            }
            let mut painter = Painter { drape: &drape, out };
            markings::paint(&mut painter, builder, &plan, s.part, full, m);
            if s.part == 0 {
                yards.crosswalks(&mut painter, &builder.roads, &plan.edges, &taken, m);
                grounds::lay(&drape, out, origin, m, true);
            }
        }
    };
    let shaded = |mut mesh: MeshData| {
        let halls = origin.as_vec2().extend(0.0);
        for (p, sky) in mesh.positions.iter().zip(&mut mesh.occlusion) {
            if let Some(k) = crate::stations::sky(*p + halls) {
                *sky = (*sky).min(k);
            }
        }
        merged(mesh, m)
    };
    let [sheets, rough] = [&input.surface.sheets, &input.surface.coarse].map(|s| absorbed(s));
    let mut out = Vec::new();
    // Blocks take their farthest level closer by than a tile becomes `Middle`.
    let near = finest == Detail::Near;
    let mut chunks = Chunks::new(if near { Detail::Near } else { Detail::Far });
    {
        let sheets = &sheets;
        let drapes: Vec<(u32, Drape)> = sheets.iter().map(|s| (s.part, Drape::new(s))).collect();
        rail::build(&mut chunks, builder, &drapes, origin, m);
        let areas = &input.tile.areas;
        let terrain = |p: Vec2| crate::buildings::terrain(input.tile, p + origin.as_vec2());
        out.extend(structures::build(
            builder, sheets, &drapes, areas, origin, &terrain, m,
        ));
        if let Some((0, base)) = drapes.first() {
            if near {
                parking::build(&mut chunks, input, &urban.streets, base, m);
            }
            out.extend(rocks::build(
                input,
                builder,
                base,
                cliffs.as_ref(),
                m,
                finest,
            ));
        }
    }
    out.extend(chunks.finish(origin, false, BLOCKS, m));
    let mut place = |lods, cast_shadows| {
        out.push(Placed {
            lods,
            origin: origin.extend(0.0),
            cast_shadows,
        });
    };
    let mut coarse = MeshData::new();
    for s in rough.iter().filter(shown) {
        mesh(&mut coarse, input, builder, s, &setting, m, None);
    }
    dress(&mut coarse, &rough, false);
    let coarse = shaded(coarse);
    if finest == Detail::Near {
        let mut over = MeshData::new();
        dress(&mut over, &sheets, true);
        let mut rims = MeshData::new();
        for s in sheets.iter().filter(shown) {
            let (s, rims) = (curbs::rounded(s), Some(&mut rims));
            mesh(&mut over, input, builder, &s, &setting, m, rims);
        }
        let fine = chunks::split(shaded(over)).into_iter();
        let coarse = chunks::split(coarse);
        let rims = chunks::split(shaded(rims));
        for ((fine, coarse), rims) in fine.zip(coarse).zip(rims) {
            if !(fine.is_empty() && coarse.is_empty()) {
                let mut lods = chunks::lods([(fine, FINE), (coarse, f32::INFINITY)]);
                lods[1].screen_size = UNDERLAY;
                place(lods, true);
            }
            if !rims.is_empty() {
                let gone = (MeshData::new(), f32::INFINITY);
                place(chunks::lods([(rims, RIMS), gone]), false);
            }
        }
    } else {
        // About half a pixel at the distance where each begins.
        let tolerance = if finest == Detail::Far { 0.12 } else { 0.06 };
        let level = Lod {
            mesh: thin(&coarse, tolerance, m),
            screen_size: 0.0,
        };
        place(vec![level], true);
    }
    out
}

/// Drops triangles while each surface stays within `tolerance` meters.  Decals
/// keep theirs, and the edges of the tile still meet the neighbors.
fn thin(mesh: &MeshData, tolerance: f32, m: &GroundMaterials) -> MeshData {
    /// Numbers for the normal, the color, and the place in the pattern.
    const ATTRIBUTES: usize = 9;
    let decals = m.decals();
    let (over, solid): (Vec<&Section>, Vec<&Section>) = mesh
        .sections
        .iter()
        .partition(|s| decals.contains(&s.material));
    let range = |s: &Section| s.indices.start as usize..s.indices.end as usize;
    // A vertex of its own tells each triangle's material afterwards.
    let mut all = MeshData::new();
    let mut owner = Vec::new();
    for s in &solid {
        let list = gather(mesh, &mesh.indices[range(s)], &mut all);
        owner.resize(all.positions.len(), s.material);
        all.triangles(s.material, &list);
    }
    if all.is_empty() {
        return mesh.clone();
    }
    let bounds = all.bounds();
    let size = (bounds.max - bounds.min).max_element();
    let positions: Vec<[f32; 3]> = all.positions.iter().map(|p| p.to_array()).collect();
    let attributes: Vec<f32> = (0..positions.len())
        .flat_map(|i| {
            let n = all.normals[i].to_array();
            n.into_iter()
                .chain(all.colors[i].map(|c| f32::from(c) / 255.0))
                .chain(all.uvs[i].to_array())
        })
        .collect();
    let rim = |v: f32| !(0.01..TILE_SIZE as f32 - 0.01).contains(&v);
    let locks: Vec<bool> = all.positions.iter().map(|p| rim(p.x) || rim(p.y)).collect();
    // A shift of the pattern by five times `tolerance`, or a change of the
    // rest by a quarter, counts as much as `tolerance`, and errors count as
    // shares of the size.
    let mut weights = [tolerance / 0.25 / size; ATTRIBUTES];
    weights[ATTRIBUTES - 2..].fill(0.2 / size);
    let kept = simplify_with_attributes_and_locks_decoder(
        &all.indices,
        &positions,
        &attributes,
        &weights,
        ATTRIBUTES * size_of::<f32>(),
        &locks,
        0,
        tolerance,
        SimplifyOptions::ErrorAbsolute,
        None,
    );
    let mut out = MeshData::new();
    for s in &solid {
        let own = |t: &&[u32; 3]| owner[t[0] as usize] == s.material;
        let part = kept.as_chunks::<3>().0.iter().filter(own).flatten();
        let part: Vec<u32> = part.copied().collect();
        let list = gather(&all, &part, &mut out);
        out.triangles(s.material, &list);
    }
    for s in over {
        let list = gather(mesh, &mesh.indices[range(s)], &mut out);
        out.triangles(s.material, &list);
    }
    out
}

/// Copies the vertices that `indices` need, and returns the new indices.
fn gather(from: &MeshData, indices: &[u32], to: &mut MeshData) -> Vec<u32> {
    let mut moved = chunks::Moved::new(from);
    indices.iter().map(|&i| moved.to(from, i, to)).collect()
}

/// Gathers triangles into one section per material.  Decals blend in the order
/// of the sections.
pub(crate) fn merged(mut mesh: MeshData, m: &GroundMaterials) -> MeshData {
    let decals = m.decals();
    let rank = |s: &Section| (decals.iter().position(|d| *d == s.material), s.material);
    mesh.sections.sort_by_key(rank);
    let mut indices = Vec::with_capacity(mesh.indices.len());
    let mut sections: Vec<Section> = Vec::new();
    for s in &mesh.sections {
        let start = indices.len() as u32;
        indices.extend_from_slice(&mesh.indices[s.indices.start as usize..s.indices.end as usize]);
        let end = indices.len() as u32;
        match sections.last_mut() {
            Some(l) if l.material == s.material => l.indices.end = end,
            _ => sections.push(Section {
                material: s.material,
                indices: start..end,
            }),
        }
    }
    MeshData {
        indices,
        sections,
        ..mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `split` on a triangle whose longest side is easy to miss, and checks
    /// that the pieces cover the triangle.
    fn split_thin(split: impl Fn(&mut Cutter, Triangle) -> Vec<Triangle>) {
        let mut normals = vec![[Vec3::Z; 3]; 3];
        let mut cutter = Cutter {
            upright: Vec::new(),
            positions: vec![
                Vec3::ZERO,
                Vec3::new(100.0, 0.0, 0.0),
                Vec3::new(0.0, 2.5, 0.0),
            ],
            normals: &mut normals,
            made: HashMap::default(),
            halved: HashMap::default(),
            known: HashMap::default(),
        };
        let whole = Triangle {
            v: [0, 1, 2],
            ground: Ground::Land(None),
            edge: None,
        };
        let out = split(&mut cutter, whole);
        let area = |t: &Triangle| {
            let [a, b, c] = t.v.map(|i| cutter.positions[i as usize].truncate());
            (b - a).perp_dot(c - a) / 2.0
        };
        assert!((out.iter().map(area).sum::<f32>() - 125.0).abs() < 0.1);
    }

    #[test]
    fn a_thin_triangle_along_an_outline_ends() {
        split_thin(|cutter, t| {
            let level = |p: Vec2| if p.y > 0.0 { 0.0 } else { 1.0 };
            let (mut verge, mut out) = (HashSet::default(), Vec::new());
            refine(cutter, t, &level, &|_| 3.0, &mut verge, &mut out);
            out
        });
    }

    #[test]
    fn a_thin_triangle_with_rock_at_one_corner_ends() {
        split_thin(|cutter, t| {
            halve(cutter, t, &mut |a, b, cutter| {
                let [p, q] = [a, b].map(|i| cutter.positions[i as usize]);
                // Every new corner is rock too.
                let crosses = (a < 2) != (b < 2);
                p.distance(q) > 3.0 && cutter.halvings(a, b) < MOST && crosses
            })
        });
    }

    #[test]
    fn lawns_absorb_lone_scraps_of_walk() {
        let lawn = Ground::Land(None);
        // Three squares in a row, `size` meters wide, with separate corners.
        let row = |size: f32, grounds: [Ground; 3]| {
            let mut sheet = Sheet::default();
            for (k, ground) in grounds.into_iter().enumerate() {
                let first = sheet.positions.len() as u32;
                let corners = [(0, 0), (1, 0), (1, 1), (0, 1)];
                let corners = corners.map(|(x, y)| Vec3::new((x + k) as f32, y as f32, 0.0));
                sheet.positions.extend(corners.map(|p| p * size + 9.0));
                for v in [[0, 1, 2], [0, 2, 3]] {
                    let v = v.map(|i| i + first);
                    let edge = None;
                    sheet.triangles.push(Triangle { v, ground, edge });
                }
            }
            scraps(&sheet).into_iter().map(|s| s.0).collect::<Vec<_>>()
        };
        assert_eq!(row(2.0, [lawn, Ground::Path, lawn]), [2, 3]);
        assert!(row(3.0, [lawn, Ground::Path, lawn]).is_empty());
        assert!(row(2.0, [lawn, Ground::Path, Ground::CurbTop]).is_empty());
        let walk = [lawn, Ground::Path, Ground::Sidewalk];
        assert_eq!(row(1.5, walk), [2, 3, 4, 5]);
    }

    #[test]
    fn scraps_of_soil_take_the_paving_around() {
        let (paved, soil) = ((MaterialId(0), Look::Worn), (MaterialId(1), Look::Dry));
        // A strip of squares, `size` meters wide, with soil in the second.
        let dress = |size: f32, kind: Option<AreaKind>| {
            let positions: Vec<Vec3> = (0..8)
                .map(|i| Vec3::new((i / 2) as f32, (i % 2) as f32, 0.0) * size + 9.0)
                .collect();
            let pieces: Vec<(Triangle, Cover)> = (0..3)
                .flat_map(|k| [[0, 2, 1], [1, 2, 3]].map(|v| v.map(|i| i + 2 * k)))
                .map(|v| {
                    let ground = Ground::Land(kind);
                    let edge = None;
                    (Triangle { v, ground, edge }, Cover::Dry)
                })
                .collect();
            let first = |k| if k / 2 == 1 { soil } else { paved };
            let mut dressed: Vec<_> = (0..6).map(first).collect();
            pave_islands(
                &pieces,
                &positions,
                &places(&positions),
                &mut dressed,
                &[paved.0],
            );
            dressed[2] == paved && dressed[3] == paved
        };
        assert!(dress(2.0, None));
        assert!(!dress(5.0, None));
        assert!(!dress(2.0, Some(AreaKind::Residential)));
    }

    #[test]
    fn joints_spread_around_a_bend() {
        let road = [[0.0, 0.0, 0.0], [50.0, 0.0, 0.0], [80.0, 40.0, 0.0]];
        let line = Line::new(&road);
        let center = DVec2::new(50.0, 0.0);
        let mut last = DVec2::ZERO;
        // Around the outside, from square to one leg to square to the other.
        let turn = (4.0f64 / 3.0).atan();
        for k in 0..=40 {
            let spoke = DVec2::from_angle(turn * k as f64 / 40.0).rotate(DVec2::new(0.0, -8.0));
            let next = line.follow(center + spoke);
            let step = next.x - last.x;
            assert!(k == 0 || (0.05..0.5).contains(&step), "{step} at {k}");
            last = next;
        }
        assert!((last.y + 8.0).abs() < 0.01, "{last}");
    }
}
