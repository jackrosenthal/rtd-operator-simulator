//! Rock that the elevation model rounds off: slabs, fins, and rimrock.

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::forms::bulbs;
use super::stage::Stage;
use super::style::Glow;
use crate::kit::{Rng, Skin};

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

/// Slabs of Fountain sandstone, dipping east at about 50 degrees.
pub fn flatirons(s: &mut Stage) {
    // From north to south: center of the foot, width, rise, and horizontal
    // run of the dip, in meters from the entry's position.
    let slabs: [(f32, f32, f32, f32, f32); 6] = [
        (170.0, 700.0, 210.0, 215.0, 185.0),
        (150.0, 470.0, 180.0, 235.0, 200.0),
        (120.0, 150.0, 260.0, 330.0, 270.0),
        (70.0, -170.0, 170.0, 240.0, 210.0),
        (20.0, -400.0, 180.0, 225.0, 190.0),
        (180.0, 250.0, 90.0, 110.0, 100.0),
    ];
    let red = stone(s, 0xa8765c);
    for (i, (x, y, w, rise, run)) in slabs.into_iter().enumerate() {
        let (a, z) = (Vec2::new(x, y - w / 2.0), Vec2::new(x - 12.0, y + w / 2.0));
        let g = s.ground(a.midpoint(z));
        let top = Vec2::new(x - run, y);
        // The crest stands clear of the mountain behind.
        let crest = (s.ground(top) - g + 26.0).max(rise);
        slab(
            s,
            red,
            &Slab {
                foot: [a.extend(g - 6.0), z.extend(g - 6.0)],
                crest: Vec3::new(-run, 0.0, crest),
                thick: 34.0,
                taper: if i == 2 { 0.3 } else { 0.42 },
                seed: i as f32 * 7.3,
            },
        );
    }
}

/// Ship Rock and Creation Rock, on both sides of the stage.
pub fn red_rocks(s: &mut Stage) {
    let red = stone(s, 0xb5654a);
    for (i, (x, y, l, rise, lean)) in [
        (60.0, -125.0, 190.0, 88.0, -60.0),
        (-20.0, 85.0, 170.0, 90.0, -62.0),
        (120.0, 10.0, 60.0, 26.0, -18.0),
        (170.0, 230.0, 120.0, 45.0, -34.0),
        (-150.0, -260.0, 130.0, 52.0, -40.0),
    ]
    .into_iter()
    .enumerate()
    {
        let (a, z) = (
            Vec2::new(x + 10.0, y - l / 2.0),
            Vec2::new(x - 10.0, y + l / 2.0),
        );
        let g = s.ground(a.midpoint(z));
        slab(
            s,
            red,
            &Slab {
                foot: [a.extend(g - 5.0), z.extend(g - 5.0)],
                crest: Vec3::new(lean, 0.0, rise),
                thick: 30.0,
                taper: 0.62,
                seed: 40.0 + i as f32 * 5.1,
            },
        );
    }
}

/// Dark basalt cap over downtown Golden.
pub fn castle_rock(s: &mut Stage) {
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
