//! Hair, grown from the scalp's faces.

use glam::{Vec2, Vec3};
use rtd_passengers::{Hair, Headwear};

use crate::appearance::Appearance;
use crate::cage::Coord;
use crate::data::Data;
use crate::materials::Materials;
use crate::mesh::{Mesh, Vertex};
use crate::noise::{noise, smoothstep};

/// Thickness of the hair at a point of the unshaped head.
fn thickness(style: Hair, b: Vec3) -> f32 {
    let top = smoothstep(0.76, 0.84, b.z);
    match style {
        Hair::Bald => 0.0,
        Hair::Buzzed => 0.003,
        Hair::Short => 0.007 + 0.020 * top,
        Hair::Medium => 0.017 + 0.018 * top,
        Hair::Long => 0.016 + 0.012 * top,
        Hair::Ponytail | Hair::Bun => 0.009 + 0.004 * top,
        Hair::Curly => 0.034 + 0.014 * top,
        Hair::Coily => 0.040 + 0.020 * top,
        Hair::Braids => 0.008,
        Hair::Locs => 0.014 + 0.008 * top,
    }
}

pub(crate) fn build(
    mesh: &mut Mesh,
    data: &Data,
    coords: &[Coord],
    points: &[Vec3],
    m: &Materials,
    a: &Appearance,
) {
    let style = a.look.hair;
    if style == Hair::Bald
        || matches!(
            a.look.headwear,
            Headwear::Hijab | Headwear::Turban | Headwear::Headwrap
        )
    {
        return;
    }
    let part = data.part("head");
    let start = mesh.vertices.len();
    let normal = {
        let mut n = vec![Vec3::ZERO; data.vertices];
        for q in &part.quads {
            let v = q.map(|c| part.vertex[c as usize] as usize);
            let d = (points[v[2]] - points[v[0]]).cross(points[v[3]] - points[v[1]]);
            for i in v {
                n[i] += d;
            }
        }
        n
    };
    let mut ids = vec![u32::MAX; data.vertices];
    let rough = match style {
        Hair::Coily | Hair::Curly => 0.35,
        Hair::Locs | Hair::Braids => 0.3,
        _ => 0.15,
    };
    for q in &part.quads {
        let v = q.map(|c| part.vertex[c as usize] as usize);
        if v.iter().filter(|&&i| data.scalp[i] > 0).count() < 4 {
            continue;
        }
        let q = v.map(|i| {
            if ids[i] == u32::MAX {
                let b = coords[i].base;
                let edge = smoothstep(0.35, 1.0, data.scalp[i] as f32 / 255.0);
                let t = thickness(style, b) * (1.0 + rough * noise(b * 60.0, a.look.seed as u32));
                let n = normal[i].normalize_or(Vec3::Z);
                ids[i] = mesh.push(Vertex {
                    pos: points[i] + n * (0.0015 + t * (0.12 + 0.88 * edge)),
                    normal: n,
                    uv: Vec2::new(b.y * 8.0, b.z * 4.0),
                    color: [255; 4],
                    sky: 255,
                    joints: data.joints[i],
                    weights: data.weights[i],
                });
            }
            ids[i]
        });
        mesh.quad(m.hair, q);
    }
    mesh.smooth(start);
}
