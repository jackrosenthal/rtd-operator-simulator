//! Snow, slush, sand, and ice on roads, from the state that tires feel.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use glam::{Affine3A, DVec2, Vec2, Vec3};
use rtd_core::world::{AreaKind, EdgeIx, RoadEdge, Surface};
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::cover::{Conditions, Cover, OnRoad, TRACK, WINDROW, traffic};
use rtd_world::surface::halls::indoors;
use rtd_world::surface::ribbon::{Drift, Ribbon, drivable, minor, street, xy};
use rtd_world::surface::{Ground, Hit, Level, SurfaceBuilder};

use crate::chunks::{Chunks, LEVELS};
use crate::drape::Drape;
use crate::facades::Detail;
use crate::noise::value;
use crate::paint::GroundMaterials;
use crate::{Placed, TileInput, rocks};

pub const REACH: [f32; LEVELS] = [70.0, 220.0, 1500.0];
/// Along the road, at the finest level.
const STEP: f64 = 2.0;
/// How much longer the marks in slush and snow are along the road than across.
const STREAK: f64 = 3.0;
/// From the closest wheel path to the edge of a lane, in meters.
const JOINT: f64 = 0.8;
/// Steps that share a block.
const BLOCK: usize = 16;
/// Above the pavement, by level.
const LIFT: [f32; LEVELS] = [0.008, 0.02, 0.05];
/// Opacity below which a layer is left out, by level.
const FAINT: [f32; LEVELS] = [0.03, 0.08, 0.15];
/// Square meters below which a piece between the strips is left out, by level.
const SPECK: [f32; LEVELS] = [0.0, 0.1, 0.6];

/// Snow on one tile's roads.  Build again when the conditions change, and draw
/// over the ground from [`crate::ground::build`], which stays as it is.
/// `finest` leaves out the levels for closer by.
pub fn build(
    input: &TileInput,
    b: &SurfaceBuilder,
    c: &Conditions,
    m: &GroundMaterials,
    finest: Detail,
) -> Vec<Placed> {
    let bare = c.snow <= 0.0005 && c.sanded <= 0.0;
    let frozen = c.temperature < 4.0 && input.surface.surveyed;
    if bare && !frozen {
        return Vec::new();
    }
    let origin = input.tile.id.origin();
    let mut flat = Chunks::new(finest);
    let mut banks = Chunks::new(finest);
    let drapes: Vec<(u32, Drape)> = input
        .surface
        .sheets
        .iter()
        .map(|s| (s.part, Drape::new(s)))
        .collect();
    if let Some((0, base)) = drapes.first()
        && frozen
    {
        rocks::ice(&mut banks, input, base, m);
    }
    if bare {
        return banks.finish(origin, false, REACH, m);
    }
    let mut roads = Vec::new();
    for ix in b.edges_within(origin - 8.0, origin + 520.0) {
        let e = &b.roads.edges[ix.ix()];
        if !drivable(e.class) || e.tunnel {
            continue;
        }
        let drift = b.drift(ix);
        roads.push(Road {
            part: b.part(ix),
            ix,
            e,
            r: Ribbon::new(&b.roads, ix, origin, &drift, |_| false),
            drift,
            origin,
        });
    }
    // Where roads overlap, the more important one covers the ground.
    roads.sort_by_key(|r| (r.part, r.e.class));
    let strips = Strips::new(&roads);
    let mut covered = Covered::default();
    for (i, road) in roads.iter().enumerate() {
        let Some((_, drape)) = drapes.iter().find(|d| d.0 == road.part) else {
            continue;
        };
        let owns = |p| strips.owner(road.part, p).is_none_or(|o| o == i);
        for q in road.pavement(&mut flat, b, drape, c, m, owns) {
            covered.add(road.part, q);
        }
        if street(road.e.class) && road.part == 0 {
            for side in [1.0, -1.0] {
                road.bank(&mut banks, drape, side, c, m);
            }
        }
    }
    corners(&mut flat, input, b, c, m, &covered);
    let mut out = flat.finish(origin, false, REACH, m);
    out.extend(banks.finish(origin, true, REACH, m));
    out
}

fn paved(g: Ground) -> bool {
    matches!(
        g,
        Ground::Road(_) | Ground::Gutter | Ground::BusPad | Ground::TrackSlab
    )
}

/// Ground in the materials of roads, on which the shaders draw no snow.
fn bare(g: Ground) -> bool {
    use AreaKind::{Driveway, Parking, Roadway};
    paved(g)
        || matches!(
            g,
            Ground::Path | Ground::Land(Some(Driveway | Parking | Roadway))
        )
}

/// Pavement which the roads' strips leave out, as in junctions and parking
/// lots.
fn corners(
    chunks: &mut Chunks,
    input: &TileInput,
    b: &SurfaceBuilder,
    c: &Conditions,
    m: &GroundMaterials,
    covered: &Covered,
) {
    let origin = input.tile.id.origin();
    for sheet in &input.surface.sheets {
        if sheet.level == Level::Tunnel {
            continue;
        }
        let mut known: HashMap<[i32; 3], Spot> = HashMap::new();
        let curbs: HashSet<u32> = sheet
            .triangles
            .iter()
            .filter(|t| !paved(t.ground))
            .flat_map(|t| t.v)
            .collect();
        for t in sheet.triangles.iter().filter(|t| bare(t.ground)) {
            // Trains sweep slabs apart from streets.
            if t.ground == Ground::TrackSlab && t.edge.is_none() {
                continue;
            }
            let road = t.edge.filter(|_| paved(t.ground));
            let class = road.map(|ix| b.roads.edges[ix.ix()].class);
            let road = road.filter(|_| class.is_some_and(drivable));
            let mut spot = |&(p, curb): &(Vec3, f32)| {
                let key = (p * 50.0).round().as_ivec3().to_array();
                *known.entry(key).or_insert_with(|| {
                    let hit = Hit {
                        z: p.z as f64,
                        normal: Vec3::Z,
                        ground: t.ground,
                        edge: t.edge,
                        level: sheet.level,
                    };
                    let world = origin + p.truncate().as_dvec2();
                    let on = road.and_then(|ix| b.on_road(world, &hit, ix));
                    let cover = match on {
                        Some(r) => {
                            let edge = if curb > 0.99 { 0.0 } else { f64::INFINITY };
                            c.road(world, hit.z, &OnRoad { edge, ..r })
                        }
                        None if road.is_some() || indoors(world) => Cover::default(),
                        None => c.land(world, hit.z, t.ground),
                    };
                    Spot {
                        p,
                        grain: p.truncate(),
                        cover,
                        traffic: road.and(class).map_or(0.0, traffic),
                    }
                })
            };
            let whole = t.v.map(|i| {
                let curb = if curbs.contains(&i) { 1.0 } else { 0.0 };
                (sheet.positions[i as usize], curb)
            });
            for piece in covered.beyond(sheet.part, whole.to_vec()) {
                let n = piece.len();
                let mid = piece.iter().map(|v| v.0).sum::<Vec3>() / n as f32;
                let long = (0..n)
                    .map(|e| piece[e].0.distance(piece[(e + 1) % n].0))
                    .fold(0.0, f32::max);
                let size = area(&piece);
                let ring: Vec<Spot> = piece.iter().map(&mut spot).collect();
                let center = (long >= 4.0).then(|| spot(&(mid, 0.0)));
                chunks.all(mid.truncate(), |out, level| {
                    if size < SPECK[level] {
                        return;
                    }
                    if let Some(center) = center.filter(|_| level == 0) {
                        for i in 0..n {
                            let corners = [Some(ring[i]), Some(ring[(i + 1) % n]), Some(center)];
                            cell(out, &corners, level, m);
                        }
                        return;
                    }
                    for i in 2..n {
                        let corners = [Some(ring[0]), Some(ring[i - 1]), Some(ring[i])];
                        cell(out, &corners, level, m);
                    }
                });
            }
        }
    }
}

/// Corners of a flat piece of ground, each with a share which ends lerp.
type Piece = Vec<(Vec3, f32)>;

/// Parts of a convex piece to the left of the line from `a` toward `d`, and to
/// the right.
fn split(piece: &Piece, a: DVec2, d: DVec2) -> [Piece; 2] {
    let side = |v: &(Vec3, f32)| d.perp_dot(v.0.truncate().as_dvec2() - a) as f32;
    let mut out = [vec![], vec![]];
    for (i, v) in piece.iter().enumerate() {
        let w = &piece[(i + 1) % piece.len()];
        let (s, t) = (side(v), side(w));
        if s >= 0.0 {
            out[0].push(*v);
        }
        if s <= 0.0 {
            out[1].push(*v);
        }
        if s * t < 0.0 {
            let u = s / (s - t);
            let x = (v.0.lerp(w.0, u), v.1 + (w.1 - v.1) * u);
            out.iter_mut().for_each(|o| o.push(x));
        }
    }
    out
}

fn area(piece: &Piece) -> f32 {
    let p = |i: usize| piece[i].0.truncate();
    (2..piece.len())
        .map(|i| (p(i - 1) - p(0)).perp_dot(p(i) - p(0)) / 2.0)
        .sum()
}

/// Finds the road whose strip covers a point.
struct Strips<'a> {
    roads: &'a [Road<'a>],
    /// Roads and their segments, by cell.
    cells: Vec<Vec<(u32, u32)>>,
}

/// Pieces of pavement which the strips cover, counterclockwise.
#[derive(Default)]
struct Covered {
    quads: Vec<(u32, [DVec2; 4])>,
    /// Quads, by cell.
    cells: HashMap<(usize, usize), Vec<u32>>,
}

impl Covered {
    fn add(&mut self, part: u32, quad: [DVec2; 4]) {
        let (lo, hi) = (
            cell_at(quad.into_iter().fold(DVec2::INFINITY, DVec2::min)),
            cell_at(quad.into_iter().fold(DVec2::NEG_INFINITY, DVec2::max)),
        );
        for y in lo.1..=hi.1 {
            for x in lo.0..=hi.0 {
                let cell = self.cells.entry((x, y)).or_default();
                cell.push(self.quads.len() as u32);
            }
        }
        self.quads.push((part, quad));
    }

    /// Parts of a triangle that no quad covers.
    fn beyond(&self, part: u32, triangle: Piece) -> Vec<Piece> {
        // Too small to see.
        const LEAST: f32 = 0.01;
        let ends = |f: fn(DVec2, DVec2) -> DVec2| {
            let p = triangle.iter().map(|v| v.0.truncate().as_dvec2());
            p.reduce(f).unwrap_or_default()
        };
        let (lo, hi) = (cell_at(ends(DVec2::min)), cell_at(ends(DVec2::max)));
        let mut near: Vec<u32> = (lo.1..=hi.1)
            .flat_map(|y| {
                (lo.0..=hi.0).flat_map(move |x| self.cells.get(&(x, y)).into_iter().flatten())
            })
            .copied()
            .filter(|&i| self.quads[i as usize].0 == part)
            .collect();
        near.sort_unstable();
        near.dedup();
        let mut left = vec![triangle];
        for i in near {
            let quad = self.quads[i as usize].1;
            let mut next = Vec::with_capacity(left.len());
            for mut piece in left {
                for e in 0..4 {
                    let [inside, outside] = split(&piece, quad[e], quad[(e + 1) % 4] - quad[e]);
                    if outside.len() > 2 && area(&outside) > LEAST {
                        next.push(outside);
                    }
                    piece = inside;
                    if piece.len() < 3 {
                        break;
                    }
                }
            }
            left = next;
            if left.is_empty() {
                break;
            }
        }
        left
    }
}

const CELL: f64 = 16.0;
const CELLS: usize = 34;

fn cell_at(p: DVec2) -> (usize, usize) {
    let q = (p / CELL + 1.0).clamp(DVec2::ZERO, DVec2::splat(CELLS as f64 - 1.0));
    (q.x as usize, q.y as usize)
}

impl<'a> Strips<'a> {
    fn new(roads: &'a [Road<'a>]) -> Self {
        let mut cells = vec![Vec::new(); CELLS * CELLS];
        for (i, r) in roads.iter().enumerate() {
            for (k, w) in r.r.p.windows(2).enumerate() {
                let reach = r.r.half[k].max(r.r.half[k + 1]) + 0.2;
                let lo = cell_at(w[0].min(w[1]) - reach);
                let hi = cell_at(w[0].max(w[1]) + reach);
                for y in lo.1..=hi.1 {
                    for x in lo.0..=hi.0 {
                        cells[y * CELLS + x].push((i as u32, k as u32));
                    }
                }
            }
        }
        Self { roads, cells }
    }

    fn owner(&self, part: u32, p: DVec2) -> Option<usize> {
        let (x, y) = cell_at(p);
        self.cells[y * CELLS + x]
            .iter()
            .find(|&&(i, k)| {
                let (road, k) = (&self.roads[i as usize], k as usize);
                let (a, d) = (road.r.p[k], road.r.p[k + 1] - road.r.p[k]);
                let t = (p - a).dot(d) / d.length_squared().max(1e-9);
                road.part == part
                    && (0.0..=1.0).contains(&t)
                    // Neighbors share an edge.
                    && p.distance(a + d * t) < road.r.half[k] - 0.1
            })
            .map(|c| c.0 as usize)
    }
}

/// Direction of the road's segment closest to `p`.
fn heading(e: &RoadEdge, p: DVec2) -> DVec2 {
    let ends = |w: &[[f32; 3]]| (xy(w[0]), xy(w[1]) - xy(w[0]));
    let far = |w: &[[f32; 3]]| {
        let (a, d) = ends(w);
        let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
        p.distance_squared(a + d * t)
    };
    e.points
        .windows(2)
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .map_or(DVec2::ZERO, |w| ends(w).1.normalize_or_zero())
}

struct Road<'a> {
    part: u32,
    ix: EdgeIx,
    e: &'a RoadEdge,
    r: Ribbon,
    drift: Drift,
    origin: DVec2,
}

/// Point of the grid over the pavement.
#[derive(Clone, Copy)]
struct Spot {
    p: Vec3,
    /// Along the road, shortened by `STREAK`, and across.  Continuous where
    /// one road follows another.
    grain: Vec2,
    cover: Cover,
    traffic: f32,
}

/// Decal colors with alpha, from the bottom up.
fn layers(s: &Spot, m: &GroundMaterials) -> [(MaterialId, [f32; 4]); 4] {
    let c = &s.cover;
    let white = c.white();
    // Tires and exhaust gray the snow.
    let clean = (1.0 - 0.09 * s.traffic - 0.14 * c.sand) * (1.0 - 0.6 * c.grime);
    let warm = 1.0 - 0.12 * c.sand - 0.2 * c.grime;
    [
        (m.sand, [1.0, 1.0, 1.0, 0.2 * c.sand * (1.0 - white)]),
        (m.slush, [0.47, 0.455, 0.435, 0.88 * c.slush]),
        (
            m.snow,
            [clean, clean * (1.0 + warm) / 2.0, clean * warm, white],
        ),
        (m.ice, [0.17, 0.19, 0.21, 0.72 * c.ice]),
    ]
}

impl Road<'_> {
    /// Meters by which the strip reaches past the lanes.
    fn over(&self) -> f64 {
        // Over the ragged edge of the asphalt.
        if self.drift.curbed { -0.02 } else { 0.15 }
    }

    fn section(&self, s: f64) -> (DVec2, DVec2, f64) {
        let r = &self.r;
        let k = r.s.partition_point(|&x| x <= s).clamp(1, r.s.len() - 1);
        let t = ((s - r.s[k - 1]) / (r.s[k] - r.s[k - 1]).max(1e-6)).clamp(0.0, 1.0);
        (
            r.p[k - 1].lerp(r.p[k], t),
            r.n[k - 1].lerp(r.n[k], t).normalize_or(r.n[k]),
            r.half[k - 1] + (r.half[k] - r.half[k - 1]) * t,
        )
    }

    /// Offsets to the right that catch every wheel path, and their count per
    /// lane.
    fn offsets(&self, s: f64, half: f64) -> Vec<f64> {
        let mut out = vec![-half + 0.02];
        for (i, l) in self.e.lanes.iter().enumerate() {
            let (left, right) = self.drift.sides(self.e, i, s);
            let (c, w) = ((left + right) / 2.0, (right - left).max(0.0) / 2.0);
            for o in [-w, -TRACK - 0.32, -TRACK, -TRACK + 0.32] {
                out.push(c + o.max(-w));
            }
            for o in [0.0, TRACK - 0.32, TRACK, TRACK + 0.32] {
                out.push(c + o.min(w));
            }
        }
        out.push(half - 0.02);
        for i in 1..out.len() {
            out[i] = out[i].max(out[i - 1]).min(half - 0.02);
        }
        if !self.drift.curbed {
            out[0] = -half - self.over();
            *out.last_mut().unwrap() = half + self.over();
        }
        out
    }

    /// Returns the pieces which this road covers.
    fn pavement(
        &self,
        chunks: &mut Chunks,
        b: &SurfaceBuilder,
        drape: &Drape,
        c: &Conditions,
        m: &GroundMaterials,
        owns: impl Fn(DVec2) -> bool,
    ) -> Vec<[DVec2; 4]> {
        let len = self.r.len();
        let count = (len / STEP).round().max(1.0) as usize;
        let traffic = traffic(self.e.class);
        let along = (self.r.p[1] - self.r.p[0]).normalize_or(DVec2::X);
        // The same for either direction of the road.
        let way = if along.x + 0.3 * along.y > 0.0 {
            1.0
        } else {
            -1.0
        };
        let start = (way * along.dot(self.origin + self.r.p[0])).rem_euclid(256.0 * STREAK);
        let near =
            |p: DVec2| p.cmpge(DVec2::splat(-6.0)).all() && p.cmple(DVec2::splat(518.0)).all();
        let rows: Vec<Vec<Option<Spot>>> = (0..=count)
            .map(|i| {
                let s = len * i as f64 / count as f64;
                let (p, n, half) = self.section(s);
                let mut offsets = self.offsets(s, half);
                if !near(p) {
                    return vec![None; offsets.len()];
                }
                let shade = b.shade(self.origin + p, self.z(s));
                let open = [-1.0, 1.0]
                    .map(|side| self.goes_on(b, drape, p - n * (side * half), n * -side));
                // Meet the other half of the road.
                if open[0] {
                    offsets[0] = offsets[0].min(-half);
                }
                if open[1] {
                    let last = offsets.len() - 1;
                    offsets[last] = offsets[last].max(half);
                }
                offsets
                    .iter()
                    .map(|&o| {
                        let q = p - n * o;
                        let at = q.as_vec2().clamp(Vec2::splat(0.001), Vec2::splat(511.999));
                        let (z, t) = drape.triangle(at)?;
                        // Aisles and driveways run on over walks, without curbs.
                        let on = bare(t.ground)
                            || t.ground == Ground::Shoulder
                            || minor(self.e.class) && t.ground != Ground::Wall;
                        if !on {
                            return None;
                        }
                        let goes_on = open[(o > 0.0) as usize];
                        let track = b.track(self.e, &self.drift, s, o);
                        let track = b.crossed(self.ix, self.origin + q, track);
                        let road = OnRoad {
                            class: self.e.class,
                            // Alike on both halves of the road where they meet.
                            track: if goes_on {
                                let own = ((half - o.abs()) / 0.9).clamp(0.0, 1.0);
                                JOINT + (track - JOINT) * own
                            } else {
                                track
                            },
                            edge: if goes_on {
                                f64::INFINITY
                            } else {
                                half - o.abs()
                            },
                            bridge: self.e.bridge,
                            shade,
                        };
                        Some(Spot {
                            p: at.extend(z),
                            grain: DVec2::new((start + way * s) / STREAK, way * o).as_vec2(),
                            cover: if indoors(self.origin + q) {
                                Cover::default()
                            } else {
                                c.road(self.origin + q, z as f64, &road)
                            },
                            traffic,
                        })
                    })
                    .collect()
            })
            .collect();
        let rows = taper(&rows);
        let wide = rows[0].len();
        let quad = |[u, v]: [usize; 2], [k, h]: [usize; 2]| {
            [rows[u][h], rows[v][h], rows[v][k], rows[u][k]]
        };
        // Cells which run into another road, or off the pavement, are left to
        // `corners`.
        let free: Vec<Vec<bool>> = rows
            .iter()
            .map(|row| {
                let free = |s: &Option<Spot>| s.is_some_and(|s| owns(s.p.truncate().as_dvec2()));
                row.iter().map(free).collect()
            })
            .collect();
        let laid = |u: usize, k: usize| {
            free[u][k] && free[u][k + 1] && free[u + 1][k] && free[u + 1][k + 1]
        };
        let mut i = 0;
        while i < count {
            let j = (i + BLOCK).min(count);
            let mid = self
                .section(len * (i + j) as f64 / 2.0 / count as f64)
                .0
                .as_vec2();
            chunks.all(mid, |out, level| {
                let (along, across) = [(1, 1), (2, 2), (4, 4)][level];
                for u in (i..j).step_by(along) {
                    let v = (u + along).min(j);
                    for k in (0..wide - 1).step_by(across) {
                        let h = (k + across).min(wide - 1);
                        if (u..v).all(|u| (k..h).all(|k| laid(u, k))) {
                            cell(out, &quad([u, v], [k, h]), level, m);
                            continue;
                        }
                        // Columns laid all the way, and then what is left of
                        // each row.
                        let long = |k: usize| (u..v).all(|u| laid(u, k));
                        for [k, h] in runs(k..h, long) {
                            cell(out, &quad([u, v], [k, h]), level, m);
                        }
                        for u in u..v {
                            for [k, h] in runs(k..h, |k| laid(u, k) && !long(k)) {
                                cell(out, &quad([u, u + 1], [k, h]), level, m);
                            }
                        }
                    }
                }
            });
            i = j;
        }

        // Join steps on one straight segment, and cells side by side.
        let segment = |u: usize| {
            let s = |i: usize, by: f64| len * i as f64 / count as f64 + by;
            let at = |s: f64| self.r.s.partition_point(|&x| x <= s);
            let (a, b) = (at(s(u, 1e-6)), at(s(u + 1, -1e-6)));
            (a == b && (0..wide - 1).all(|k| laid(u, k))).then_some(a)
        };
        let mut covered = Vec::new();
        let mut add = |u: [usize; 2], k: [usize; 2]| {
            let q = quad(u, k).map(|s| s.map(|s| s.p.truncate().as_dvec2()));
            if let [Some(a), Some(b), Some(c), Some(d)] = q {
                covered.push([a, b, c, d]);
            }
        };
        let mut u = 0;
        while u < count {
            let mut v = u + 1;
            if let Some(line) = segment(u) {
                while v < count && segment(v) == Some(line) {
                    v += 1;
                }
                add([u, v], [0, wide - 1]);
            } else {
                let mut k = 0;
                while k + 1 < wide {
                    let mut h = k;
                    while h + 1 < wide && laid(u, h) {
                        h += 1;
                    }
                    if h > k {
                        add([u, v], [k, h]);
                    }
                    k = h.max(k + 1);
                }
            }
            u = v;
        }
        covered
    }

    /// Whether the pavement goes on beyond the edge at `p`, toward `out`, into
    /// a road which runs the same way.
    fn goes_on(&self, b: &SurfaceBuilder, drape: &Drape, p: DVec2, out: DVec2) -> bool {
        let q = p + out * 0.5;
        if q.min_element() < 0.0 || q.max_element() > 512.0 {
            return false;
        }
        let Some((_, t)) = drape.triangle(q.as_vec2()) else {
            return false;
        };
        let Some(other) = t.edge.filter(|_| paved(t.ground)) else {
            return false;
        };
        let along = |e: &RoadEdge| heading(e, self.origin + q);
        along(&b.roads.edges[other.ix()]).dot(along(self.e)) > 0.7
    }

    fn z(&self, s: f64) -> f64 {
        let k = self
            .r
            .s
            .partition_point(|&x| x <= s)
            .clamp(1, self.r.s.len() - 1);
        self.r.z[k]
    }

    /// Snow that plows pushed off the pavement.
    fn bank(
        &self,
        chunks: &mut Chunks,
        drape: &Drape,
        side: f64,
        c: &Conditions,
        m: &GroundMaterials,
    ) {
        if matches!(self.e.surface, Surface::Pavers) {
            return;
        }
        const N: usize = 9;
        const OUT: [f64; N] = [-0.18, -0.04, 0.26, 0.42, 0.62, 0.85, 1.1, 1.3, WINDROW];
        const BLOCK: usize = 48;
        /// The curb's side of the bank stays straight up to the end.
        const CURB: f64 = 0.26;
        /// Steps over which an end tapers off.
        const ROUND: usize = 5;
        // From the points on either side of a curb to the curb's top, wherever
        // `curbs` draws the curve.
        const TOP: [f64; 3] = [0.0, 0.1, -0.1];
        // Least depth between the edges, or the ground pokes through.
        const LEAST: f32 = 0.035;
        // Behind a curb, the edge of a lawn stands up to 7 cm higher; see
        // `rim` in `ground.rs`.
        const OVER_LAWN: [f32; 4] = [LEAST, LEAST, 0.105, 0.07];
        let len = self.r.len();
        let count = (len / 0.5).round().max(1.0) as usize;
        // `full` is 1 where the bank is whole, and 0 where the bank ends.
        let section = |i: usize, full: f32| -> Piled<[Vec3; N]> {
            let (p, n, half) = self.section(len * i as f64 / count as f64);
            let at = |o: f64| p + n * (side * (half + o));
            let mut row = [Vec3::ZERO; N];
            let mut high: f32 = 0.0;
            for (k, (r, o)) in row.iter_mut().zip(OUT).enumerate() {
                let out = o;
                let o = o.min(CURB + (o - CURB) * (0.5 + 0.5 * full as f64));
                let q = at(o).as_vec2();
                if q.min_element() < 0.0 || q.max_element() > 512.0 {
                    return Piled::Beyond;
                }
                if indoors(self.origin + at(o)) {
                    return Piled::Bare;
                }
                let Some((z, g)) = drape.ground(q) else {
                    return Piled::Beyond;
                };
                let open = matches!(
                    g,
                    Ground::Land(_)
                        | Ground::Shoulder
                        | Ground::CurbTop
                        | Ground::CurbFace
                        | Ground::Sidewalk
                );
                if o > 0.0 && !open {
                    return Piled::Bare;
                }
                let h = c.windrow(self.origin + at(o), z as f64, self.e.class, out);
                high = high.max(h);
                *r = q.extend(z + h * full - 0.02);
                if k > 0 && k < N - 1 {
                    let to = TOP.get(k).copied().unwrap_or(0.0);
                    let top = drape.ground(at(o + to).as_vec2());
                    // A curb, and not a wall.
                    let top = top.map_or(z, |t| t.0.clamp(z, z + 0.2));
                    let least = match g {
                        Ground::Land(_) => OVER_LAWN.get(k).copied().unwrap_or(LEAST),
                        _ => LEAST,
                    };
                    r.z = top + h.max(least) * full - 0.02;
                }
            }
            if high > 0.03 {
                Piled::Row(row)
            } else {
                Piled::Bare
            }
        };
        let whole: Vec<_> = (0..=count).map(|i| section(i, 1.0)).collect();
        let bare = |i: usize| matches!(whole.get(i), Some(Piled::Bare));
        let rows: Vec<Option<[Vec3; N]>> = whole
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let Piled::Row(row) = row else { return None };
                let end = (1..=ROUND).find(|&d| bare(i + d) || i >= d && bare(i - d));
                let Some(d) = end else { return Some(*row) };
                let rest = 1.0 - (d - 1) as f32 / ROUND as f32;
                match section(i, (1.0 - rest * rest).max(0.0).sqrt()) {
                    Piled::Row(row) => Some(row),
                    _ => Some(*row),
                }
            })
            .collect();
        let mut i = 0;
        while i < count {
            let j = (i + BLOCK).min(count);
            let Some(mid) = rows[i..=j].iter().flatten().next() else {
                i = j;
                continue;
            };
            chunks.all(mid[3].truncate(), |out, level| {
                let (along, across) = [(1, 1), (4, 2), (12, 4)][level];
                let mut mesh = MeshData::new();
                let mut u = i;
                while u < j {
                    let v = (u + along).min(j);
                    if let (Some(a), Some(b)) = (&rows[u], &rows[v]) {
                        let base = mesh.positions.len() as u32;
                        let picks: Vec<usize> = (0..N).step_by(across).collect();
                        for row in [a, b] {
                            for &k in &picks {
                                // Sand and grime come along from the road.
                                let world = self.origin + row[k].truncate().as_dvec2();
                                let near = 1.0 - k as f32 / (N - 1) as f32;
                                let grime = near.sqrt() * (0.2 + 0.7 * value(world, 0.8, 61));
                                let tint = Vec3::ONE.lerp(Vec3::new(0.52, 0.47, 0.40), grime);
                                let x = mesh.vertex(row[k], Vec3::Z, row[k].truncate());
                                let c = (tint * 255.0).to_array().map(|c| c as u8);
                                mesh.colors[x as usize] = [c[0], c[1], c[2], 255];
                            }
                        }
                        let w = picks.len() as u32;
                        for k in 0..w - 1 {
                            let q = [base + k, base + w + k, base + w + k + 1, base + k + 1];
                            // `OUT` runs to the left on the left side.
                            let q = if side > 0.0 {
                                q
                            } else {
                                [q[1], q[0], q[3], q[2]]
                            };
                            mesh.triangles(m.bank, &[q[0], q[1], q[2], q[0], q[2], q[3]]);
                        }
                    }
                    u = v;
                }
                if !mesh.is_empty() {
                    mesh.smooth_normals();
                    out.append(&mesh, Affine3A::IDENTITY);
                }
            });
            i = j;
        }
    }
}

/// What plows left at one place along the curb.
enum Piled<T> {
    Row(T),
    /// A drive, a street, or too little snow.
    Bare,
    /// Another tile knows.
    Beyond,
}

/// Spread snow and slush along the road, so that patches end gradually.  The
/// first and last rows stay as they are, to meet the next road.
fn taper(rows: &[Vec<Option<Spot>>]) -> Vec<Vec<Option<Spot>>> {
    const SPREAD: usize = 2;
    let blend = |i: usize, k: usize| {
        let mut spot = rows[i][k]?;
        let reach = SPREAD.min(i).min(rows.len() - 1 - i);
        let (mut sum, mut total) = ([0.0; 3], 0.0);
        let near = &rows[i - reach..=i + reach];
        for (j, row) in near.iter().enumerate() {
            let Some(c) = row[k].map(|s| s.cover) else {
                continue;
            };
            let weight = (reach + 1 - reach.abs_diff(j)) as f32;
            for (to, x) in sum.iter_mut().zip([c.snow, c.packed, c.slush]) {
                *to += x * weight;
            }
            total += weight;
        }
        let c = &mut spot.cover;
        [c.snow, c.packed, c.slush] = sum.map(|x| x / total);
        Some(spot)
    };
    (0..rows.len())
        .map(|i| (0..rows[i].len()).map(|k| blend(i, k)).collect())
        .collect()
}

/// Ranges of neighbors within `all` for which `keep` holds.
fn runs(all: Range<usize>, keep: impl Fn(usize) -> bool) -> Vec<[usize; 2]> {
    let mut out: Vec<[usize; 2]> = Vec::new();
    for k in all.filter(|&k| keep(k)) {
        match out.last_mut().filter(|r| r[1] == k) {
            Some(r) => r[1] = k + 1,
            None => out.push([k, k + 1]),
        }
    }
    out
}

/// One convex, counterclockwise cell, in each layer that shows.
fn cell<const N: usize>(
    out: &mut MeshData,
    corners: &[Option<Spot>; N],
    level: usize,
    m: &GroundMaterials,
) {
    if corners.iter().any(Option::is_none) {
        return;
    }
    let corners = corners.map(Option::unwrap);
    let colors = corners.map(|s| layers(&s, m));
    for l in 0..colors[0].len() {
        if colors.iter().all(|c| c[l].1[3] < FAINT[level]) {
            continue;
        }
        let v: [u32; N] = std::array::from_fn(|i| {
            let p = corners[i].p + Vec3::Z * LIFT[level];
            let v = out.vertex(p, Vec3::Z, corners[i].grain);
            out.colors[v as usize] = colors[i][l].1.map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8);
            v
        });
        for i in 2..N {
            out.triangles(colors[0][l].0, &[v[0], v[i - 1], v[i]]);
        }
    }
}
