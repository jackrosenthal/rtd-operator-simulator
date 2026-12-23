//! What people wear on their heads and faces.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_passengers::{Gender, Headwear};

use crate::appearance::Appearance;
use crate::bones::Bone;
use crate::cage::Coord;
use crate::data::Data;
use crate::fit::{CENTER, Fit, Loft, RADII};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::{Mesh, Vertex, quantize};
use crate::noise::{bump, lerp, noise, smoothstep};

/// Distance of the head's surface from the middle of the skull, by azimuth
/// and elevation, without the ears.
struct Dome(Vec<f32>);

impl Dome {
    const AROUND: usize = 36;
    const UP: usize = 19;

    fn new(points: impl Iterator<Item = Vec3>) -> Self {
        let mut r = vec![0.05f32; Self::AROUND * Self::UP];
        let points: Vec<(Vec3, f32)> = points
            .filter(|p| p.z > 0.66 && !(p.y.abs() > 0.076 && p.z < 0.765 && p.x > -0.012))
            .map(|p| ((p - CENTER).normalize(), p.distance(CENTER)))
            .collect();
        for (i, r) in r.iter_mut().enumerate() {
            let d = Self::direction((i % Self::AROUND) as f32, (i / Self::AROUND) as f32);
            // A hat bridges hollows narrower than this cone.
            *r = points
                .iter()
                .map(|(n, l)| (n.dot(d), l))
                .filter(|(c, _)| *c > 0.93)
                .map(|(c, l)| l * c)
                .fold(*r, f32::max);
        }
        Self(r)
    }

    fn direction(k: f32, i: f32) -> Vec3 {
        let a = k / Self::AROUND as f32 * TAU;
        let e = i / (Self::UP - 1) as f32 * PI - PI / 2.0;
        Vec3::new(a.cos() * e.cos(), a.sin() * e.cos(), e.sin())
    }

    /// Point `gap` outside the head, at azimuth `a` from the front toward the
    /// left, and elevation `e`.
    fn at(&self, a: f32, e: f32, gap: f32) -> Vec3 {
        let x = (a / TAU).rem_euclid(1.0) * Self::AROUND as f32;
        let y = ((e / PI + 0.5) * (Self::UP - 1) as f32).clamp(0.0, Self::UP as f32 - 1.001);
        let (k, i) = (x as usize, y as usize);
        let get = |i: usize, k: usize| self.0[i * Self::AROUND + k % Self::AROUND];
        let row = |i| lerp(get(i, k), get(i, k + 1), x - k as f32);
        let r = lerp(row(i), row(i + 1), y - i as f32);
        let d = Vec3::new(a.cos() * e.cos(), a.sin() * e.cos(), e.sin());
        CENTER + d * (r + gap)
    }
}

fn follow(p: Vec3) -> ([u8; 4], [u8; 4]) {
    let down = smoothstep(0.66, 0.54, p.z);
    (
        [Bone::Head as u8, Bone::Neck1 as u8, Bone::Chest as u8, 0],
        quantize([1.0 - down, down * (1.0 - down) * 1.4, down * down, 0.0]),
    )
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

/// The rim of a turban: from the forehead over the tops of the ears to the
/// nape.
fn wrap_rim(a: f32) -> f32 {
    let c = a.cos();
    -0.50 + 0.55 * c.max(0.0).powf(0.6) - 0.34 * (-c).max(0.0).powf(1.2)
}

/// A head to dress.
pub(crate) struct Skull {
    dome: Dome,
    fit: Fit,
}

/// Points of the unshaped head which lie on its surface.
fn surface(data: &Data) -> Vec<usize> {
    let part = data.part("head");
    let mut used: Vec<usize> = part.vertex.iter().map(|&v| v as usize).collect();
    used.sort_unstable();
    used.dedup();
    used
}

/// Middle of the eyes of the unshaped head.
const EYES: Vec3 = Vec3::new(0.135, 0.0, 0.726);

impl Skull {
    pub fn sculpted(data: &Data, coords: &[Coord], points: &[Vec3]) -> Self {
        let used = surface(data);
        let pairs = used
            .iter()
            // The mouth's inside would pull masks and scarves in.
            .filter(|&&i| data.lips[i] == 0 && coords[i].base.z > 0.58)
            .map(|&i| (coords[i].base, points[i]))
            .collect();
        Self {
            dome: Dome::new(used.iter().map(|&i| coords[i].base)),
            fit: Fit::new(pairs),
        }
    }

    /// `head` holds points of a bare head, and `eyes` the middles of its
    /// eyes.
    pub fn photographed(data: &Data, coords: &[Coord], head: &[Vec3], eyes: [Vec3; 2]) -> Self {
        let base: Vec<Vec3> = surface(data)
            .into_iter()
            .filter(|&i| data.lips[i] == 0)
            .map(|i| coords[i].base)
            .collect();
        let mid = (eyes[0] + eyes[1]) * 0.5;
        let k = eyes[0].distance(eyes[1]) / 0.064;
        let k = k.clamp(0.8, 1.15);
        let here = |p: Vec3| mid + (p - EYES) * k;
        let moved: Vec<Vec3> = head.iter().map(|&p| EYES + (p - mid) / k).collect();
        let (from, to) = (
            Dome::new(base.iter().copied()),
            Dome::new(moved.iter().copied()),
        );
        // Thick hair is not skull.
        let mut to = to;
        for (t, f) in to.0.iter_mut().zip(&from.0) {
            *t = t.clamp(f * 0.94, f * 1.055);
        }
        let mut pairs = Vec::new();
        for i in 6..Dome::UP {
            for j in 0..Dome::AROUND {
                let a = j as f32 / Dome::AROUND as f32 * TAU;
                let e = i as f32 / (Dome::UP - 1) as f32 * PI - PI / 2.0;
                if e < -0.75 && a.cos() < 0.3 {
                    continue;
                }
                pairs.push((from.at(a, e, 0.0), here(to.at(a, e, 0.0))));
            }
        }
        // The face, for glasses and masks: how far each head reaches ahead.
        let ahead = |points: &[Vec3], y: f32, z: f32| {
            points
                .iter()
                .filter(|p| p.x > 0.05 && (p.y - y).abs() < 0.007 && (p.z - z).abs() < 0.007)
                .map(|p| p.x)
                .max_by(f32::total_cmp)
        };
        for i in 0..12 {
            for j in -5..=5 {
                let (y, z) = (j as f32 * 0.012, 0.62 + i as f32 * 0.012);
                if let (Some(a), Some(b)) = (ahead(&base, y, z), ahead(&moved, y, z)) {
                    pairs.push((Vec3::new(a, y, z), here(Vec3::new(b, y, z))));
                }
            }
        }
        Self {
            dome: from,
            fit: Fit::new(pairs),
        }
    }

    /// Presses hair down under a hat.  `p` is a point of the person, and the
    /// result lies on or below the skull where the hat covers `p`.
    pub fn press(&self, p: Vec3, hat: Headwear) -> Vec3 {
        let edge = |a: f32| match hat {
            Headwear::None | Headwear::Hijab => 9.0,
            Headwear::Beanie => rim(a, 0.15, -0.14, -0.46),
            Headwear::Cap => rim(a, 0.27, 0.03, -0.20),
            Headwear::Turban | Headwear::Headwrap => wrap_rim(a),
            Headwear::HardHat => rim(a, 0.34, 0.16, 0.06),
            Headwear::BikeHelmet => rim(a, 0.14, -0.06, -0.30),
            Headwear::SunHat | Headwear::CowboyHat => 0.10,
        };
        let q = self.fit.back(p) - CENTER;
        let r = q.length().max(1e-4);
        let (a, e) = (q.y.atan2(q.x), (q.z / r).asin());
        let wrapped = matches!(hat, Headwear::Turban | Headwear::Headwrap);
        let soft = if wrapped { 0.5 } else { 0.24 };
        let over = smoothstep(edge(a) - soft, edge(a) + 0.02, e);
        if over <= 0.0 {
            return p;
        }
        let most = (self.dome.at(a, e, 0.0) - CENTER).length() * if wrapped { 0.95 } else { 0.985 };
        let c = self.fit.rough(CENTER);
        c + (p - c) * lerp(1.0, (most / r).min(1.0), over)
    }
}

pub(crate) fn build(mesh: &mut Mesh, skull: Skull, m: &Materials, a: &Appearance) {
    let Skull { dome, fit } = skull;
    let mut w = Loft { mesh, fit, follow };
    let mut r = Pcg32::seed_from_u64(a.look.seed ^ 0x3a7);
    let skull = &|a: f32, e: f32, gap: f32| dome.at(a, e, gap);
    let full = [255; 3];
    let hat = |f: Fabric| m.cloth(slot::ACCENT, f);
    match a.look.headwear {
        Headwear::None => {}
        Headwear::Beanie => {
            let slouch = r.random_range(0.0..0.028);
            let edge = move |a: f32| rim(a, 0.15, -0.14, -0.46);
            let dome = move |u: f32, v: f32| {
                let a = u * TAU;
                let e = lerp(PI / 2.0, edge(a), v);
                let p = skull(a, e, 0.0075 - 0.0045 * smoothstep(0.80, 1.0, v));
                let s = slouch * smoothstep(0.55, 0.0, v);
                p + Vec3::new(-s, 0.0, s * 0.35)
            };
            w.loft(hat(Fabric::Knit), full, (12, 28), dome);
            if r.random_bool(0.8) {
                // The cuff, folded up over the rim.
                w.loft(hat(Fabric::Knit), [228; 3], (5, 28), move |u, v| {
                    let a = u * TAU;
                    let gap = [0.0070, 0.0105, 0.0110, 0.0100, 0.0075, 0.0010]
                        [(v * 5.0).round() as usize];
                    let up = [0.50, 0.46, 0.25, 0.04, -0.02, 0.0][(v * 5.0).round() as usize];
                    skull(a, edge(a) + up, gap)
                });
            }
            if r.random_bool(0.2) {
                let top = skull(0.0, PI / 2.0, 0.012 + slouch * 0.35) - Vec3::X * slouch;
                w.loft(hat(Fabric::Fleece), full, (7, 12), move |u, v| {
                    let (s, c) = (v * PI).sin_cos();
                    let a = u * TAU;
                    top + Vec3::new(s * a.cos(), s * a.sin(), c + 0.8)
                        * (0.024 + 0.003 * noise(Vec3::new(u * 9.0, v * 7.0, 0.0), 8))
                });
            }
        }
        Headwear::Cap => {
            let edge = |a: f32| rim(a, 0.27, 0.03, -0.20);
            w.loft(hat(Fabric::Wool), full, (12, 28), move |u, v| {
                let a = u * TAU;
                let front = bump(a.cos(), 1.0, 0.5) * smoothstep(0.0, 0.5, v);
                skull(a, lerp(PI / 2.0, edge(a), v), 0.0055 + 0.010 * front)
            });
            w.loft(hat(Fabric::Wool), [215; 3], (2, 28), move |u, v| {
                let a = u * TAU;
                skull(a, edge(a), 0.0055 - 0.0045 * v) - Vec3::Z * 0.001
            });
            // The bill, over and under.
            let backward = r.random_bool(0.07);
            let bend = r.random_range(0.010..0.024);
            let bill = move |s: f32, t: f32, up: f32| {
                let a = s * 1.12;
                let at = skull(a, edge(a) + 0.05, 0.0095);
                let reach = 0.074 * (1.0 - s.powi(4)).max(0.0).powf(0.6);
                let p = at
                    + Vec3::new(1.0, s * 0.18, -0.10).normalize() * reach * t
                    + Vec3::Z * (up - bend * s * s * t + 0.004 * t * (1.0 - t));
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
            let level = 0.772;
            let shape = move |a: f32, t: f32| {
                // From the middle of the crown, down the side, and out.
                let base = CENTER.with_z(level)
                    + Vec3::new(a.cos(), a.sin(), 0.0) * Vec3::new(0.110, 0.091, 0.0);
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
            let edge = |a: f32| rim(a, 0.08, -0.08, -0.34);
            let shell = move |a: f32, t: f32, gap: f32| {
                let p = skull(a, lerp(PI / 2.0, edge(a), t), gap);
                p - Vec3::X * 0.016 * smoothstep(0.2, -1.0, a.cos()) * t
            };
            w.loft(m.plastic, color, (12, 44), move |u, v| {
                let a = u * TAU;
                shell(a, v, 0.022 - 0.012 * smoothstep(0.86, 1.0, v))
            });
            // Vents, as dark ovals along the head.
            for (row, y) in [-0.62, -0.32, 0.0, 0.32, 0.62f32].into_iter().enumerate() {
                for k in 0..5 {
                    let at = -0.62 + 0.40 * k as f32 + 0.1 * (row % 2) as f32;
                    w.loft(m.rubber, [26; 3], (2, 8), move |u, v| {
                        let b = u * TAU;
                        let q = Vec2::new(at + 0.13 * v * b.cos(), y + 0.055 * v * b.sin());
                        let up = (1.0 - q.length_squared()).max(0.05).sqrt();
                        CENTER + Vec3::new(q.x, q.y, up) * (RADII + 0.0228) - Vec3::X * 0.004
                    });
                }
            }
            strap(&mut w, m);
        }
        Headwear::Hijab => hijab(&mut w, m, &mut r),
        Headwear::Turban | Headwear::Headwrap => {
            let turban = a.look.headwear == Headwear::Turban;
            let edge = wrap_rim;
            let bulk = if turban { 0.031 } else { 0.022 };
            w.loft(hat(Fabric::Jersey), full, (34, 44), move |u, v| {
                let a = u * TAU;
                let e = lerp(PI / 2.0, edge(a), v);
                // Bands cross at the front.
                let slant =
                    v * 7.0 - 2.4 * a.sin().abs() * smoothstep(-0.4, 1.0, a.cos()) - 0.4 * a.sin();
                let band = (slant * PI).sin().abs().powf(0.6);
                let body = (v.powf(0.62) * PI * 0.985).sin().max(0.0).powf(0.8);
                let body = body.max(0.16 * smoothstep(1.0, 0.94, v));
                let p = skull(a, e, 0.0025 + bulk * body * (0.62 + 0.46 * band))
                    + Vec3::Z * bulk * 0.6 * smoothstep(0.5, 0.0, v);
                // The rim turns in to the head behind the ears.
                CENTER + (p - CENTER) * (1.0 - 0.17 * smoothstep(0.93, 1.0, v) * a.sin().abs())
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
        mask(&mut w, m, &mut r);
    }
    if a.look.headphones && a.look.headwear == Headwear::None {
        headphones(&mut w, m, &mut r, skull);
    }
}

fn strap(w: &mut Loft, m: &Materials) {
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
fn hijab(w: &mut Loft, m: &Materials, r: &mut Pcg32) {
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
        let open = lerp(1.02, 0.50, up * 0.5 + 0.5) - 0.12 * t.sin().powi(2);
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

fn glasses(w: &mut Loft, m: &Materials, a: &Appearance, r: &mut Pcg32) {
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
                Vec3::new(bow(y) + 0.004 * e(sn), y, z)
            })
            .collect();
        w.rod(material, tint, &ring, radius, true);
        // The lens, which catches the light.
        let start = w.mesh.vertices.len() as u32;
        let push = |w: &mut Loft, p: Vec3| {
            let v = Vertex::on(
                Bone::Head,
                w.fit.apply(p),
                Vec3::new(1.0, 0.35 * p.y / 0.03, 0.08).normalize(),
                Vec2::ZERO,
            );
            // Coated lenses reflect little of the sky.
            w.mesh.push(Vertex { sky: 60, ..v })
        };
        push(w, Vec3::new(bow(center.x) + 0.0012, center.x, center.y));
        for p in &ring {
            push(w, *p);
        }
        let lens = if sun { m.shade } else { m.glass };
        for k in 0..20 {
            let (p, q) = (start + 1 + k, start + 1 + (k + 1) % 20);
            w.mesh.triangles(lens, [start, p, q]);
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

fn mask(w: &mut Loft, m: &Materials, r: &mut Pcg32) {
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

fn headphones(w: &mut Loft, m: &Materials, r: &mut Pcg32, skull: &dyn Fn(f32, f32, f32) -> Vec3) {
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
            let (s, c) = a.sin_cos();
            let top = skull(PI / 2.0 * c.signum(), s.max(0.0).asin(), 0.009);
            let side = Vec3::new(CENTER.x, c.signum() * 0.092, CENTER.z - 0.03 + 0.05 * s);
            top.lerp(side, smoothstep(0.62, 0.95, c.abs()))
                .with_x(CENTER.x - 0.012)
        })
        .collect();
    w.rod(m.plastic, tint, &band, 0.0048, false);
    for s in [1.0, -1.0f32] {
        w.loft(m.plastic, tint, (5, 18), move |u, v| {
            let a = s * u * TAU;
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
