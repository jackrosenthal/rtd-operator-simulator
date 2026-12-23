//! Rock that the elevation model rounds off: slabs, fins, and rimrock.

use std::collections::HashMap;

use glam::{Vec2, Vec3, Vec4};
use rtd_render::Surface;
use serde::Deserialize;

use super::forms::bulbs;
use super::stage::Stage;
use super::style::Glow;
use crate::kit::{Rng, Skin};

/// Rows of samples from the elevation model where the ground is bare rock.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relief {
    /// Meters between samples.
    pub cell: f32,
    /// First sample, relative to the landmark.
    pub corner: [f32; 2],
    pub run: Vec<Run>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    /// Column and row of the first sample.
    pub at: [i32; 2],
    /// Decimeters above the landmark's ground, eastward.
    pub z: Vec<i32>,
}

/// Deterministic value noise in -1..1.
fn noise(p: Vec2) -> f32 {
    let cell = p.floor();
    let t = p - cell;
    let t = t * t * (Vec2::splat(3.0) - 2.0 * t);
    let h = |x: f32, y: f32| Rng::at(cell.x + x, cell.y + y).unit() * 2.0 - 1.0;
    let (a, b) = (h(0.0, 0.0), h(1.0, 0.0));
    let (c, d) = (h(0.0, 1.0), h(1.0, 1.0));
    let (p, q) = (a + (b - a) * t.x, c + (d - c) * t.x);
    p + (q - p) * t.y
}

fn rough(p: Vec2) -> f32 {
    noise(p) + noise(p * 2.7 + 9.0) * 0.45 + noise(p * 6.1 + 4.0) * 0.2
}

/// Rock face between a buried foot line and a jagged crest.  `u` runs along
/// the crest and `v` from the foot to the crest.
struct Slab {
    /// Foot at both ends, on the ground.
    foot: [Vec3; 2],
    /// Crest above the middle, relative to the middle of the foot.
    crest: Vec3,
    /// Thickness behind the face.
    thick: f32,
    /// Share of the width left at the crest.
    taper: f32,
    seed: f32,
}

fn slab(s: &mut Stage, skin: Skin, r: &Slab) {
    let (n, m) = if s.near() {
        (22, 22)
    } else if s.far() {
        (4, 5)
    } else {
        (10, 11)
    };
    let [a, z] = r.foot;
    let along = z - a;
    let w = along.length();
    let dir = along / w;
    let out = dir.cross(r.crest).normalize_or(Vec3::Z);
    let at = |i: i32, k: i32, back: bool| {
        let (u, v) = (i as f32 / n as f32, k as f32 / m as f32);
        let jag = 0.1 * rough(Vec2::new(r.seed + u * 4.0, 1.7));
        let v = v * (1.0 - 0.32 * (2.0 * u - 1.0).abs().powf(1.6) + jag);
        let spread = 1.0 - (1.0 - r.taper) * v.powf(1.4);
        let p = a + along * (0.5 + (u - 0.5) * spread) + r.crest * v;
        // Cracks run down the dip.
        let q = Vec2::new(u * w / 22.0 + r.seed, v * r.crest.length() / 40.0);
        let bump = rough(q) * w * 0.022;
        let depth = if back {
            -r.thick * (1.0 - v * 0.8)
        } else {
            bump
        };
        p + out * depth
    };
    let mut grid = Vec::new();
    for back in [false, true] {
        for k in 0..=m {
            for i in 0..=n {
                let p = at(i, k, back);
                let (dx, dy) = (
                    at(i + 1, k, back) - at(i - 1, k, back),
                    at(i, k + 1, back) - at(i, k - 1, back),
                );
                let normal = dx.cross(dy).normalize_or(out) * if back { -1.0 } else { 1.0 };
                let shade =
                    0.86 + 0.14 * noise(Vec2::new(i as f32 * 0.8 + r.seed, k as f32 * 0.25));
                let c = skin.shaded(shade).color;
                grid.push(s.b.vertex(
                    p,
                    normal,
                    dir.extend(1.0),
                    Vec2::new(p.dot(dir), p.z) / 6.0,
                    c,
                ));
            }
        }
    }
    let id = |i: i32, k: i32, back: bool| {
        grid[(k * (n + 1) + i + if back { (n + 1) * (m + 1) } else { 0 }) as usize]
    };
    let mut idx = Vec::new();
    for k in 0..m {
        for i in 0..n {
            idx.extend([
                id(i, k, false),
                id(i + 1, k, false),
                id(i + 1, k + 1, false),
            ]);
            idx.extend([
                id(i, k, false),
                id(i + 1, k + 1, false),
                id(i, k + 1, false),
            ]);
            idx.extend([id(i + 1, k, true), id(i, k, true), id(i, k + 1, true)]);
            idx.extend([
                id(i + 1, k, true),
                id(i, k + 1, true),
                id(i + 1, k + 1, true),
            ]);
        }
        for (i, j) in [(0, false), (n, true)] {
            let q = [
                id(i, k, true),
                id(i, k, false),
                id(i, k + 1, false),
                id(i, k + 1, true),
            ];
            let q = if j { [q[1], q[0], q[3], q[2]] } else { q };
            idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
        }
    }
    for i in 0..n {
        let q = [
            id(i, m, false),
            id(i + 1, m, false),
            id(i + 1, m, true),
            id(i, m, true),
        ];
        idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
    }
    s.b.indices(skin.mat, &idx);
}

fn stone(s: &Stage, color: u32) -> Skin {
    s.m.tint(Surface::Rock, crate::kit::rgb(color))
}

/// Dark basalt cap over downtown Golden.
pub fn castle_rock(s: &mut Stage) {
    relief(s, 0x6b5e52);
    let basalt = stone(s, 0x5d5148);
    let n = if s.far() { 8 } else { 20 };
    let rim = |i: i32, k: f32| {
        let a = i.rem_euclid(n) as f32 / n as f32 * std::f32::consts::TAU;
        let r = (32.0 + 7.0 * noise(Vec2::new(a.cos() * 2.0 + 5.0, a.sin() * 2.0))) * k;
        Vec2::new(a.cos() * r * 1.15, a.sin() * r)
    };
    let top = 24.0;
    for i in 0..n {
        let (a, z) = (rim(i, 1.12), rim(i + 1, 1.12));
        let (b, y) = (rim(i, 0.94), rim(i + 1, 0.94));
        let h = |i: i32| top + 2.5 * noise(Vec2::new(i.rem_euclid(n) as f32 * 0.9, 3.0));
        let (ga, gz) = (s.ground(a) - 4.0, s.ground(z) - 4.0);
        // Columns read as shaded vertical facets.
        let skin = basalt.shaded(0.8 + 0.2 * (i % 3) as f32 / 2.0);
        s.b.quad(
            skin,
            [
                a.extend(ga),
                z.extend(gz),
                y.extend(h(i + 1)),
                b.extend(h(i)),
            ],
        );
        s.b.tri(
            basalt,
            [
                b.extend(h(i)),
                y.extend(h(i + 1)),
                Vec3::new(0.0, 0.0, top + 2.0),
            ],
        );
    }
}

/// Whitewashed stones on the hillside, with bulbs at night.
pub fn mines_m(s: &mut Stage) {
    // Lies on the slope that faces east over Golden, 104 by 107 feet.
    let (w, h) = (31.7, 32.6);
    let g = |p: Vec2| s.ground(p);
    // Height rises to the west, so the letter's top points west.
    let at = |u: f32, v: f32| {
        let p = Vec2::new(-(v - 0.5) * h, (u - 0.5) * w);
        p.extend(g(p) + 0.45)
    };
    let strokes = [
        [[0.06, 0.0], [0.06, 1.0]],
        [[0.06, 1.0], [0.5, 0.3]],
        [[0.5, 0.3], [0.94, 1.0]],
        [[0.94, 1.0], [0.94, 0.0]],
    ];
    let quads: Vec<[Vec3; 4]> = strokes
        .iter()
        .flat_map(|[a, z]| {
            let (a, z) = (Vec2::from(*a), Vec2::from(*z));
            let side = (z - a).perp().normalize() * 0.075;
            let n = if s.far() { 1 } else { 8 };
            (0..n).map(move |i| {
                let (p, q) = (
                    a.lerp(z, i as f32 / n as f32),
                    a.lerp(z, (i + 1) as f32 / n as f32),
                );
                [p - side, q - side, q + side, p + side].map(|c| (c.x, c.y))
            })
        })
        .map(|q| q.map(|(u, v)| at(u, v)))
        .collect();
    let paths: Vec<[Vec3; 2]> = strokes
        .iter()
        .map(|[a, z]| [at(a[0], a[1]), at(z[0], z[1])].map(|p| p + Vec3::Z * 0.4))
        .collect();
    let white = s.matte(0xf4f3ee);
    for q in quads {
        let n = (q[1] - q[0]).cross(q[2] - q[0]);
        let q = if n.z < 0.0 {
            [q[3], q[2], q[1], q[0]]
        } else {
            q
        };
        s.b.quad(white, q);
    }
    for [a, z] in paths {
        if s.far() {
            // Wide enough to read across the valley.
            s.b.tube(s.m.glow(Glow::Bulb), a, z, 0.12, 0.12, 4, false);
        } else {
            bulbs(s, a, z, 1.2, 0.12, Glow::Bulb);
        }
    }
}

/// Bare rock where the elevation model is steep.  Terrain meshes are too
/// coarse for slabs and rims, so this cloth lies a little above them.
pub fn relief(s: &mut Stage, color: u32) {
    let Some(r) = s.relief else {
        return;
    };
    let cells: usize = r.run.iter().map(|q| q.z.len()).sum();
    // Coarser grids keep the highest sample of each block, so fins survive.
    let step = match (s.near(), s.far()) {
        (true, _) => 1,
        (_, true) => ((cells as f32 * 2.0 / 700.0).sqrt().ceil() as i32).max(3),
        _ => 2,
    };
    let mut grid: HashMap<[i32; 2], (Vec2, f32)> = HashMap::new();
    for q in &r.run {
        for (k, z) in q.z.iter().enumerate() {
            let [i, j] = [q.at[0] + k as i32, q.at[1]];
            let p = Vec2::from(r.corner) + Vec2::new(i as f32, j as f32) * r.cell;
            let e = grid
                .entry([i.div_euclid(step), j.div_euclid(step)])
                .or_insert((p, f32::MIN));
            if *z as f32 > e.1 {
                *e = (p, *z as f32);
            }
        }
    }
    let lift = if step == 1 { 1.2 } else { 3.0 };
    let at = |k: [i32; 2]| grid.get(&k).map(|(p, z)| p.extend(z / 10.0 + lift));
    let skin = stone(s, color);
    let mut keys: Vec<[i32; 2]> = grid.keys().copied().collect();
    keys.sort_unstable();
    let mut ids = HashMap::new();
    for &[i, j] in &keys {
        let p = at([i, j]).unwrap();
        let d = |a: [i32; 2], z: [i32; 2]| at(z).unwrap_or(p) - at(a).unwrap_or(p);
        let n = d([i - 1, j], [i + 1, j])
            .cross(d([i, j - 1], [i, j + 1]))
            .normalize_or(Vec3::Z);
        // Dark water streaks run down the slabs.
        let q = p.truncate() / 24.0;
        let k = 0.9 + 0.16 * noise(Vec2::new(q.x * 0.35, q.y * 1.6)) + 0.08 * noise(q * 3.0);
        let uv = Vec2::new(p.y, p.z + p.x) / 8.0;
        let id = s.b.vertex(
            p,
            n,
            Vec4::new(0.0, 1.0, 0.0, 1.0),
            uv,
            skin.shaded(k).color,
        );
        ids.insert([i, j], id);
    }
    let mut idx = Vec::new();
    for &[i, j] in &keys {
        let q = [[i, j], [i + 1, j], [i + 1, j + 1], [i, j + 1]].map(|k| ids.get(&k).copied());
        match q {
            [Some(a), Some(b), Some(c), Some(d)] => idx.extend([a, b, c, a, c, d]),
            [Some(a), Some(b), None, Some(d)] => idx.extend([a, b, d]),
            [Some(a), Some(b), Some(c), None] => idx.extend([a, b, c]),
            [None, Some(b), Some(c), Some(d)] => idx.extend([b, c, d]),
            [Some(a), None, Some(c), Some(d)] => idx.extend([a, c, d]),
            _ => {}
        }
    }
    s.b.indices(skin.mat, &idx);
}

/// Leaning finger of red sandstone.
pub fn devils_thumb(s: &mut Stage) {
    let red = stone(s, 0x9c6a58);
    let g = s.ground(Vec2::ZERO);
    for (x, w, rise, lean, seed) in [
        (0.0, 34.0, 62.0, -16.0, 3.0),
        (26.0, 60.0, 34.0, -26.0, 8.0),
    ] {
        slab(
            s,
            red,
            &Slab {
                foot: [
                    Vec3::new(x + 8.0, -w / 2.0, g - 8.0),
                    Vec3::new(x + 8.0, w / 2.0, g - 8.0),
                ],
                crest: Vec3::new(lean, 0.0, rise),
                thick: 16.0,
                taper: 0.55,
                seed,
            },
        );
    }
}
