//! Dirt along the lines where two kinds of ground meet: grime at the foot of
//! a curb, soil which spills over a walk, and the joint beside a slab.

use std::collections::HashMap;

use glam::{IVec3, Vec3};
use rtd_core::world::AreaKind;
use rtd_render::MeshData;
use rtd_world::surface::{Ground, Sheet, Triangle};

use crate::paint::GroundMaterials;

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
        _ => return None,
    })
}

const GRIME: [f32; 3] = [0.30, 0.28, 0.26];
const SOIL: [f32; 3] = [0.47, 0.40, 0.32];
/// Sand and fine gravel which plows push off the road.
const SAND: [f32; 3] = [0.64, 0.57, 0.48];

/// Color, width in meters, and strength.
type Dirt = ([f32; 3], f32, f32);

/// The dirt on `on` along the edge to `beside`.
fn dirt(on: Kind, beside: Kind) -> Option<Dirt> {
    use Kind::*;
    Some(match (on, beside) {
        (Slab | Asphalt, Face) => (GRIME, 0.24, 0.85),
        (Asphalt, Slab) => (GRIME, 0.16, 0.65),
        (Slab | Asphalt | Walk, Soil | Verge) => (SOIL, 0.38, 0.9),
        (Verge, Slab | Asphalt) => (SAND, 0.7, 1.0),
        _ => return None,
    })
}

pub fn build(out: &mut MeshData, sheet: &Sheet, m: &GroundMaterials) {
    let mut indices = Vec::new();
    for (t, edge, dirt) in borders(sheet) {
        strip(out, &mut indices, sheet, t, edge, dirt);
    }
    out.triangles(m.seam, &indices);
}

/// Edges with dirt, each with the triangle where the dirt lies.
fn borders(sheet: &Sheet) -> Vec<(&Triangle, [u32; 2], Dirt)> {
    // Kinds of ground have separate vertices at the same places.
    let place = |v: u32| (sheet.positions[v as usize] * 100.0).round().as_ivec3();
    let mut open: HashMap<(IVec3, IVec3), (&Triangle, Kind, [u32; 2])> = HashMap::new();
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
            found.extend(dirt(on, beside).map(|d| (t, edge, d)));
            found.extend(dirt(beside, on).map(|d| (other, back, d)));
        }
    }
    found
}

/// Fades from the edge into the triangle, whose third corner may be nearer
/// than the dirt reaches.
fn strip(
    out: &mut MeshData,
    indices: &mut Vec<u32>,
    sheet: &Sheet,
    t: &Triangle,
    edge: [u32; 2],
    (color, width, strength): Dirt,
) {
    let [a, b] = edge.map(|i| sheet.positions[i as usize]);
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
    let reach = width.min(room);
    let mut vertex = |at: Vec3, alpha: f32| {
        let i = out.vertex(at + n * LIFT, n, at.truncate());
        let [r, g, b] = color;
        out.colors[i as usize] = [r, g, b, alpha].map(|v| (v * 255.0) as u8);
        i
    };
    let far = strength * (1.0 - reach / width);
    let v = [
        vertex(a, strength),
        vertex(b, strength),
        vertex(b + into * reach, far),
        vertex(a + into * reach, far),
    ];
    indices.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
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
