//! Denver's street, yard, and foothills trees, as shared meshes that follow
//! the season.

pub mod undergrowth;

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3, Vec4};
use rtd_render::{
    Image, Lod, Material, MaterialId, MeshData, MeshHandle, Shading, Surface, TextureId, Uploader,
};

use crate::kit::{Builder, Color, Rng, Skin, mix, rgb};
use crate::raster::{Canvas, Paint, picture};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    Honeylocust,
    Ash,
    Elm,
    Maple,
    Cottonwood,
    Crabapple,
    Spruce,
    AustrianPine,
    Ponderosa,
    DouglasFir,
}

impl Species {
    pub const ALL: [Species; 10] = [
        Species::Honeylocust,
        Species::Ash,
        Species::Elm,
        Species::Maple,
        Species::Cottonwood,
        Species::Crabapple,
        Species::Spruce,
        Species::AustrianPine,
        Species::Ponderosa,
        Species::DouglasFir,
    ];
    pub const CONIFERS: [Species; 4] = [
        Species::Spruce,
        Species::AustrianPine,
        Species::Ponderosa,
        Species::DouglasFir,
    ];

    pub fn evergreen(self) -> bool {
        Self::CONIFERS.contains(&self)
    }

    fn habit(self) -> Habit {
        use Species::*;
        let base = Habit {
            height: 12.0,
            fork: 0.2,
            spread: 0.42,
            leaders: 4,
            profile: |t| (PI * t.powf(0.8)).sin().max(0.0).powf(0.55),
            girth: 0.016,
            rise: 0.35,
            cards: 330,
            card: 1.5,
            bark: rgb(0xb4aca0),
        };
        match self {
            Honeylocust => Habit {
                spread: 0.46,
                cards: 260,
                rise: 0.2,
                bark: rgb(0x9c9088),
                ..base
            },
            Ash => base,
            Elm => Habit {
                height: 14.0,
                fork: 0.24,
                leaders: 5,
                profile: |t| (PI * (t * 0.86 + 0.1).powf(1.25)).sin().max(0.0).powf(0.6),
                rise: 0.55,
                ..base
            },
            Maple => Habit {
                fork: 0.16,
                spread: 0.36,
                profile: |t| (PI * (t * 0.94 + 0.05).powf(0.72)).sin().max(0.0).powf(0.6),
                cards: 360,
                ..base
            },
            Cottonwood => Habit {
                height: 20.0,
                fork: 0.16,
                spread: 0.4,
                leaders: 5,
                girth: 0.026,
                rise: 0.5,
                cards: 430,
                card: 2.0,
                bark: rgb(0xa39a8c),
                ..base
            },
            Crabapple => Habit {
                height: 5.0,
                fork: 0.2,
                spread: 0.52,
                leaders: 5,
                girth: 0.026,
                rise: 0.15,
                cards: 220,
                card: 0.95,
                bark: rgb(0x8c7c74),
                ..base
            },
            Spruce => Habit {
                height: 14.0,
                fork: 0.03,
                spread: 0.21,
                profile: |t| (1.0 - t).powf(0.85),
                girth: 0.014,
                rise: -0.22,
                bark: rgb(0x8a7a6e),
                ..base
            },
            AustrianPine => Habit {
                height: 11.0,
                fork: 0.1,
                spread: 0.3,
                profile: |t| ((1.0 - t) * 1.25).min(1.0).powf(0.7) * (0.6 + 2.0 * t).min(1.0),
                girth: 0.014,
                rise: 0.18,
                bark: rgb(0x6c6058),
                ..base
            },
            Ponderosa => Habit {
                height: 18.0,
                fork: 0.3,
                spread: 0.225,
                profile: |t| (PI * (t * 0.8 + 0.17)).sin().max(0.0).powf(0.8),
                girth: 0.015,
                rise: 0.08,
                bark: rgb(0xa87858),
                ..base
            },
            DouglasFir => Habit {
                height: 17.0,
                fork: 0.07,
                spread: 0.165,
                profile: |t| ((1.0 - t) * 1.12).min(1.0).powf(0.75) * (0.72 + 1.6 * t).min(1.0),
                girth: 0.014,
                rise: -0.04,
                bark: rgb(0x7d6f64),
                ..base
            },
        }
    }

    /// Foliage on a day of the year, 1 to 366: how much there is, and the
    /// colors that mix through the crown.
    fn foliage(self, day: u32) -> Foliage {
        use Species::*;
        let f = |share: f32, a: u32, b: u32| Foliage {
            share,
            colors: [rgb(a), rgb(b)],
        };
        let ramp = |from: u32, to: u32| {
            ((day as f32 - from as f32) / (to as f32 - from as f32)).clamp(0.0, 1.0)
        };
        match self {
            Spruce => return f(1.0, 0x5a6c62, 0x43554a),
            AustrianPine => return f(1.0, 0x43523a, 0x4f5f40),
            Ponderosa => return f(1.0, 0x50603e, 0x616f48),
            DouglasFir => return f(1.0, 0x3e4f38, 0x4b5b41),
            Crabapple if (108..132).contains(&day) => return f(1.0, 0xf2b9cc, 0xe58aac),
            _ => {}
        }
        let (green, fall, out, turn, drop) = match self {
            Honeylocust => ([0x7d8a4c, 0x6a7a40], [0xd9b43c, 0xc9a02e], 128, 270, 300),
            Ash => ([0x566b3a, 0x4a5e34], [0xd6b040, 0xa35a3c], 125, 266, 296),
            Elm => ([0x53673a, 0x5f713f], [0xb9a040, 0x9a8a3a], 112, 280, 312),
            Maple => ([0x506539, 0x455a32], [0xc9502c, 0xd98a30], 118, 274, 306),
            Cottonwood => ([0x6a7a42, 0x5e723e], [0xe0b438, 0xd3a02c], 122, 278, 308),
            _ => ([0x55673b, 0x4c5c36], [0xa8582e, 0xb87a34], 116, 276, 306),
        };
        let spring = ramp(out - 16, out + 8);
        let turned = ramp(turn, drop - 8);
        let share = spring * (1.0 - ramp(drop - 14, drop + 8));
        let young = rgb(0x98a35c);
        let color = |i: usize| {
            mix(
                mix(young, rgb(green[i]), ramp(out, out + 25)),
                rgb(fall[i]),
                turned,
            )
        };
        Foliage {
            share,
            colors: [color(0), color(1)],
        }
    }

    fn sprig(self) -> Sprig {
        match self {
            Species::Honeylocust => Sprig::Feathery,
            Species::Spruce | Species::DouglasFir => Sprig::Spray,
            Species::AustrianPine | Species::Ponderosa => Sprig::Tuft,
            _ => Sprig::Broad,
        }
    }
}

struct Foliage {
    share: f32,
    colors: [Color; 2],
}

struct Habit {
    /// Meters, before each tree is scaled.
    height: f32,
    /// Share of the height below the crown.
    fork: f32,
    /// Crown radius over height.
    spread: f32,
    leaders: usize,
    /// Relative crown radius from the crown's bottom to the top.
    profile: fn(f32) -> f32,
    /// Trunk radius over height.
    girth: f32,
    /// How steeply side branches climb.
    rise: f32,
    cards: usize,
    card: f32,
    bark: Color,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Sprig {
    Broad,
    Feathery,
    Spray,
    Tuft,
    Bare,
    /// The same leaves, smaller, for the larger cards of the coarse model.
    BroadFar,
    FeatheryFar,
}

impl Sprig {
    fn far(self) -> Self {
        match self {
            Sprig::Broad => Sprig::BroadFar,
            Sprig::Feathery => Sprig::FeatheryFar,
            other => other,
        }
    }
}

/// Leaves or twigs on a card.  Bright, since vertex colors tint the result.
fn sprig(kind: Sprig) -> Image {
    // Twigs are much finer than leaves.
    let size = if kind == Sprig::Bare { 512 } else { 256 };
    let n = size as f32;
    let mut c = Canvas::new(size, size);
    let mut r = Rng::new(kind as u64 + 11);
    let gray = |r: &mut Rng, lo: f32, hi: f32| {
        let v = r.range(lo, hi);
        [v * r.range(0.92, 1.08), v, v * r.range(0.8, 0.95)]
    };
    let wood = [0.2, 0.15, 0.1];
    let turn = |a: f32| Vec2::new(a.cos(), a.sin());
    match kind {
        Sprig::Broad | Sprig::Feathery | Sprig::BroadFar | Sprig::FeatheryFar => {
            let broad = matches!(kind, Sprig::Broad | Sprig::BroadFar);
            let k = if matches!(kind, Sprig::Broad | Sprig::Feathery) {
                1.0
            } else {
                0.62
            };
            let mid = Vec2::splat(n / 2.0);
            // Small clusters with gaps between, or a card seen from afar turns
            // into one large leaf.
            let mut clusters: Vec<Vec2> = Vec::new();
            let mut tries = 0;
            while clusters.len() < 30 && tries < 4000 {
                tries += 1;
                let a = turn(r.range(0.0, TAU));
                let q = a * r.unit().sqrt() * n * 0.4;
                if clusters.iter().all(|c| c.distance(q) > n * 0.115) {
                    clusters.push(q);
                }
            }
            for q in &clusters {
                c.stroke(mid + *q * 0.15, mid + *q * 0.9, 1.3, 0.7, wood);
            }
            let each = (if broad { 8.0 } else { 3.6 } / (k * k)) as usize;
            for q in &clusters {
                // Whole clusters catch the light, or miss it.
                let shade = 0.36 + 0.42 * r.unit();
                let small = r.range(0.7, 1.15);
                for _ in 0..each {
                    let away = turn(r.range(0.0, TAU)) * r.unit().sqrt() * n * 0.068 * small;
                    let at = mid + *q + away;
                    let out = away.normalize_or(Vec2::X);
                    let dir = turn(out.y.atan2(out.x) + r.range(-1.2, 1.2));
                    if broad {
                        let len = r.range(10.0, 16.0) * k;
                        let color = gray(&mut r, shade, shade + 0.22);
                        c.leaf(at - dir * len / 2.0, dir, Vec2::new(len, len * 0.5), color);
                    } else {
                        let len = r.range(20.0, 30.0) * k;
                        let root = at - dir * len / 2.0;
                        c.stroke(root, root + dir * len, 0.9, 0.5, wood);
                        for j in 0..8 {
                            let p = root + dir * len * (j as f32 + 0.5) / 8.0;
                            for side in [-1.0, 1.0] {
                                let d = (dir * 0.35 + dir.perp() * side).normalize();
                                let color = gray(&mut r, shade, shade + 0.22);
                                c.leaf(p, d, Vec2::new(6.0, 3.0) * k.sqrt(), color);
                            }
                        }
                    }
                }
            }
        }
        Sprig::Spray => {
            // Branch from the bottom center, with hanging side twigs.
            let root = Vec2::new(n / 2.0, n);
            c.stroke(root, Vec2::new(n / 2.0, 14.0), 5.0, 1.5, wood);
            let mut twigs = vec![(root, Vec2::NEG_Y, n - 8.0)];
            for i in 0..20 {
                let t = i as f32 / 20.0;
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let p = Vec2::new(n / 2.0, n * (0.97 - 0.9 * t));
                let d = Vec2::new(side, r.range(-1.25, -0.7)).normalize();
                twigs.push((p, d, n * (0.52 - 0.34 * t) * r.range(0.55, 1.1)));
            }
            for (p, d, len) in twigs {
                c.stroke(p, p + d * len, 2.0, 1.0, wood);
                let steps = (len / 2.4) as usize;
                for k in 0..steps {
                    let q = p + d * len * k as f32 / steps as f32;
                    for side in [-1.0, 1.0] {
                        let e = (d * r.range(0.5, 1.0) + d.perp() * side).normalize();
                        let light = 0.28 + 0.5 * k as f32 / steps as f32;
                        let color = gray(&mut r, light, light + 0.24);
                        c.stroke(q, q + e * r.range(5.0, 8.5), 1.7, 0.8, color);
                    }
                }
            }
        }
        Sprig::Tuft => {
            // Bough from the bottom center.  Long needles stand in brushes at
            // the ends of the twigs, with sky between.
            let root = Vec2::new(n / 2.0, n);
            let mut ends = vec![(Vec2::new(n / 2.0, n * 0.17), Vec2::NEG_Y)];
            c.stroke(root, ends[0].0, 5.0, 2.0, wood);
            for i in 0..12 {
                let t = i as f32 / 12.0;
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let from = Vec2::new(n / 2.0, n * (0.88 - 0.68 * t));
                let d = turn(-PI / 2.0 + side * r.range(0.7, 1.2));
                let len = n * r.range(0.24, 0.42) * (1.0 - 0.45 * t);
                c.stroke(from, from + d * len, 2.6, 1.3, wood);
                ends.push((from + d * len, d));
                for (k, turned) in [(0.75, side), (0.5, -side)] {
                    let from = from + d * len * k;
                    let d = turn(d.to_angle() + turned * r.range(0.7, 1.1));
                    let to = from + d * n * r.range(0.05, 0.1);
                    c.stroke(from, to, 1.8, 1.2, wood);
                    ends.push((to, d));
                }
            }
            for (at, d) in ends {
                let shade = r.range(0.7, 1.0);
                let size = r.range(0.8, 1.2);
                for k in 0..30 {
                    // Mostly forward, and light needles over dark ones.
                    let e = turn(d.to_angle() + (r.unit() + r.unit() - 1.0) * 2.9);
                    let start = at - d * r.range(0.0, 7.0);
                    let color = if k < 14 {
                        gray(&mut r, 0.1, 0.2)
                    } else {
                        gray(&mut r, 0.35 * shade, shade)
                    };
                    let len = r.range(11.0, 21.0) * size;
                    c.stroke(start, start + e * len, 1.3, 0.6, color);
                }
            }
        }
        Sprig::Bare => {
            let mut stack = vec![(Vec2::new(n / 2.0, n), -PI / 2.0, n * 0.27, 8.0f32, 0)];
            while let Some((p, a, len, w, level)) = stack.pop() {
                let bend = a + r.range(-0.15, 0.15);
                let q = p + turn(bend) * len;
                let v = r.range(0.7, 1.0);
                c.stroke(p, q, w, w * 0.7, [v; 3]);
                if level < 5 {
                    let kids = if r.chance(0.55) { 3 } else { 2 };
                    for k in 0..kids {
                        let spread = (k as f32 - (kids - 1) as f32 / 2.0) * 0.62;
                        let next = len * r.range(0.66, 0.9);
                        let b = bend + spread + r.range(-0.2, 0.2);
                        stack.push((q, b, next, (w * 0.7).max(2.4), level + 1));
                    }
                }
            }
        }
    }
    c.finish()
}

/// Where foliage hangs.
struct Anchor {
    at: Vec3,
    dir: Vec3,
    size: f32,
}

struct Skeleton {
    /// Polylines with radii at the ends, and the order: 0 is the trunk.
    limbs: Vec<(Vec<Vec3>, f32, f32, u8)>,
    anchors: Vec<Anchor>,
    /// Center and radius of the crown.
    crown: (Vec3, Vec3),
}

fn curve(a: Vec3, c: Vec3, b: Vec3, n: usize) -> Vec<Vec3> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            a.lerp(c, t).lerp(c.lerp(b, t), t)
        })
        .collect()
}

fn along(path: &[Vec3], t: f32) -> (Vec3, Vec3) {
    let x = t.clamp(0.0, 0.999) * (path.len() - 1) as f32;
    let i = x as usize;
    let d = path[i + 1] - path[i];
    (path[i] + d * x.fract(), d.normalize_or(Vec3::Z))
}

fn broadleaf(h: &Habit, r: &mut Rng) -> Skeleton {
    let (height, radius) = (h.height, h.height * h.spread);
    let fork = height * h.fork;
    let bottom = fork * 0.95;
    let envelope = |z: f32| {
        let t = ((z - bottom) / (height - bottom)).clamp(0.0, 1.0);
        (h.profile)(t) * radius
    };
    let polar = |a: f32| Vec3::new(a.cos(), a.sin(), 0.0);
    let girth = height * h.girth;
    let top = Vec3::new(r.range(-0.15, 0.15), r.range(-0.15, 0.15), fork);
    let mut limbs = vec![(
        curve(Vec3::ZERO, Vec3::new(0.0, 0.0, fork * 0.5), top, 3),
        girth * 1.12,
        girth * 0.85,
        0,
    )];
    let mut anchors = Vec::new();
    let start = r.range(0.0, TAU);
    for i in 0..=h.leaders {
        let center = i == h.leaders;
        let a = start + (i as f32 + r.range(-0.25, 0.25)) / h.leaders as f32 * TAU;
        let z = if center {
            height * r.range(0.94, 0.99)
        } else {
            height * r.range(0.72, 0.9)
        };
        let out = if center { 0.1 } else { r.range(0.5, 0.72) };
        let tip = polar(a) * envelope(z.min(height * 0.8)) * out + Vec3::Z * z;
        let knee = top.lerp(tip, 0.4) + polar(a) * (tip.truncate().length() * 0.18)
            - Vec3::Z * (z - fork) * 0.06;
        let path = curve(top, knee, tip, 6);
        limbs.push((path.clone(), girth * 0.62, girth * 0.1, 1));
        anchors.push(Anchor {
            at: tip,
            dir: Vec3::Z,
            size: 1.0,
        });
        let sides = 9;
        for k in 0..sides {
            let t = 0.12 + 0.83 * (k as f32 + r.unit() * 0.6) / sides as f32;
            let (p, d) = along(&path, t);
            let b = if center {
                r.range(0.0, TAU)
            } else {
                a + r.range(-1.5, 1.5)
            };
            let z = (p.z + (height - p.z) * h.rise * r.range(0.4, 1.0)).min(height * 0.97);
            let end = polar(b) * envelope(z) * r.range(0.82, 1.0) + Vec3::Z * z;
            let end = p + (end - p).clamp_length_max(radius * 0.95);
            let mid = p.lerp(end, 0.45) + d * p.distance(end) * 0.12;
            let branch = curve(p, mid, end, 4);
            let thick = girth * 0.32 * (1.0 - 0.6 * t);
            limbs.push((branch.clone(), thick, girth * 0.05, 2));
            for m in 0..5 {
                let t = 0.32 + 0.68 * m as f32 / 4.0;
                let (q, d) = along(&branch, t);
                let jitter = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-0.4, 1.0));
                anchors.push(Anchor {
                    at: q,
                    dir: (d + jitter * 0.75).normalize_or(Vec3::Z),
                    size: r.range(0.8, 1.15),
                });
            }
        }
    }
    let half = (height - bottom) / 2.0;
    Skeleton {
        limbs,
        anchors,
        crown: (
            Vec3::new(0.0, 0.0, bottom + half),
            Vec3::new(radius, radius, half),
        ),
    }
}

/// Cards that make a conifer's crown: whorls of branches off one trunk.
fn conifer(
    s: Species,
    h: &Habit,
    r: &mut Rng,
    coarse: bool,
    day: u32,
    leaf: MaterialId,
) -> Builder {
    let mut b = Builder::new();
    let height = h.height;
    let radius = height * h.spread;
    let bark = Skin::new(Surface::Bark.into(), h.bark);
    let foliage = s.foliage(day);
    let girth = height * h.girth;
    let sides = if coarse { 4 } else { 8 };
    b.tube(
        bark,
        Vec3::ZERO,
        Vec3::Z * height * 0.55,
        girth,
        girth * 0.55,
        sides,
        false,
    );
    b.tube(
        bark,
        Vec3::Z * height * 0.55,
        Vec3::Z * height * 0.99,
        girth * 0.55,
        girth * 0.05,
        sides,
        false,
    );
    let spruce = s.sprig() == Sprig::Spray;
    let whorls = match (spruce, coarse) {
        (true, false) => 34,
        (true, true) => 22,
        (false, false) => 18,
        (false, true) => 10,
    };
    let bottom = height * h.fork;
    let mut spin = 0.0f32;
    for w in 0..whorls {
        let t = (w as f32 + r.range(-0.2, 0.2)).max(0.0) / whorls as f32;
        let z = bottom + (height - bottom) * t;
        let reach = (h.profile)(t) * radius;
        let arms = match (spruce, coarse) {
            (true, false) => 7,
            (true, true) | (false, false) => 6,
            (false, true) => 5,
        };
        let gap = (height - bottom) / whorls as f32;
        spin += 2.4;
        for k in 0..arms {
            let a = spin + (k as f32 + r.range(-0.3, 0.3)) / arms as f32 * TAU;
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            // Long and short boughs leave a ragged edge.
            let short = if spruce { 0.62 } else { 0.45 };
            let len = reach * r.range(short, 1.25) + 0.12;
            // Old pines lose branches here and there.
            if !spruce && t < 0.8 && r.chance(0.14) {
                continue;
            }
            let color = mix(foliage.colors[0], foliage.colors[1], r.unit());
            // Boughs leave the trunk at any height, or the crown stacks up in
            // plates.
            let root = Vec3::Z * (z + r.range(-0.55, 0.55) * gap).min(height * 0.985);
            let tip = root + out * len + Vec3::Z * len * (h.rise + 0.45 * t * t);
            if spruce {
                let dir = (tip - root).normalize();
                let side = Vec3::Z.cross(out);
                let half = (len * if coarse { 0.55 } else { 0.42 }).max(0.25);
                let n = (out * 0.75 + Vec3::Z * 0.65).normalize();
                for tilt in [0.55f32, -0.55] {
                    let across = (side * tilt.cos() + Vec3::Z * tilt.sin()) * half;
                    bough(&mut b, leaf, color, [root, dir * len, across], n);
                }
            } else {
                if !coarse || k % 2 == 0 {
                    b.sky = 200;
                    b.tube(bark, root, tip, girth * 0.22, girth * 0.06, 3, false);
                }
                let dir = (tip - root).normalize();
                let side = Vec3::Z.cross(out);
                let size = len.max(height * 0.055);
                let start = root + dir * (len - size * 0.82);
                let tilts: &[f32] = if coarse {
                    &[0.5, -0.6]
                } else {
                    &[0.1, 1.1, -0.9]
                };
                for tilt in tilts {
                    let tilt = tilt + r.range(-0.25, 0.25);
                    let across = (side * tilt.cos() + Vec3::Z * tilt.sin()) * size * 0.46;
                    let n = (out * 0.7 + Vec3::Z * 0.6 + across.normalize() * 0.35).normalize();
                    bough(&mut b, leaf, color, [start, dir * size, across], n);
                }
            }
        }
    }
    b
}

/// A stiff card that darkens toward the trunk, where the crown shades itself.
fn bough(b: &mut Builder, mat: MaterialId, c: Color, at: [Vec3; 3], n: Vec3) {
    let dark = [c[0] / 2, c[1] / 2, c[2] / 2, c[3]];
    shaded(b, mat, [(dark, 70), (c, 245)], at, n, true);
}

/// A card from `at[0]`, growing along `at[1]` and spanning `at[2]` to each
/// side.  Faces the side that `n` points to.
fn card(b: &mut Builder, mat: MaterialId, c: Color, at: [Vec3; 3], n: Vec3, stiff: bool) {
    let sky = b.sky;
    shaded(b, mat, [(c, sky); 2], at, n, stiff);
}

/// A card with a color and a share of the sky at the root, and at the tip.
fn shaded(
    b: &mut Builder,
    mat: MaterialId,
    ends: [(Color, u8); 2],
    at: [Vec3; 3],
    n: Vec3,
    stiff: bool,
) {
    let [root, grow, across] = at;
    let mut across = across;
    if across.cross(grow).dot(n) < 0.0 {
        across = -across;
    }
    let t: Vec4 = across.normalize_or(Vec3::X).extend(1.0);
    let mut corner = |p: Vec3, u: f32, tip: bool| {
        let (c, sky) = ends[tip as usize];
        // Alpha is how much the leaves flutter.
        let flutter = match (stiff, tip) {
            (true, false) => 0,
            (true, true) => 90,
            (false, _) => 200,
        };
        b.sky = sky;
        let uv = Vec2::new(u, if tip { 0.0 } else { 1.0 });
        b.vertex(p, n, t, uv, [c[0], c[1], c[2], flutter])
    };
    let v = [
        corner(root - across, 0.0, false),
        corner(root + across, 1.0, false),
        corner(root + across + grow, 1.0, true),
        corner(root - across + grow, 0.0, true),
    ];
    b.indices(mat, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
}

/// A card centered on `p`, turned roughly toward `n`.
fn puff(b: &mut Builder, mat: MaterialId, c: Color, p: Vec3, n: Vec3, size: f32, r: &mut Rng) {
    let wild = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    let face = (n + wild * 0.95).normalize_or(n);
    let (x, y) = face.any_orthonormal_pair();
    let (sin, cos) = r.range(0.0, TAU).sin_cos();
    let (x, y) = (x * cos + y * sin, y * cos - x * sin);
    let shading = (n + face * 0.12 + Vec3::Z * 0.25).normalize_or(Vec3::Z);
    let half = size / 2.0;
    card(
        b,
        mat,
        c,
        [p - y * half, y * size, x * half],
        shading,
        false,
    );
}

struct Skins {
    leaf: MaterialId,
    /// For the coarse model.
    far: MaterialId,
    twig: MaterialId,
}

fn deciduous(
    s: Species,
    h: &Habit,
    k: &Skeleton,
    r: &mut Rng,
    coarse: bool,
    day: u32,
    skins: &Skins,
) -> Builder {
    let mut b = Builder::new();
    let foliage = s.foliage(day);
    let bark = Skin::new(Surface::Bark.into(), h.bark);
    let bare = foliage.share < 0.35;
    for (path, r0, r1, order) in &k.limbs {
        if coarse && *order == 2 && !bare {
            continue;
        }
        let sides = match (order, coarse) {
            (0, false) => 9,
            (1, false) => 6,
            (2, false) => 4,
            (0, true) => 5,
            _ => 3,
        };
        b.sky = if bare {
            255
        } else {
            [230, 170, 130][*order as usize]
        };
        let step = if coarse && *order > 0 {
            path.len() - 1
        } else {
            1
        };
        let n = path.len() - 1;
        for i in (0..n).step_by(step) {
            let j = (i + step).min(n);
            let at = |i: usize| r0 + (r1 - r0) * i as f32 / n as f32;
            // Roots flare.
            let flare = if *order == 0 && i == 0 { 1.25 } else { 1.0 };
            b.tube(bark, path[i], path[j], at(i) * flare, at(j), sides, false);
        }
    }
    if bare {
        b.sky = 170;
        let twig = mix(h.bark, rgb(0x54483e), 0.85);
        for (i, a) in k.anchors.iter().enumerate() {
            if coarse && i % 2 == 1 {
                continue;
            }
            let len = h.card * 1.25 * a.size * if coarse { 1.25 } else { 1.0 };
            let side = a.dir.any_orthonormal_vector();
            let (sin, cos) = r.range(0.0, TAU).sin_cos();
            let side = side * cos + a.dir.cross(side) * sin;
            let n = (a.at - k.crown.0).normalize_or(Vec3::Z);
            let half = side * len * 0.5;
            card(&mut b, skins.twig, twig, [a.at, a.dir * len, half], n, true);
        }
    }
    let leafy = foliage.share;
    if leafy > 0.02 {
        let count = if coarse { h.cards } else { h.cards * 3 };
        let size = h.card * if coarse { 1.0 } else { 0.64 };
        for i in 0..count {
            // Branch tips first, and then the rest of the crown's shell.
            let p = if i < k.anchors.len() * 2 / 3 {
                let a = &k.anchors[(i * 7919) % k.anchors.len()];
                a.at + a.dir * size * 0.25
            } else {
                let v = loop {
                    let v = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
                    let t = v.z * 0.5 + 0.5;
                    let edge = (h.profile)(t);
                    let q = v.truncate().length();
                    if q < edge && q > edge * 0.45 {
                        break v;
                    }
                };
                k.crown.0 + v * k.crown.1 * 0.94
            };
            if !r.chance(leafy) {
                continue;
            }
            let rel = (p - k.crown.0) / k.crown.1;
            let depth = rel.length().min(1.0);
            b.sky = (95.0 + 150.0 * depth * (0.72 + 0.28 * rel.z.clamp(-1.0, 1.0))) as u8;
            let n = (rel * Vec3::new(1.0, 1.0, 0.8)).normalize_or(Vec3::Z);
            let c = mix(foliage.colors[0], foliage.colors[1], r.unit());
            let leaf = if coarse { skins.far } else { skins.leaf };
            puff(&mut b, leaf, c, p, n, size * r.range(0.8, 1.2), r);
        }
    }
    b
}

/// Tree meshes for one day of the year.
pub struct Trees {
    meshes: HashMap<Species, Vec<MeshHandle>>,
    images: Vec<TextureId>,
}

pub const SHAPES: usize = 3;

impl Trees {
    /// `day` of the year, 1 to 366.  Takes a while: build once per session.
    pub fn new(up: &Uploader, day: u32) -> Self {
        let kinds = [
            Sprig::Broad,
            Sprig::Feathery,
            Sprig::Spray,
            Sprig::Tuft,
            Sprig::Bare,
            Sprig::BroadFar,
            Sprig::FeatheryFar,
        ];
        let mut images = Vec::new();
        let sprigs: HashMap<Sprig, (Image, MaterialId)> = kinds
            .into_iter()
            .map(|k| {
                let image = sprig(k);
                images.push(up.create_image(image.clone()));
                let bare = k == Sprig::Bare;
                let material = up.add_material(&Material {
                    shading: Shading::Foliage {
                        translucency: match k {
                            Sprig::Bare => 0.0,
                            Sprig::Spray | Sprig::Tuft => 0.15,
                            _ => 0.55,
                        },
                        wind: if bare { 0.05 } else { 0.12 },
                    },
                    color_map: images.last().copied(),
                    double_sided: true,
                    alpha_test: true,
                    roughness: 0.9,
                    ..Material::default()
                });
                (k, (image, material))
            })
            .collect();
        let twig = sprigs[&Sprig::Bare].1;
        let work: Vec<(Species, u64)> = Species::ALL
            .into_iter()
            .flat_map(|s| (0..SHAPES as u64).map(move |i| (s, i)))
            .collect();
        let build = |&(s, i): &(Species, u64)| {
            let skins = Skins {
                leaf: sprigs[&s.sprig()].1,
                far: sprigs[&s.sprig().far()].1,
                twig,
            };
            let h = s.habit();
            let seed = s as u64 * 101 + i * 7 + 3;
            let r = &mut Rng::new(seed);
            let [near, middle] = if s.evergreen() {
                [false, true].map(|coarse| {
                    let r = &mut Rng::new(seed);
                    conifer(s, &h, r, coarse, day, skins.leaf)
                })
            } else {
                let k = broadleaf(&h, r);
                [false, true].map(|coarse| deciduous(s, &h, &k, r, coarse, day, &skins))
            };
            let (near, middle) = (near.finish(), middle.finish());
            let bare = !s.evergreen() && s.foliage(day).share < 0.35;
            let (far, picture) = impostor(up, &near, &sprigs, bare, s.evergreen());
            // Conifers have more boughs up close, for a shorter distance.
            let start = if s.evergreen() { 0.3 } else { 0.24 };
            let lods = [lod(near, start), lod(middle, 0.075), lod(far, 0.006)];
            (up.upload_lods(&lods), picture)
        };
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
        let mut meshes: HashMap<Species, Vec<MeshHandle>> = HashMap::new();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::thread::scope(|scope| {
            let run = || {
                let mut out = Vec::new();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(w) = work.get(i) else { break };
                    out.push((i, build(w)));
                }
                out
            };
            let hands: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
            let mut all: Vec<_> = hands.into_iter().flat_map(|h| h.join().unwrap()).collect();
            all.sort_by_key(|d| d.0);
            all
        });
        for (i, (mesh, picture)) in done {
            meshes.entry(work[i].0).or_default().push(mesh);
            images.push(picture);
        }
        Self { meshes, images }
    }

    /// Remove instances of the meshes first.
    pub fn free(&self, up: &Uploader) {
        self.meshes
            .values()
            .flatten()
            .for_each(|&m| up.free_mesh(m));
        self.images.iter().for_each(|&i| up.free_image(i));
    }

    /// Mesh of a species, and the height that the mesh has.
    pub fn mesh(&self, s: Species, shape: usize) -> (MeshHandle, f32) {
        (self.meshes[&s][shape % SHAPES], s.habit().height)
    }
}

fn lod(mesh: MeshData, screen_size: f32) -> Lod {
    Lod { mesh, screen_size }
}

/// Two crossed cards with pictures of the tree.
fn impostor(
    up: &Uploader,
    mesh: &MeshData,
    sprigs: &HashMap<Sprig, (Image, MaterialId)>,
    bare: bool,
    evergreen: bool,
) -> (MeshData, TextureId) {
    const SIZE: [usize; 2] = [256, 256];
    let bounds = mesh
        .positions
        .iter()
        .fold(Vec3::ZERO, |m, p| m.max(p.abs()));
    let span = Vec2::new(bounds.x.max(bounds.y) * 2.04, bounds.z * 1.01);
    let mut canvas = Canvas::new(SIZE[0] * 2, SIZE[1]);
    // Paint the shade of the crown into the picture: dark by the trunk, under
    // the boughs, and in the gaps between clumps.
    let mut mesh = mesh.clone();
    let clump = 9.0 / span.y;
    for (o, p) in mesh.occlusion.iter_mut().zip(&mesh.positions) {
        let edge = p.truncate().length() / (span.x * 0.5) + 0.35 * p.z / span.y;
        let q = *p * clump;
        let gap = (q.x * 1.9 + q.z).sin() + (q.y * 2.1 - q.z * 1.3).sin() + (q.z * 2.6 + q.x).sin();
        // Boughs of conifers are dark at the root already.
        let base = if evergreen { 0.7 } else { 0.35 };
        let shade = (base + 0.75 * edge).min(1.0) * (0.78 + 0.16 * gap);
        *o = (*o as f32 * shade.clamp(0.0, 1.0)) as u8;
    }
    let mesh = &mesh;
    let bark = rtd_render::srgb(0x6a5b4c);
    for view in 0..2 {
        picture(
            &mut canvas,
            view * SIZE[0],
            SIZE,
            span,
            view as f32 * PI / 2.0,
            mesh,
            |m| {
                sprigs
                    .values()
                    .find(|s| s.1 == m)
                    .map_or(Paint::Flat(bark), |s| Paint::Image(&s.0))
            },
        );
    }
    let picture = up.create_image(canvas.finish());
    let mat = up.add_material(&Material {
        shading: Shading::Foliage {
            translucency: match (bare, evergreen) {
                (true, _) => 0.0,
                (_, true) => 0.25,
                _ => 0.4,
            },
            wind: 0.03,
        },
        color_map: Some(picture),
        double_sided: true,
        alpha_test: true,
        roughness: 0.8,
        ..Material::default()
    });
    let mut b = Builder::new();
    for view in 0..2 {
        let (sin, cos) = (view as f32 * PI / 2.0).sin_cos();
        let right = Vec3::new(-sin, cos, 0.0) * span.x / 2.0;
        let u = view as f32 * 0.5;
        let up = Vec3::Z * span.y;
        let mut vertex = |p: Vec3, uv: Vec2| {
            let n = (p.with_z(p.z * 0.4) / span.x + Vec3::Z * 0.6).normalize();
            // Twigs shade each other, which a flat picture cannot.
            let shade = rgb(if bare { 0x9a9a9a } else { 0xf4f4f4 });
            b.vertex(p, n, right.normalize().extend(1.0), uv, shade)
        };
        let v = [
            vertex(-right, Vec2::new(u, 1.0)),
            vertex(right, Vec2::new(u + 0.5, 1.0)),
            vertex(right + up, Vec2::new(u + 0.5, 0.0)),
            vertex(up - right, Vec2::new(u, 0.0)),
        ];
        b.indices(mat, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
    }
    (b.finish(), picture)
}
