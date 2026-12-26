//! Hair: a cap on the scalp, and cards, braids, or fuzz that grow from it.
//!
//! Strands grow around the unshaped head, and are then fitted to the shaped
//! one.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_passengers::{Gender, Hair, Headwear};

use crate::appearance::Appearance;
use crate::bones::Bone;
use crate::cage::Coord;
use crate::data::Data;
use crate::fit::{CENTER, Fit, RADII, outward};
use crate::materials::Materials;
use crate::mesh::{Mesh, Vertex, quantize};
use crate::noise::{lerp, noise, smoothstep};

const CROWN: Vec3 = Vec3::new(0.012, 0.0, 0.842);
/// Where ponytails and buns are tied.
const TIE: Vec3 = Vec3::new(-0.056, 0.0, 0.775);

/// Positive where hair grows, in about meters.  `back` moves the hairline
/// back, as men's hairlines do with age.
fn hairline(b: Vec3, back: f32) -> f32 {
    let y = b.y.abs();
    let front = b.z
        - (0.806 + 0.010 * smoothstep(0.015, 0.05, y))
        - back * (0.35 + smoothstep(0.01, 0.045, y));
    let low = lerp(0.688, 0.738, smoothstep(0.015, 0.035, b.x));
    let side = (0.080 - back * 0.3 - b.x + 0.7 * (b.z - 0.77).max(0.0)).min(b.z - low);
    let ear = if y > 0.079 && b.z < 0.748 && b.x > 0.0 {
        -1.0
    } else {
        1.0
    };
    front.max(side).min(ear)
}

#[derive(Clone, Copy)]
struct Growth {
    length: f32,
    /// Spread of the lengths.
    ragged: f32,
    /// Distance kept from the scalp.
    lift: f32,
    /// Pull of gravity against the hair's stiffness, per step.
    drop: f32,
    width: f32,
    /// Strip of the strand texture.
    strip: usize,
    steps: usize,
    comb: Comb,
    count: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Comb {
    /// Down from a part beside the middle.
    Part,
    /// Forward on top, and down at the sides.
    Forward,
    /// Up and back.
    Back,
    /// To the tie behind the head.
    Tied,
    /// Every way.
    Loose,
}

fn growth(style: Hair, r: &mut Pcg32, man: bool) -> Option<Growth> {
    let base = Growth {
        length: 0.05,
        ragged: 0.25,
        lift: 0.010,
        drop: 0.12,
        width: 0.022,
        strip: 0,
        steps: 5,
        comb: Comb::Forward,
        count: 330,
    };
    Some(match style {
        Hair::Bald | Hair::Buzzed | Hair::Coily => return None,
        Hair::Short => Growth {
            length: r.random_range(0.030..0.062),
            lift: r.random_range(0.006..0.014),
            strip: 1,
            steps: 4,
            comb: if r.random_bool(0.35) {
                Comb::Back
            } else if man || r.random_bool(0.5) {
                Comb::Forward
            } else {
                Comb::Part
            },
            ..base
        },
        Hair::Medium => Growth {
            length: r.random_range(0.11..0.17),
            lift: 0.014,
            drop: 0.30,
            width: 0.026,
            strip: if r.random_bool(0.4) { 2 } else { 0 },
            steps: 7,
            comb: Comb::Part,
            ..base
        },
        Hair::Long => Growth {
            length: r.random_range(0.28..0.42),
            lift: 0.015,
            drop: 0.42,
            width: 0.030,
            strip: if r.random_bool(0.4) { 2 } else { 0 },
            steps: 10,
            comb: Comb::Part,
            count: 300,
            ..base
        },
        Hair::Ponytail | Hair::Bun => Growth {
            length: 0.20,
            lift: 0.005,
            drop: 0.0,
            ragged: 0.0,
            width: 0.028,
            steps: 7,
            comb: Comb::Tied,
            count: 210,
            ..base
        },
        Hair::Curly => Growth {
            length: r.random_range(0.09..0.17),
            lift: 0.030,
            drop: 0.20,
            width: 0.040,
            strip: 3,
            steps: 7,
            comb: Comb::Loose,
            count: 360,
            ..base
        },
        Hair::Braids => Growth {
            length: r.random_range(0.24..0.36),
            lift: 0.007,
            drop: 0.40,
            ragged: 0.08,
            width: 0.0042,
            steps: 11,
            comb: Comb::Part,
            count: 62,
            ..base
        },
        Hair::Locs => Growth {
            length: r.random_range(0.14..0.32),
            lift: 0.010,
            drop: 0.38,
            ragged: 0.2,
            width: 0.0056,
            steps: 9,
            comb: Comb::Part,
            count: 66,
            ..base
        },
    })
}

/// Pushes a point of a strand out of the head, neck, and shoulders.
fn clear(p: Vec3, gap: f32) -> Vec3 {
    let mut p = p;
    let q = (p - CENTER) / (RADII + gap);
    let d = q.length();
    if d < 1.0 && p.z > 0.70 {
        p = CENTER + q / d.max(1e-3) * (RADII + gap);
    }
    if p.z < 0.735 {
        // The neck, widening into the shoulders and clothes.
        let k = smoothstep(0.62, 0.54, p.z);
        let half = Vec2::new(lerp(0.058, 0.108, k), lerp(0.060, 0.17, k)) + gap;
        let o = Vec2::new(p.x - 0.022, p.y);
        let d = (o / half).length();
        if d < 1.0 {
            // Forward or back of the shoulders, and not through the arms.
            let o = if k > 0.0 {
                let x = half.x * (1.0 - (o.y / half.y).powi(2)).max(0.0).sqrt();
                Vec2::new(if o.x > 0.03 { x } else { -x }, o.y)
            } else {
                o / d.max(1e-3)
            };
            p.x = o.x + 0.022;
            p.y = o.y;
        }
    }
    p
}

struct Grower<'a> {
    fit: Fit,
    m: &'a Materials,
    /// Length of one side of the part.
    part: f32,
}

impl Grower<'_> {
    fn strand(&self, root: Vec3, g: &Growth, r: &mut Pcg32) -> Vec<Vec3> {
        let n = outward(root);
        let side = if root.y > self.part { 1.0 } else { -1.0 };
        let wild = Vec3::from_array(std::array::from_fn(|_| r.random_range(-1.0..1.0)));
        let low = smoothstep(0.80, 0.755, root.z);
        let flow = match g.comb {
            Comb::Part => {
                Vec3::new(-0.35 + 0.25 * smoothstep(0.08, 0.13, root.x), side, -0.25) + wild * 0.12
            }
            Comb::Forward => {
                let top = Vec3::new(1.0, 0.25 * side, 0.0);
                top.lerp(Vec3::new(-0.15, 0.0, -1.0), low) + wild * 0.30
            }
            Comb::Back => {
                Vec3::new(-1.0, 0.35 * side, 0.1).lerp(Vec3::new(-0.6, 0.0, -0.8), low)
                    + wild * 0.15
            }
            Comb::Tied => TIE - root,
            Comb::Loose => (root - CROWN).normalize_or(n) * 0.5 + wild * 0.9,
        };
        let shorter = if g.comb == Comb::Forward || g.comb == Comb::Back {
            // Sides are cut closer than the top.
            lerp(1.0, 0.45, low)
        } else {
            1.0
        };
        let length = if g.comb == Comb::Tied {
            root.distance(TIE) * 1.12
        } else {
            g.length * shorter * (1.0 - g.ragged * r.random::<f32>())
        };
        let step = length / g.steps as f32;
        let gap = 0.002 + g.lift * r.random_range(0.35..1.0) * shorter;
        let along = |n: Vec3, v: Vec3| (v - n * v.dot(n)).normalize_or(Vec3::NEG_Z);
        let start = if g.comb == Comb::Loose { 1.3 } else { 0.5 };
        let mut dir = (along(n, flow) + n * start).normalize();
        let mut p = root - n * 0.002;
        let mut line = vec![p];
        for k in 0..g.steps {
            let t = (k + 1) as f32 / g.steps as f32;
            p += dir * step;
            p = clear(p, gap * smoothstep(0.0, 0.45, t));
            line.push(p);
            let n = outward(p);
            let want = match g.comb {
                Comb::Tied => along(n, TIE - p),
                Comb::Loose => (dir + wild * 0.2).normalize(),
                _ if p.z > 0.74 => along(n, flow),
                _ => Vec3::NEG_Z,
            };
            dir = (dir.lerp(want, 0.55) - Vec3::Z * g.drop * (0.4 + t)).normalize_or(want);
        }
        line
    }

    fn skin(p: Vec3) -> ([u8; 4], [u8; 4]) {
        // Hair below the neck follows the chest.
        let down = smoothstep(0.68, 0.56, p.z);
        (
            [Bone::Head as u8, Bone::Neck1 as u8, Bone::Chest as u8, 0],
            quantize([1.0 - down, down * (1.0 - down), down * down, 0.0]),
        )
    }

    fn vertex(&self, p: Vec3, normal: Vec3, uv: Vec2, shade: f32) -> Vertex {
        let (joints, weights) = Self::skin(p);
        Vertex {
            pos: self.fit.apply(p),
            normal,
            uv,
            color: [255; 4],
            sky: (255.0 * shade.clamp(0.3, 1.0)) as u8,
            joints,
            weights,
        }
        .tint([(shade.clamp(0.0, 1.0) * 255.0) as u8; 3])
    }

    /// A ribbon of strands along `line`.
    fn card(&self, mesh: &mut Mesh, line: &[Vec3], g: &Growth, r: &mut Pcg32) {
        let u0 = g.strip as f32 * 0.25 + 0.012;
        let span = 0.226;
        let part = r.random_range(0.45..1.0);
        let u0 = u0 + span * (1.0 - part) * r.random::<f32>();
        let tone = r.random_range(0.72..1.0);
        let last = line.len() - 1;
        let mut before = None;
        for (k, &p) in line.iter().enumerate() {
            let t = k as f32 / last as f32;
            let along = line[(k + 1).min(last)] - line[k.saturating_sub(1)];
            let out = if p.z > 0.70 {
                outward(p)
            } else {
                Vec3::new(p.x - 0.02, p.y, 0.0).normalize_or(Vec3::NEG_X)
            };
            let across = along.cross(out).normalize_or(Vec3::Y);
            let w = g.width * part * lerp(1.0, 0.75, t * t);
            let normal = (out + along.normalize_or(Vec3::Z) * 0.1).normalize();
            let shade = tone * lerp(0.55, 1.0, smoothstep(0.0, 0.4, t));
            let ids = [-0.5, 0.0, 0.5].map(|s| {
                // Ribbons curve around the head.
                let q = p + across * w * s - out * w * w * 2.2 * (s * s * 4.0);
                let n = (normal + across * s * 0.7).normalize();
                let uv = Vec2::new(u0 + span * part * (s + 0.5), 0.01 + t * 0.98);
                mesh.push(self.vertex(q, n, uv, shade))
            });
            if let Some(b) = before {
                let b: [u32; 3] = b;
                for i in 0..2 {
                    mesh.quad(self.m.faces().strands, [b[i + 1], b[i], ids[i], ids[i + 1]]);
                }
            }
            before = Some(ids);
        }
    }

    /// A braid or a loc along `line`.
    fn rope(&self, mesh: &mut Mesh, line: &[Vec3], radius: f32, braided: bool) {
        const SIDES: u32 = 5;
        let last = line.len() - 1;
        let rows = if braided { last * 2 } else { last };
        let mut before = None;
        for k in 0..=rows {
            let at = k as f32 / rows as f32 * last as f32;
            let i = (at as usize).min(last - 1);
            let p = line[i].lerp(line[i + 1], at - i as f32);
            let along = (line[i + 1] - line[i]).normalize_or(Vec3::NEG_Z);
            let a = along.any_orthonormal_vector();
            let b = along.cross(a);
            let swell = if braided {
                1.0 + 0.22 * if k % 2 == 0 { 1.0 } else { -1.0 }
            } else {
                1.0 + 0.18 * noise(p * 140.0, 4)
            };
            let taper = if k == rows { 0.45 } else { 1.0 };
            let first = mesh.vertices.len() as u32;
            for s in 0..=SIDES {
                let (sn, cs) = (s as f32 / SIDES as f32 * TAU).sin_cos();
                let n = a * cs + b * sn;
                let uv = Vec2::new(s as f32 / SIDES as f32, at * 0.9);
                let shade = lerp(0.6, 0.95, smoothstep(0.0, 2.0, at));
                mesh.push(self.vertex(p + n * radius * swell * taper, n, uv, shade));
            }
            if let Some(b) = before {
                for s in 0..SIDES {
                    let b: u32 = b;
                    mesh.quad(self.m.hair, [b + s, b + s + 1, first + s + 1, first + s]);
                }
            }
            before = Some(first);
        }
    }

    fn ball(&self, mesh: &mut Mesh, center: Vec3, radius: f32) {
        let (rows, sides) = (8u32, 14u32);
        let first = mesh.vertices.len() as u32;
        for i in 0..=rows {
            let (sp, cp) = (i as f32 / rows as f32 * PI).sin_cos();
            for k in 0..=sides {
                let a = k as f32 / sides as f32 * TAU;
                let n = Vec3::new(-cp, sp * a.cos(), sp * a.sin());
                // A coil wound around the tie.
                let coil = 1.0 + 0.07 * (a + cp * 7.0).sin();
                let uv = Vec2::new(0.012 + 0.226 * (cp * 0.5 + 0.5), a / TAU * 2.0);
                let p = center + n * Vec3::new(0.72, 1.0, 1.0) * radius * coil;
                mesh.push(self.vertex(p, n, uv, 0.72 + 0.28 * (a + cp * 7.0).sin().abs()));
            }
        }
        for i in 0..rows {
            for k in 0..sides {
                let q = first + i * (sides + 1) + k;
                mesh.quad(self.m.hair, [q, q + sides + 1, q + sides + 2, q + 1]);
            }
        }
    }
}

/// Room for a hat: strands above it are pressed flat.
fn hatted(h: Headwear) -> bool {
    !matches!(h, Headwear::None)
}

pub(crate) fn hidden(h: Headwear) -> bool {
    matches!(h, Headwear::Hijab | Headwear::Turban | Headwear::Headwrap)
}

/// Builds the hair for one level of detail: 0 is the nearest.
pub(crate) fn build(
    data: &Data,
    coords: &[Coord],
    points: &[Vec3],
    m: &Materials,
    a: &Appearance,
    level: usize,
) -> Mesh {
    let mut mesh = Mesh::default();
    let style = a.look.hair;
    if hidden(a.look.headwear) {
        return mesh;
    }
    let part = data.part("head");
    let used: Vec<usize> = {
        let mut v: Vec<usize> = part.vertex.iter().map(|&v| v as usize).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let skull: Vec<usize> = used
        .iter()
        .copied()
        .filter(|&i| coords[i].base.z > 0.715 && hairline(coords[i].base, 0.0) > -0.02)
        .collect();
    let mut r = Pcg32::seed_from_u64(a.look.seed ^ 0x4a12);
    let man = a.gender == Gender::Man;
    let age = f32::from(a.age);
    let back = if man {
        0.022 * smoothstep(25.0, 70.0, age) * r.random_range(0.0..1.0)
    } else {
        0.0
    };
    let hat = hatted(a.look.headwear);
    let normal = crate::head::normals(part, points, data.vertices);
    let grower = Grower {
        fit: Fit::new(skull.iter().map(|&i| (coords[i].base, points[i])).collect()),
        m,
        part: if r.random_bool(0.5) { 0.018 } else { -0.018 },
    };
    let bald_top = style == Hair::Bald && age > 35.0;
    let keeps = |b: Vec3| {
        let k = hairline(b, back);
        if bald_top {
            // What is left around the sides and the back.
            k.min(0.782 - b.z - 0.15 * (b.x + 0.02).max(0.0))
                .min(0.085 - b.x)
        } else {
            k
        }
    };
    if style == Hair::Bald && !bald_top {
        return mesh;
    }

    // Layers over the scalp: `(height, material, shade)`.
    let puff = |b: Vec3| {
        let top = smoothstep(0.74, 0.84, b.z);
        let full = match style {
            Hair::Coily => lerp(0.018, 0.045, top) * (1.0 + 0.10 * noise(b * 38.0, 3)),
            Hair::Buzzed | Hair::Bald => 0.0035,
            Hair::Braids | Hair::Locs => 0.0035,
            _ => 0.005,
        };
        let full = if hat { full.min(0.004) } else { full };
        full * smoothstep(-0.004, 0.018, keeps(b)).max(0.15)
    };
    let layers: Vec<(f32, rtd_render::MaterialId, f32)> = match (style, level) {
        (Hair::Coily, 0) => vec![
            (0.25, m.hair, 0.45),
            (0.78, m.faces().shells[0], 0.62),
            (0.87, m.faces().shells[1], 0.76),
            (0.95, m.faces().shells[2], 0.88),
            (1.04, m.faces().shells[3], 1.0),
        ],
        (Hair::Coily, _) => vec![(0.92, m.hair, 0.85)],
        (Hair::Buzzed | Hair::Bald, 0) => vec![
            (0.15, m.faces().shells[0], 0.8),
            (0.55, m.faces().shells[1], 0.9),
            (0.95, m.faces().shells[2], 1.0),
        ],
        (_, 0) => vec![
            (0.3, m.faces().shells[0], 0.5),
            (0.8, m.faces().strands, 0.62),
        ],
        _ => vec![(1.0, m.hair, 0.8)],
    };
    let bulk = if level == 0 || style == Hair::Coily {
        0.0
    } else {
        // Without cards, the cap carries the style's volume.
        growth(style, &mut r.clone(), man).map_or(0.0, |g| g.lift * 0.75)
    };
    for (height, material, shade) in layers {
        // Strands start behind the stubble at the hairline.
        let line = if material == m.faces().strands {
            0.006
        } else {
            0.0
        };
        let place = |mesh: &mut Mesh, a: usize, b: usize, t: f32| {
            let base = coords[a].base.lerp(coords[b].base, t);
            let normal = normal[a].lerp(normal[b], t).normalize_or(Vec3::Z);
            let d = outward(base);
            let polar = base.distance(CROWN) / 0.30;
            let around = (base.y).atan2(base.x - CROWN.x) / TAU + 0.5;
            let uv = if material == m.faces().strands {
                let k = (around * 14.0).rem_euclid(2.0);
                let k = if k > 1.0 { 2.0 - k } else { k };
                Vec2::new(0.015 + 0.22 * k, polar.clamp(0.10, 0.98))
            } else {
                Vec2::new(d.x + d.y, d.z - d.y * 0.5) * 2.6
            };
            let k = keeps(base);
            let lift = 0.0006 + height * puff(base) + bulk * smoothstep(0.0, 0.03, k);
            let near = if t < 0.5 { a } else { b };
            mesh.push(
                Vertex {
                    pos: points[a].lerp(points[b], t) + normal * lift,
                    normal,
                    uv,
                    color: [255; 4],
                    sky: (shade * 255.0) as u8,
                    joints: data.joints[near],
                    weights: data.weights[near],
                }
                .tint([(shade * 255.0) as u8; 3]),
            )
        };
        let mut made = rustc_hash::FxHashMap::<(usize, usize), u32>::default();
        for q in &part.quads {
            let v = q.map(|c| part.vertex[c as usize] as usize);
            for t in [[v[0], v[1], v[2]], [v[0], v[2], v[3]]] {
                let f = t.map(|i| keeps(coords[i].base) - line);
                // The part of the triangle inside the hairline.
                let mut ring = Vec::with_capacity(4);
                for k in 0..3 {
                    let n = (k + 1) % 3;
                    if f[k] > 0.0 {
                        ring.push((t[k], t[k], 0.0));
                    }
                    if (f[k] > 0.0) != (f[n] > 0.0) {
                        let (a, b, fa, fb) = if t[k] < t[n] {
                            (t[k], t[n], f[k], f[n])
                        } else {
                            (t[n], t[k], f[n], f[k])
                        };
                        ring.push((a, b, fa / (fa - fb)));
                    }
                }
                let ids: Vec<u32> = ring
                    .into_iter()
                    .map(|(a, b, t)| {
                        *made
                            .entry((a, b))
                            .or_insert_with(|| place(&mut mesh, a, b, t))
                    })
                    .collect();
                for k in 2..ids.len() {
                    mesh.triangles(material, [ids[0], ids[k - 1], ids[k]]);
                }
            }
        }
    }

    // Roots, spread evenly over the scalp.
    let Some(mut g) = growth(style, &mut r, man) else {
        return mesh;
    };
    let ropes = matches!(style, Hair::Braids | Hair::Locs);
    let long = g.length > 0.2 && !ropes;
    if level == 1 {
        g.count /= if ropes { 2 } else { 5 };
        g.width *= if ropes { 1.7 } else { 2.0 };
        g.steps = g.steps.min(5);
    } else if level == 2 {
        if !long && !ropes {
            return mesh;
        }
        g.count = 14;
        g.width = 0.07;
        g.steps = 3;
        g.strip = 0;
    }
    if man && g.comb == Comb::Part && age > 40.0 {
        g.length *= 0.7;
    }
    let mut roots: Vec<Vec3> = Vec::new();
    let mut tries = 0;
    let spacing = (0.052 / g.count as f32).sqrt() * 0.62;
    while roots.len() < g.count && tries < 14_000 {
        tries += 1;
        let v = Vec3::from_array(std::array::from_fn(|_| r.random_range(-1.0..1.0)));
        if v.length_squared() > 1.0 {
            continue;
        }
        let p = CENTER + v.normalize_or(Vec3::Z) * RADII;
        let k = hairline(p, back);
        // More along the hairline, to hide the cap's edge.
        let near = if k < 0.012 { 0.6 } else { 1.0 };
        if k < 0.001
            || hat && p.z > 0.765 - 0.10 * (p.x - 0.05)
            || roots.iter().any(|q| q.distance(p) < spacing * near)
        {
            continue;
        }
        roots.push(p);
    }
    for root in roots {
        let line = grower.strand(root, &g, &mut r);
        if ropes && level < 2 {
            grower.rope(&mut mesh, &line, g.width, style == Hair::Braids);
        } else {
            grower.card(&mut mesh, &line, &g, &mut r);
        }
    }
    match style {
        Hair::Ponytail => {
            let length = r.random_range(0.16..0.32);
            let tail = Growth {
                length,
                ragged: 0.35,
                lift: 0.012,
                drop: 0.5,
                width: 0.026,
                steps: 7,
                count: if level == 0 { 34 } else { 9 },
                ..g
            };
            for _ in 0..tail.count {
                let mut dir =
                    Vec3::new(-1.0, r.random_range(-0.45..0.45), r.random_range(0.0..0.7));
                let mut p = TIE + Vec3::new(-0.004, r.random_range(-0.006..0.006), 0.0);
                let mut line = vec![p];
                let step = length * r.random_range(0.75..1.0) / tail.steps as f32;
                for _ in 0..tail.steps {
                    dir = (dir.normalize() - Vec3::Z * tail.drop).normalize();
                    p = clear(p + dir * step, 0.004);
                    line.push(p);
                }
                grower.card(&mut mesh, &line, &tail, &mut r);
            }
        }
        Hair::Bun => grower.ball(
            &mut mesh,
            TIE + Vec3::new(-0.018, 0.0, 0.012),
            r.random_range(0.026..0.036),
        ),
        _ => {}
    }
    mesh
}
