//! Meshes, skeletons, and motion from FBX files.

use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use glam::{Mat4, Quat, Vec2, Vec3};
use rtd_core::people::*;
use rustc_hash::FxHashMap;
use ufbx::{CoordinateAxes, LoadOpts, SceneRoot};

use super::{turn, turn_quat};

pub struct Body {
    pub mesh: Mesh,
    /// `JOINTS`, then `EXTRA_POINTS`.
    pub joints: Vec<Vec3>,
    /// Rotation of each source bone as modeled.
    pub bind: Vec<Quat>,
    pub sheets: Vec<(Sheet, String)>,
}

fn open(path: &Path) -> Result<SceneRoot> {
    let opts = LoadOpts {
        target_unit_meters: 1.0,
        target_axes: CoordinateAxes::right_handed_z_up(),
        ..Default::default()
    };
    let path = path.to_str().context("path is not UTF-8")?;
    ufbx::load_file(path, opts).map_err(|e| anyhow!("{path}: {}", e.description))
}

fn matrix(m: &ufbx::Matrix) -> Mat4 {
    let c = |x, y, z, w| glam::Vec4::new(x as f32, y as f32, z as f32, w);
    Mat4::from_cols(
        c(m.m00, m.m10, m.m20, 0.0),
        c(m.m01, m.m11, m.m21, 0.0),
        c(m.m02, m.m12, m.m22, 0.0),
        c(m.m03, m.m13, m.m23, 1.0),
    )
}

fn joint(name: &str) -> Option<usize> {
    let short = name.strip_prefix("Bip01 ")?;
    JOINTS.iter().position(|j| !j.is_empty() && *j == short)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const NECK: usize = 4;
const HEAD: usize = 6;
const JAW: usize = 7;
const LEFT: usize = 10;
const SIDE: usize = 25;

/// Joints and rotations as modeled.
fn skeleton(scene: &SceneRoot) -> Result<(Vec<Vec3>, Vec<Quat>)> {
    let mut at = vec![Vec3::NAN; JOINTS.len()];
    let mut bind = vec![Quat::IDENTITY; JOINTS.len()];
    for n in &scene.nodes {
        if let Some(j) = joint(&n.element.name) {
            let (_, q, p) = matrix(&n.node_to_world).to_scale_rotation_translation();
            at[j] = turn(p);
            bind[j] = turn_quat(q);
        }
    }
    // The joints without a name.
    at[NECK + 1] = at[NECK].lerp(at[HEAD], 0.5);
    bind[NECK + 1] = bind[NECK];
    for s in [LEFT, LEFT + SIDE] {
        at[s + 1] = at[s + 2];
        bind[s + 1] = bind[s + 2];
        at[s + 4] = at[s + 3].lerp(at[s + 5], 0.5);
        bind[s + 4] = bind[s + 3];
    }
    for (j, p) in at.iter().enumerate() {
        ensure!(p.is_finite(), "no joint {}", JOINTS[j]);
    }
    Ok((at, bind))
}

/// Shares arms and the neck between the joints which the source lacks.
fn spread(j: usize, w: f32, p: Vec3, at: &[Vec3], out: &mut [f32]) {
    let along = |a: Vec3, b: Vec3| ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    if j == NECK {
        let t = smoothstep(0.1, 0.9, along(at[NECK], at[HEAD]));
        out[NECK] += w * (1.0 - t);
        out[NECK + 1] += w * t;
        return;
    }
    if j >= LEFT {
        let s = LEFT + (j - LEFT) / SIDE * SIDE;
        if j == s + 2 {
            let t = smoothstep(0.05, 0.75, along(at[s + 2], at[s + 3]));
            out[s + 1] += w * (1.0 - t);
            out[s + 2] += w * t;
            return;
        }
        if j == s + 3 {
            let t = smoothstep(0.15, 0.9, along(at[s + 3], at[s + 5]));
            out[s + 3] += w * (1.0 - t);
            out[s + 4] += w * t;
            return;
        }
    }
    out[j] += w;
}

/// Bytes of the four largest weights, summing to 255.
fn quantize(w: &[f32]) -> ([u8; 4], [u8; 4]) {
    let mut order: Vec<usize> = (0..w.len()).filter(|&j| w[j] > 0.0).collect();
    order.sort_by(|&a, &b| w[b].total_cmp(&w[a]));
    order.truncate(4);
    let sum: f32 = order.iter().map(|&j| w[j]).sum::<f32>().max(1e-6);
    let (mut joints, mut weights) = ([0; 4], [0u8; 4]);
    let mut left = 255i32;
    for (k, &j) in order.iter().enumerate().skip(1) {
        joints[k] = j as u8;
        weights[k] = (w[j] / sum * 255.0).round() as u8;
        left -= i32::from(weights[k]);
    }
    joints[0] = order.first().copied().unwrap_or(HEAD) as u8;
    weights[0] = left as u8;
    (joints, weights)
}

/// Channels of the source per morph, in the order of `rtd_people`'s `Morph`,
/// with the jaw's opening in place of wide eyes.
const SHAPES: [&[(&str, f32)]; MORPHS] = [
    &[("AK_09_EyeBlinkLeft", 1.0), ("AK_10_EyeBlinkRight", 1.0)],
    &[
        ("AK_44_MouthSmileLeft", 0.9),
        ("AK_45_MouthSmileRight", 0.9),
        ("AK_07_CheekSquintLeft", 0.7),
        ("AK_08_CheekSquintRight", 0.7),
        ("AK_19_EyeSquintLeft", 0.35),
        ("AK_20_EyeSquintRight", 0.35),
        ("AK_28_MouthDimpleLeft", 0.3),
        ("AK_29_MouthDimpleRight", 0.3),
    ],
    &[
        ("AK_30_MouthFrownLeft", 0.9),
        ("AK_31_MouthFrownRight", 0.9),
        ("AK_42_MouthShrugLower", 0.4),
    ],
    &[
        ("AK_03_BrowInnerUp", 0.7),
        ("AK_04_BrowOuterUpLeft", 1.0),
        ("AK_05_BrowOuterUpRight", 1.0),
        ("AK_21_EyeWideLeft", 0.6),
        ("AK_22_EyeWideRight", 0.6),
    ],
    &[
        ("AK_03_BrowInnerUp", 1.0),
        ("AK_01_BrowDownLeft", 0.25),
        ("AK_02_BrowDownRight", 0.25),
    ],
    &[
        ("AK_01_BrowDownLeft", 1.0),
        ("AK_02_BrowDownRight", 1.0),
        ("AK_50_NoseSneerLeft", 0.45),
        ("AK_51_NoseSneerRight", 0.45),
        ("AK_19_EyeSquintLeft", 0.35),
        ("AK_20_EyeSquintRight", 0.35),
        ("AK_36_MouthPressLeft", 0.4),
        ("AK_37_MouthPressRight", 0.4),
    ],
    &[("AA_VI_14_U", 1.0)],
    &[("AK_25_JawOpen", 1.0)],
];

pub fn load(path: &Path) -> Result<Body> {
    let scene = open(path)?;
    let (mut joints, bind) = skeleton(&scene)?;
    let node = scene
        .nodes
        .iter()
        .find(|n| n.mesh.is_some())
        .context("no mesh")?;
    let mesh = node.mesh.as_ref().context("no mesh")?;
    let place = matrix(&node.geometry_to_world);
    let point = |v: &ufbx::Vec3| {
        turn(place.transform_point3(Vec3::new(v.x as f32, v.y as f32, v.z as f32)))
    };
    let direction = |v: &ufbx::Vec3| {
        turn(place.transform_vector3(Vec3::new(v.x as f32, v.y as f32, v.z as f32)))
    };
    let points: Vec<Vec3> = mesh.vertices.iter().map(point).collect();

    let skin = mesh.skin_deformers.iter().next().context("no skin")?;
    let mut bones = Vec::new();
    for c in &skin.clusters {
        let bone = c.bone_node.as_ref().context("cluster without a bone")?;
        // The file's pose must be the one in which the skin was bound.
        let bound = matrix(&bone.node_to_world) * matrix(&c.geometry_to_bone);
        let off = (bound.w_axis - place.w_axis).truncate().length();
        ensure!(off < 0.02, "{} moved by {off} m", bone.element.name);
        bones.push(match joint(&bone.element.name) {
            // Morphs move the jaw.
            Some(JAW) => HEAD,
            Some(j) => j,
            None if bone.element.name.ends_with("Bip01") => 0,
            // The face's muscles.
            None => HEAD,
        });
    }
    let bound: Vec<([u8; 4], [u8; 4])> = skin
        .vertices
        .iter()
        .enumerate()
        .map(|(v, s)| {
            let mut w = [0.0f32; JOINTS.len()];
            for k in s.weight_begin..s.weight_begin + s.num_weights {
                let x = &skin.weights[k as usize];
                let j = bones[x.cluster_index as usize];
                spread(j, x.weight as f32, points[v], &joints, &mut w);
            }
            quantize(&w)
        })
        .collect();

    // Corners which agree on everything become one vertex.
    let mut out = Mesh::default();
    let mut from = Vec::new();
    let mut seen = FxHashMap::<(u32, [i32; 5]), u32>::default();
    let mut sheets = Vec::new();
    let mut gear = 0;
    for (m, material) in mesh.materials.iter().enumerate() {
        let name = material.element.name.to_string();
        let short = name.rsplit('_').next().unwrap_or(&name).to_owned();
        let sheet = match &*short {
            "body" => Sheet::Body,
            "head" => Sheet::Head,
            "opacity" => Sheet::Cards,
            _ => {
                gear += 1;
                Sheet::Gear(gear)
            }
        };
        sheets.push((sheet, name));
        let mut indices = Vec::new();
        for (f, face) in mesh.faces.iter().enumerate() {
            if mesh.face_material[f] as usize != m {
                continue;
            }
            ensure!(face.num_indices == 3, "faces must be triangles");
            for i in face.index_begin..face.index_begin + 3 {
                let i = i as usize;
                let v = mesh.vertex_indices[i];
                let n = direction(&mesh.vertex_normal[i]).normalize_or(Vec3::Z);
                let uv = &mesh.vertex_uv[i];
                let uv = Vec2::new(uv.x as f32, 1.0 - uv.y as f32);
                let round = |x: f32, k: f32| (x * k).round() as i32;
                let key = [
                    round(uv.x, 16384.0),
                    round(uv.y, 16384.0),
                    round(n.x, 200.0),
                    round(n.y, 200.0),
                    round(n.z, 200.0),
                ];
                indices.push(*seen.entry((v, key)).or_insert_with(|| {
                    from.push(v as usize);
                    out.positions.push(points[v as usize].to_array());
                    out.normals.push(n.to_array());
                    out.uvs.push(uv.to_array());
                    out.joints.push(bound[v as usize].0);
                    out.weights.push(bound[v as usize].1);
                    from.len() as u32 - 1
                }));
            }
        }
        out.parts.push(Part {
            region: Region::Gear,
            sheet,
            material: short,
            color: [1.0; 3],
            skin: false,
            indices,
        });
    }

    morphs(mesh, &direction, &points, &from, &mut out)?;
    extras(&mut joints, &out);
    Ok(Body {
        mesh: out,
        joints,
        bind,
        sheets,
    })
}

fn morphs(
    mesh: &ufbx::Mesh,
    direction: &dyn Fn(&ufbx::Vec3) -> Vec3,
    points: &[Vec3],
    from: &[usize],
    out: &mut Mesh,
) -> Result<()> {
    let blend = mesh.blend_deformers.iter().next().context("no morphs")?;
    let normals = |p: &[Vec3]| {
        let mut n = vec![Vec3::ZERO; p.len()];
        for f in &mesh.faces {
            let t: [usize; 3] =
                std::array::from_fn(|k| mesh.vertex_indices[f.index_begin as usize + k] as usize);
            let d = (p[t[1]] - p[t[0]]).cross(p[t[2]] - p[t[0]]);
            for i in t {
                n[i] += d;
            }
        }
        n.into_iter()
            .map(Vec3::normalize_or_zero)
            .collect::<Vec<_>>()
    };
    let rest = normals(points);
    for shapes in SHAPES {
        let mut moved = points.to_vec();
        for &(name, w) in shapes {
            let channel = blend
                .channels
                .iter()
                .find(|c| c.element.name.ends_with(name))
                .with_context(|| format!("no morph {name}"))?;
            let shape = channel
                .keyframes
                .iter()
                .next_back()
                .context("morph without a shape")?;
            let s = &shape.shape;
            for (&v, d) in s.offset_vertices.iter().zip(&s.position_offsets) {
                moved[v as usize] += direction(d) * w;
            }
        }
        let bent = normals(&moved);
        let shifts = from.iter().enumerate().filter_map(|(k, &v)| {
            let offset = moved[v] - points[v];
            let normal = bent[v] - rest[v];
            (offset.length() > 1e-5 || normal.length() > 0.01).then(|| Shift {
                vertex: k as u32,
                offset: offset.to_array(),
                normal: normal.to_array(),
            })
        });
        out.morphs.push(shifts.collect());
    }
    Ok(())
}

/// Adds the crown, and the tips of the toes and fingers.
fn extras(joints: &mut Vec<Vec3>, m: &Mesh) {
    // Hair hides the crown, so measure from the eyes.
    let eyes = (joints[8] + joints[9]) * 0.5;
    joints.push(Vec3::new(joints[HEAD].x, 0.0, eyes.z + 0.112));
    let farthest = |j: usize, score: &dyn Fn(Vec3) -> f32| {
        let on = |v: &usize| m.joints[*v][0] as usize == j && m.weights[*v][0] > 128;
        (0..m.positions.len())
            .filter(on)
            .map(|v| Vec3::from(m.positions[v]))
            .max_by(|a, b| score(*a).total_cmp(&score(*b)))
    };
    let mut tips = Vec::new();
    for s in [LEFT, LEFT + SIDE] {
        let toe = s + 24;
        let tip = farthest(toe, &|p| p.x).unwrap_or(joints[toe] + Vec3::X * 0.08);
        joints.push(tip);
        for finger in 0..5 {
            let j = s + 6 + finger * 3 + 2;
            let (a, b) = (joints[j - 1], joints[j]);
            let on = (b - a).normalize_or(Vec3::NEG_Z);
            let tip = farthest(j, &|p| (p - b).dot(on)).map_or(0.02, |p| (p - b).dot(on));
            tips.push(b + on * tip.clamp(0.012, 0.035));
        }
    }
    joints.extend(tips);
}

const RATE: f64 = 15.0;

pub fn clip(path: &Path, name: &str, avatar: u32, bind: &[Quat], hips: f32) -> Result<Clip> {
    let scene = open(path)?;
    let anim = scene.anim_stacks.iter().next().context("no motion")?;
    let length = anim.time_end - anim.time_begin;
    // A whole number of frames, so that loops close.
    let frames = (length * RATE).round().max(2.0) as u32;
    let mut clip = Clip {
        name: name.to_owned(),
        avatar,
        rate: (f64::from(frames) / length) as f32,
        frames,
        root: Vec::new(),
        turns: Vec::new(),
    };
    let of: Vec<Option<usize>> = scene.nodes.iter().map(|n| joint(&n.element.name)).collect();
    for f in 0..frames {
        let t = anim.time_begin + length * f64::from(f) / f64::from(frames);
        let mut world = vec![Mat4::IDENTITY; scene.nodes.len()];
        let mut turns = vec![Quat::IDENTITY; JOINTS.len()];
        let mut root = Vec3::ZERO;
        for (i, n) in scene.nodes.iter().enumerate() {
            let local = ufbx::evaluate_transform(&anim.anim, n, t);
            let local = matrix(&ufbx::transform_to_matrix(&local));
            world[i] = match n.parent.as_ref() {
                Some(p) => world[p.element.typed_id as usize] * local,
                None => local,
            };
            if let Some(j) = of[i] {
                let (_, q, p) = world[i].to_scale_rotation_translation();
                turns[j] = (turn_quat(q) * bind[j].inverse()).normalize();
                if j == 0 {
                    root = turn(p) / hips;
                }
            }
        }
        turns[NECK + 1] = turns[NECK].slerp(turns[HEAD], 0.5);
        for s in [LEFT, LEFT + SIDE] {
            turns[s + 1] = turns[s + 2];
            turns[s + 4] = turns[s + 3];
        }
        clip.root.push(root.to_array());
        clip.turns.extend(
            turns
                .iter()
                .map(|q| q.to_array().map(|x| (x * 32767.0).round() as i16)),
        );
    }
    Ok(clip)
}
