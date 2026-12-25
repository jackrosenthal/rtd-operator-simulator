//! Meshes of the finished ground, from the same triangles that ground queries
//! read.

use std::collections::{HashMap, HashSet};

use glam::{DVec2, IVec3, Vec2, Vec3};
use meshopt::{SimplifyOptions, simplify_with_attributes_and_locks_decoder};
use rtd_core::geo::{self, TILE_SIZE};
use rtd_core::world::{
    AreaKind, Building, BuildingKind, COVER_CELLS, EdgeIx, PropKind, RoadClass, Surface, Tile,
};
use rtd_render::{Lod, MaterialId, MeshData, Section};
use rtd_world::surface::halls::lincoln_walk;
use rtd_world::surface::ribbon::{street, xy};
use rtd_world::surface::{Ground, Level, Sheet, SurfaceBuilder, Triangle};

use crate::buildings::district::{District, district};
use crate::chunks::{self, Chunks};
use crate::cliffs::{self, Cliffs, Corner};
use crate::drape::Drape;
use crate::facades::Detail;
use crate::kit::{contains, ring};
use crate::landmarks::depot_plaza;
use crate::markings::{self, Painter};
use crate::noise::value;
use crate::paint::{GroundMaterials, VERGE_SHADE};
use crate::stations::{freeride, junction, plaza, union};
use crate::streets::Streets;
use crate::yards::Yards;
use crate::{Placed, TileInput, median, parking, paving, rail, rocks, seams, structures, wear};

/// Surfaces that shade smoothly into each other.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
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
    /// Around paved aisles.
    aisles: Vec<bool>,
}

const URBAN: usize = 32;

/// Lushness, 0 to 1, where the survey shows only pavement.
const SPARSE: f32 = 0.4;

impl Urban {
    pub fn new(buildings: &[Building], surface: &SurfaceBuilder, origin: DVec2) -> Self {
        let mut cells = vec![0.0f32; URBAN * URBAN];
        let mut settled = vec![0u16; URBAN * URBAN];
        let mut aisles = vec![false; URBAN * URBAN];
        let cell = 512.0 / URBAN as f64;
        for e in surface.edges_within(origin - cell, origin + TILE_SIZE + cell) {
            let e = &surface.roads.edges[e.ix()];
            if e.class != RoadClass::ParkingAisle
                || !matches!(e.surface, Surface::Asphalt | Surface::Concrete)
            {
                continue;
            }
            for w in e.points.windows(2) {
                let (a, z) = (xy(w[0]) - origin, xy(w[1]) - origin);
                let n = (a.distance(z) / cell * 2.0).ceil().max(1.0) as usize;
                for i in 0..=n {
                    let c = (a.lerp(z, i as f64 / n as f64) / cell).floor().as_ivec2();
                    for y in -1..=1 {
                        for x in -1..=1 {
                            let q = c + glam::IVec2::new(x, y);
                            if q.min_element() >= 0 && q.max_element() < URBAN as i32 {
                                aisles[q.y as usize * URBAN + q.x as usize] = true;
                            }
                        }
                    }
                }
            }
        }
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
            aisles,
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

    fn paved_lot(&self, p: Vec2) -> bool {
        self.settled(p) || self.at(p) || self.aisles[Self::cell(p)]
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
}

/// Appends the sheet's triangles.  `fine` breaks cliffs into blocks.
fn mesh(
    out: &mut MeshData,
    input: &TileInput,
    b: &SurfaceBuilder,
    sheet: &Sheet,
    setting: &Setting,
    fine: bool,
    m: &GroundMaterials,
) {
    let Setting {
        urban,
        strips,
        cliffs,
    } = *setting;
    let origin = input.tile.id.origin();
    let mut normals: HashMap<(u32, Smooth), Vec3> = HashMap::with_capacity(sheet.positions.len());
    let smooth = |g: Ground| match g {
        Ground::Road(_) | Ground::Gutter | Ground::BusPad | Ground::TrackSlab => Smooth::Road,
        Ground::CurbFace | Ground::Wall => Smooth::Face,
        _ => Smooth::Top,
    };
    for t in &sheet.triangles {
        let [a, b, c] = t.v.map(|i| sheet.positions[i as usize]);
        let n = (b - a).cross(c - a);
        for i in t.v {
            *normals.entry((i, smooth(t.ground))).or_default() += n;
        }
    }
    let (positions, pieces) = cut(input.tile, sheet, &mut normals);
    let rockiness = |i: u32, normals: &HashMap<(u32, Smooth), Vec3>| {
        let n = normals.get(&(i, Smooth::Top)).copied().unwrap_or(Vec3::Z);
        ((0.9 - n.normalize_or(Vec3::Z).z) / 0.16).clamp(0.0, 1.0)
    };
    let grid = grid(input);
    let tile = input.tile;
    let shade = Shade::new(tile);
    let mall = |t: &Triangle| {
        t.ground == Ground::Paving
            || t.edge
                .is_some_and(|e| b.roads.edges[e.ix()].class == RoadClass::Busway)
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
    // Kinds of ground have separate vertices at the same places.
    let place = |i: u32| (positions[i as usize] * 100.0).round().as_ivec3();
    let pavement: HashSet<IVec3> = sheet
        .triangles
        .iter()
        .filter(|t| matches!(t.ground, Ground::Road(_) | Ground::Gutter))
        .flat_map(|t| t.v.map(place))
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
    let mut slot: HashMap<MaterialId, usize> = HashMap::new();
    let mut push = |groups: &mut Vec<(MaterialId, Vec<u32>)>, material, v: &[u32]| {
        let g = *slot.entry(material).or_insert_with(|| {
            groups.push((material, Vec::new()));
            groups.len() - 1
        });
        groups[g].1.extend(v);
    };
    let mut made: HashMap<(u32, MaterialId, Look), u32> =
        HashMap::with_capacity(sheet.positions.len() * 2);
    let center = |t: &Triangle| {
        t.v.iter()
            .map(|&i| positions[i as usize].truncate())
            .sum::<Vec2>()
            / 3.0
    };
    let styled = |t: &Triangle, cover: Cover| {
        let center = center(t);
        let mut ground = t.ground;
        if sheet.part == 0
            && matches!(ground, Ground::Land(_) | Ground::Shoulder)
            && let Some(s) = strips.iter().find(|s| s.covers(center))
        {
            ground = Ground::Road(s.surface);
        }
        let (mut material, mut look) = style(ground, center, urban, m);
        if matches!(ground, Ground::CurbFace | Ground::CurbTop) {
            let p = positions[t.v[0] as usize] + origin.as_vec2().extend(0.0);
            if crate::stations::yellow_curb(p) {
                material = m.yellow_curb;
            }
        }
        let fast = |e: EdgeIx| b.roads.edges[e.ix()].class == RoadClass::Motorway;
        if t.edge.is_some_and(fast) || ground != t.ground {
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
        }
        if ground == Ground::Shoulder {
            if cliffs.is_some() {
                (material, look) = (m.gravel, Look::Grit);
            } else if tile.cover_at(center.x, center.y).is_some_and(|v| v > 0.8) {
                (material, look) = (m.grass, Look::GreenVerge);
            }
        }
        if matches!(ground, Ground::Land(_)) && crate::landmarks::lawn(origin + center.as_dvec2()) {
            (material, look) = (m.grass, Look::Lawn);
        } else if let Ground::Land(kind) = ground
            && let Some(share) = tile.cover_at(center.x, center.y)
        {
            let thin = share < 0.2;
            let built = (urban.at(center), urban.settled(center));
            if let Some(s) = grown(kind, thin, cover, built, m) {
                (material, look) = s;
            }
            // The stations' sidewalks reach the street.
            if material == m.concrete_road && rebuilt(origin + center.as_dvec2()) {
                material = m.sidewalk;
            }
        }
        // The survey counts crowns as lush, but needles lie below them.
        if cliffs.is_some()
            && !urban.settled(center)
            && matches!(look, Look::Turf | Look::Lawn | Look::Dry | Look::Prairie)
        {
            let verge = cliffs.is_some_and(|c| c.road(center) <= VERGE);
            let material = if verge { m.prairie } else { m.forest };
            return (material, Look::Dry);
        }
        // Maps call hiking trails footways.
        if cliffs.is_some()
            && !urban.settled(center)
            && matches!(t.ground, Ground::Sidewalk | Ground::Path)
        {
            // Trees hide the trails which climb the slopes.
            let q = t.v.map(|i| positions[i as usize]);
            let up = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Z).z;
            (material, look) = if up > 0.95 {
                (m.dirt, Look::Plain)
            } else {
                (m.forest, Look::Dry)
            };
        }
        (material, look)
    };
    let bare = |cliffs: &Cliffs, t: &Triangle, cover: Cover| {
        let p = t.v.map(|i| positions[i as usize]);
        let flat = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
        let round: f32 =
            t.v.iter()
                .filter_map(|&i| normals.get(&(i, Smooth::Top)))
                .map(|n| n.normalize_or(Vec3::Z).z / 3.0)
                .sum();
        // One odd triangle does not make a cliff.
        let upright = flat.z.max(round - 0.06);
        upright < 0.92
            && matches!(t.ground, Ground::Land(_))
            && matches!(styled(t, cover).1, Look::Prairie | Look::Dry)
            && cliffs.bare(origin, center(t), upright, shade.at(center(t)))
    };
    let mut rock: Vec<bool> = pieces
        .iter()
        .map(|(t, cover)| cliffs.is_some_and(|c| bare(c, t, *cover)))
        .collect();
    if cliffs.is_some() {
        settle(&mut rock, &pieces, &positions);
    }
    let edge: HashSet<u32> = pieces
        .iter()
        .zip(&rock)
        .filter(|(_, rock)| !**rock)
        .flat_map(|((t, _), _)| t.v)
        .collect();
    let foot: HashSet<u32> = pieces
        .iter()
        .zip(&rock)
        .filter(|(_, rock)| **rock)
        .flat_map(|((t, _), _)| t.v)
        .filter(|i| edge.contains(i))
        .collect();
    // Gravel lies at the foot of the rock beside a road.
    let rubble = |t: &Triangle| {
        t.v.iter().any(|i| foot.contains(i))
            && cliffs.is_some_and(|c| {
                t.v.iter()
                    .all(|&i| c.road(positions[i as usize].truncate()) <= 1.5 * VERGE)
            })
    };
    let gravel: HashSet<u32> = pieces
        .iter()
        .zip(&rock)
        .filter(|((t, _), rock)| !**rock && rubble(t))
        .flat_map(|((t, _), _)| t.v)
        .collect();
    for ((t, cover), rock) in pieces.iter().zip(&rock) {
        if t.ground == Ground::Platform {
            continue;
        }
        let corners = t.v.map(|i| positions[i as usize].truncate());
        if sheet.level == Level::Tunnel && junction::floors(corners, origin.as_vec2()) {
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
        if let Some(cliffs) = cliffs.filter(|_| *rock) {
            let corners = t.v.map(|i| {
                let p = positions[i as usize];
                let inside = Vec2::splat(TILE_SIZE as f32 - 0.1);
                let border = p.truncate().cmple(Vec2::splat(0.1)) | p.truncate().cmpge(inside);
                Corner {
                    p,
                    n: normals[&(i, Smooth::Top)].normalize_or(Vec3::Z),
                    free: f32::from(!border.any() && !edge.contains(&i)),
                    dark: if edge.contains(&i) {
                        0.5
                    } else {
                        0.25 * shade.at(p.truncate())
                    },
                }
            });
            let v = cliffs.lay(out, origin, corners, fine);
            push(&mut groups, m.cliff, &v);
            continue;
        }
        let center = center(t);
        let (mut material, mut look) = styled(t, *cover);
        let wild = matches!(look, Look::Prairie | Look::Dry);
        if wild && t.v.iter().any(|&i| rockiness(i, &normals) > 0.0) {
            (material, look) = (m.slope, Look::Slope);
        }
        if wild && rubble(t) {
            (material, look) = (m.gravel, Look::Rubble);
        }
        if material == m.pavers && mall(t) {
            material = m.mall;
        }
        if material == m.sidewalk && plaza::paved(origin + center.as_dvec2()) {
            material = m.station;
        }
        let walk = material == m.sidewalk
            || material == m.slabs
            || material == m.concrete_road && matches!(t.ground, Ground::Path | Ground::Land(_));
        if walk && union::paved(origin + center.as_dvec2()) {
            material = m.banded;
        }
        let class = smooth(t.ground);
        let v = t.v.map(|i| {
            *made.entry((i, material, look)).or_insert_with(|| {
                let p = lowered(positions[i as usize]);
                let n = normals[&(i, class)].normalize_or(Vec3::Z);
                let at = origin + p.truncate().as_dvec2();
                let uv = if [m.sidewalk, m.concrete_road, m.slabs].contains(&material) {
                    // A whole number of repeats keeps numbers small.
                    const WHOLE: f64 = 12.0;
                    let start = (grid.rotate(origin) / WHOLE).floor() * WHOLE;
                    (grid.rotate(at) - start).as_vec2()
                } else if material == m.mall {
                    (paving::uv(at) - paving::uv(origin).floor()).as_vec2()
                } else if material == m.station {
                    plaza::uv(at)
                } else if material == m.banded {
                    union::uv(at)
                } else {
                    p.truncate()
                };
                let k = out.vertex(p, n, uv);
                out.colors[k as usize] = match look {
                    Look::Slope => slope(at, rockiness(i, &normals)),
                    // Bare soil fades out before rock begins.
                    Look::Prairie => {
                        let [r, g, b, a] = tint(look, at);
                        let keep = ((n.z - 0.9) / 0.06).clamp(0.0, 1.0);
                        [r, g, b, 255 - ((255 - a) as f32 * keep) as u8]
                    }
                    Look::Turf | Look::Dry => {
                        let [r, g, b, a] = tint(look, at);
                        let v = around(tile, p.truncate()).1.unwrap_or(SPARSE);
                        // Both looks meet in dry grass.
                        let keep = match look {
                            Look::Turf => v * 2.0 - 1.0,
                            // Soil here is tan, much lighter than the dirt texture.
                            _ => 0.8 + v * 0.4,
                        };
                        // Grass thins out toward gravel.
                        let keep = if gravel.contains(&i) { 0.0 } else { keep };
                        [r, g, b, (a as f32 * keep.clamp(0.0, 1.0)) as u8]
                    }
                    Look::Verge | Look::GreenVerge => {
                        let inner = pavement.contains(&place(i));
                        let green = look == Look::GreenVerge;
                        let [r, g, b, a] = tint(if green { Look::Turf } else { Look::Dry }, at);
                        let k = if green { 1.0 } else { VERGE_SHADE };
                        let [r, g, b] = [r, g, b].map(|v| (v as f32 * k) as u8);
                        [r, g, b, if inner { 0 } else { a }]
                    }
                    // Darker than old city streets in photos.
                    Look::Asphalt if cliffs.is_some() => {
                        let [r, g, b, a] = tint(look, at).map(f32::from);
                        [r * 0.82, g * 0.81, b * 0.79, a].map(|v| v as u8)
                    }
                    _ => tint(look, at),
                };
                if matches!(look, Look::Slope | Look::Prairie | Look::Dry | Look::Rubble) {
                    if let Some(cliffs) = cliffs {
                        out.occlusion[k as usize] = cliffs::sky(n);
                        let c = &mut out.colors[k as usize];
                        // Grit and dry grass beside the road, and darker litter
                        // beyond.
                        let verge = cliffs.road(p.truncate()) <= VERGE;
                        let dark = match look {
                            Look::Rubble => [1.0; 3],
                            _ if verge => [0.90, 0.83, 0.78],
                            _ => [0.70, 0.64, 0.54],
                        };
                        for (c, dark) in c.iter_mut().zip(dark) {
                            *c = (f32::from(*c) * dark) as u8;
                        }
                    }
                    let open = cliffs.map_or(0.0, |c| {
                        1.0 - ((c.road(p.truncate()) - VERGE) / 10.0).clamp(0.0, 1.0)
                    });
                    shade.fall(&mut out.colors[k as usize], p.truncate(), open, look);
                }
                k
            })
        });
        push(&mut groups, material, &v);
    }
    for (material, idx) in groups {
        out.triangles(material, &idx);
    }
}

/// Joins scattered triangles of rock, and of soil, with what surrounds them.
fn settle(rock: &mut [bool], pieces: &[(Triangle, Cover)], positions: &[Vec3]) {
    let area = |t: &Triangle| {
        let [a, b, c] = t.v.map(|i| positions[i as usize]);
        (b - a).cross(c - a).length()
    };
    for _ in 0..2 {
        let mut share: HashMap<u32, (f32, f32)> = HashMap::new();
        for ((t, _), rock) in pieces.iter().zip(rock.iter()) {
            if !matches!(t.ground, Ground::Land(_)) {
                continue;
            }
            let area = area(t);
            for i in t.v {
                let s = share.entry(i).or_default();
                s.0 += if *rock { area } else { 0.0 };
                s.1 += area;
            }
        }
        for ((t, _), rock) in pieces.iter().zip(rock.iter_mut()) {
            if !matches!(t.ground, Ground::Land(_)) {
                continue;
            }
            let around: f32 = t.v.iter().map(|i| share[i].0 / share[i].1.max(1e-6)).sum();
            *rock = around > if *rock { 1.2 } else { 1.9 };
        }
    }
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
    /// far away, needles and shade fill the gaps between the trees.
    fn fall(&self, color: &mut [u8; 4], p: Vec2, open: f32, look: Look) {
        let k = (self.at(p) * 2.0).min(1.0) * (1.0 - open);
        // Alpha chooses needles over grass, but rock over grass on a slope.
        let second = if look == Look::Slope { 1.0 } else { 0.2 };
        for (c, dark) in color.iter_mut().zip([0.62, 0.67, 0.58, second]) {
            *c = (f32::from(*c) * (1.0 + (dark - 1.0) * k)) as u8;
        }
    }
}

/// How the vertex color varies.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Look {
    Plain,
    /// Crumbled pink granite.
    Grit,
    /// Soil and chips below a rock face.
    Rubble,
    Asphalt,
    /// Asphalt of a freeway, laid at once and resurfaced often.
    FastAsphalt,
    Lot,
    Concrete,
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
    /// Dry grass as thin as the survey shows.
    Dry,
    /// Weeds between pavement and dry grass, or a lawn.
    Verge,
    GreenVerge,
    /// Wild land that turns to rock where steep.
    Slope,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cover {
    Paved,
    Lush,
    Dry,
}

/// Corners made where open land changes from one cover to another.
struct Cutter<'a> {
    positions: Vec<Vec3>,
    normals: &'a mut HashMap<(u32, Smooth), Vec3>,
    made: HashMap<(u32, u32), u32>,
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

    fn between(&mut self, i: u32, j: u32, s: f32) -> u32 {
        *self.made.entry((i, j)).or_insert_with(|| {
            let n = |i| self.normals[&(i, Smooth::Top)].normalize_or(Vec3::Z);
            let n = n(i).lerp(n(j), s);
            let new = self.positions.len() as u32;
            let p = self.positions[i as usize].lerp(self.positions[j as usize], s);
            self.positions.push(p);
            self.normals.insert((new, Smooth::Top), n);
            new
        })
    }
}

/// Cuts open land where the survey's cover changes.  Returns the positions,
/// with the new corners at the end, and the triangles.
fn cut(
    tile: &Tile,
    sheet: &Sheet,
    normals: &mut HashMap<(u32, Smooth), Vec3>,
) -> (Vec<Vec3>, Vec<(Triangle, Cover)>) {
    // The survey's cells straddle the edges of roads without curbs.
    let verge: HashSet<u32> = sheet
        .triangles
        .iter()
        .filter(|t| t.ground == Ground::Shoulder)
        .flat_map(|t| t.v)
        .collect();
    let mut cutter = Cutter {
        positions: sheet.positions.clone(),
        normals,
        made: HashMap::new(),
    };
    let mut out = Vec::with_capacity(sheet.triangles.len());
    let mut open = Vec::new();
    let mut pieces = Vec::new();
    for t in &sheet.triangles {
        if !matches!(t.ground, Ground::Land(k) if surveyed(k)) {
            out.push((*t, Cover::Dry));
            continue;
        }
        let level = t.v.map(|i| {
            if verge.contains(&i) {
                return -0.5;
            }
            around(tile, sheet.positions[i as usize].truncate()).0 - 0.5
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
    for t in open {
        let level = t.v.map(|i| {
            let p = cutter.positions[i as usize].truncate();
            around(tile, p).1.unwrap_or(SPARSE) - 0.5
        });
        cutter.cut(&t, level, &mut pieces);
        out.extend(pieces.drain(..).map(|(t, lush)| {
            let cover = if lush { Cover::Lush } else { Cover::Dry };
            (t, cover)
        }));
    }
    (cutter.positions, out)
}

/// Whether the survey says more about the ground than the kind of area does.
fn surveyed(kind: Option<AreaKind>) -> bool {
    use AreaKind::*;
    !matches!(
        kind,
        Some(Water | Parking | Plaza | Platform | Driveway | Forest | Sport)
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
            _ if urban => (m.sidewalk, Look::Concrete),
            Some(Commercial | Industrial | Railway | Airfield) => (m.yard, Look::Lot),
            Some(Residential) => (m.slabs, Look::Concrete),
            None if settled => (m.slabs, Look::Concrete),
            // Mostly riprap and gutters beside highways.
            None => (m.prairie, Look::Dry),
            _ => return None,
        });
    }
    Some(match kind {
        _ if cover == Cover::Lush => (m.grass, Look::Turf),
        Some(Railway | Industrial) if thin => (m.gravel, Look::Plain),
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
            Some(Parking) if urban.paved_lot(p) => (m.lot, Look::Lot),
            Some(Parking) => (m.gravel, Look::Plain),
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
        Look::Grit => [255, 226, 200, 255],
        Look::Rubble => [214, 200, 184, 255],
        Look::Asphalt => {
            let age = 0.6 * value(p, 140.0, 1) + 0.4 * value(p, 17.0, 2);
            grey(shade(0.84, 1.0, value(p, 45.0, 3)), shade(1.0, 0.1, age))
        }
        Look::FastAsphalt => {
            let k = 0.8 + 0.07 * value(p, 90.0, 3);
            let [r, g, b] = [1.0, 0.985, 0.965].map(|c| (c * k * 255.0) as u8);
            [r, g, b, 255]
        }
        Look::Lot => {
            let age = 0.5 * value(p, 60.0, 4) + 0.5 * value(p, 9.0, 5);
            grey(shade(0.8, 0.98, value(p, 25.0, 6)), shade(0.7, 0.0, age))
        }
        Look::Concrete => grey(shade(0.86, 1.0, value(p, 11.0, 7)), 255),
        Look::Street => {
            let k = 0.86 + 0.14 * value(p, 11.0, 7);
            let [r, g, b] = [0.92, 0.965, 1.0].map(|c| (c * k * 255.0) as u8);
            [r, g, b, 255]
        }
        Look::FastConcrete => {
            let k = 0.93 + 0.07 * value(p, 37.0, 7);
            let [r, g, b] = [0.9, 0.96, 1.0].map(|c| (c * k * 255.0) as u8);
            [r, g, b, 255]
        }
        Look::Gutter => grey(shade(0.7, 0.92, value(p, 6.0, 8)), 255),
        Look::Lawn | Look::Turf | Look::GreenVerge => {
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
pub const FINE: f32 = 180.0;
/// Meters from which the farthest level stands for tracks, rocks, and the like.
pub const LOCAL: f32 = rocks::REACH[1];

/// Everything at ground level for one tile.  From `Middle` on, the pavement
/// lacks the fine level, and at `Far` all else lacks the levels for near by.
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
    let taken: Vec<DVec2> = plan.crosswalks.iter().map(|c| c.0).collect();
    let cliffs = Cliffs::new(input, builder);
    let setting = Setting {
        urban: &urban,
        strips: &strips,
        cliffs: cliffs.as_ref(),
    };
    let level = |sheets: &[Sheet], full: bool| {
        let mut out = MeshData::new();
        let sheets = sheets.iter().filter(|s| !plaza::footbridge(s, origin));
        for s in sheets.clone() {
            mesh(&mut out, input, builder, s, &setting, full, m);
        }
        for s in sheets {
            let drape = Drape::new(s);
            if s.part == 0 {
                freeride::paving::lay(&drape, &mut out, builder, origin, full, m);
            }
            if full {
                seams::build(&mut out, s, m);
                wear::build(
                    &mut out,
                    builder,
                    &input.tile.props,
                    &drape,
                    s.part,
                    &plan.edges,
                    origin,
                    &yards,
                    m,
                );
                if s.part == 0 {
                    rocks::gullies(&mut out, input.tile, &drape, m);
                    yards.wear(&mut out, builder, input.tile, &drape, &plan.edges, m);
                }
            }
            let mut painter = Painter {
                drape: &drape,
                out: &mut out,
            };
            markings::paint(&mut painter, builder, &plan, s.part, full, m);
            if s.part == 0 {
                yards.crosswalks(&mut painter, &builder.roads, &plan.edges, &taken, m);
            }
        }
        let halls = origin.as_vec2().extend(0.0);
        for (p, sky) in out.positions.iter().zip(&mut out.occlusion) {
            if let Some(k) = crate::stations::sky(*p + halls) {
                *sky = (*sky).min(k);
            }
        }
        merged(out, m)
    };
    let mut out = Vec::new();
    // Only the pavement differs between near and middle.
    let local = match finest {
        Detail::Far => Detail::Far,
        _ => Detail::Near,
    };
    let mut chunks = Chunks::new(local);
    {
        let sheets = &input.surface.sheets;
        let drapes: Vec<(u32, Drape)> = sheets.iter().map(|s| (s.part, Drape::new(s))).collect();
        rail::build(&mut chunks, builder, &drapes, origin, m);
        let areas = &input.tile.areas;
        let terrain = |p: Vec2| crate::buildings::terrain(input.tile, p + origin.as_vec2());
        out.extend(structures::build(
            builder, sheets, &drapes, areas, origin, &terrain, m,
        ));
        if let Some((0, base)) = drapes.first() {
            let streets = Streets::around(builder, origin);
            parking::build(&mut chunks, input, &streets, base, m);
            out.extend(rocks::build(
                input,
                builder,
                base,
                cliffs.as_ref(),
                m,
                local,
            ));
        }
    }
    out.extend(chunks.finish(origin, false, [45.0, 160.0, 600.0], m));
    let mut place = |lods| {
        out.push(Placed {
            lods,
            origin: origin.extend(0.0),
            cast_shadows: true,
        });
    };
    let coarse = level(&input.surface.coarse, false);
    if finest == Detail::Near {
        let fine = chunks::split(level(&input.surface.sheets, true));
        for (fine, coarse) in fine.into_iter().zip(chunks::split(coarse)) {
            if !(fine.is_empty() && coarse.is_empty()) {
                place(chunks::lods([(fine, FINE), (coarse, f32::INFINITY)]));
            }
        }
    } else {
        // About half a pixel at the distance where each begins.
        let tolerance = if finest == Detail::Far { 0.12 } else { 0.06 };
        place(vec![Lod {
            mesh: thin(&coarse, tolerance, m),
            screen_size: 0.0,
        }]);
    }
    out
}

/// Drops triangles while each surface stays within `tolerance` meters.  Decals
/// keep theirs, and the edges of the tile still meet the neighbors.
fn thin(mesh: &MeshData, tolerance: f32, m: &GroundMaterials) -> MeshData {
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
        })
        .collect();
    let rim = |v: f32| !(0.01..TILE_SIZE as f32 - 0.01).contains(&v);
    let locks: Vec<bool> = all.positions.iter().map(|p| rim(p.x) || rim(p.y)).collect();
    // A change of a quarter counts as much as `tolerance`, and errors count as
    // shares of the size.
    let weight = tolerance / 0.25 / size;
    let kept = simplify_with_attributes_and_locks_decoder(
        &all.indices,
        &positions,
        &attributes,
        &[weight; 7],
        7 * size_of::<f32>(),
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
    let mut places = HashMap::new();
    let mut place = |&i: &u32| {
        *places
            .entry(i)
            .or_insert_with(|| chunks::copy(from, i as usize, to))
    };
    indices.iter().map(&mut place).collect()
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
