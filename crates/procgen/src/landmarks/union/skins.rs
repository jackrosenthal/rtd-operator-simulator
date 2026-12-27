//! Stone, tile, and paving of Union Station, painted to match photos.

use glam::{Vec2, Vec3};
use rtd_render::{Image, Material, MaterialId, Shading, TextureId, Uploader, srgb};

use super::super::style::Materials;
use crate::kit::{Rng, Skin, rgb};
use crate::noise::unit;
use crate::palette::{ROOM, SHOP_ROOM, windows};

/// Materials of the station.  Texture coordinates are meters until
/// [`Skins::scale`] turns them into repeats.
#[derive(Clone, Copy)]
pub struct Skins {
    /// Pale gray terra-cotta blocks, in courses of [`COURSE`].
    pub ashlar: Skin,
    /// Courses with a deep groove between them.
    pub banded: Skin,
    /// The same clay without joints, for moldings and carving.
    pub carved: Skin,
    /// Pink-tan granite at the foot of the walls.
    pub base: Skin,
    /// Rough rhyolite of the wings.
    pub rhyolite: Skin,
    /// Sandstone trim of the wings.
    pub trim: Skin,
    pub tile: Skin,
    /// Paint, tinted per vertex.
    pub iron: Skin,
    /// Opaque glass, tinted per vertex.
    pub gloss: Skin,
    /// The train hall's roof, which glows from inside at night.
    pub fabric: Skin,
    /// Reflective film over office windows, tinted per vertex.
    pub film: Skin,
    /// Milky green glass in the canopy, with a bar at each whole `u`.
    pub canopy: Skin,
    /// Thin bars of the arched windows, on the image of [`lead`].
    pub lead: Skin,
    /// Clear panes in front of a modeled room.
    pub pane: Skin,
    /// Slabs of the fountain, wet or dry, tinted per vertex.
    pub pad: Skin,
    /// Gray granite slabs, tinted per vertex.
    pub slab: Skin,
    /// Channel letters: orange enamel with a glow at night.
    pub letter: Skin,
    /// Clock face, lit from behind.
    pub dial: Skin,
    /// Gray glass behind the clock's numerals.
    pub tinted: Skin,
    /// Windows seen from afar, warm at night.
    pub blind: Skin,
    /// Rooms behind ordinary windows, lit at night.
    pub lit: Skin,
    pub curtain: Skin,
    /// Leaded glass of the hall's lanterns.
    pub lantern: Skin,
    /// Lit globes and bulbs.
    pub globe: Skin,
    /// Lit neon tube.
    pub tube: Skin,
    /// Standing-seam metal of the main roof.
    pub seam: Skin,
    /// Walls of the great hall, lit by lamps.
    pub plaster: Skin,
    /// The same plaster where the lamps hardly reach.
    pub recess: Skin,
    /// Walls of the bars on the ground floor, the parts which their lamps
    /// hardly reach, and the floors.
    pub bar: [Skin; 3],
    /// Water in the air, on the image of [`spray`].  The vertex alpha turns
    /// clear water into foam.
    pub water: Skin,
    /// Drawn curtains of a lit room, on the images of [`drapes`].
    pub drapes: Skin,
    /// Panes before the hotel's rooms, and before the restaurants.
    pub home: Skin,
    pub shop: Skin,
    /// Speckled granite of the seats, tinted per vertex.
    pub granite: Skin,
    /// Canvas and leaves, tinted per vertex.
    pub cloth: Skin,
    /// Colored holiday lights.
    pub bulbs: [Skin; 5],
}

/// Height of a course of blocks.
pub const COURSE: f32 = 0.46;
/// The first joint above the plaza.
pub const FIRST: f32 = 0.08;

struct Texel {
    color: Vec3,
    /// Meters.
    height: f32,
}

/// Noise that repeats after `period` cells.
fn wave(p: Vec2, period: i64, salt: u64) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i64, i.y as i64);
    let at = |a: i64, b: i64| unit((x + a).rem_euclid(period), (y + b).rem_euclid(period), salt);
    let low = at(0, 0) + (at(1, 0) - at(0, 0)) * f.x;
    let high = at(0, 1) + (at(1, 1) - at(0, 1)) * f.x;
    low + (high - low) * f.y
}

fn rough(uv: Vec2, cells: i64, octaves: u32, salt: u64) -> f32 {
    let (mut sum, mut weight, mut k) = (0.0, 0.5, cells);
    for o in 0..octaves {
        sum += weight * wave(uv * k as f32, k, salt + o as u64);
        weight *= 0.5;
        k *= 2;
    }
    sum / (1.0 - weight * 2.0)
}

/// Paints a square of `size` meters: color, and normals from the height.
fn paint(n: u32, size: f32, f: impl Fn(Vec2) -> Texel + Sync) -> [Image; 2] {
    let texel =
        |i: u32| f(Vec2::new((i % n) as f32 + 0.5, n as f32 - (i / n) as f32 - 0.5) / n as f32);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() / 2);
    let rows = n.div_ceil(threads.clamp(1, 8) as u32);
    // No parallel iterator: a worker which waits for one may start on another
    // landmark, and wait there for this picture.
    let texels: Vec<Texel> = std::thread::scope(|s| {
        let texel = &texel;
        let parts: Vec<_> = (0..n)
            .step_by(rows as usize)
            .map(|y| {
                let part = y * n..(y + rows).min(n) * n;
                s.spawn(move || part.map(texel).collect::<Vec<_>>())
            })
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    let at = |x: u32, y: u32| texels[((y % n) * n + x % n) as usize].height;
    let step = size / n as f32;
    let (mut color, mut normal) = (Vec::new(), Vec::new());
    for y in 0..n {
        for x in 0..n {
            let t = &texels[(y * n + x) as usize];
            color.extend(
                t.color
                    .to_array()
                    .map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8),
            );
            color.push(255);
            let dx = (at(x + 1, y) - at(x + n - 1, y)) / (2.0 * step);
            let dy = (at(x, y + n - 1) - at(x, y + 1)) / (2.0 * step);
            let v = Vec3::new(-dx, -dy, 1.0).normalize() * 0.5 + 0.5;
            normal.extend(v.to_array().map(|c| (c * 255.0) as u8));
            normal.push(255);
        }
    }
    [color, normal].map(|rgba| Image {
        width: n,
        height: n,
        rgba,
    })
}

/// Column and distance to the closest joint in a course of units about
/// `width` wide.  `lengths` in units of the repeat.
fn units(uv: Vec2, rows: i64, across: i64, salt: u64) -> (i64, i64, Vec2) {
    let y = uv.y * rows as f32;
    let row = (y.floor() as i64).rem_euclid(rows);
    let shift = 0.5 * (row % 2) as f32 + 0.22 * (unit(row, 0, salt) - 0.5);
    let x = uv.x * across as f32 + shift;
    // Joints wander, so that units differ in length.
    let edge = |i: i64| i as f32 + 0.5 * (unit(i.rem_euclid(across), row, salt + 1) - 0.5);
    let mut i = x.floor() as i64;
    if x < edge(i) {
        i -= 1;
    } else if x >= edge(i + 1) {
        i += 1;
    }
    let dx = (x - edge(i)).min(edge(i + 1) - x) / across as f32;
    let dy = y.fract().min(1.0 - y.fract()) / rows as f32;
    (i.rem_euclid(across), row, Vec2::new(dx, dy))
}

fn hex(c: u32) -> Vec3 {
    let [r, g, b, _] = rgb(c);
    Vec3::new(r as f32, g as f32, b as f32) / 255.0
}

fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const ASHLAR: f32 = COURSE * 10.0;
const CARVED: f32 = 1.5;
const RHYOLITE: f32 = 3.6;
const TILE: f32 = 2.64;
/// Meters per repeat of [`plaza`].
pub const PLAZA: f32 = 3.6;
const SEAM: f32 = 2.4;
/// Length and depth of a slab of the fountain.
pub const SLAB: [f32; 2] = [1.5, 1.0];
/// Meters per repeat of [`pad`]: two slabs by three.
const PAD: f32 = 3.0;
const GRANITE: f32 = 0.8;
/// Spacing of the canopy's glazing bars.
pub const PURLIN: f32 = 0.6;
/// Share of [`lead`] from the top which shows a light; below lies one
/// level bar, for a strip [`STRIP`] high.
pub const LIGHT: f32 = 0.875;
pub const STRIP: f32 = 0.14;
/// Columns of [`spray`] which each hold one jet, from the nozzle at `v` = 0 to
/// the ground at `v` = 1.  They fill the left half.
pub const JETS: usize = 4;
/// Columns of [`drapes`].
pub const ROOMS: usize = 4;

fn ashlar(banded: bool) -> [Image; 2] {
    paint(1024, ASHLAR, |uv| {
        let uv = uv - Vec2::new(0.0, FIRST / ASHLAR);
        // Grooves lie below the joint, as `masonry::courses` cuts them.
        let below = (1.0 - (uv.y * 10.0).rem_euclid(1.0)) * COURSE;
        let groove = if banded {
            smooth(0.062, 0.045, below)
        } else {
            0.0
        };
        let (i, j, d) = units(uv, 10, 6, 11);
        let d = d.min_element() * ASHLAR;
        let joint = 1.0 - smooth(0.003, 0.009, d);
        let shade = 0.93 + 0.13 * unit(i, j, 12);
        // Units lean pink, green, or neutral.
        let lean = unit(i, j, 13);
        let hue = hex(0xe0d8c6)
            .lerp(hex(0xe2d3c1), smooth(0.7, 1.0, lean))
            .lerp(hex(0xd5d5c3), smooth(0.3, 0.0, lean));
        let speck = unit((uv.x * 1024.0) as i64, (uv.y * 1024.0) as i64, 14);
        let stain = 0.94 + 0.12 * rough(uv * Vec2::new(1.0, 1.0), 5, 4, 15);
        let k = shade * stain * (0.95 + 0.1 * speck) * (1.0 - 0.42 * joint) * (1.0 - 0.66 * groove);
        Texel {
            color: hue * k,
            height: -0.006 * joint + 0.0012 * speck - 0.03 * groove,
        }
    })
}

fn carved() -> [Image; 2] {
    paint(512, CARVED, |uv| {
        let speck = unit((uv.x * 512.0) as i64, (uv.y * 512.0) as i64, 21);
        let k = (0.92 + 0.12 * rough(uv, 4, 4, 22)) * (0.94 + 0.12 * speck);
        Texel {
            color: hex(0xe0d8c6) * k,
            height: 0.0015 * speck,
        }
    })
}

fn rhyolite() -> [Image; 2] {
    const HUES: [u32; 7] = [
        0xc2a294, 0xb49890, 0xcab09f, 0xa68e88, 0xbda796, 0xc6a497, 0xada097,
    ];
    paint(1024, RHYOLITE, |uv| {
        let (i, j, d) = units(uv, 12, 7, 31);
        let d = d.min_element() * RHYOLITE;
        let joint = 1.0 - smooth(0.004, 0.014, d);
        let pick = (unit(i, j, 32) * HUES.len() as f32) as usize;
        let hue = hex(HUES[pick.min(HUES.len() - 1)]);
        // Faces swell from the joints, and break in ridges.
        let swell = smooth(0.0, 0.07, d) * 0.03;
        let crag = rough(uv + Vec2::splat(unit(i, j, 33)), 14, 5, 34);
        let height = (swell + (crag - 0.5) * 0.045 * smooth(0.0, 0.05, d)) * (1.0 - joint);
        let k = (0.8 + 0.25 * unit(i, j, 35)) * (0.72 + 0.56 * crag);
        Texel {
            color: (hue * k).lerp(hex(0xa39a8c), joint * 0.7),
            height,
        }
    })
}

/// Interlocking concrete tiles.
fn tile() -> [Image; 2] {
    paint(512, TILE, |uv| {
        let y = uv.y * 8.0;
        let row = y.floor() as i64;
        let x = uv.x * 8.0 + 0.5 * (row % 2) as f32;
        let (i, fx, fy) = ((x.floor() as i64).rem_euclid(8), x.fract(), y.fract());
        let gap = 1.0 - smooth(0.02, 0.06, fx.min(1.0 - fx));
        // The lower edge laps over the next row.
        let lap = smooth(0.0, 0.07, fy);
        let k = (0.86 + 0.2 * unit(i, row, 41)) * (0.55 + 0.45 * lap) * (1.0 - 0.3 * gap);
        let wear = 0.9 + 0.2 * rough(uv, 9, 4, 42);
        Texel {
            color: hex(0x5b5d63) * k * wear,
            height: 0.02 * (1.0 - fy) * lap - 0.006 * gap,
        }
    })
}

/// Carnelian granite in long slabs, thermal finished.
pub fn plaza() -> [Image; 2] {
    paint(1024, PLAZA, |uv| {
        let (i, j, d) = units(uv, 8, 5, 51);
        let d = d.min_element() * PLAZA;
        let joint = 1.0 - smooth(0.003, 0.008, d);
        let swirl = rough(uv + Vec2::splat(unit(i, j, 52)), 9, 5, 53);
        let speck = unit((uv.x * 1024.0) as i64, (uv.y * 1024.0) as i64, 54);
        let color = hex(0xa28a80)
            .lerp(hex(0xb58f7f), unit(i, j, 55))
            .lerp(hex(0x7f7b7c), smooth(0.45, 0.75, swirl) * 0.8);
        let k = (0.88 + 0.16 * unit(i, j, 56)) * (0.86 + 0.28 * speck) * (0.85 + 0.3 * swirl);
        Texel {
            color: color * k * (1.0 - 0.45 * joint),
            height: -0.003 * joint + 0.001 * speck,
        }
    })
}

/// Granite with a thermal finish.
fn pad() -> [Image; 2] {
    paint(1024, PAD, |uv| {
        let to_joint = |x: f32, unit: f32| {
            let x = (x * PAD / unit).fract();
            x.min(1.0 - x) * unit
        };
        let d = to_joint(uv.x, SLAB[0]).min(to_joint(uv.y, SLAB[1]));
        let joint = 1.0 - smooth(0.002, 0.006, d);
        let swirl = rough(uv, 7, 5, 71);
        let speck = unit((uv.x * 1024.0) as i64, (uv.y * 1024.0) as i64, 72);
        let k = (0.86 + 0.2 * swirl) * (0.93 + 0.08 * speck) * (1.0 - 0.25 * joint);
        Texel {
            color: Vec3::splat(k),
            height: 0.003 * swirl + 0.0002 * speck - 0.001 * joint,
        }
    })
}

// Bars thinner than a pixel flicker as geometry, so images average them.

fn milky() -> Image {
    let [color, _] = paint(256, PURLIN, |uv| {
        let bar = smooth(0.024, 0.016, uv.x.min(1.0 - uv.x) * PURLIN);
        let k = 0.94 + 0.12 * rough(uv, 3, 3, 87);
        Texel {
            color: (hex(0x93a9a0) * k).lerp(hex(0x8a928d), bar),
            height: 0.0,
        }
    });
    color
}

/// Coverage of a light's thin bars: starred panels at the head and the foot,
/// and two uprights between.
fn lead() -> Image {
    const N: usize = 512;
    const SIZE: Vec2 = Vec2::new(0.642, 2.19);
    const FOOT: f32 = 0.58;
    const HEAD: f32 = 1.47;
    let (w, h) = (SIZE.x, SIZE.y);
    let mut bars = vec![
        ([0.0, FOOT], [w, FOOT], 0.016),
        ([0.0, HEAD], [w, HEAD], 0.016),
    ];
    for (lo, hi) in [(0.0, FOOT), (HEAD, h)] {
        let mid = (lo + hi) / 2.0;
        bars.extend([
            ([0.0, lo], [w, hi], 0.013),
            ([0.0, hi], [w, lo], 0.013),
            ([w / 2.0, lo], [w / 2.0, hi], 0.013),
            ([0.0, mid], [w, mid], 0.013),
        ]);
    }
    for x in [w / 3.0, w * 2.0 / 3.0] {
        bars.push(([x, FOOT], [x, HEAD], 0.011));
    }
    let cover = |x: usize, y: usize| {
        let (u, v) = ((x as f32 + 0.5) / N as f32, (y as f32 + 0.5) / N as f32);
        if v > LIGHT {
            let off = ((v - LIGHT) / (1.0 - LIGHT) - 0.5).abs() * STRIP;
            return smooth(0.017, 0.011, off);
        }
        let p = Vec2::new(u, 1.0 - v / LIGHT) * SIZE;
        let part = |&(a, b, r): &([f32; 2], [f32; 2], f32)| {
            let (a, b) = (Vec2::from(a), Vec2::from(b));
            let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            smooth(r + 0.003, r - 0.003, p.distance(a.lerp(b, t)))
        };
        bars.iter().map(part).fold(0.0, f32::max)
    };
    Image {
        width: N as u32,
        height: N as u32,
        rgba: (0..N * N)
            .flat_map(|i| [255, 255, 255, (cover(i % N, i / N) * 255.0) as u8])
            .collect(),
    }
}

/// Folds of curtains side by side in [`ROOMS`] columns, and how the lamps of
/// each room shine through.
fn drapes() -> [Image; 2] {
    let fold = |uv: Vec2| {
        let sway = 0.004 * wave(Vec2::new(uv.x * 32.0, uv.y * 3.0), 32, 94);
        0.5 + 0.5 * ((uv.x + sway) * 40.0 * std::f32::consts::TAU).sin()
    };
    let [cloth, _] = paint(512, 1.0, |uv| Texel {
        color: hex(0xcdc3b0) * (0.72 + 0.28 * fold(uv)),
        height: 0.0,
    });
    let [light, _] = paint(512, 1.0, |uv| {
        let room = (uv.x * ROOMS as f32) as usize % ROOMS;
        let (power, x, y, reach) = [
            (1.0, 0.7, 0.55, 0.8),
            (0.75, 0.3, 0.45, 0.6),
            (0.8, 0.5, 0.6, 1.2),
            (0.6, 0.2, 0.5, 0.8),
        ][room];
        let at = Vec2::new((uv.x * ROOMS as f32).fract(), uv.y) - Vec2::new(x, y);
        let pool = 1.0 / (1.0 + at.length_squared() / (reach * reach) * 2.0);
        Texel {
            color: Vec3::new(1.0, 0.94, 0.86) * power * pool * (0.55 + 0.45 * fold(uv)),
            height: 0.0,
        }
    });
    [cloth, light]
}

/// Dark, coarse crystals with a thermal finish.
fn granite() -> [Image; 2] {
    paint(512, GRANITE, |uv| {
        let coarse = wave(uv * 128.0, 128, 81);
        let fine = wave(uv * 256.0, 256, 82);
        let swirl = rough(uv, 3, 3, 83);
        let pale = smooth(0.62, 0.8, coarse) * (0.5 + 0.5 * fine);
        let pink = smooth(0.7, 0.85, wave(uv * 96.0, 96, 84));
        let k = (0.5 + 0.22 * fine + 0.34 * pale) * (0.88 + 0.2 * swirl);
        Texel {
            color: Vec3::ONE.lerp(Vec3::new(1.12, 0.9, 0.86), pink) * k,
            height: 0.0006 * fine + 0.0004 * coarse,
        }
    })
}

/// Coverage of water: [`JETS`] on the left, a splash from above at the upper
/// right, and two splashes from the side at the lower right.
fn spray() -> Image {
    const N: usize = 1024;
    const WIDE: usize = N / 2 / JETS;
    let mut cover = vec![0.0f32; N * N];
    // Drops stay inside of their cell, which mipmaps would mix otherwise.
    let mut drop = |[x0, y0, x1, y1]: [f32; 4], c: Vec2, r: Vec2, k: f32| {
        let lo = (c - r).max(Vec2::new(x0 + 3.0, y0)).floor();
        let hi = (c + r + 1.0).min(Vec2::new(x1 - 3.0, y1));
        for y in lo.y as usize..hi.y.max(0.0) as usize {
            for x in lo.x as usize..hi.x.max(0.0) as usize {
                let d = (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - c) / r;
                let a = &mut cover[y * N + x];
                *a = a.max(k * smooth(1.0, 0.55, d.length()));
            }
        }
    };
    let mut rng = Rng::new(91);
    for jet in 0..JETS {
        let x0 = (jet * WIDE) as f32;
        let cell = [x0, 0.0, x0 + WIDE as f32, N as f32];
        for _ in 0..800 {
            let t = rng.range(0.03, 1.0).sqrt();
            let off = (rng.unit() + rng.unit() - 1.0) * (0.25 + 0.7 * t);
            let c = Vec2::new(x0 + (0.5 + 0.5 * off) * WIDE as f32, t * N as f32);
            let r = rng.range(1.2, 3.2);
            drop(cell, c, Vec2::new(r, r * 1.6), rng.range(0.4, 0.95));
        }
    }
    let half = N as f32 / 2.0;
    let ring = [half, 0.0, N as f32, half];
    for _ in 0..1100 {
        let far = rng.unit().powf(0.8) * 0.94;
        let (sin, cos) = rng.range(0.0, std::f32::consts::TAU).sin_cos();
        let c = Vec2::new(1.5 + 0.5 * far * cos, 0.5 + 0.5 * far * sin) * half;
        let r = rng.range(1.5, 5.0) * (1.2 - 0.7 * far);
        drop(
            ring,
            c,
            Vec2::splat(r),
            rng.range(0.3, 0.8) * (1.0 - 0.6 * far),
        );
    }
    for crown in 0..2 {
        let y0 = half * (1.0 + 0.5 * crown as f32);
        let cell = [half, y0, N as f32, y0 + half / 2.0];
        for _ in 0..420 {
            let side = rng.unit() + rng.unit() - 1.0;
            let high = rng.unit().powi(2) * (1.0 - side.abs()) * 0.95;
            let c = Vec2::new(half * (1.5 + 0.48 * side), y0 + (1.0 - high) * half / 2.0);
            let r = rng.range(1.2, 4.0) * (1.0 - 0.5 * high);
            drop(cell, c, Vec2::splat(r), rng.range(0.35, 0.9));
        }
    }
    // The unbroken stream, in long strands which part on the way.
    for y in 0..N {
        let t = y as f32 / N as f32;
        for x in 0..N / 2 {
            let s = ((x % WIDE) as f32 + 0.5) / WIDE as f32 * 2.0 - 1.0;
            let core = 0.8 - 0.45 * t;
            let strand = wave(Vec2::new(x as f32 / 7.0, t * 14.0), 4096, 92);
            let gap = wave(Vec2::new(x as f32 / 5.0, t * 60.0), 4096, 93);
            let part = smooth(0.2, 0.75, t);
            let whole = smooth(1.0, 0.6, s.abs() / core)
                * smooth(part - 0.3, part + 0.15, 0.5 * strand + 0.5 * gap)
                * (0.55 + 0.45 * strand);
            let a = &mut cover[y * N + x];
            *a = a.max(whole);
        }
    }
    Image {
        width: N as u32,
        height: N as u32,
        rgba: cover
            .iter()
            .flat_map(|a| [255, 255, 255, (a.clamp(0.0, 1.0) * 255.0) as u8])
            .collect(),
    }
}

fn seam() -> [Image; 2] {
    paint(512, SEAM, |uv| {
        let x = (uv.x * 6.0).fract();
        let d = x.min(1.0 - x) * SEAM / 6.0;
        let rib = 1.0 - smooth(0.012, 0.022, d);
        let k = 0.93 + 0.12 * rough(uv * Vec2::new(1.0, 1.0), 6, 4, 61);
        Texel {
            color: hex(0x8d8480) * k * (1.0 - 0.12 * rib),
            height: 0.03 * rib,
        }
    })
}

impl Skins {
    /// `flows` while water runs over the fountain.
    pub fn new(m: &Materials, flows: bool) -> Self {
        let image = |name: &str, tint: u32, roughness: f32, make: fn() -> [Image; 2]| -> Skin {
            m.custom(name, |up| {
                let [color, normal] = make();
                Material {
                    color_map: Some(up.create_compressed_image(color, false)),
                    normal_map: Some(up.create_compressed_image(normal, true)),
                    ..Material::plain(srgb(tint), roughness)
                }
            })
            .into()
        };
        let plain = |name: &str, make: &dyn Fn(&Uploader) -> Material| -> Skin {
            m.custom(name, make).into()
        };
        let clay = |up: &Uploader| -> [TextureId; 2] {
            let [color, normal] = carved();
            [
                up.create_compressed_image(color, false),
                up.create_compressed_image(normal, true),
            ]
        };
        let glass = |color: u32, opacity: f32, roughness: f32| Material {
            shading: Shading::Glass {
                opacity,
                rain: rtd_render::GlassRain::None,
            },
            double_sided: true,
            ..Material::plain(srgb(color), roughness)
        };
        Self {
            ashlar: image("union-ashlar", 0xffffff, 0.85, || ashlar(false)),
            banded: image("union-banded", 0xffffff, 0.85, || ashlar(true)),
            carved: plain("union-carved", &|up| {
                let [color, normal] = clay(up);
                Material {
                    color_map: Some(color),
                    normal_map: Some(normal),
                    ..Material::plain([1.0; 3], 0.85)
                }
            }),
            base: image("union-base", 0xe2c9b8, 0.7, carved),
            rhyolite: image("union-rhyolite", 0xffffff, 0.92, rhyolite),
            trim: image("union-trim", 0xf4e6d2, 0.9, carved),
            tile: image("union-tile", 0xd2d2da, 0.75, tile),
            iron: plain("union-iron", &|_| Material::plain([1.0; 3], 0.42)),
            gloss: plain("union-gloss", &|_| Material::plain([1.0; 3], 0.06)),
            fabric: plain("union-fabric", &|_| Material {
                shading: Shading::Foliage {
                    translucency: 0.3,
                    wind: 0.0,
                },
                double_sided: true,
                emissive: srgb(0xfff0d8).map(|c| c * 10.0),
                ..Material::plain(srgb(0xf0efea), 0.55)
            }),
            film: plain("union-film", &|_| glass(0xffffff, 0.6, 0.03)),
            lead: plain("union-lead", &|up| Material {
                color_map: Some(up.create_compressed_image(lead(), false)),
                ..glass(0x35453f, 1.0, 0.42)
            }),
            canopy: plain("union-canopy", &|up| Material {
                color_map: Some(up.create_compressed_image(milky(), false)),
                shading: Shading::Foliage {
                    translucency: 0.75,
                    wind: 0.0,
                },
                double_sided: true,
                emissive: srgb(0xffe2b0).map(|c| c * 0.6),
                ..Material::plain([1.0; 3], 0.3)
            }),
            pane: plain("union-pane", &|_| glass(0x9fb4c4, 0.2, 0.03)),
            pad: if flows {
                plain("union-pad-wet", &|up| {
                    let [color, normal] = pad();
                    Material {
                        color_map: Some(up.create_compressed_image(color, false)),
                        normal_map: Some(up.create_compressed_image(normal, true)),
                        normal_strength: 0.3,
                        // The moving water flickers in smoother stone.
                        ..Material::plain(srgb(0x9c9c9c), 0.42)
                    }
                })
            } else {
                image("union-pad-dry", 0xffffff, 0.85, pad)
            },
            slab: image("union-slab", 0xffffff, 0.62, carved),
            letter: plain("union-letter", &|_| Material {
                emissive: srgb(0xff2408).map(|c| c * 25.0),
                weathered: false,
                ..Material::plain(srgb(0xe06a40), 0.4)
            }),
            dial: plain("union-dial", &|_| Material {
                emissive: srgb(0xffdf9c).map(|c| c * 90.0),
                weathered: false,
                ..Material::plain(srgb(0xe9e7dc), 0.4)
            }),
            tinted: plain("union-tinted", &|_| Material {
                emissive: srgb(0xe6cf90).map(|c| c * 45.0),
                weathered: false,
                ..Material::plain(srgb(0x5b6e74), 0.15)
            }),
            lit: plain("union-lit", &|_| Material {
                emissive: srgb(0xffc07c).map(|c| c * 40.0),
                ..Material::plain(srgb(0x1d2326), 0.05)
            }),
            curtain: plain("union-curtain", &|_| Material {
                emissive: srgb(0xffcc90).map(|c| c * 8.0),
                ..Material::plain(srgb(0x8f8c84), 0.35)
            }),
            lantern: plain("union-lantern", &|_| Material {
                emissive: srgb(0xffcf8c).map(|c| c * 260.0),
                weathered: false,
                ..Material::plain(srgb(0xe8d9b8), 0.35)
            }),
            globe: plain("union-globe", &|_| Material {
                emissive: srgb(0xffe2b4).map(|c| c * 2600.0),
                weathered: false,
                ..Material::plain(srgb(0xf6f2e6), 0.3)
            }),
            blind: plain("union-blind", &|_| Material {
                emissive: srgb(0xffb868).map(|c| c * 7.0),
                ..Material::plain(srgb(0x23282b), 0.08)
            }),
            tube: plain("union-tube", &|_| Material {
                emissive: srgb(0xffa070).map(|c| c * 7000.0),
                weathered: false,
                ..Material::plain(srgb(0xf7c4a8), 0.25)
            }),
            seam: image("union-seam", 0xffffff, 0.5, seam),
            plaster: plain("union-plaster", &|_| Material {
                emissive: srgb(0xffc98a).map(|c| c * 7.0),
                weathered: false,
                ..Material::plain([1.0; 3], 0.85)
            }),
            recess: plain("union-recess", &|_| Material {
                emissive: srgb(0xffb468).map(|c| c * 2.2),
                weathered: false,
                ..Material::plain([1.0; 3], 0.85)
            }),
            bar: [
                ("union-bar-wall", 0xffc98a, 50.0, 0xffffff),
                ("union-bar-dim", 0xffb468, 22.0, 0xffffff),
                ("union-bar-floor", 0xd08a50, 16.0, 0x6b4c33),
            ]
            .map(|(name, light, nits, color)| {
                plain(name, &|_| Material {
                    emissive: srgb(light).map(|c| c * nits),
                    weathered: false,
                    ..Material::plain(srgb(color), 0.85)
                })
            }),
            water: plain("union-water", &|up| Material {
                color_map: Some(up.create_compressed_image(spray(), false)),
                emissive: srgb(0xe6f2ff).map(|c| c * 5.0),
                shading: Shading::Foam { opacity: 0.9 },
                double_sided: true,
                ..Material::plain(srgb(0xf4f8fa), 0.85)
            }),
            home: plain("union-home", &|_| {
                windows(0xdfe6e4, [ROOM.x, ROOM.y, 4.5], 0.6, 4.0)
            }),
            shop: plain("union-shop", &|_| {
                windows(0xe6ecea, [SHOP_ROOM.x, SHOP_ROOM.y, 9.0], 1.0, 8.0)
            }),
            drapes: plain("union-drapes", &|up| {
                let [cloth, light] = drapes().map(|i| up.create_compressed_image(i, false));
                Material {
                    color_map: Some(cloth),
                    emissive_map: Some(light),
                    emissive: srgb(0xffcf96).map(|c| c * 110.0),
                    ..Material::plain([1.0; 3], 0.25)
                }
            }),
            granite: image("union-granite", 0xffffff, 0.75, granite),
            cloth: plain("union-cloth", &|_| Material {
                shading: Shading::Foliage {
                    translucency: 0.35,
                    wind: 0.0,
                },
                double_sided: true,
                ..Material::plain([1.0; 3], 0.9)
            }),
            bulbs: [0xffd9a0, 0xff2a1a, 0x2adf4a, 0x2444ff, 0xffb020].map(|hue| {
                plain(&format!("union-bulb-{hue}"), &|_| Material {
                    emissive: srgb(hue).map(|c| c * 1400.0),
                    weathered: false,
                    ..Material::plain(srgb(hue), 0.3)
                })
            }),
        }
    }

    /// Repeats per meter of a material's image.
    pub fn scale(&self, m: MaterialId) -> f32 {
        let size = [
            (self.ashlar, ASHLAR),
            (self.banded, ASHLAR),
            (self.carved, CARVED),
            (self.base, CARVED),
            (self.trim, CARVED),
            (self.rhyolite, RHYOLITE),
            (self.tile, TILE),
            (self.pad, PAD),
            (self.slab, CARVED),
            (self.granite, GRANITE),
            (self.seam, SEAM),
        ];
        size.iter()
            .find(|s| s.0.mat == m)
            .map_or(1.0, |s| 1.0 / s.1)
    }
}
