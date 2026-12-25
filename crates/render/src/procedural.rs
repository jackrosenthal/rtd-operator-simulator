//! Stand-ins for the photographed surfaces, so that the renderer runs
//! without downloads.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};
use rayon::prelude::*;

use crate::material::{Surface, SurfaceInfo};
use crate::surfaces::{SurfaceImages, encode};

/// One texel: height, tint relative to the average, roughness relative to
/// the average, and a second color's share.
#[derive(Clone, Copy)]
struct Texel {
    height: f32,
    shade: f32,
    rough: f32,
    metal: f32,
    tint: Vec3,
}

impl Texel {
    fn new(height: f32, shade: f32) -> Self {
        Self {
            height,
            shade,
            rough: 1.0,
            metal: 1.0,
            tint: Vec3::ONE,
        }
    }
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x8da6_b343)
        .wrapping_add((y as u32).wrapping_mul(0xd816_3841))
        .wrapping_add(seed.wrapping_mul(0xcb1a_b31f));
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Value noise that repeats every `period` cells.
fn noise(p: Vec2, period: i32, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let (x, y) = (i.x as i32, i.y as i32);
    let h = |dx: i32, dy: i32| {
        hash(
            (x + dx).rem_euclid(period),
            (y + dy).rem_euclid(period),
            seed,
        )
    };
    let a = h(0, 0) + (h(1, 0) - h(0, 0)) * u.x;
    let b = h(0, 1) + (h(1, 1) - h(0, 1)) * u.x;
    a + (b - a) * u.y
}

fn fbm(uv: Vec2, frequency: i32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut total, mut f) = (0.0, 0.5, 0.0, frequency);
    for o in 0..octaves {
        sum += noise(uv * f as f32, f, seed + o) * amp;
        total += amp;
        amp *= 0.55;
        f *= 2;
    }
    sum / total
}

/// Distances to the nearest two feature points, and the nearest cell's hash.
fn cells(uv: Vec2, frequency: i32, seed: u32) -> (f32, f32, f32) {
    let p = uv * frequency as f32;
    let i = p.floor();
    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0.0);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (i.x as i32 + dx, i.y as i32 + dy);
            let (wx, wy) = (cx.rem_euclid(frequency), cy.rem_euclid(frequency));
            let q = Vec2::new(
                cx as f32 + hash(wx, wy, seed),
                cy as f32 + hash(wx, wy, seed + 1),
            );
            let d = q.distance(p);
            if d < d1 {
                (d2, d1, id) = (d1, d, hash(wx, wy, seed + 2));
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2, id)
}

/// Distance from the nearest feature point, the point's hash, and the way from
/// there.
fn nearest(uv: Vec2, frequency: i32, seed: u32) -> (f32, f32, Vec2) {
    let p = uv * frequency as f32;
    let i = p.floor().as_ivec2();
    let mut best = (9.0f32, 0.0, Vec2::ZERO);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (i.x + dx, i.y + dy);
            let (wx, wy) = (cx.rem_euclid(frequency), cy.rem_euclid(frequency));
            let shift = Vec2::new(hash(wx, wy, seed), hash(wx, wy, seed + 1));
            let out = p - Vec2::new(cx as f32, cy as f32) - shift;
            if out.length() < best.0 {
                best = (out.length(), hash(wx, wy, seed + 2), out);
            }
        }
    }
    best
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Running bond of `cols` x `rows` blocks.  Returns the distance from the
/// joint in block heights, and the block's hash.
fn bond(uv: Vec2, cols: i32, rows: i32, shift: f32, aspect: f32) -> (f32, f32, Vec2) {
    let y = uv.y * rows as f32;
    let row = y.floor();
    let x = uv.x * cols as f32 + if row as i32 % 2 == 1 { shift } else { 0.0 };
    let col = x.floor();
    let f = Vec2::new(x - col, y - row);
    let dx = f.x.min(1.0 - f.x) * aspect;
    let dy = f.y.min(1.0 - f.y);
    let id = hash((col as i32).rem_euclid(cols), row as i32, 5);
    (dx.min(dy), id, f)
}

fn aggregate(uv: Vec2, seed: u32, contrast: f32) -> Texel {
    let (a1, a2, id) = cells(uv, 190, seed);
    let (b1, _, id2) = cells(uv, 90, seed + 9);
    let stone = smooth(0.0, 0.35, a2 - a1);
    let big = smooth(0.42, 0.2, b1);
    let wide = fbm(uv, 4, 5, seed + 20);
    let shade = 1.0
        + contrast * ((id - 0.5) * 0.7 * stone + big * (id2 - 0.35) * 0.8 - (1.0 - stone) * 0.25)
        + (wide - 0.5) * 0.3;
    Texel {
        rough: 1.0 + (0.5 - stone) * 0.08,
        ..Texel::new(0.45 * stone + 0.35 * big * id2 + 0.2 * wide, shade)
    }
}

fn concrete(uv: Vec2, seed: u32) -> Texel {
    let broad = fbm(uv, 3, 6, seed);
    let fine = fbm(uv, 64, 3, seed + 10);
    let (d, _, id) = cells(uv, 60, seed + 20);
    let pit = if id > 0.8 { smooth(0.16, 0.05, d) } else { 0.0 };
    Texel::new(
        0.6 + (fine - 0.5) * 0.35 - pit * 0.5,
        1.0 + (broad - 0.5) * 0.38 + (fine - 0.5) * 0.16 - pit * 0.25,
    )
}

fn masonry(uv: Vec2, cols: i32, rows: i32, aspect: f32, vary: f32, seed: u32) -> Texel {
    let warp = Vec2::new(fbm(uv, 24, 2, seed), fbm(uv, 24, 2, seed + 5)) - 0.5;
    let (d, id, _) = bond(uv + warp * 0.004, cols, rows, 0.5, aspect);
    let face = smooth(0.06, 0.13, d);
    let grain = fbm(uv, 90, 3, seed + 8);
    let brick = 1.0 + (id - 0.5) * vary + (grain - 0.5) * 0.35;
    let mortar = 1.25 + (grain - 0.5) * 0.3;
    let hue = (id * 7.13).fract() - 0.5;
    Texel {
        tint: Vec3::ONE.lerp(Vec3::new(1.0 + hue * 0.12, 1.0, 1.0 - hue * 0.12), face)
            * if face < 0.5 {
                Vec3::new(0.94, 1.06, 1.12)
            } else {
                Vec3::ONE
            },
        ..Texel::new(
            face * (0.7 + 0.2 * id) + grain * 0.12,
            mortar + (brick - mortar) * face,
        )
    }
}

fn stones(uv: Vec2, frequency: i32, seed: u32, vary: f32) -> Texel {
    let (d1, d2, id) = cells(uv, frequency, seed);
    let (e1, e2, id2) = cells(uv, frequency * 2 + 1, seed + 7);
    let dome = (1.0 - d1).max(0.0) * smooth(0.0, 0.2, d2 - d1);
    let small = (1.0 - e1).max(0.0) * smooth(0.0, 0.25, e2 - e1) * 0.55;
    let (h, i) = if dome > small {
        (dome, id)
    } else {
        (small, id2)
    };
    let grain = fbm(uv, 80, 3, seed + 3);
    Texel::new(
        h,
        (0.45 + 0.75 * smooth(0.05, 0.5, h)) * (1.0 + (i - 0.5) * vary) + (grain - 0.5) * 0.25,
    )
}

fn planks(uv: Vec2, rows: i32, lap: bool, seed: u32) -> Texel {
    let y = uv.y * rows as f32;
    let row = y.floor();
    let f = y - row;
    let id = hash(row as i32, 0, seed);
    let grain = fbm(Vec2::new(uv.x * 0.25 + id, uv.y * 4.0), 16, 4, seed + 2);
    let gap = if lap {
        smooth(0.0, 0.07, f)
    } else {
        smooth(0.0, 0.04, f.min(1.0 - f))
    };
    // Lapped boards tilt outward toward the bottom edge.
    let height = if lap { 0.3 + 0.6 * (1.0 - f) } else { 0.7 } * gap + grain * 0.05;
    Texel::new(
        height,
        (0.55 + 0.45 * gap) * (1.0 + (id - 0.5) * 0.12 + (grain - 0.5) * 0.25),
    )
}

fn metal(uv: Vec2, seed: u32) -> Texel {
    let smudge = fbm(uv, 5, 5, seed);
    Texel {
        rough: 0.85 + smudge * 0.3,
        ..Texel::new(
            0.5 + (fbm(uv, 40, 2, seed + 3) - 0.5) * 0.05,
            1.0 + (smudge - 0.5) * 0.1,
        )
    }
}

fn blades(uv: Vec2, seed: u32) -> Texel {
    let (mut best, mut shade) = (0.0f32, 0.6);
    for k in 0..3 {
        let turn = k as f32 * 1.05 + 0.3;
        let warp = noise(uv * 24.0, 24, seed + k) * 0.9;
        // Integer slopes keep the pattern tiling.
        let (a, b) = ((turn.cos() * 150.0).round(), (turn.sin() * 150.0).round());
        let across = uv.x * a + uv.y * b + warp * 5.0;
        let strand = 1.0 - ((across.rem_euclid(1.0)) - 0.5).abs() * 2.0;
        let clump = noise(uv * 70.0, 70, seed + 30 + k);
        let h = strand * (0.35 + 0.65 * clump);
        if h > best {
            best = h;
            shade = 0.45 + 0.8 * h + (clump - 0.5) * 0.5;
        }
    }
    let wide = fbm(uv, 4, 4, seed + 60);
    let dry = smooth(
        0.52,
        0.8,
        noise(uv * 60.0, 60, seed + 70) * 0.6 + wide * 0.4,
    );
    Texel {
        tint: Vec3::ONE.lerp(Vec3::new(1.45, 1.12, 0.95), dry * 0.7),
        ..Texel::new(best, shade * (0.75 + 0.5 * wide))
    }
}

/// A dry mountainside from above: soil, broken granite, bunches of straw, and
/// sage.
fn scrub(uv: Vec2, seed: u32) -> Texel {
    let wide = fbm(uv, 3, 4, seed);
    let grain = fbm(uv, 60, 3, seed + 10);
    let fine = fbm(uv, 150, 2, seed + 90);
    let mut t = Texel {
        tint: Vec3::new(1.12, 0.98, 0.80),
        ..Texel::new(
            0.10 * grain + 0.12 * wide,
            0.72 + 0.35 * grain + 0.4 * (wide - 0.5),
        )
    };
    let lay = |t: &mut Texel, k: f32, tint: Vec3, shade: f32, height: f32| {
        t.tint = t.tint.lerp(tint, k);
        t.shade += (shade - t.shade) * k;
        t.height += (height - t.height) * k;
    };
    // Cells across, the share of cells left empty, and the radius in cells.
    for (k, (f, empty, radius)) in [
        (90, 0.66, 0.36),
        (36, 0.74, 0.38),
        (15, 0.74, 0.40),
        (8, 0.80, 0.36),
    ]
    .into_iter()
    .enumerate()
    {
        let (_, id, d) = nearest(uv, f, seed + 20 + 10 * k as u32);
        if id <= empty {
            continue;
        }
        let own = (id * 4096.0) as i32;
        let q = (0..5)
            .map(|k| {
                let a = id * 44.0 + k as f32 * 1.2566 + hash(own, k, 9) * 0.9;
                d.dot(Vec2::from_angle(a)) * (1.0 + 0.5 * hash(own, k, 11))
            })
            .fold(0.0, f32::max);
        let r = radius * (0.55 + 0.45 * (id - empty) / (1.0 - empty));
        let on = smooth(r, r * 0.86, q);
        t.shade *= 1.0 - 0.5 * smooth(r * 1.6, r, q) * (1.0 - on);
        let facet = (1.0 - q / r).clamp(0.0, 1.0);
        let pale = 1.05 + 0.5 * hash(own, 2, 5) + 0.35 * (grain - 0.5);
        let high = 0.25 + (9.0 / f as f32).min(0.6) * (facet * 2.2).min(0.8);
        lay(&mut t, on, Vec3::new(1.02, 1.0, 0.98), pale, high);
    }
    let straw = Vec3::new(1.12, 1.02, 0.74);
    let sage = Vec3::new(0.97, 1.0, 0.87);
    let shrub = Vec3::new(0.86, 0.93, 0.77);
    for (f, empty, radius, layer, tint, shade) in [
        (44, 0.45, 0.60, 80, straw, 0.86),
        (26, 0.50, 0.62, 60, straw, 0.95),
        (17, 0.82, 0.52, 70, sage, 0.70),
        (11, 0.86, 0.42, 95, shrub, 0.52),
    ] {
        let (d, id, out) = nearest(uv, f, seed + layer);
        if id + (wide - 0.5) * 1.1 <= empty {
            continue;
        }
        const BLADES: i32 = 72;
        let turn = out.to_angle().rem_euclid(TAU) / TAU;
        let blade = Vec2::new(turn * BLADES as f32, d * 2.0 + id * 50.0);
        let strand = 0.6 * noise(blade, BLADES, seed + layer + 3) + 0.4 * fine;
        let own = 0.55 + 0.6 * hash((id * 4096.0) as i32, 7, 3);
        let r = radius * own * (0.35 + 1.1 * strand);
        let on = smooth(r, r * 0.6, d);
        t.shade *= 1.0 - 0.45 * smooth(r * 1.6, r * 0.8, d) * (1.0 - on);
        let edge = (d / r).min(1.0);
        let dome = (1.0 - edge * edge) * (0.5 + 0.5 * strand);
        let light = shade * (0.3 + strand + 0.2 * edge);
        let high = 0.25 + 0.75 * dome * (14.0 / f as f32).min(1.0);
        lay(&mut t, on * 0.9, tint, light, high);
    }
    t
}

fn texel(s: Surface, uv: Vec2) -> Texel {
    use Surface::*;
    let seed = s as u32 * 101;
    match s {
        AsphaltNew => aggregate(uv, seed, 0.55),
        Asphalt => aggregate(uv, seed, 0.6),
        AsphaltWorn => {
            let mut t = aggregate(uv, seed, 0.75);
            t.shade += (fbm(uv, 6, 4, seed + 50) - 0.5) * 0.35;
            t
        }
        AsphaltCracked => {
            let mut t = aggregate(uv, seed, 0.65);
            let warp = Vec2::new(fbm(uv, 8, 4, seed + 60), fbm(uv, 8, 4, seed + 70)) - 0.5;
            let (d1, d2, _) = cells(uv + warp * 0.14, 5, seed + 80);
            let crack = smooth(0.035, 0.008, d2 - d1) * smooth(0.35, 0.6, fbm(uv, 3, 3, seed + 90));
            t.height = t.height * 0.7 + 0.3 - crack * 0.8;
            t.shade *= 1.0 - crack * 0.7;
            t
        }
        ConcreteRoad | ConcreteWall | Plaster => {
            let mut t = concrete(uv, seed);
            if s == Plaster {
                t.shade = 1.0 + (t.shade - 1.0) * 0.4;
            }
            t
        }
        Sidewalk => {
            let mut t = concrete(uv, seed);
            let f = (uv * 2.0).fract();
            let d = f.min(1.0 - f).min_element() * 1.5;
            let joint = smooth(0.012, 0.004, d);
            t.height = t.height * (1.0 - joint) + smooth(0.0, 0.03, d) * 0.15;
            t.shade *= 1.0 - joint * 0.55;
            t.shade *= 1.0 + 0.08 * (hash((uv.x * 2.0) as i32, (uv.y * 2.0) as i32, 3) - 0.5);
            t
        }
        ConcretePanel => {
            let mut t = concrete(uv, seed);
            let d = uv.min(1.0 - uv).min_element() * 4.0;
            let joint = smooth(0.016, 0.006, d);
            let f = (uv * 2.0).fract() - 0.5;
            let hole = smooth(0.012, 0.007, f.length());
            t.height -= joint * 0.7 + hole * 0.5;
            t.shade *= 1.0 - joint * 0.6 - hole * 0.5;
            t
        }
        ConcreteBlock => {
            let mut t = masonry(uv, 5, 10, 2.0, 0.1, seed);
            t.tint = Vec3::ONE;
            t
        }
        Pavers => masonry(uv, 10, 20, 2.0, 0.5, seed),
        GranitePavers => {
            let mut t = masonry(uv, 4, 8, 2.0, 0.22, seed);
            t.shade += (noise(uv * 256.0, 256, seed) - 0.5) * 0.35;
            t.height = 0.5 + (t.height - 0.5) * 0.4;
            t
        }
        TactilePaving => {
            let f = (uv * 10.0).fract() - 0.5;
            let dome = smooth(0.32, 0.18, f.length());
            Texel::new(
                dome,
                0.92 + 0.16 * dome + (fbm(uv, 20, 3, seed) - 0.5) * 0.2,
            )
        }
        BrickRed | BrickBrown | BrickTan => masonry(uv, 10, 30, 3.0, 0.5, seed),
        BrickPainted => {
            let mut t = masonry(uv, 10, 30, 3.0, 0.05, seed);
            t.shade = 1.0 + (t.shade - 1.0) * 0.25;
            t.tint = Vec3::ONE;
            t
        }
        Stucco => {
            let f = fbm(uv, 48, 4, seed);
            Texel::new(
                f,
                1.0 + (f - 0.5) * 0.3 + (fbm(uv, 3, 4, seed + 9) - 0.5) * 0.18,
            )
        }
        SidingPainted => {
            let mut t = planks(uv, 16, true, seed);
            t.shade = 1.0 + (t.shade - 1.0) * 0.55;
            t
        }
        SidingWood => planks(uv, 12, true, seed),
        WoodPlanks => planks(uv, 14, false, seed),
        Stone => {
            let mut t = masonry(uv, 4, 9, 2.0, 0.55, seed);
            t.height += (fbm(uv, 12, 4, seed + 4) - 0.5) * 0.5;
            t
        }
        Granite => {
            let (_, _, id) = cells(uv, 150, seed);
            let (_, _, id2) = cells(uv, 70, seed + 4);
            Texel::new(0.5, 0.72 + 0.4 * id + 0.2 * id2)
        }
        MetalCorrugated => {
            let wave = (uv.x * 24.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let mut t = metal(uv, seed);
            t.height = wave;
            t.shade *= 0.88 + 0.2 * wave;
            t
        }
        MetalPanel => {
            let mut t = metal(uv, seed);
            let d = (uv.x.min(1.0 - uv.x)).min(uv.y.min(1.0 - uv.y)) * 2.0;
            let joint = smooth(0.012, 0.004, d);
            t.height -= joint * 0.5;
            t.shade *= 1.0 - joint * 0.7;
            t
        }
        MetalBrushed => {
            let line = noise(Vec2::new(uv.x * 4.0, uv.y * 256.0), 256, seed);
            let mut t = metal(uv, seed);
            t.height = line * 0.3;
            t.shade += (line - 0.5) * 0.12;
            t.rough += (line - 0.5) * 0.3;
            t
        }
        MetalPainted => {
            let f = fbm(uv, 90, 2, seed);
            let mut t = metal(uv, seed);
            t.height = f * 0.4;
            t
        }
        Plastic => {
            // Leather grain of molded panels: flat pebbles between creases.
            let (d1, d2, id) = cells(uv, 280, seed);
            let crease = smooth(0.0, 0.32, d2 - d1);
            let wide = fbm(uv, 6, 4, seed + 9);
            Texel {
                rough: 0.8 + 0.4 * wide + 0.12 * (1.0 - crease),
                ..Texel::new(
                    0.35 * crease + 0.1 * id,
                    0.86 + 0.12 * crease + 0.12 * (wide - 0.5),
                )
            }
        }
        MetalGalvanized => {
            let (d1, d2, id) = cells(uv, 22, seed);
            let mut t = metal(uv, seed);
            t.shade += (id - 0.5) * 0.22 * smooth(0.0, 0.1, d2 - d1);
            t.rough += (id - 0.5) * 0.3;
            t
        }
        MetalRusty => {
            let f = fbm(uv, 6, 6, seed);
            let g = fbm(uv, 40, 4, seed + 8);
            Texel {
                tint: Vec3::ONE.lerp(Vec3::new(1.5, 0.85, 0.55), smooth(0.4, 0.65, f)),
                metal: 1.0 - smooth(0.35, 0.6, f),
                ..Texel::new(f * 0.5 + g * 0.5, 0.55 + 0.9 * g)
            }
        }
        MetalTread => {
            let p = uv * 16.0;
            let i = p.floor();
            let f = p - i - 0.5;
            let turn = if (i.x as i32 + i.y as i32) % 2 == 0 {
                Vec2::new(f.x + f.y, f.x - f.y)
            } else {
                Vec2::new(f.x - f.y, f.x + f.y)
            };
            let bar = smooth(1.0, 0.7, (turn * Vec2::new(1.5, 5.5)).length());
            let mut t = metal(uv, seed);
            t.height = bar;
            t.shade *= 0.85 + 0.3 * bar;
            t
        }
        RoofShingle => {
            let (_, id, f) = bond(uv, 10, 21, 0.5, 2.0);
            let tab = smooth(0.0, 0.03, f.x.min(1.0 - f.x)) * smooth(0.0, 0.1, f.y);
            let grit = noise(uv * 256.0, 256, seed);
            Texel::new(
                (1.0 - f.y) * 0.6 * tab + grit * 0.15,
                (0.6 + 0.4 * tab) * (1.0 + (id - 0.5) * 0.45) + (grit - 0.5) * 0.3,
            )
        }
        RoofTile => {
            let y = uv.y * 6.0;
            let f = y.fract();
            let barrel = (uv.x * 10.0 * std::f32::consts::PI).sin().abs();
            let id = hash((uv.x * 10.0) as i32, y as i32, seed);
            Texel::new(
                barrel * 0.7 + (1.0 - f) * 0.3,
                (0.5 + 0.55 * barrel)
                    * (0.75 + 0.25 * smooth(0.0, 0.1, f))
                    * (1.0 + (id - 0.5) * 0.4),
            )
        }
        RoofMembrane => {
            let mut t = concrete(uv, seed);
            let seam = smooth(
                0.02,
                0.008,
                (uv.x * 2.0).fract().min(1.0 - (uv.x * 2.0).fract()),
            );
            t.height = 0.5 + seam * 0.2 + (t.height - 0.5) * 0.3;
            t.shade *= 1.0 - seam * 0.15;
            t
        }
        RoofGravel => stones(uv, 64, seed, 0.5),
        Gravel => stones(uv, 44, seed, 0.55),
        Ballast => stones(uv, 22, seed, 0.5),
        Mulch => {
            let warp = Vec2::new(fbm(uv, 12, 2, seed), fbm(uv, 12, 2, seed + 5)) - 0.5;
            stones(uv * Vec2::new(1.0, 1.0) + warp * 0.12, 30, seed, 0.9)
        }
        Dirt => {
            let f = fbm(uv, 8, 6, seed);
            let (d, _, id) = cells(uv, 40, seed + 6);
            let pebble = if id > 0.7 { smooth(0.3, 0.1, d) } else { 0.0 };
            Texel::new(f * 0.6 + pebble * 0.4, 0.72 + 0.55 * f + pebble * 0.2)
        }
        Rock => {
            let f = fbm(uv, 4, 7, seed);
            let ridge = 1.0 - (fbm(uv, 6, 6, seed + 20) * 2.0 - 1.0).abs();
            Texel::new(f * 0.5 + ridge * 0.5, 0.45 + 0.45 * f + 0.4 * ridge)
        }
        Grass | GrassDry => blades(uv, seed),
        Scrub => scrub(uv, seed),
        Snow => {
            let f = fbm(uv, 5, 6, seed);
            Texel::new(f, 0.97 + 0.05 * f)
        }
        Bark | BarkPlates => {
            let p = Vec2::new(uv.x, uv.y * 0.25);
            let ridge = 1.0 - (fbm(p, 16, 5, seed) * 2.0 - 1.0).abs() * 2.2;
            let r = ridge.max(0.0);
            Texel::new(r, 0.45 + 0.75 * r + (fbm(uv, 40, 3, seed + 9) - 0.5) * 0.3)
        }
        Rubber => {
            let f = fbm(uv, 60, 3, seed);
            Texel::new(f * 0.4, 1.0 + (f - 0.5) * 0.25)
        }
        Fabric => {
            let p = uv * 64.0;
            let over = (p.x.floor() + p.y.floor()) as i32 % 2 == 0;
            let f = p.fract() - 0.5;
            let thread = 1.0 - if over { f.y } else { f.x }.abs() * 2.0;
            Texel::new(
                thread * if over { 1.0 } else { 0.7 },
                0.7 + 0.45 * thread + (fbm(uv, 8, 3, seed) - 0.5) * 0.2,
            )
        }
        FloorVinyl => {
            let (d, _, id) = cells(uv, 110, seed);
            let fleck = if id > 0.6 { smooth(0.35, 0.2, d) } else { 0.0 };
            Texel::new(0.5, 0.95 + fleck * (id - 0.6) * 1.6)
        }
        RoadPaint => {
            let mut t = aggregate(uv, seed, 0.12);
            t.shade = 1.0 + (t.shade - 1.0) * 0.5;
            t
        }
    }
}

/// Distances to a long crack and to a small one, in tiles, but stretched
/// where the noise which bends the cracks is uneven.
fn cracks(uv: Vec2) -> Vec2 {
    let warp = Vec2::new(fbm(uv, 5, 6, 60), fbm(uv, 5, 6, 70)) - 0.5;
    let (a, b, _) = cells(uv + warp * 0.3, 2, 80);
    let (c, d, _) = cells(uv + warp * 0.16, 13, 90);
    Vec2::new((b - a) / 4.0, (d - c) / 13.0)
}

/// Replaces the occlusion in `orm` with a few long cracks, each in a web of
/// small ones which thins out to the sides.
pub(crate) fn webs(orm: &mut [u8], size: u32) {
    let n = size as usize;
    let uv = |x: usize, y: usize| Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / n as f32;
    let far: Vec<Vec2> = (0..n * n)
        .into_par_iter()
        .map(|i| cracks(uv(i % n, i / n)))
        .collect();
    let at = |x: usize, y: usize| far[y % n * n + x % n];
    let rows = orm.par_chunks_exact_mut(n * 4).enumerate();
    rows.for_each(|(y, row)| {
        for (x, t) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let uv = uv(x, y);
            let across = (at(x + 1, y) - at(x + n - 1, y)) * n as f32 / 2.0;
            let along = (at(x, y + 1) - at(x, y + n - 1)) * n as f32 / 2.0;
            let slope = (across * across + along * along).map(f32::sqrt);
            // Even widths, in spite of the stretching.
            let even = at(x, y) / slope.max(Vec2::splat(0.3));
            let wide = fbm(uv, 3, 3, 95);
            let near = smooth(0.19, 0.03, at(x, y).x * 2.0 + (wide - 0.5) * 0.35);
            let web = smooth(0.0016, 0.0004, even.y) * near;
            let long = smooth(0.002, 0.0007, even.x * (0.6 + wide * 0.8))
                * smooth(0.2, 0.4, fbm(uv, 4, 3, 99));
            t[0] = ((1.0 - long.max(web * 0.8)) * 255.0) as u8;
        }
    });
}

/// Meters of relief the height map spans.
fn relief(s: Surface) -> f32 {
    use Surface::*;
    match s {
        Ballast | RoofTile => 0.05,
        Rock | Scrub => 0.12,
        Gravel | Mulch | Stone | RoofShingle | SidingPainted | SidingWood => 0.02,
        Bark | BarkPlates | Grass | GrassDry | MetalCorrugated => 0.022,
        BrickRed | BrickBrown | BrickTan | ConcreteBlock | Pavers | RoofGravel => 0.008,
        Dirt | Snow => 0.02,
        TactilePaving | MetalTread => 0.004,
        AsphaltNew | Asphalt | AsphaltWorn => 0.005,
        AsphaltCracked | WoodPlanks | BrickPainted => 0.007,
        MetalPainted | Plaster | FloorVinyl | Granite => 0.0006,
        Plastic => 0.0005,
        MetalBrushed | Fabric | Rubber => 0.0008,
        _ => 0.004,
    }
}

pub(crate) fn generate(s: Surface, size: u32) -> SurfaceImages {
    let info = s.info();
    let n = size as usize;
    let texels: Vec<Texel> = (0..n * n)
        .map(|i| {
            let uv = Vec2::new((i % n) as f32 + 0.5, (i / n) as f32 + 0.5) / n as f32;
            texel(s, uv)
        })
        .collect();
    pack(&info, relief(s), n, &texels)
}

fn pack(info: &SurfaceInfo, relief: f32, n: usize, texels: &[Texel]) -> SurfaceImages {
    let base = Vec3::from(crate::material::srgb(info.color));
    let mean = texels
        .iter()
        .fold(Vec3::ZERO, |a, t| a + t.tint * t.shade.max(0.0))
        / texels.len() as f32;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let slope = relief / (info.size / n as f32) * 0.5;
    let at = |x: usize, y: usize| texels[y % n * n + x % n].height;
    let mut maps = [0; 3].map(|_| Vec::with_capacity(n * n * 4));
    for y in 0..n {
        for x in 0..n {
            let t = texels[y * n + x];
            let c = base * t.tint * t.shade.max(0.0) / mean;
            maps[0].extend([encode(c.x), encode(c.y), encode(c.z), 255]);
            let dx = (at(x + 1, y) - at(x + n - 1, y)) * slope;
            let dy = (at(x, y + 1) - at(x, y + n - 1)) * slope;
            let nrm = Vec3::new(-dx, -dy, 1.0).normalize() * 0.5 + 0.5;
            maps[1].extend([byte(nrm.x), byte(nrm.y), byte(nrm.z), 255]);
            // Hollows see less sky.
            let step = (n / 128).max(1);
            let around =
                (at(x + step, y) + at(x + n - step, y) + at(x, y + step) + at(x, y + n - step))
                    / 4.0;
            let ao = 1.0 - ((around - t.height) * 1.6).clamp(0.0, 0.6);
            maps[2].extend([
                byte(ao),
                byte(info.rough * t.rough),
                byte(info.metal * t.metal),
                byte(t.height),
            ]);
        }
    }
    SurfaceImages { maps }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn albedo_averages_to_the_surface_color() {
        for s in [Surface::BrickRed, Surface::Grass, Surface::Asphalt] {
            let image = generate(s, 128);
            let mean = |c: usize| {
                let sum: f32 = image.maps[0]
                    .iter()
                    .skip(c)
                    .step_by(4)
                    .map(|&v| crate::material::srgb(v as u32)[2])
                    .sum();
                sum / (128.0 * 128.0)
            };
            let want = crate::material::srgb(s.info().color);
            for (c, w) in want.iter().enumerate() {
                assert!((mean(c) - w).abs() < 0.02, "{s:?} {c}: {} {w}", mean(c));
            }
        }
    }
}
