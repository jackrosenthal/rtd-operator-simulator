//! Meshes of the finished ground, from the same triangles that ground queries
//! read.

use std::collections::HashMap;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::world::{AreaKind, Building, BuildingKind, Surface};
use rtd_render::{Lod, MaterialId, MeshData, Section};
use rtd_world::surface::{Ground, Sheet, SurfaceBuilder};

use crate::chunks::Chunks;
use crate::drape::Drape;
use crate::markings::{self, Painter};
use crate::noise::value;
use crate::paint::GroundMaterials;
use crate::{Placed, TileInput, rail, structures, wear};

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
    /// Any building at all, in a wider circle.
    settled: Vec<bool>,
}

const URBAN: usize = 32;

impl Urban {
    pub fn new(buildings: &[Building], origin: DVec2) -> Self {
        let mut cells = vec![0.0f32; URBAN * URBAN];
        let mut settled = vec![false; URBAN * URBAN];
        let cell = 512.0 / URBAN as f64;
        for b in buildings {
            if let Some(p) = b.footprint.outer.first() {
                let c = ((DVec2::new(p[0] as f64, p[1] as f64) - origin) / cell).as_ivec2();
                for y in -4..=4 {
                    for x in -4..=4 {
                        let q = c + glam::IVec2::new(x, y);
                        if q.min_element() >= 0 && q.max_element() < URBAN as i32 {
                            settled[q.y as usize * URBAN + q.x as usize] = true;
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
        Self { cells, settled }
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
        self.settled[Self::cell(p)]
    }
}

/// Appends the sheet's triangles.
pub fn mesh(
    out: &mut MeshData,
    input: &TileInput,
    sheet: &Sheet,
    urban: &Urban,
    m: &GroundMaterials,
) {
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
    let mut groups: Vec<(MaterialId, Vec<u32>)> = Vec::new();
    let mut slot: HashMap<MaterialId, usize> = HashMap::new();
    let mut made: HashMap<(u32, MaterialId, Look), u32> =
        HashMap::with_capacity(sheet.positions.len() * 2);
    for t in &sheet.triangles {
        if t.ground == Ground::Platform {
            continue;
        }
        let center =
            t.v.iter()
                .map(|&i| sheet.positions[i as usize].truncate())
                .sum::<Vec2>()
                / 3.0;
        let (material, look) = style(t.ground, center, urban, m);
        let class = smooth(t.ground);
        let v = t.v.map(|i| {
            *made.entry((i, material, look)).or_insert_with(|| {
                let p = sheet.positions[i as usize];
                let n = normals[&(i, class)].normalize_or(Vec3::Z);
                let k = out.vertex(p, n, p.truncate());
                out.colors[k as usize] = tint(look, origin + p.truncate().as_dvec2());
                k
            })
        });
        let g = *slot.entry(material).or_insert_with(|| {
            groups.push((material, Vec::new()));
            groups.len() - 1
        });
        groups[g].1.extend(v);
    }
    for (material, idx) in groups {
        out.triangles(material, &idx);
    }
}

/// How the vertex color varies.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Look {
    Plain,
    Asphalt,
    Lot,
    Concrete,
    /// Dirt collects in the gutter.
    Gutter,
    Lawn,
    Prairie,
}

fn style(g: Ground, p: Vec2, urban: &Urban, m: &GroundMaterials) -> (MaterialId, Look) {
    use AreaKind::*;
    match g {
        Ground::Road(Surface::Asphalt) => (m.asphalt, Look::Asphalt),
        Ground::Road(Surface::Concrete) => (m.concrete_road, Look::Concrete),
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
        Ground::BusPad => (m.concrete_road, Look::Concrete),
        Ground::TrackSlab => (m.slab, Look::Gutter),
        Ground::Ballast => (m.ballast, Look::Plain),
        Ground::Shoulder => (m.gravel, Look::Plain),
        Ground::Platform => (m.sidewalk, Look::Concrete),
        Ground::Land(kind) => match kind {
            Some(Water) => (m.water, Look::Plain),
            Some(Parking) => (m.asphalt, Look::Lot),
            Some(Plaza) => (m.sidewalk, Look::Concrete),
            Some(Grass | Park | Cemetery | Sport) => (m.grass, Look::Lawn),
            Some(Forest) => (m.prairie, Look::Prairie),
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

fn tint(look: Look, p: DVec2) -> [u8; 4] {
    let shade = |lo: f32, hi: f32, t: f32| ((lo + (hi - lo) * t) * 255.0) as u8;
    let grey = |v: u8, a: u8| [v, v, v, a];
    match look {
        Look::Plain => [255; 4],
        Look::Asphalt => {
            let age = 0.6 * value(p, 140.0, 1) + 0.4 * value(p, 17.0, 2);
            grey(shade(0.84, 1.0, value(p, 45.0, 3)), shade(1.0, 0.1, age))
        }
        Look::Lot => {
            let age = 0.5 * value(p, 60.0, 4) + 0.5 * value(p, 9.0, 5);
            grey(shade(0.8, 0.98, value(p, 25.0, 6)), shade(0.7, 0.0, age))
        }
        Look::Concrete => grey(shade(0.86, 1.0, value(p, 11.0, 7)), 255),
        Look::Gutter => grey(shade(0.7, 0.92, value(p, 6.0, 8)), 255),
        Look::Lawn => {
            let dry = 0.55 * value(p, 38.0, 9) + 0.45 * value(p, 7.0, 10);
            grey(shade(0.85, 1.0, value(p, 13.0, 11)), shade(1.0, 0.25, dry))
        }
        Look::Prairie => {
            let bare = 0.5 * value(p, 24.0, 12) + 0.5 * value(p, 5.0, 13);
            grey(shade(0.86, 1.0, value(p, 60.0, 14)), shade(1.0, 0.3, bare))
        }
    }
}

/// Everything at ground level for one tile.
pub fn build(input: &TileInput, builder: &SurfaceBuilder, m: &GroundMaterials) -> Vec<Placed> {
    let origin = input.tile.id.origin();
    let urban = Urban::new(&input.tile.buildings, origin);
    let plan = markings::Plan::new(builder, origin);
    let level = |sheets: &[Sheet], full: bool, screen_size: f32| {
        let mut out = MeshData::new();
        for s in sheets {
            mesh(&mut out, input, s, &urban, m);
        }
        for s in sheets {
            let drape = Drape::new(s);
            if full {
                wear::build(&mut out, builder, &drape, s.part, &plan.edges, origin, m);
            }
            let mut painter = Painter {
                drape: &drape,
                out: &mut out,
            };
            markings::paint(&mut painter, builder, &plan, s.part, full, m);
        }
        Lod {
            mesh: merged(out, m),
            screen_size,
        }
    };
    let mut out = Vec::new();
    let mut chunks = Chunks::default();
    {
        let sheets = &input.surface.sheets;
        let drapes: Vec<(u32, Drape)> = sheets.iter().map(|s| (s.part, Drape::new(s))).collect();
        rail::build(&mut chunks, builder, &drapes, origin, m);
        out.extend(structures::build(builder, sheets, &drapes, origin, m));
    }
    out.extend(chunks.finish(origin, false, m));
    out.push(Placed {
        lods: vec![
            level(&input.surface.sheets, true, 1.3),
            level(&input.surface.coarse, false, 0.0),
        ],
        origin: origin.extend(0.0),
        cast_shadows: true,
    });
    out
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
