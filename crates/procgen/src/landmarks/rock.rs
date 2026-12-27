//! Rock that the elevation model rounds off: slabs, fins, and rimrock.

use std::collections::HashMap;

use glam::{Vec2, Vec3, Vec4};
use rtd_render::Surface;
use serde::Deserialize;

use super::stage::Stage;
use super::style::Glow;
use crate::kit::{Rng, Skin, contains, polygon};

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

/// Outline of the letter in meters east and north, from the aerial photos of
/// 2022.  The letter's top points up the slope, to the southwest.
const MINES_M: [[f32; 2]; 26] = [
    [-25.6, -0.5],
    [-21.4, -5.8],
    [-4.0, -4.7],
    [-9.9, -17.2],
    [-11.5, -19.8],
    [-7.2, -25.0],
    [-4.0, -23.0],
    [-3.8, -20.5],
    [11.4, -10.1],
    [13.2, -11.9],
    [17.6, -9.5],
    [10.9, -1.6],
    [7.5, -3.9],
    [8.9, -6.6],
    [-2.1, -13.2],
    [3.9, -1.1],
    [3.9, 1.2],
    [-12.0, -0.2],
    [-0.9, 7.8],
    [0.8, 5.9],
    [4.2, 8.1],
    [-1.0, 15.9],
    [-4.6, 13.2],
    [-3.6, 10.9],
    [-20.9, 0.1],
    [-22.5, 1.8],
];

/// Whitewashed stones on the hillside above Golden, with a string of lamps
/// around the letter.
pub fn mines_m(s: &mut Stage) {
    let ring = MINES_M.map(Vec2::from);
    let next = ring.iter().cycle().skip(1);
    let sides: Vec<(Vec2, Vec2)> = ring.iter().copied().zip(next.copied()).collect();
    let ground = s.surface();
    // Distant land misses the slope by up to 1.8 m.
    let lift = if s.far() { 2.2 } else { 0.5 };
    let at = |p: Vec2, z: f32| p.extend(ground(p) + lift + z);
    let white = s.tint(Surface::Gravel, 0xeeece6);
    let mut edge = Vec::new();
    for &(a, z) in &sides {
        let n = if s.far() { 1 } else { a.distance(z) as u32 };
        for i in 0..n.max(1) {
            let p = a.lerp(z, i as f32 / n.max(1) as f32);
            let mut rng = Rng::at(p.x, p.y);
            let stray = Vec2::new(rng.range(-0.25, 0.25), rng.range(-0.25, 0.25));
            edge.push(if s.far() { p } else { p + stray });
        }
    }
    s.b.sloped(white, &polygon(&edge), |p| ground(p) + lift, true);
    if s.near() {
        let mut stone = |p: Vec2| {
            let mut rng = Rng::at(p.x * 3.0, p.y * 3.0);
            let p = p + Vec2::new(rng.range(-0.4, 0.4), rng.range(-0.4, 0.4));
            let (r, h) = (rng.range(0.16, 0.38), rng.range(0.1, 0.24));
            let skin = white.shaded(rng.range(0.82, 1.0));
            let shape = [(r, -0.3), (r * 0.8, h * 0.7), (0.0, h)];
            s.b.lathe(skin, at(p, 0.0), &shape, 5);
        };
        for &(a, z) in &sides {
            let n = (a.distance(z) / 0.6) as u32;
            (0..n).for_each(|i| stone(a.lerp(z, i as f32 / n as f32)));
        }
        for i in 0..44 * 41 {
            let p = Vec2::new((i % 44) as f32 - 25.5, (i / 44) as f32 - 24.5);
            if contains(&ring, p) {
                stone(p);
            }
        }
    }
    // Red on Valentine's Day and Christmas.
    let red = matches!(s.day, 45 | 359);
    let glow = match (red, s.far()) {
        (false, false) => Glow::White,
        (false, true) => Glow::WhiteString,
        (true, false) => Glow::Red,
        (true, true) => Glow::RedString,
    };
    for &(a, z) in &sides {
        let (a, z) = (at(a, 0.4), at(z, 0.4));
        if s.far() {
            s.b.tube(s.m.glow(glow), a, z, 1.2, 1.2, 4, false);
            continue;
        }
        // Smaller lamps would fall between pixels from a few hundred meters.
        let (r, apart) = if s.near() { (0.1, 0.65) } else { (0.2, 1.3) };
        let n = (a.distance(z) / apart).round() as u32;
        for i in 0..n {
            let c = a.lerp(z, i as f32 / n as f32);
            let shape = [(0.0, -r), (r, 0.0), (0.0, r)];
            s.b.lathe(s.m.glow(glow), c, &shape, 4);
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
