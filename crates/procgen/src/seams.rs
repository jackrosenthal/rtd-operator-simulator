//! Dirt along the lines where two kinds of ground meet: grime at the foot of
//! a curb, soil which spills over a walk, the joint beside a slab, and the
//! reeds of a shore.

use glam::Vec3;
use rtd_core::world::{AreaKind, Tile};
use rtd_render::MeshData;
use rtd_world::surface::{Ground, Sheet, Triangle};
use rustc_hash::FxHashMap as HashMap;

use crate::ground::{paved_land, places};
use crate::noise::value;
use crate::paint::GroundMaterials;
use crate::props::grounds;

const LIFT: f32 = 0.002;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Asphalt,
    Slab,
    Face,
    Walk,
    Soil,
    /// Sandy soil and weeds beside pavement without a curb.
    Verge,
    Water,
}

fn kind(g: Ground) -> Option<Kind> {
    use AreaKind::*;
    use rtd_core::world::Surface;
    Some(match g {
        Ground::Road(Surface::Asphalt) | Ground::Land(Some(Parking)) => Kind::Asphalt,
        Ground::Road(Surface::Concrete | Surface::Pavers)
        | Ground::Gutter
        | Ground::BusPad
        | Ground::TrackSlab => Kind::Slab,
        Ground::CurbFace => Kind::Face,
        Ground::CurbTop
        | Ground::Sidewalk
        | Ground::Paving
        | Ground::Path
        | Ground::CurbRamp
        | Ground::Median { planted: false }
        | Ground::Land(Some(Plaza | Driveway)) => Kind::Walk,
        Ground::Road(_)
        | Ground::Trail
        | Ground::Median { planted: true }
        | Ground::Land(Some(Grass | Park | Scrub | Cemetery | Sport | Residential) | None) => {
            Kind::Soil
        }
        Ground::Shoulder => Kind::Verge,
        Ground::Land(Some(Water)) => Kind::Water,
        _ => return None,
    })
}

const GRIME: [f32; 3] = [0.30, 0.28, 0.26];
const SOIL: [f32; 3] = [0.47, 0.40, 0.32];
/// Sand and fine gravel which plows push off the road.
const SAND: [f32; 3] = [0.64, 0.57, 0.48];

/// The open joint between asphalt and concrete.
const JOINT: [f32; 3] = [0.09, 0.085, 0.08];

/// Dead reeds and mud.  Aerial photos show them around almost every pond.
const REEDS: [f32; 3] = [0.43, 0.33, 0.22];

/// Color, width in meters, and strength.
type Dirt = ([f32; 3], f32, f32);

/// The dirt on `on` along the edge to `beside`.
fn dirt(on: Kind, beside: Kind) -> Option<Dirt> {
    use Kind::*;
    Some(match (on, beside) {
        (Slab | Asphalt, Face) => (GRIME, 0.24, 0.85),
        (Asphalt, Slab) => (JOINT, 0.07, 1.0),
        (Slab | Asphalt | Walk, Soil | Verge) => (SOIL, 0.38, 0.9),
        (Verge, Slab | Asphalt) => (SAND, 0.7, 1.0),
        (Water, Soil) => (REEDS, 1.6, 1.6),
        (Soil, Water) => (REEDS, 2.8, 1.1),
        _ => return None,
    })
}

pub fn build(out: &mut MeshData, sheet: &Sheet, tile: &Tile, m: &GroundMaterials) {
    let mut indices = Vec::new();
    for border in borders(sheet) {
        strip(out, &mut indices, sheet, tile, border);
    }
    out.triangles(m.seam, &indices);
}

struct Border<'a> {
    /// Where the dirt lies.
    on: &'a Triangle,
    beside: Ground,
    edge: [u32; 2],
    dirt: Dirt,
}

fn borders<'a>(sheet: &'a Sheet) -> Vec<Border<'a>> {
    let places = places(&sheet.positions);
    let place = |v: u32| places[v as usize];
    let mut open: HashMap<(u32, u32), (&Triangle, Kind, [u32; 2])> = HashMap::default();
    let steep = |t: &Triangle| {
        let [p, q, r] = t.v.map(|i| sheet.positions[i as usize]);
        (q - p).cross(r - p).normalize_or(Vec3::Z).z < 0.95
    };
    let mut found = Vec::new();
    for t in &sheet.triangles {
        let Some(on) = kind(t.ground) else { continue };
        for k in 0..3 {
            let edge = [t.v[k], t.v[(k + 1) % 3]];
            let (a, b) = (place(edge[0]), place(edge[1]));
            let Some((other, beside, back)) = open.remove(&(b, a)) else {
                open.insert((a, b), (t, on, edge));
                continue;
            };
            // A hiking trail, not a walk.
            if on == Kind::Walk && steep(t) || beside == Kind::Walk && steep(other) {
                continue;
            }
            let border = |dirt, on: &'a Triangle, beside: &Triangle, edge| Border {
                on,
                beside: beside.ground,
                edge,
                dirt,
            };
            found.extend(dirt(on, beside).map(|d| border(d, t, other, edge)));
            found.extend(dirt(beside, on).map(|d| border(d, other, t, back)));
        }
    }
    found
}

/// Fades from the edge into the triangle, whose third corner may be nearer
/// than the dirt reaches.
fn strip(out: &mut MeshData, indices: &mut Vec<u32>, sheet: &Sheet, tile: &Tile, border: Border) {
    let origin = tile.id.origin();
    let (t, (color, width, strength)) = (border.on, border.dirt);
    let shore = [t.ground, border.beside].contains(&Ground::Land(Some(AreaKind::Water)));
    // Meters between changes along the strip.
    let step = if shore { 1.2 } else { 3.0 };
    let [a, b] = border.edge.map(|i| sheet.positions[i as usize]);
    let [p, q, r] = t.v.map(|i| sheet.positions[i as usize]);
    let n = (q - p).cross(r - p).normalize_or(Vec3::Z);
    let along = b - a;
    if along.length_squared() < 0.01 {
        return;
    }
    let into = n.cross(along).normalize_or_zero();
    let room = [p, q, r]
        .iter()
        .map(|c| (*c - a).dot(into))
        .fold(0.0, f32::max);
    let mut vertex = |at: Vec3, alpha: f32| {
        let i = out.vertex(at + n * LIFT, n, at.truncate());
        let [r, g, b] = color;
        out.colors[i as usize] = [r, g, b, alpha].map(|v| (v * 255.0) as u8);
        i
    };
    // Rain and brooms leave patches, not an even band.
    let count = (along.length() / step).round().max(1.0);
    let mut last: Option<[u32; 2]> = None;
    for k in 0..=count as u32 {
        let at = a + along * (k as f32 / count);
        let world = origin + at.truncate().as_dvec2();
        if grounds::covers(world) {
            last = None;
            continue;
        }
        let width = width * (0.35 + 1.1 * value(world, 2.5, 31));
        // Pavement on both sides leaves no soil to spill.
        let paved = paved_land(tile, border.beside, (at - into * 0.5).truncate());
        let bare = 1.0 - ((paved - 0.25) * 2.5).clamp(0.0, 1.0);
        let strength = (bare * strength * (0.15 + 1.3 * value(world, 5.1, 32))).min(1.0);
        if strength < 0.02 {
            last = None;
            continue;
        }
        let reach = width.min(room);
        let now = [
            vertex(at, strength),
            vertex(at + into * reach, strength * (1.0 - reach / width)),
        ];
        if let Some([near, far]) = last {
            indices.extend([near, now[0], now[1], near, now[1], far]);
        }
        last = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use rtd_core::world::Surface;

    use super::*;

    #[test]
    fn dirt_lies_only_between_kinds() {
        let corners = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::X, Vec3::ZERO, -Vec3::Y];
        let sheet = |grounds: [Ground; 2]| Sheet {
            positions: corners.to_vec(),
            triangles: [([0, 1, 2], grounds[0]), ([3, 4, 5], grounds[1])]
                .map(|(v, ground)| Triangle {
                    v,
                    ground,
                    edge: None,
                })
                .to_vec(),
            ..Sheet::default()
        };
        let road = Ground::Road(Surface::Asphalt);
        assert_eq!(borders(&sheet([road, road])).len(), 0);
        assert_eq!(borders(&sheet([road, Ground::Gutter])).len(), 1);
    }
}
