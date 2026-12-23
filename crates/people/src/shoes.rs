//! Shoes, built around the ankle, ball, and toe joints.

use glam::{Vec2, Vec3};

use crate::appearance::Shoes;
use crate::bones::{Bone, Side, Skeleton};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::{Mesh, Vertex, quantize};
use crate::noise::{lerp, smoothstep};

struct Style {
    sole: f32,
    heel: f32,
    /// Sole wider than the upper by.
    welt: f32,
    /// Height of the shaft above the sole at the ankle.
    shaft: f32,
    /// Extra girth around the foot.
    girth: f32,
    /// 0 pointed to 1 square.
    toe: f32,
    toe_height: f32,
    fabric: Fabric,
    sole_color: [u8; 3],
    rigid: bool,
}

fn style(f: Shoes) -> Style {
    let base = Style {
        sole: 0.022,
        heel: 0.006,
        welt: 0.004,
        shaft: 0.078,
        girth: 0.006,
        toe: 0.55,
        toe_height: 0.05,
        fabric: Fabric::Nylon,
        sole_color: [225, 224, 218],
        rigid: false,
    };
    match f {
        Shoes::Sneakers => base,
        Shoes::DressShoes => Style {
            sole: 0.010,
            heel: 0.016,
            welt: 0.003,
            shaft: 0.066,
            girth: 0.003,
            toe: 0.35,
            toe_height: 0.042,
            fabric: Fabric::Leather,
            sole_color: [34, 28, 24],
            ..base
        },
        Shoes::Flats => Style {
            sole: 0.008,
            heel: 0.004,
            welt: 0.001,
            shaft: 0.045,
            girth: 0.001,
            toe: 0.45,
            toe_height: 0.036,
            fabric: Fabric::Leather,
            sole_color: [40, 34, 30],
            ..base
        },
        Shoes::WorkBoots => Style {
            sole: 0.024,
            heel: 0.010,
            welt: 0.006,
            shaft: 0.165,
            girth: 0.011,
            toe: 0.7,
            toe_height: 0.062,
            fabric: Fabric::Leather,
            sole_color: [46, 40, 34],
            ..base
        },
        Shoes::WinterBoots => Style {
            sole: 0.026,
            heel: 0.008,
            welt: 0.005,
            shaft: 0.215,
            girth: 0.010,
            toe: 0.6,
            toe_height: 0.056,
            fabric: Fabric::Nylon,
            sole_color: [40, 38, 38],
            ..base
        },
        Shoes::SnowboardBoots => Style {
            sole: 0.030,
            heel: 0.006,
            welt: 0.006,
            shaft: 0.27,
            girth: 0.015,
            toe: 0.75,
            toe_height: 0.066,
            sole_color: [30, 30, 32],
            ..base
        },
        Shoes::SkiBoots => Style {
            sole: 0.042,
            heel: 0.002,
            welt: 0.0,
            shaft: 0.27,
            girth: 0.015,
            toe: 0.9,
            toe_height: 0.070,
            fabric: Fabric::Leather,
            sole_color: [30, 30, 32],
            rigid: true,
        },
    }
}

/// Lift of the foot above the floor.
pub(crate) fn sole(f: Shoes) -> f32 {
    let s = style(f);
    s.sole
}

/// Half width of the shaft at a height above the sole.
fn shaft(sk: &Skeleton, s: &Style, z: f32) -> f32 {
    0.033 + sk.height * 0.004 + s.girth + smoothstep(0.1, 0.3, z) * 0.022
}

/// Height where trousers end over boots.
const HEM: f32 = 0.085;

/// Makes room for boots inside the trousers of `mesh`.
pub(crate) fn clear(mesh: &mut Mesh, sk: &Skeleton, f: Shoes) {
    let s = style(f);
    let legs = Side::BOTH.map(|side| side.of(Bone::CalfL) as u8);
    for v in &mut mesh.vertices {
        let Some(k) = legs.iter().position(|&l| (l..l + 3).contains(&v.joints[0])) else {
            continue;
        };
        if v.pos.z > 0.30 {
            continue;
        }
        let ankle = sk.rest[Side::BOTH[k].of(Bone::FootL) as usize];
        let low = HEM + 0.25 * v.pos.z;
        v.pos.z = v.pos.z.max(low);
        // The hem swings with the shaft, and not with the foot.
        if v.pos.z < 0.24 {
            (v.joints, v.weights) = ([legs[k], 0, 0, 0], [255, 0, 0, 0]);
        }
        let mut d = Vec2::new(v.pos.x - ankle.x - 0.004, v.pos.y - ankle.y);
        d.x /= 1.28;
        let room = (shaft(sk, &s, v.pos.z) + 0.013) * smoothstep(0.30, 0.20, v.pos.z);
        d = d.normalize_or(Vec2::X) * d.length().max(room);
        v.pos.x = ankle.x + 0.004 + d.x * 1.28;
        v.pos.y = ankle.y + d.y;
    }
}

const RING: usize = 20;

/// Shafts end at `hidden` above the floor, where trousers cover them.
pub(crate) fn build(
    mesh: &mut Mesh,
    m: &Materials,
    sk: &Skeleton,
    f: Shoes,
    accent: [u8; 3],
    hidden: f32,
) {
    let mut s = style(f);
    s.shaft = s.shaft.min(hidden);
    for side in Side::BOTH {
        shoe(mesh, m, sk, &s, f, side, accent, hidden);
    }
}

#[allow(clippy::too_many_arguments)]
fn shoe(
    mesh: &mut Mesh,
    m: &Materials,
    sk: &Skeleton,
    s: &Style,
    f: Shoes,
    side: Side,
    accent: [u8; 3],
    hidden: f32,
) {
    let start = mesh.vertices.len();
    let ankle = sk.rest[side.of(Bone::FootL) as usize];
    let ball = sk.rest[side.of(Bone::ToesL) as usize];
    let mut ahead = ball - ankle;
    ahead.z = 0.0;
    let ahead = ahead.normalize();
    let left = Vec3::Z.cross(ahead);
    // Length from heel to toe follows from the ankle-to-ball distance.
    let reach = sk.foot;
    let heel = -reach * 0.42;
    let tip = reach + sk.toe * 1.08 + 0.012 + s.girth * 0.5;
    let length = tip - heel;
    let half = (length * 0.185).max(0.03) + s.girth * 0.55;
    // The foot rests on the inside of the sole at z = 0.
    let at = |x: f32, y: f32, z: f32| {
        Vec3::new(ankle.x, ankle.y, 0.0) + ahead * x + left * y + Vec3::Z * z
    };
    let foot = side.of(Bone::FootL) as u8;
    let toes = side.of(Bone::ToesL) as u8;
    let calf = side.of(Bone::CalfL) as u8;
    let skin = |x: f32, z: f32| -> ([u8; 4], [u8; 4]) {
        let t = if s.rigid {
            0.0
        } else {
            smoothstep(reach - 0.025, reach + 0.03, x)
        };
        // The shaft follows the shin; a ski boot's cuff barely gives.
        let top = ankle.z + 0.02;
        let c = smoothstep(top, top + if s.rigid { 0.12 } else { 0.07 }, z);
        let w = [(1.0 - t) * (1.0 - c), t * (1.0 - c), c, 0.0];
        ([foot, toes, calf, 0], quantize(w))
    };

    // Half width of the outline at a fraction of the length, inside and out.
    let outline = |t: f32, sign: f32| {
        let inner = sign * side.sign() < 0.0;
        let body = lerp(
            0.72,
            if inner { 0.98 } else { 1.04 },
            smoothstep(0.12, 0.68, t),
        );
        let waist = if inner { 0.12 } else { 0.03 };
        let body = body - waist * crate::noise::bump(t, 0.42, 0.16);
        let back = (1.0 - (1.0 - (t / 0.16).min(1.0)).powi(2)).sqrt();
        let e = lerp(1.6, 3.4, s.toe);
        let f = ((t - 0.72) / 0.28).max(0.0);
        let front = (1.0 - f.powf(e)).max(0.0).powf(1.0 / 1.9);
        half * body * back.max(0.02) * front.max(0.02)
    };
    // The toe curves inward toward the big toe.
    let bend = |t: f32| -side.sign() * length * 0.03 * smoothstep(0.55, 1.0, t);

    let tint = |k: f32| [255.0 * k; 3].map(|c: f32| c as u8);
    let upper = m.cloth(slot::SHOES, s.fabric);
    let lift = |t: f32| s.heel * (1.0 - smoothstep(0.3, 0.62, t)) + 0.006 * smoothstep(0.8, 1.0, t);

    // Upper: arches from edge to edge, open at the ankle.
    let steps = 22;
    let top = s.shaft;
    let instep = |t: f32| {
        // Height of the upper's ridge along the foot.
        let toe = s.toe_height;
        let rise = lerp(toe, top.min(0.115), smoothstep(0.78, 0.42, t));
        rise * (1.0 - (t - 0.86).max(0.0) * 1.9)
    };
    let mut last: Option<u32> = None;
    for i in 0..=steps {
        let t = (i as f32 / steps as f32).clamp(0.004, 0.996);
        let x = heel + t * length;
        let ridge = instep(t).max(0.016) + lift(t);
        let first = mesh.vertices.len() as u32;
        for k in 0..=RING {
            let a = k as f32 / RING as f32 * std::f32::consts::PI;
            let (sn, cs) = a.sin_cos();
            let w = outline(t, cs.signum());
            let y = w * cs.signum() * cs.abs().powf(0.72) + bend(t);
            let z = lift(t) + (ridge - lift(t)) * sn.max(0.0).powf(0.62);
            let (joints, weights) = skin(x, z);
            let v = Vertex {
                pos: at(x, y, z),
                normal: Vec3::Z,
                uv: Vec2::new(k as f32 / RING as f32, t) * 0.6,
                color: [255; 4],
                sky: 255,
                joints,
                weights,
            };
            let seam =
                f == Shoes::Sneakers && ((0.30..0.36).contains(&t) || k % 7 == 3 && t < 0.55);
            let c = if seam { accent } else { tint(1.0) };
            mesh.push(v.tint(c));
        }
        if let Some(p) = last {
            for k in 0..RING as u32 {
                mesh.quad(upper, [p + k, p + k + 1, first + k + 1, first + k]);
            }
        }
        last = Some(first);
    }

    // Shaft or collar around the ankle.
    // Narrower where trousers hide the rest of the boot.
    let covered = |z: f32| {
        if hidden < 0.2 {
            0.014 * smoothstep(HEM + 0.01, HEM + 0.05, z)
        } else {
            0.0
        }
    };
    let radius = |z: f32| shaft(sk, s, z) - covered(z);
    let low = 0.035_f32.min(top * 0.5);
    let rows = 6;
    let mut last: Option<u32> = None;
    let mut ring = |mesh: &mut Mesh, z: f32, r: f32, shade: f32, sky: u8| {
        let first = mesh.vertices.len() as u32;
        for k in 0..=RING {
            let a = k as f32 / RING as f32 * std::f32::consts::TAU;
            let (sn, cs) = a.sin_cos();
            // Leans forward with the shin in rigid boots.
            let lean = if s.rigid {
                (z - 0.1).max(0.0) * 0.04
            } else {
                0.0
            };
            let (joints, weights) = skin(0.0, z);
            mesh.push(
                Vertex {
                    pos: at(cs * r * 1.28 + 0.004 + lean, sn * r, z),
                    normal: Vec3::Z,
                    uv: Vec2::new(k as f32 / RING as f32, z * 4.0),
                    color: [255; 4],
                    sky,
                    joints,
                    weights,
                }
                .tint(tint(shade)),
            );
        }
        if let Some(p) = last {
            for k in 0..RING as u32 {
                mesh.quad(upper, [p + k, p + k + 1, first + k + 1, first + k]);
            }
        }
        last = Some(first);
    };
    for i in 0..=rows {
        let z = lerp(low, top, i as f32 / rows as f32) + s.heel;
        ring(mesh, z, radius(z), 1.0, 255);
    }
    let top = top + s.heel;
    ring(mesh, top + 0.002, radius(top) - 0.004, 0.8, 200);
    ring(mesh, top - 0.03, radius(top) - 0.008, 0.25, 40);

    // Sole.
    let rubber = m.rubber;
    let n = 40;
    let rim = |i: usize| {
        // Around the outline: out along the left edge, and back on the right.
        let a = i as f32 / n as f32 * 2.0;
        let (t, sign) = if a <= 1.0 { (a, 1.0) } else { (2.0 - a, -1.0) };
        let t = 0.5 - 0.5 * (t * std::f32::consts::PI).cos();
        let t = t.clamp(0.004, 0.996);
        let x = heel
            + t * length
            + if t < 0.02 {
                -s.welt
            } else if t > 0.98 {
                s.welt
            } else {
                0.0
            };
        (x, sign * (outline(t, sign) + s.welt) + bend(t), lift(t))
    };
    let mut rows = Vec::new();
    for level in 0..3 {
        let first = mesh.vertices.len() as u32;
        for i in 0..=n {
            let (x, y, l) = rim(i % n);
            let z = match level {
                0 => l + 0.004,
                _ => -s.sole + if x > reach { l * 0.7 } else { 0.0 },
            };
            let (joints, weights) = skin(x, 0.0);
            let shade = if level == 2 { 0.5 } else { 1.0 };
            let c = s.sole_color.map(|c| (c as f32 * shade) as u8);
            mesh.push(
                Vertex {
                    pos: at(x, y, z),
                    normal: Vec3::NEG_Z,
                    uv: Vec2::new(i as f32 * 0.1, z * 10.0),
                    color: [255; 4],
                    sky: 255,
                    joints,
                    weights,
                }
                .tint(c),
            );
        }
        rows.push(first);
    }
    for i in 0..n as u32 {
        let (a, b) = (rows[0] + i, rows[1] + i);
        mesh.quad(rubber, [a, a + 1, b + 1, b]);
    }
    // Bottom, as strips across the foot.
    for i in 0..n as u32 / 2 {
        let (a, b) = (rows[2] + i, rows[2] + i + 1);
        let (c, d) = (rows[2] + n as u32 - i - 1, rows[2] + n as u32 - i);
        mesh.quad(rubber, [a, b, c, d]);
    }
    mesh.smooth(start);
}
