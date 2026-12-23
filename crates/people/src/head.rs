//! Faces: skin with expressions, eyes, teeth, and lashes.

use glam::{Vec2, Vec3};

use crate::bones::{Bone, Side, Skeleton};
use crate::cage::Coord;
use crate::data::{Data, Part};
use crate::materials::Materials;
use crate::mesh::{Mesh, Vertex};

/// Blend shapes, in the order of `Figure::morphs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Morph {
    Blink,
    Smile,
    /// Corners of the mouth down.
    Sad,
    BrowsUp,
    /// Inner brows up.
    Worry,
    /// Brows down, and nose wrinkled.
    Anger,
    /// Lips forward, as in "oo".
    Purse,
    /// Eyes wide.
    Wide,
}

const MORPHS: [&[(&str, f32)]; 8] = [
    &[("eye-left-closure", 1.0), ("eye-right-closure", 1.0)],
    &[
        ("mouth-corner-puller", 1.0),
        ("mouth-upward-retraction", 0.25),
        ("eye-left-slit", 0.3),
        ("eye-right-slit", 0.3),
    ],
    &[("mouth-depression", 0.9), ("mouth-compression", 0.2)],
    &[("eyebrows-left-up", 1.0), ("eyebrows-right-up", 1.0)],
    &[
        ("eyebrows-left-inner-up", 1.0),
        ("eyebrows-right-inner-up", 1.0),
    ],
    &[
        ("eyebrows-left-down", 1.0),
        ("eyebrows-right-down", 1.0),
        ("nose-compression", 0.35),
    ],
    &[("mouth-pursing", 0.8), ("mouth-protusion", 0.4)],
    &[("eye-left-opened-up", 1.0), ("eye-right-opened-up", 1.0)],
];

fn normals(part: &Part, points: &[Vec3], count: usize) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; count];
    for q in &part.quads {
        let v = q.map(|c| part.vertex[c as usize] as usize);
        let d = (points[v[2]] - points[v[0]]).cross(points[v[3]] - points[v[1]]);
        for i in v {
            n[i] += d;
        }
    }
    n.into_iter().map(|n| n.normalize_or_zero()).collect()
}

/// Adds the faces of `part` which `keep` accepts, with skin weights.  Returns
/// the source vertex of each new mesh vertex.
pub(crate) fn add_part(
    mesh: &mut Mesh,
    data: &Data,
    part: &Part,
    points: &[Vec3],
    material: rtd_render::MaterialId,
    keep: impl Fn(usize) -> bool,
    tint: impl Fn(usize) -> [u8; 3],
) -> Vec<usize> {
    let normal = normals(part, points, data.vertices);
    let mut ids = vec![u32::MAX; part.vertex.len()];
    let mut from = Vec::new();
    for q in &part.quads {
        if !q.iter().any(|&c| keep(part.vertex[c as usize] as usize)) {
            continue;
        }
        let q = q.map(|c| {
            let c = c as usize;
            if ids[c] == u32::MAX {
                let v = part.vertex[c] as usize;
                ids[c] = mesh.push(
                    Vertex {
                        pos: points[v],
                        normal: normal[v],
                        uv: part.uv[c] * Vec2::new(1.0, -1.0) + Vec2::Y,
                        color: [255; 4],
                        sky: 255,
                        joints: data.joints[v],
                        weights: data.weights[v],
                    }
                    .tint(tint(v)),
                );
                from.push(v);
            }
            ids[c]
        });
        mesh.quad(material, q);
    }
    from
}

pub(crate) fn build(
    mesh: &mut Mesh,
    data: &Data,
    coords: &[Coord],
    points: &[Vec3],
    sk: &Skeleton,
    m: &Materials,
    bare: impl Fn(&Coord) -> bool,
) {
    assert!(mesh.vertices.is_empty(), "morphs cover the first vertices");
    let lips = |v: usize| {
        let k = data.lips[v] as f32 / 255.0;
        [1.0, 1.0 - 0.25 * k, 1.0 - 0.22 * k].map(|c| (c * 255.0) as u8)
    };
    let mut from = add_part(
        mesh,
        data,
        data.part("head"),
        points,
        m.face,
        |v| bare(&coords[v]),
        lips,
    );
    let lash = |_: usize| [30, 24, 22];
    from.extend(add_part(
        mesh,
        data,
        data.part("lashes"),
        points,
        m.mouth,
        |_| true,
        lash,
    ));

    // The same faces under each expression.
    let scale = sk.height / data.points[data.vertices + crate::bones::BONES].z;
    let _ = scale;
    let base = normals(data.part("head"), points, data.vertices);
    mesh.morphs = MORPHS
        .iter()
        .map(|targets| {
            let mut moved = points.to_vec();
            for &(name, w) in *targets {
                data.target(&format!("face-{name}"))
                    .each(|i, d| moved[i] += d * w);
            }
            let bent = normals(data.part("head"), &moved, data.vertices);
            from.iter()
                .map(|&v| (moved[v] - points[v], bent[v] - base[v]))
                .collect()
        })
        .collect();

    add_part(
        mesh,
        data,
        data.part("teeth"),
        points,
        m.mouth,
        |_| true,
        |_| [226, 216, 198],
    );
    add_part(
        mesh,
        data,
        data.part("tongue"),
        points,
        m.mouth,
        |_| true,
        |_| [150, 78, 76],
    );
    for side in Side::BOTH {
        let bone = match side {
            Side::Left => Bone::EyeL,
            Side::Right => Bone::EyeR,
        };
        let center = sk.rest[bone as usize];
        let part = data.part("eyes");
        let radius = part
            .vertex
            .iter()
            .map(|&v| points[v as usize].distance(center))
            .filter(|&r| r < 0.03)
            .fold(0.0, f32::max);
        eye(mesh, m, bone, center, radius.min(0.0145));
    }
}

fn eye(mesh: &mut Mesh, m: &Materials, bone: Bone, center: Vec3, radius: f32) {
    // Degrees from the axis: pupil, iris, and white.
    const RINGS: [(f32, [u8; 3]); 10] = [
        (0.0, [6, 5, 5]),
        (9.5, [6, 5, 5]),
        (10.5, [84, 58, 38]),
        (22.0, [70, 47, 30]),
        (26.5, [38, 26, 18]),
        (28.5, [206, 200, 192]),
        (45.0, [222, 216, 208]),
        (65.0, [206, 190, 180]),
        (85.0, [180, 150, 140]),
        (110.0, [150, 110, 100]),
    ];
    let sides = 24u32;
    let mut last = None;
    for (deg, color) in RINGS {
        let (s, c) = deg.to_radians().sin_cos();
        // The cornea bulges.
        let r = radius * (1.0 + 0.045 * (1.0 - (deg / 27.0).min(1.0).powi(2)));
        let first = mesh.vertices.len() as u32;
        for k in 0..=sides {
            let (y, z) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            let n = Vec3::new(c, s * y, s * z);
            let uv = Vec2::new(0.5 + s * y * 0.5, 0.5 - s * z * 0.5);
            mesh.push(Vertex::on(bone, center + n * r, n, uv).tint(color));
        }
        if let Some(p) = last {
            for k in 0..sides {
                mesh.quad(m.eye, [p + k, first + k, first + k + 1, p + k + 1]);
            }
        }
        last = Some(first);
    }
}
