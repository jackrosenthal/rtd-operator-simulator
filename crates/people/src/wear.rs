//! What people wear on their heads and faces.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_passengers::{Gender, Headwear};
use rtd_render::MaterialId;

use crate::appearance::Appearance;
use crate::bones::Bone;
use crate::cage::Coord;
use crate::data::Data;
use crate::fit::{CENTER, Fit, RADII};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::{Mesh, Vertex, quantize};
use crate::noise::{bump, lerp, noise, smoothstep};

/// Point `gap` outside the skull, at azimuth `a` from the front toward the
/// left, and elevation `e`.
fn skull(a: f32, e: f32, gap: f32) -> Vec3 {
    let d = Vec3::new(a.cos() * e.cos(), a.sin() * e.cos(), e.sin());
    CENTER + d * (RADII + gap)
}

fn follow(p: Vec3) -> ([u8; 4], [u8; 4]) {
    let down = smoothstep(0.66, 0.54, p.z);
    (
        [Bone::Head as u8, Bone::Neck1 as u8, Bone::Chest as u8, 0],
        quantize([1.0 - down, down * (1.0 - down) * 1.4, down * down, 0.0]),
    )
}

struct Maker<'a> {
    mesh: &'a mut Mesh,
    fit: Fit,
}

impl Maker<'_> {
    /// A surface of `rows` from top to bottom around the vertical axis, or
    /// part of one, facing out.
    fn loft(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        (rows, cols): (u32, u32),
        point: impl Fn(f32, f32) -> Vec3,
    ) {
        let start = self.mesh.vertices.len();
        for i in 0..=rows {
            for k in 0..=cols {
                let (u, v) = (k as f32 / cols as f32, i as f32 / rows as f32);
                let p = point(u, v);
                let (joints, weights) = follow(p);
                self.mesh.push(
                    Vertex {
                        pos: self.fit.apply(p),
                        normal: Vec3::Z,
                        uv: Vec2::new(u * 1.3, v * rows as f32 * 0.03),
                        color: [255; 4],
                        sky: 255,
                        joints,
                        weights,
                    }
                    .tint(tint),
                );
            }
        }
        for i in 0..rows {
            for k in 0..cols {
                let q = start as u32 + i * (cols + 1) + k;
                self.mesh
                    .quad(material, [q, q + cols + 1, q + cols + 2, q + 1]);
            }
        }
        self.mesh.smooth(start);
    }

    /// A rod through `line`.
    fn rod(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        line: &[Vec3],
        radius: f32,
        close: bool,
    ) {
        const SIDES: u32 = 6;
        let start = self.mesh.vertices.len();
        let n = line.len();
        let rows = if close { n + 1 } else { n };
        for i in 0..rows {
            let p = line[i % n];
            let (before, after) = if close {
                (line[(i + n - 1) % n], line[(i + 1) % n])
            } else {
                (line[i.saturating_sub(1)], line[(i + 1).min(n - 1)])
            };
            let along = (after - before).normalize_or(Vec3::X);
            let a = along.cross(Vec3::Z).normalize_or(Vec3::Y);
            let b = a.cross(along);
            let (joints, weights) = follow(p);
            let center = self.fit.apply(p);
            for k in 0..=SIDES {
                let (s, c) = (k as f32 / SIDES as f32 * TAU).sin_cos();
                let normal = a * c + b * s;
                self.mesh.push(
                    Vertex {
                        pos: center + normal * radius,
                        normal,
                        uv: Vec2::new(k as f32 / SIDES as f32 * 0.05, i as f32 * 0.02),
                        color: [255; 4],
                        sky: 255,
                        joints,
                        weights,
                    }
                    .tint(tint),
                );
            }
        }
        for i in 0..rows as u32 - 1 {
            for k in 0..SIDES {
                let q = start as u32 + i * (SIDES + 1) + k;
                self.mesh
                    .quad(material, [q + SIDES + 1, q, q + 1, q + SIDES + 2]);
            }
        }
    }
}

/// Elevation of a hat's rim, lower behind.
fn rim(a: f32, front: f32, side: f32, back: f32) -> f32 {
    let c = a.cos();
    side + if c > 0.0 {
        (front - side) * c.powf(1.4)
    } else {
        (back - side) * (-c).powf(1.4)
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
    let part = data.part("head");
    let mut used: Vec<usize> = part.vertex.iter().map(|&v| v as usize).collect();
    used.sort_unstable();
    used.dedup();
    let pairs = used
        .iter()
        // The mouth's inside would pull masks and scarves in.
        .filter(|&&i| data.lips[i] == 0 && coords[i].base.z > 0.58)
        .map(|&i| (coords[i].base, points[i]))
        .collect();
    let mut w = Maker {
        mesh,
        fit: Fit::new(pairs),
    };
    let mut r = Pcg32::seed_from_u64(a.look.seed ^ 0x3a7);
    let full = [255; 3];
    let hat = |f: Fabric| m.cloth(slot::ACCENT, f);
    match a.look.headwear {
        Headwear::None => {}
        Headwear::Beanie => {
            let slouch = r.random_range(0.0..0.028);
            let edge = move |a: f32| rim(a, 0.30, -0.02, -0.38);
            let dome = move |u: f32, v: f32| {
                let a = u * TAU;
                let e = lerp(PI / 2.0, edge(a), v);
                let p = skull(a, e, 0.0085 + 0.004 * smoothstep(0.0, 0.5, v));
                let s = slouch * smoothstep(0.55, 0.0, v);
                p + Vec3::new(-s * 0.7, 0.0, s)
            };
            w.loft(hat(Fabric::Knit), full, (12, 28), dome);
            if r.random_bool(0.8) {
                // The cuff, folded up over the rim.
                w.loft(hat(Fabric::Knit), [228; 3], (5, 28), move |u, v| {
                    let a = u * TAU;
                    let gap =
                        [0.0125, 0.0165, 0.0165, 0.0165, 0.013, 0.006][(v * 5.0).round() as usize];
                    let up = [0.62, 0.55, 0.30, 0.06, -0.03, 0.0][(v * 5.0).round() as usize];
                    skull(a, edge(a) + up, gap)
                });
            }
            if r.random_bool(0.2) {
                let top = skull(0.0, PI / 2.0, 0.012 + slouch) - Vec3::X * slouch * 0.7;
                w.loft(hat(Fabric::Fleece), full, (7, 12), move |u, v| {
                    let (s, c) = (v * PI).sin_cos();
                    let a = u * TAU;
                    top + Vec3::new(s * a.cos(), s * a.sin(), c + 0.8)
                        * (0.024 + 0.003 * noise(Vec3::new(u * 9.0, v * 7.0, 0.0), 8))
                });
            }
        }
        Headwear::Cap => {
            let edge = |a: f32| rim(a, 0.36, 0.06, -0.16);
            w.loft(hat(Fabric::Wool), full, (12, 28), move |u, v| {
                let a = u * TAU;
                let front = bump(a.cos(), 1.0, 0.5) * smoothstep(0.0, 0.5, v);
                skull(a, lerp(PI / 2.0, edge(a), v), 0.008 + 0.008 * front)
            });
            w.loft(hat(Fabric::Wool), [215; 3], (2, 28), move |u, v| {
                let a = u * TAU;
                skull(a, edge(a), 0.008 - 0.004 * v) - Vec3::Z * 0.001
            });
            // The bill, over and under.
            let backward = r.random_bool(0.07);
            let bend = r.random_range(0.010..0.024);
            let bill = move |s: f32, t: f32, up: f32| {
                let a = s * 1.12;
                let at = skull(a, edge(a) + 0.02, 0.009);
                let reach = 0.074 * (1.0 - s.powi(4)).max(0.0).powf(0.6);
                let p = at
                    + Vec3::new(1.0, s * 0.18, -0.10).normalize() * reach * t
                    + Vec3::Z * (up - bend * s * s * (0.3 + 0.7 * t) + 0.004 * t * (1.0 - t));
                if backward {
                    Vec3::new(2.0 * CENTER.x - p.x, -p.y, p.z - 0.018)
                } else {
                    p
                }
            };
            w.loft(hat(Fabric::Wool), [235; 3], (4, 14), move |u, v| {
                bill(u * 2.0 - 1.0, v, 0.0015)
            });
            w.loft(hat(Fabric::Wool), [130; 3], (4, 14), move |u, v| {
                bill(1.0 - u * 2.0, v, -0.0015)
            });
        }
        Headwear::SunHat | Headwear::CowboyHat => {
            let west = a.look.headwear == Headwear::CowboyHat;
            let (tall, wide) = if west { (0.112, 0.082) } else { (0.082, 0.078) };
            let level = 0.796;
            let shape = move |a: f32, t: f32| {
                // From the middle of the crown, down the side, and out.
                let base = CENTER.with_z(level)
                    + Vec3::new(a.cos(), a.sin(), 0.0) * Vec3::new(0.106, 0.087, 0.0);
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                if t < 0.35 {
                    let k = t / 0.35;
                    let crease = if west {
                        0.026 * bump(a.sin() * k, 0.0, 0.30) - 0.010
                    } else {
                        -0.008 * k * k
                    };
                    let r = if west { 0.78 } else { 0.84 } * k;
                    CENTER.with_z(level + tall - crease) + (base - CENTER.with_z(level)) * r
                } else if t < 0.62 {
                    let k = (t - 0.35) / 0.27;
                    let r = lerp(if west { 0.80 } else { 0.86 }, 1.0, k);
                    CENTER.with_z(level + tall * (1.0 - k)) + (base - CENTER.with_z(level)) * r
                } else {
                    let k = (t - 0.62) / 0.38;
                    let lift = if west {
                        0.052 * a.sin().powi(2) * k * k - 0.014 * a.cos().powi(2) * k
                    } else {
                        -0.016 * k + 0.006 * (a * 3.0).sin() * k
                    };
                    base + out * wide * k + Vec3::Z * (lift + 0.001)
                }
            };
            let cloth = if west { Fabric::Wool } else { Fabric::Jersey };
            w.loft(hat(cloth), full, (16, 36), move |u, v| shape(u * TAU, v));
            w.loft(hat(cloth), [150; 3], (5, 36), move |u, v| {
                shape((1.0 - u) * TAU, 0.62 + 0.38 * v) - Vec3::Z * 0.0025
            });
            w.loft(
                m.cloth(slot::SHOES, Fabric::Leather),
                [200; 3],
                (2, 36),
                move |u, v| {
                    let p = shape(u * TAU, 0.50 + 0.11 * v);
                    p + Vec3::new((u * TAU).cos(), (u * TAU).sin(), 0.0) * 0.002
                },
            );
        }
        Headwear::HardHat => {
            let color = *[
                [238, 238, 232],
                [250, 200, 40],
                [240, 110, 30],
                [40, 96, 170],
            ]
            .get(r.random_range(0..4usize))
            .unwrap();
            w.loft(m.plastic, color, (14, 40), move |u, v| {
                let a = u * TAU;
                let t = (v / 0.82).min(1.0);
                let ridge = 0.004 * bump(a.sin() * t, 0.0, 0.12) * smoothstep(1.0, 0.7, t);
                let p = skull(
                    a,
                    lerp(PI / 2.0, rim(a, 0.34, 0.16, 0.06), t),
                    0.026 + ridge,
                );
                let k = ((v - 0.82) / 0.18).max(0.0);
                let out = 0.010 + 0.034 * smoothstep(0.2, 0.9, a.cos());
                p + Vec3::new(a.cos(), a.sin(), -0.30) * out * k
            });
            w.loft(m.rubber, [60; 3], (1, 40), move |u, v| {
                let a = (1.0 - u) * TAU;
                skull(a, rim(a, 0.30, 0.12, 0.02), 0.012 + 0.024 * v)
            });
        }
        Headwear::BikeHelmet => {
            let color = *[
                [232, 234, 236],
                [36, 38, 42],
                [196, 40, 34],
                [40, 104, 168],
                [190, 220, 50],
            ]
            .get(r.random_range(0..5usize))
            .unwrap();
            let edge = |a: f32| rim(a, 0.40, 0.22, 0.02);
            let shell = move |a: f32, t: f32, gap: f32| {
                let p = skull(a, lerp(PI / 2.0, edge(a), t), gap);
                p - Vec3::X * 0.016 * smoothstep(0.2, -1.0, a.cos()) * t
            };
            w.loft(m.plastic, color, (12, 44), move |u, v| {
                let a = u * TAU;
                shell(a, v, 0.028 - 0.016 * smoothstep(0.86, 1.0, v))
            });
            // Vents, as dark ovals along the head.
            for (row, y) in [-0.62, -0.32, 0.0, 0.32, 0.62f32].into_iter().enumerate() {
                for k in 0..4 {
                    let at = -0.62 + 0.40 * k as f32 + 0.1 * (row % 2) as f32;
                    w.loft(m.rubber, [26; 3], (2, 8), move |u, v| {
                        let b = u * TAU;
                        let q = Vec2::new(at + 0.13 * v * b.cos(), y + 0.055 * v * b.sin());
                        let up = (1.0 - q.length_squared()).max(0.05).sqrt();
                        CENTER + Vec3::new(q.x, q.y, up) * (RADII + 0.0288) - Vec3::X * 0.004
                    });
                }
            }
            strap(&mut w, m);
        }
        Headwear::Hijab => hijab(&mut w, m, &mut r),
        Headwear::Turban | Headwear::Headwrap => {
            let turban = a.look.headwear == Headwear::Turban;
            let edge = move |a: f32| rim(a, 0.40, if turban { -0.12 } else { 0.0 }, -0.42);
            let bulk = if turban { 0.040 } else { 0.022 };
            w.loft(hat(Fabric::Jersey), full, (22, 44), move |u, v| {
                let a = u * TAU;
                let e = lerp(PI / 2.0, edge(a), v);
                // Bands cross at the front.
                let slant =
                    v * 7.0 - 2.4 * a.sin().abs() * smoothstep(-0.4, 1.0, a.cos()) - 0.4 * a.sin();
                let band = (slant * PI).sin().abs().powf(0.6);
                let body = (v * PI * 0.92).sin().max(0.0).powf(0.6);
                skull(a, e, 0.006 + bulk * body * (0.80 + 0.22 * band))
                    + Vec3::Z * bulk * 0.35 * smoothstep(0.4, 0.0, v)
            });
            if !turban {
                let knot = skull(0.35, 0.85, 0.030);
                w.loft(hat(Fabric::Jersey), [235; 3], (8, 14), move |u, v| {
                    let (s, c) = (v * PI).sin_cos();
                    let a = u * TAU;
                    let wrap = 1.0 + 0.08 * (a * 2.0 + v * 9.0).sin();
                    knot + Vec3::new(s * a.cos(), s * a.sin(), c * 0.8) * 0.034 * wrap
                });
            }
        }
    }
    if a.look.glasses {
        glasses(&mut w, m, a, &mut r);
    }
    if a.look.face_mask {
        mask(&mut w, m, data, coords, points, &mut r);
    }
    if a.look.headphones && a.look.headwear == Headwear::None {
        headphones(&mut w, m, &mut r);
    }
}

fn strap(w: &mut Maker, m: &Materials) {
    let line: Vec<Vec3> = (0..=14)
        .map(|k| {
            let a = k as f32 / 14.0 * PI;
            // From one temple, under the chin, to the other.
            Vec3::new(
                lerp(0.066, 0.088, a.sin()),
                0.083 * a.cos() * lerp(1.0, 0.86, a.sin()),
                0.770 - 0.146 * a.sin().powf(0.55),
            )
        })
        .collect();
    w.rod(m.rubber, [40; 3], &line, 0.0032, false);
}

/// A scarf over the hair, ears, and neck, draped over the shoulders.
fn hijab(w: &mut Maker, m: &Materials, r: &mut Pcg32) {
    let cloth = m.cloth(slot::ACCENT, Fabric::Jersey);
    let seed = r.random_range(0..999u32);
    let o = Vec3::new(0.045, 0.0, 0.728);
    // Distance from `o` to the outside of the skull, the jaw, and the neck.
    let hull = move |d: Vec3| {
        let exit = |c: Vec3, r: Vec3| {
            let (p, q) = ((o - c) / r, d / r);
            let (a, b, k) = (q.dot(q), p.dot(q), p.dot(p) - 1.0);
            let s = b * b - a * k;
            if s < 0.0 { 0.0 } else { (-b + s.sqrt()) / a }
        };
        exit(CENTER, RADII + Vec3::new(0.003, 0.009, 0.008))
            .max(exit(
                Vec3::new(0.078, 0.0, 0.672),
                Vec3::new(0.082, 0.066, 0.056),
            ))
            .max(exit(
                Vec3::new(0.026, 0.0, 0.640),
                Vec3::new(0.068, 0.070, 0.10),
            ))
    };
    // Around the face, from the opening to the back of the head.
    w.loft(cloth, [255; 3], (18, 48), move |u, v| {
        let t = u * TAU;
        // The opening is an oval about the face's axis.
        let up = t.cos();
        let open = lerp(0.92, 0.80, up * 0.5 + 0.5) - 0.17 * t.sin().powi(2);
        let phi = lerp(open, PI * 0.985, v.powf(0.9));
        let d = Vec3::new(phi.cos(), phi.sin() * t.sin(), phi.sin() * up);
        let fold = noise(Vec3::new(t.sin() * 3.0, t.cos() * 3.0, v * 9.0), seed);
        let lip = 0.004 * bump(v, 0.03, 0.03);
        o + d * (hull(d) + 0.006 + lip + 0.0035 * fold * smoothstep(0.0, 0.2, v))
    });
    // Over the neck and shoulders, with one end across the chest.
    w.loft(cloth, [244; 3], (16, 56), move |u, v| {
        let a = u * TAU;
        let front = a.cos().max(0.0);
        let z = 0.652 - v * lerp(0.115, 0.185, front) - 0.02 * v * (a + 0.6).sin();
        let k = smoothstep(0.0, 0.62, v);
        let half = Vec2::new(
            lerp(0.074, 0.115, k) + 0.030 * front * k,
            lerp(0.074, 0.178, smoothstep(0.15, 1.0, v)),
        );
        let fold = noise(
            Vec3::new(a.cos() * 4.0, a.sin() * 4.0, z * 14.0 + a.sin() * 2.0),
            seed,
        );
        let wave = 1.0 + 0.07 * fold * k;
        Vec3::new(0.026 + half.x * a.cos() * wave, half.y * a.sin() * wave, z)
    });
}

fn glasses(w: &mut Maker, m: &Materials, a: &Appearance, r: &mut Pcg32) {
    let sun = r.random_bool(0.12);
    let metal = r.random_bool(0.35);
    let (material, tint, radius) = if metal {
        (
            m.metal,
            *[[190, 160, 100], [170, 172, 176], [60, 60, 64]]
                .get(r.random_range(0..3usize))
                .unwrap(),
            0.0009,
        )
    } else {
        (
            m.plastic,
            *[[22, 22, 24], [70, 42, 24], [40, 48, 70], [96, 30, 36]]
                .get(r.random_range(0..4usize))
                .unwrap(),
            0.0017,
        )
    };
    let round = r.random_range(2.0..4.2);
    let half = Vec2::new(
        r.random_range(0.0225..0.0265),
        r.random_range(0.0155..0.0215),
    ) * if a.gender == Gender::Woman { 0.97 } else { 1.0 };
    let bow = |y: f32| 0.1525 - 3.6 * y * y;
    for s in [1.0, -1.0f32] {
        let center = Vec2::new(0.0322 * s, 0.7262);
        let ring: Vec<Vec3> = (0..20)
            .map(|k| {
                let (sn, cs) = (k as f32 / 20.0 * TAU).sin_cos();
                let e = |x: f32| x.signum() * x.abs().powf(2.0 / round);
                let y = center.x + half.x * e(cs);
                let z = center.y + half.y * e(sn);
                Vec3::new(bow(y) - 0.004 * e(sn) * -1.0, y, z)
            })
            .collect();
        w.rod(material, tint, &ring, radius, true);
        // The lens, which catches the light.
        let start = w.mesh.vertices.len() as u32;
        let push = |w: &mut Maker, p: Vec3| {
            let v = Vertex::on(
                Bone::Head,
                w.fit.apply(p),
                Vec3::new(1.0, 0.35 * p.y / 0.03, 0.08).normalize(),
                Vec2::ZERO,
            );
            w.mesh.push(v)
        };
        push(w, Vec3::new(bow(center.x) + 0.0012, center.x, center.y));
        for p in &ring {
            push(w, *p);
        }
        let lens = if sun { m.shade } else { m.glass };
        for k in 0..20 {
            let (p, q) = (start + 1 + k, start + 1 + (k + 1) % 20);
            // Seen from the front, +y lies to the right.
            let t = if s > 0.0 {
                [start, p, q]
            } else {
                [start, p, q]
            };
            w.mesh.triangles(lens, t);
        }
        // Temples, over the ear.
        let y = 0.0322 + half.x;
        let arm = [
            Vec3::new(bow(y) - 0.001, y * s, 0.7335),
            Vec3::new(bow(y) - 0.008, (y + 0.006) * s, 0.7355),
            Vec3::new(0.105, 0.0745 * s, 0.7385),
            Vec3::new(0.065, 0.0825 * s, 0.7420),
            Vec3::new(0.034, 0.0835 * s, 0.7440),
            Vec3::new(0.018, 0.0790 * s, 0.7290),
        ];
        w.rod(material, tint, &arm, radius * 1.1, false);
    }
    let inner = 0.0322 - half.x;
    let bridge = [-1.0, -0.5, 0.0, 0.5, 1.0f32].map(|k| {
        Vec3::new(
            bow(0.0) + 0.0015,
            inner * k,
            0.7315 + 0.0030 * (1.0 - k * k),
        )
    });
    w.rod(material, tint, &bridge, radius, false);
}

fn mask(
    w: &mut Maker,
    m: &Materials,
    data: &Data,
    coords: &[Coord],
    points: &[Vec3],
    r: &mut Pcg32,
) {
    let _ = (data, coords, points);
    let tint = *[[170, 200, 222], [236, 238, 238], [40, 42, 46]]
        .get(r.random_range(0..3usize))
        .unwrap();
    w.loft(m.paper, tint, (8, 16), |u, v| {
        // From ear to ear, and from the nose to below the chin.
        let s = 1.0 - 2.0 * u;
        let y = 0.066 * s;
        let top = 0.7035 - 0.008 * s * s;
        let bottom = 0.6305 + 0.030 * s * s;
        let z = lerp(top, bottom, v);
        let nose = 0.176 * bump(z, 0.692, 0.045) + 0.168 * (1.0 - bump(z, 0.692, 0.045));
        let round = 7.5 * y * y + 60.0 * y.powi(4);
        let pleat = 0.0011 * (v * 3.0 * TAU).sin();
        Vec3::new(nose - round - 0.022 * smoothstep(0.7, 1.0, v) + pleat, y, z)
    });
    for s in [1.0, -1.0f32] {
        for z in [0.694, 0.664] {
            let line = [
                Vec3::new(0.122, 0.0645 * s, z),
                Vec3::new(0.085, 0.0775 * s, lerp(z, 0.71, 0.4)),
                Vec3::new(0.040, 0.0850 * s, lerp(z, 0.725, 0.85)),
            ];
            w.rod(m.paper, [240; 3], &line, 0.0011, false);
        }
    }
}

fn headphones(w: &mut Maker, m: &Materials, r: &mut Pcg32) {
    let tint = *[[30, 30, 33], [226, 226, 224], [60, 84, 120], [150, 60, 60]]
        .get(r.random_range(0..4usize))
        .unwrap();
    if r.random_bool(0.45) {
        // Earbuds.
        for s in [1.0, -1.0f32] {
            let line = [
                Vec3::new(0.048, 0.081 * s, 0.722),
                Vec3::new(0.051, 0.087 * s, 0.721),
                Vec3::new(0.054, 0.0885 * s, 0.705),
            ];
            w.rod(m.plastic, [236; 3], &line, 0.0036, false);
        }
        return;
    }
    let band: Vec<Vec3> = (0..=18)
        .map(|k| {
            let a = lerp(-0.12, PI + 0.12, k as f32 / 18.0);
            CENTER + Vec3::new(-0.012, a.cos() * 0.094, a.sin() * 0.097 - 0.002)
        })
        .collect();
    w.rod(m.plastic, tint, &band, 0.0062, false);
    for s in [1.0, -1.0f32] {
        w.loft(m.plastic, tint, (5, 18), move |u, v| {
            let a = -s * u * TAU;
            let out = [0.081, 0.084, 0.098, 0.104, 0.104, 0.104][(v * 5.0).round() as usize];
            let size = [0.030, 0.034, 0.034, 0.028, 0.015, 0.0][(v * 5.0).round() as usize];
            Vec3::new(
                0.044 + size * a.cos(),
                out * s,
                0.724 + size * 1.18 * a.sin(),
            )
        });
    }
}
