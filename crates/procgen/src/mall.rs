//! Granite of 16th Street, as rebuilt from 2022 to 2025: large pavers on the
//! busway, small ones on the walks, and smooth stones along the flush edge
//! between.  Dimensions are in feet, as on the plans.

use std::sync::LazyLock;

use glam::{DVec2, Vec2};
use rtd_core::geo;
use rtd_core::world::{EdgeIx, RoadClass, RoadGraph};
use rtd_render::{Image, Material, MaterialId, MeshData, Uploader};
use rtd_world::surface::ribbon::street;
use rtd_world::surface::{Ground, SurfaceBuilder};

use crate::drape::{Corner, Drape};
use crate::noise::unit;
use crate::paint::GroundMaterials;
use crate::paving;
use crate::trees::Species;

const FOOT: f64 = 0.3048;

/// Where the axis crosses Market Street and Broadway.
const ENDS: [(f64, f64); 2] = [(39.7498571, -104.9983166), (39.7418383, -104.9878298)];
/// Meters along the axis to each cross street, from Wazee Street to Broadway.
const CROSS: [f64; 14] = [
    -210.8, -105.6, 0.0, 106.4, 211.4, 317.4, 421.4, 527.5, 633.7, 736.2, 844.6, 950.0, 1055.5,
    1160.8,
];
const BROADWAY: f64 = 1318.5;
/// Blocks from Arapahoe Street to Tremont Place have equal walks.
const MIDDLE: std::ops::Range<usize> = 5..12;
/// The first block with the granite, southeast of Market Street.
const FIRST: usize = 2;
/// Meters between samples of the busway's center.
const STEP: f64 = 4.0;

/// Meters from the busway's center to the outer side of the walks.
const REACH: f64 = 13.2;
/// Meters from the middle of a block to the last lamp or tree.
const BUILT: f64 = 42.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Design {
    /// Walks of equal width.
    Middle,
    /// The wide walk lies on the northeast side.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    Busway,
    Southwest,
    Northeast,
}

/// Part of the street which one image covers.  Images run across the street
/// along `u`, and along the street along `v`.
#[derive(Clone, Copy)]
struct Field {
    design: Design,
    zone: Zone,
}

/// Feet along each side of an image, a repeat of every pattern.  The renderer
/// repeats only square images.
const SPAN: f64 = 32.0;
/// Feet from the busway's center to the inner side of the walks' images.
const WALK: f64 = 11.5;

const FIELDS: [Field; 5] = [
    Field {
        design: Design::Middle,
        zone: Zone::Busway,
    },
    // Both sides of the street.
    Field {
        design: Design::Middle,
        zone: Zone::Northeast,
    },
    Field {
        design: Design::End,
        zone: Zone::Busway,
    },
    Field {
        design: Design::End,
        zone: Zone::Southwest,
    },
    Field {
        design: Design::End,
        zone: Zone::Northeast,
    },
];

#[derive(Clone, Debug)]
pub struct Materials {
    fields: [MaterialId; FIELDS.len()],
    /// White tiles which warn people on foot at the ends of blocks.
    pub domes: MaterialId,
}

impl Materials {
    pub fn new(up: &Uploader) -> Self {
        Self {
            fields: FIELDS.map(|f| {
                up.add_material(&Material {
                    roughness: 0.72,
                    ..Material::image(up.draw_image(move || f.image()))
                })
            }),
            domes: up.add_material(&Material {
                shading: rtd_render::Shading::Decal { wear: 0.0 },
                roughness: 0.8,
                ..Material::image(up.create_image(paving::domed([214.0, 211.0, 200.0])))
            }),
        }
    }

    pub fn granite(&self) -> [MaterialId; FIELDS.len()] {
        self.fields
    }
}

/// Line along the middle of the street: where Market Street crosses, and the
/// direction toward Broadway.
fn axis() -> (DVec2, DVec2) {
    static AXIS: LazyLock<(DVec2, DVec2)> = LazyLock::new(|| {
        let [a, b] = ENDS.map(|(lat, lon)| geo::project(lat, lon));
        (a, (b - a).normalize())
    });
    *AXIS
}

/// Meters toward Broadway, and to the northeast.
fn along(p: DVec2) -> DVec2 {
    let (a, d) = axis();
    DVec2::new((p - a).dot(d), d.perp_dot(p - a))
}

fn world(q: DVec2) -> DVec2 {
    let (a, d) = axis();
    a + d * q.x + d.perp() * q.y
}

/// The block at `u` meters along the axis, and the block's middle.
fn block(u: f64) -> Option<(usize, f64)> {
    let k = CROSS.partition_point(|&c| c <= u).checked_sub(1)?;
    let end = CROSS.get(k + 1).copied().unwrap_or(BROADWAY);
    (u < end).then_some((k, (CROSS[k] + end) / 2.0))
}

/// Whether `p` lies on the rebuilt street, or where another street crosses.
pub fn rebuilt(p: DVec2) -> bool {
    let q = along(p);
    (-5.0..BROADWAY + 15.0).contains(&q.x) && q.y.abs() < 20.0
}

/// Whether traffic toward `dir` runs along the busway.
pub fn follows(dir: DVec2) -> bool {
    dir.dot(axis().1).abs() > 0.8
}

fn design(block: usize) -> Design {
    if MIDDLE.contains(&block) {
        Design::Middle
    } else {
        Design::End
    }
}

/// Where the busway runs in the map.
pub struct Street {
    /// Meters from the axis to the busway's center, every [`STEP`] meters from
    /// the first cross street.
    center: Vec<f64>,
}

impl Street {
    /// Reads the busway's center from `edges`, unless the busway is not among
    /// them.
    pub fn new(roads: &RoadGraph, edges: &[EdgeIx]) -> Option<Self> {
        let mut halves: Vec<[DVec2; 2]> = Vec::new();
        for e in edges {
            let e = &roads.edges[e.ix()];
            let named = e
                .name
                .is_some_and(|n| roads.names[n as usize] == "16th Street");
            if e.class != RoadClass::Busway || !named {
                continue;
            }
            // The side of oncoming buses, or the middle of a street with both
            // directions.
            let both = e.lanes.iter().any(|l| l.forward) && e.lanes.iter().any(|l| !l.forward);
            let left = if both {
                0.0
            } else {
                f64::from(e.width()) / 2.0
            };
            for w in e.points.windows(2) {
                let [a, b] = [w[0], w[1]].map(|p| along(DVec2::new(p[0].into(), p[1].into())));
                let side = if b.x > a.x { left } else { -left };
                let shift = DVec2::new(0.0, side);
                halves.push([a + shift, b + shift]);
            }
        }
        let count = ((BROADWAY - CROSS[0]) / STEP) as usize + 1;
        let known: Vec<Option<f64>> = (0..count)
            .map(|i| {
                let u = CROSS[0] + i as f64 * STEP;
                let at = |[a, b]: &[DVec2; 2]| {
                    let t = (u - a.x) / (b.x - a.x);
                    (0.0..=1.0).contains(&t).then_some(a.y + (b.y - a.y) * t)
                };
                let (sum, n) = halves
                    .iter()
                    .filter_map(at)
                    .filter(|v| v.abs() < 8.0)
                    .fold((0.0, 0), |(sum, n), v| (sum + v, n + 1));
                (n > 0).then(|| sum / f64::from(n))
            })
            .collect();
        let near = |i: usize| {
            let known = known
                .iter()
                .enumerate()
                .filter_map(|(k, v)| Some((k, (*v)?)));
            known.min_by_key(|(k, _)| k.abs_diff(i)).map(|(_, v)| v)
        };
        let center = (0..count).map(near).collect::<Option<_>>()?;
        Some(Self { center })
    }

    /// The street within reach of the tile at `origin`.
    pub fn near(b: &SurfaceBuilder, origin: DVec2) -> Option<Self> {
        let size = DVec2::splat(geo::TILE_SIZE);
        let ends = [CROSS[0], BROADWAY].map(|u| world(DVec2::new(u, 0.0)));
        let margin = DVec2::splat(30.0);
        let (lo, hi) = (ends[0].min(ends[1]) - margin, ends[0].max(ends[1]) + margin);
        if (origin + size).cmplt(lo).any() || origin.cmpgt(hi).any() {
            return None;
        }
        Self::new(&b.roads, &b.edges_within(lo, hi))
    }

    fn center(&self, u: f64) -> f64 {
        let i = ((u - CROSS[0]) / STEP).clamp(0.0, (self.center.len() - 1) as f64);
        let (a, b) = (i as usize, (i as usize + 1).min(self.center.len() - 1));
        self.center[a] + (self.center[b] - self.center[a]) * i.fract()
    }

    /// Meters toward Broadway, and from the busway's center to the northeast.
    fn at(&self, p: DVec2) -> DVec2 {
        let q = along(p);
        DVec2::new(q.x, q.y - self.center(q.x))
    }

    fn world(&self, q: DVec2) -> DVec2 {
        world(DVec2::new(q.x, q.y + self.center(q.x)))
    }

    /// The granite of a triangle on the busway or beside, when `corners` lie on
    /// the rebuilt street.
    pub fn granite(
        &self,
        corners: [DVec2; 3],
        ground: Ground,
        m: &Materials,
    ) -> Option<MaterialId> {
        let q = corners.map(|p| self.at(p));
        if q.iter().any(|q| q.y.abs() > REACH) {
            return None;
        }
        let middle = (q[0] + q[1] + q[2]) / 3.0;
        let (k, _) = block(middle.x).filter(|b| b.0 >= FIRST)?;
        let design = design(k);
        let zone = match ground {
            Ground::Road(_) => Zone::Busway,
            _ if design == Design::Middle || middle.y > 0.0 => Zone::Northeast,
            _ => Zone::Southwest,
        };
        let field = |f: &Field| f.design == design && f.zone == zone;
        FIELDS.iter().position(field).map(|i| m.fields[i])
    }

    /// Texture coordinates at `p`, unless `material` lies elsewhere.
    pub fn uv(&self, p: DVec2, material: MaterialId, m: &Materials) -> Option<Vec2> {
        let field = FIELDS[m.fields.iter().position(|&f| f == material)?];
        let q = self.at(p);
        let (_, middle) = block(q.x)?;
        let v = q.y / FOOT;
        let across = match field.zone {
            Zone::Busway => v / SPAN + 0.5,
            _ => (v.abs() - WALK) / SPAN,
        };
        let along = (q.x - middle) / (SPAN * FOOT);
        Some(DVec2::new(across.clamp(0.0, 1.0), along).as_vec2())
    }

    /// Lays the white tiles at both ends of each block: across the walks, and
    /// back along the busway.
    pub fn warn(
        &self,
        drape: &Drape,
        out: &mut MeshData,
        b: &SurfaceBuilder,
        origin: DVec2,
        m: &GroundMaterials,
    ) {
        /// Meters from the busway's center to the tiles.
        const INNER: f64 = 4.0;
        const OUTER: f64 = 11.8;
        /// Meters of the part along the busway.
        const RETURN: f64 = 5.2;
        let tile = f64::from(paving::TILE);
        let mut lay = |a: DVec2, z: DVec2| {
            let corners = [a, DVec2::new(z.x, a.y), z, DVec2::new(a.x, z.y)].map(|q| {
                let uv = ((q - a) / tile).as_vec2();
                Corner::new((self.world(q) - origin).as_vec2(), uv, [1.0; 4])
            });
            drape.polygon(out, m.mall.domes, &corners, 0.004, |t| {
                !matches!(
                    t.ground,
                    Ground::Road(_) | Ground::Gutter | Ground::CurbFace | Ground::CurbTop
                )
            });
        };
        for cross in CROSS[FIRST..].iter().copied().chain([BROADWAY]) {
            for (toward, open) in [(1.0, cross < BROADWAY), (-1.0, cross > CROSS[FIRST])] {
                if !open {
                    continue;
                }
                for side in [-1.0, 1.0] {
                    let Some(curb) = self.curb(b, cross, toward, side) else {
                        continue;
                    };
                    let mut strip = |u: [f64; 2], v: [f64; 2]| {
                        let [a, b] = [0, 1].map(|i| DVec2::new(curb + toward * u[i], side * v[i]));
                        lay(a.min(b), a.max(b));
                    };
                    strip([0.2, 0.2 + tile], [INNER, OUTER]);
                    strip([0.2 + tile, RETURN], [INNER, INNER + tile]);
                }
            }
        }
    }

    /// Meters along the axis to the curb of a cross street, on the side
    /// `toward` which the block lies, beside one of the walks.
    fn curb(&self, b: &SurfaceBuilder, cross: f64, toward: f64, side: f64) -> Option<f64> {
        const BESIDE: f64 = 7.5;
        let p = self.world(DVec2::new(cross, side * BESIDE));
        let r = DVec2::splat(30.0);
        let edges = b.edges_within(p - r, p + r);
        let curbs = edges.iter().filter_map(|e| {
            let e = &b.roads.edges[e.ix()];
            if e.class == RoadClass::Busway || !street(e.class) {
                return None;
            }
            let half = f64::from(e.width()) / 2.0;
            e.points.windows(2).find_map(|w| {
                let [a, z] = [w[0], w[1]].map(|p| self.at(DVec2::new(p[0].into(), p[1].into())));
                let t = (side * BESIDE - a.y) / (z.y - a.y);
                let u = a.x + (z.x - a.x) * t;
                let crosses = (0.0..=1.0).contains(&t) && (u - cross).abs() < 15.0;
                crosses.then_some(u + toward * half)
            })
        });
        curbs.max_by(|a, b| (a * toward).total_cmp(&(b * toward)))
    }

    /// What stands beside the busway, where, and the direction to Broadway.
    pub fn rows(&self) -> impl Iterator<Item = (Thing, DVec2, DVec2)> + '_ {
        /// From a lamp to the next tree.
        const PITCH: f64 = 16.0;
        /// Of the trees along the outer side of the wide walks.
        const OUTER: f64 = 31.0;
        const SPECIES: [Species; 2] = [Species::Honeylocust, Species::Elm];
        let mut out = Vec::new();
        for (k, middle) in (0..CROSS.len()).filter_map(|k| block(CROSS[k] + 1.0)) {
            let (across, shift) = match design(k) {
                Design::Middle => (17.0, 4.0),
                Design::End => (15.2, 0.0),
            };
            for i in -9..=9_i32 {
                for side in [-1.0, 1.0] {
                    let mut put = |thing, along: f64, across: f64| {
                        let u = (f64::from(i) * PITCH + shift + along) * FOOT;
                        if u.abs() < BUILT {
                            out.push((thing, DVec2::new(middle + u, side * across * FOOT)));
                        }
                    };
                    // A tree on one side faces a lamp on the other.
                    let wide = design(k) == Design::End && side > 0.0;
                    let lamp = (i.rem_euclid(2) == 1) != wide;
                    let tree = Thing::Tree(SPECIES[(k + usize::from(side > 0.0)) % 2]);
                    if k < FIRST {
                        // Old trees still stand there.
                        match i.rem_euclid(4) {
                            1 => put(Thing::Lamp, 0.0, across),
                            3 => put(Thing::Tubs, 0.0, across),
                            _ => {}
                        }
                        continue;
                    }
                    put(if lamp { Thing::Lamp } else { tree }, 0.0, across);
                    put(Thing::Tubs, PITCH / 2.0, across + 1.0);
                    if wide && lamp {
                        put(tree, 0.0, OUTER);
                    }
                }
            }
        }
        out.into_iter()
            .map(|(thing, q)| (thing, self.world(q), axis().1))
    }

    /// Whether [`Self::rows`] stand in for the map's trees and lamps at `p`.
    pub fn replants(&self, p: DVec2) -> bool {
        let q = self.at(p);
        block(q.x).is_some_and(|(k, middle)| k >= FIRST && (q.x - middle).abs() < BUILT)
            && q.y.abs() < REACH
    }

    /// Meters from `p` to `q` along the street, when both lie on the same side.
    pub fn apart(&self, p: DVec2, q: DVec2) -> Option<f64> {
        let [p, q] = [p, q].map(|p| self.at(p));
        (p.y * q.y > 0.0 && q.y.abs() < REACH).then(|| (p.x - q.x).abs())
    }
}

/// What stands in the rows beside the busway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Lamp,
    Tree(Species),
    Tubs,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Dark,
    Light,
    Red,
}

/// Distance from the closest multiple of `every` after `first`.
fn off(u: f64, first: f64, every: f64) -> f64 {
    ((u - first + every / 2.0).rem_euclid(every) - every / 2.0).abs()
}

/// Square on a corner, `half` feet from the center to each corner, and
/// repeated along the street.
fn diamond(u: f64, v: f64, [first, across]: [f64; 2], every: f64, half: f64) -> bool {
    off(u, first, every) + (v - across).abs() <= half
}

/// Large diamonds, 16 feet apart, around a disk and a square in turn.
fn medallion(u: f64, v: f64) -> Option<Tone> {
    if off(u, 0.0, 16.0) + v.abs() > 7.8 {
        return None;
    }
    let disk = DVec2::new(off(u, 0.0, 32.0), v.abs());
    let square = DVec2::new(off(u, 16.0, 32.0), v.abs());
    let red = disk.length() <= 4.0 && disk.max_element() > 2.0 || square.max_element() <= 2.0;
    Some(if red { Tone::Red } else { Tone::Light })
}

/// Granite `u` feet from the middle of the block, and `v` feet northeast of the
/// busway's center.
fn tone(design: Design, u: f64, v: f64) -> Tone {
    let northeast = v > 0.0;
    let v = v.abs();
    let lit = |shapes: &[([f64; 2], f64, f64)]| {
        shapes
            .iter()
            .any(|&(at, every, half)| diamond(u, v, at, every, half))
    };
    // Stretched across the street.
    let hexagon = |first: f64, across: f64, every: f64, half: f64| {
        let d = off(u, first, every);
        d <= 2.0 && d + (v - across).abs() <= half
    };
    let light = match design {
        Design::Middle => {
            if let Some(tone) = medallion(u, v) {
                return tone;
            }
            if diamond(u, v, [4.0, 17.0], 8.0, 1.9) {
                return Tone::Red;
            }
            hexagon(0.0, 12.0, 16.0, 3.4)
                || hexagon(8.0, 13.3, 16.0, 2.8)
                || lit(&[
                    ([8.0, 8.0], 16.0, 3.5),
                    ([4.0, 17.0], 8.0, 3.7),
                    ([0.0, 21.3], 8.0, 1.6),
                    ([4.0, 25.2], 8.0, 1.7),
                    ([0.0, 30.1], 8.0, 0.9),
                    ([4.0, 34.1], 8.0, 0.9),
                    ([0.0, 38.1], 8.0, 0.9),
                ])
        }
        Design::End => {
            if diamond(u, v, [4.0, 6.1], 8.0, 2.0) {
                return Tone::Red;
            }
            if northeast && let Some(tone) = medallion(u - 8.0, v - 23.0) {
                return tone;
            }
            hexagon(0.0, 0.0, 8.0, 4.0)
                || hexagon(0.0, 12.0, 8.0, 4.0)
                || lit(&[([4.0, 6.1], 8.0, 3.7), ([0.0, 15.4], 16.0, 3.7)])
                || northeast
                    && lit(&[
                        ([0.0, 27.2], 16.0, 2.6),
                        ([0.0, 31.0], 32.0, 3.1),
                        ([12.0, 32.7], 32.0, 1.7),
                        ([20.0, 32.7], 32.0, 1.7),
                        ([0.0, 37.8], 8.0, 0.95),
                        ([4.0, 41.8], 8.0, 0.95),
                    ])
                || !northeast
                    && lit(&[
                        ([5.2, 18.3], 16.0, 1.85),
                        ([-5.2, 18.3], 16.0, 1.85),
                        ([0.0, 22.2], 8.0, 0.95),
                        ([4.0, 26.2], 8.0, 0.95),
                        ([0.0, 30.2], 8.0, 0.95),
                        ([4.0, 34.2], 8.0, 0.95),
                    ])
        }
    };
    if light { Tone::Light } else { Tone::Dark }
}

/// Lines along the edge, in feet from the busway's center: where the large
/// pavers end, the slot which drains the busway, and where the small ones
/// begin.
const EDGE: [f64; 3] = [10.4, 11.7, 12.9];
/// Rows of rough cobbles outside the stones, which a cane finds, and feet
/// across and along each cobble.
const ROWS: f64 = 4.0;
const COBBLE: [f64; 2] = [0.45, 1.0 / 3.0];
/// Pavers of the busway along 16 feet of a diagonal pattern line.
const COUNT: i64 = 17;

impl Field {
    fn image(self) -> Image {
        /// Pixels per foot.
        const FINE: f64 = 64.0;
        let size = (SPAN * FINE) as u32;
        let from = match self.zone {
            Zone::Busway => -SPAN / 2.0,
            _ => WALK,
        };
        let side = if self.zone == Zone::Southwest {
            -1.0
        } else {
            1.0
        };
        let mut rgba = Vec::with_capacity((size * size * 4) as usize);
        for y in 0..size {
            for x in 0..size {
                let v = side * (from + (f64::from(x) + 0.5) / FINE);
                let u = (f64::from(y) + 0.5) / FINE;
                let speckle = unit((x / 2).into(), (y / 2).into(), 71) - 0.5;
                let grain = 0.6 * speckle + 0.4 * (unit(x.into(), y.into(), 72) - 0.5);
                let color = self.color(u, v, grain, 1.0 / FINE);
                rgba.extend(color.map(|c| (c * 255.0).clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
        }
        Image {
            width: size,
            height: size,
            rgba,
        }
    }

    /// sRGB color, with `grain` from -0.5 to 0.5, and `pixel` in feet.
    fn color(self, u: f64, v: f64, grain: f32, pixel: f64) -> [f32; 3] {
        const PALE: [f32; 3] = [0.655, 0.65, 0.635];
        /// Feet along the smooth stones.
        const STONE: f64 = 4.0;
        // The share of a pixel within `half` feet of a line at a distance.
        let line = |distance: f64, half: f64| {
            ((half + pixel / 2.0 - distance) / pixel).clamp(0.0, 1.0) as f32
        };
        let (base, coarse) = match tone(self.design, u, v) {
            Tone::Dark => ([0.44, 0.443, 0.452], 0.1),
            Tone::Light => ([0.628, 0.624, 0.614], 0.3),
            Tone::Red => ([0.59, 0.515, 0.495], 0.22),
        };
        let v = v.abs();
        let [inner, slot, outer] = EDGE;
        let (color, joint, gap) = if (inner..outer).contains(&v) {
            let color: [f32; 3] = std::array::from_fn(|i| 0.55 * base[i] + 0.45 * PALE[i]);
            let k = 1.0 + 0.4 * coarse * grain;
            (color.map(|c| c * k), line(off(u, 2.0, STONE), 0.005), 0.3)
        } else if (outer..outer + ROWS * COBBLE[0]).contains(&v) {
            let row = (v - outer) / COBBLE[0];
            let piece = u / COBBLE[1] + 0.5 * (row.floor() % 2.0);
            let away = |x: f64| x.fract().min(1.0 - x.fract());
            let d = (away(row) * COBBLE[0]).min(away(piece) * COBBLE[1]);
            let around = (SPAN / COBBLE[1]).round() as i64;
            let k = unit((piece.floor() as i64).rem_euclid(around), row as i64, 74);
            let k = (0.86 + 0.2 * k) * (1.0 + 1.8 * coarse * grain);
            (base.map(|c| c * k), line(d, 0.013), 0.6)
        } else {
            // Courses run on the diagonal.
            let side = 16.0 / std::f64::consts::SQRT_2 / COUNT as f64;
            let (p, q) = ((u + v), (u - v));
            let [p, q] = [p, q].map(|c| c / std::f64::consts::SQRT_2 / side);
            let away = |x: f64| x.fract().abs().min(1.0 - x.fract().abs());
            let round = COUNT * (SPAN / 16.0) as i64;
            let (joint, gap, piece) = if v < inner {
                let (i, j) = (p.floor() as i64, q.floor() as i64);
                let d = away(p).min(away(q)) * side;
                (line(d, 0.015), 0.42, [i - j, (i + j).rem_euclid(2 * round)])
            } else {
                // Half as wide, in running bond.
                let j = (2.0 * q).floor() as i64;
                let p = p + 0.5 * j.rem_euclid(2) as f64;
                let i = p.floor() as i64;
                let d = (away(p) * side).min(away(2.0 * q) * side / 2.0);
                (line(d, 0.007), 0.62, [2 * i - j, j.rem_euclid(2 * round)])
            };
            let k = (0.95 + 0.1 * unit(piece[0], piece[1], 73)) * (1.0 + coarse * grain);
            (base.map(|c| c * k), joint, gap)
        };
        let dark = [(inner, 0.02), (slot, 0.027), (outer, 0.01)]
            .map(|(at, half)| line((v - at).abs(), half))
            .into_iter()
            .fold(0.0, f32::max);
        let k = (1.0 - joint * (1.0 - gap)) * (1.0 - 0.62 * dark);
        color.map(|c| c * k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_repeat_along_the_street() {
        for f in FIELDS {
            for i in 0..4000 {
                let u = f64::from(i) * 0.0137 + 0.003;
                let across = f64::from(i % 97) * 0.33 + 0.011;
                let v = match f.zone {
                    Zone::Busway => across - SPAN / 2.0,
                    Zone::Southwest => -WALK - across,
                    Zone::Northeast => WALK + across,
                };
                let [a, b] = [u, u + SPAN].map(|u| f.color(u, v, 0.0, 1.0 / 64.0));
                let same = a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
                assert!(same, "{:?} {:?} at {u}, {v}", f.design, f.zone);
            }
        }
    }
}
