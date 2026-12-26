//! Faces: skin with expressions, eyes, teeth, and lashes.

use glam::{Vec2, Vec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_passengers::{FacialHair, Gender};

use crate::appearance::Appearance;
use crate::bones::{Bone, Side, Skeleton};
use crate::cage::Coord;
use crate::data::{Data, Part};
use crate::materials::Materials;
use crate::mesh::{Mesh, Vertex};
use crate::noise::smoothstep;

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

pub(crate) fn normals(part: &Part, points: &[Vec3], count: usize) -> Vec<Vec3> {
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn build(
    mesh: &mut Mesh,
    data: &Data,
    coords: &[Coord],
    points: &[Vec3],
    sk: &Skeleton,
    m: &Materials,
    a: &Appearance,
    bare: impl Fn(&Coord) -> bool,
) {
    assert!(mesh.vertices.is_empty(), "morphs cover the first vertices");
    let stage = match a.age {
        0..38 => 0,
        38..62 => 1,
        _ => 2,
    };
    let plain = |_: usize| [255; 3];
    let part = data.part("head");
    let mut from = add_part(
        mesh,
        data,
        part,
        points,
        m.faces().face[stage],
        |v| bare(&coords[v]),
        plain,
    );
    let normal = normals(part, points, data.vertices);
    let mut over =
        |mesh: &mut Mesh, material, lift: f32, tint: [u8; 3], keep: &dyn Fn(Vec3) -> bool| {
            let start = mesh.vertices.len();
            let added = add_part(
                mesh,
                data,
                part,
                points,
                material,
                |v| keep(coords[v].base),
                |_| tint,
            );
            for (v, &i) in mesh.vertices[start..].iter_mut().zip(&added) {
                v.pos += normal[i] * lift;
            }
            from.extend(added);
        };
    let mut r = Pcg32::seed_from_u64(a.look.seed ^ 0xb409);
    let full = match a.gender {
        Gender::Man => r.random_bool(0.85),
        Gender::Woman => r.random_bool(0.2),
        Gender::Nonbinary => r.random_bool(0.5),
    };
    let on_brow = |b: Vec3| b.x > 0.05 && (0.728..0.768).contains(&b.z) && b.y.abs() < 0.064;
    over(
        mesh,
        m.faces().brows[usize::from(!full)],
        0.0006,
        [205; 3],
        &on_brow,
    );
    let on_beard = |b: Vec3| b.z < 0.735 && b.z > 0.605 && b.x > 0.008;
    let on_lip = |b: Vec3| (0.660..0.692).contains(&b.z) && b.y.abs() < 0.034 && b.x > 0.10;
    match a.look.facial_hair {
        FacialHair::None => {}
        FacialHair::Stubble => over(mesh, m.faces().stubble, 0.0005, [150; 3], &on_beard),
        FacialHair::Mustache => {
            for (k, lift) in [0.001, 0.003, 0.005].into_iter().enumerate() {
                over(
                    mesh,
                    m.faces().beard,
                    lift,
                    [115 + 28 * k as u8; 3],
                    &on_lip,
                );
            }
        }
        FacialHair::Beard => {
            let long = r.random_range(0.004..0.013);
            for (k, t) in [0.12, 0.4, 0.7, 1.0].into_iter().enumerate() {
                over(
                    mesh,
                    m.faces().beard,
                    0.0008 + long * t,
                    [92 + 28 * k as u8; 3],
                    &on_beard,
                );
            }
        }
    }
    let first = mesh.vertices.len();
    let lashes = add_part(
        mesh,
        data,
        data.part("lashes"),
        points,
        m.faces().lashes,
        |_| true,
        |_| [255; 3],
    );
    for (v, &i) in mesh.vertices[first..].iter_mut().zip(&lashes) {
        // Cards of short strands: rooted at the lid, longer above.
        let side = if points[i].y > 0.0 {
            Bone::EyeL
        } else {
            Bone::EyeR
        };
        let center = sk.rest[side as usize];
        let d = v.pos - center;
        let out = ((d.length() - 0.0135) / 0.010).clamp(0.0, 1.0);
        let keep = if d.z > 0.0 { 0.62 } else { 0.22 };
        v.pos -= d.normalize_or_zero() * out * 0.010 * (1.0 - keep);
        let along = (d.y.atan2(d.z.abs()) * 1.1 + 1.6).rem_euclid(0.44);
        let along = if along > 0.22 { 0.44 - along } else { along };
        v.uv = Vec2::new(0.262 + along, 0.45 + 0.54 * out);
    }
    from.extend(lashes);

    // The same faces under each expression.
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
    let iris = m.faces().eyes[iris(a)];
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
        eye(mesh, iris, bone, center, radius.min(0.0145));
    }
}

fn eye(mesh: &mut Mesh, material: rtd_render::MaterialId, bone: Bone, center: Vec3, radius: f32) {
    // Degrees from the axis; the texture shows the front half.
    const RINGS: [f32; 9] = [0.0, 9.0, 18.0, 26.5, 33.0, 45.0, 60.0, 78.0, 105.0];
    let sides = 24u32;
    let mut last = None;
    for deg in RINGS {
        let (s, c) = deg.to_radians().sin_cos();
        // The cornea bulges.
        let r = radius * (1.0 + 0.045 * (1.0 - (deg / 27.0).min(1.0).powi(2)));
        let first = mesh.vertices.len() as u32;
        for k in 0..=sides {
            let (y, z) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            let n = Vec3::new(c, s * y, s * z);
            // Past the rim, hold the edge of the image.
            let e = if deg > 85.0 { 0.985 } else { s * 0.985 };
            let uv = Vec2::new(0.5 + e * y * 0.5, 0.5 - e * z * 0.5);
            mesh.push(Vertex::on(bone, center + n * r, n, uv));
        }
        if let Some(p) = last {
            for k in 0..sides {
                mesh.quad(material, [p + k, p + k + 1, first + k + 1, first + k]);
            }
        }
        last = Some(first);
    }
}

/// Index into `Materials::eyes`, by ancestry.
fn iris(a: &Appearance) -> usize {
    let mut r = Pcg32::seed_from_u64(a.look.seed ^ 0xe7e5);
    let light =
        (a.features[2] - 0.35).clamp(0.0, 0.6) * smoothstep(6.5, 2.5, f32::from(a.look.skin_tone));
    if !r.random_bool(f64::from(light * 1.1).clamp(0.0, 1.0)) {
        return usize::from(r.random_bool(f64::from(0.25 + 0.6 * (1.0 - a.features[2]))));
    }
    r.random_range(2..6)
}
