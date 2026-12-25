//! Grass and shrubs, as shared meshes that follow the season.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};
use rtd_render::{
    Image, Mapping, Material, MaterialId, MeshHandle, Shading, Surface, TextureId, Uploader,
};

use super::{Sprig, card, lod, puff, sprig};
use crate::kit::{Builder, Color, Rng, Skin, mix, rgb};
use crate::raster::Canvas;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Growth {
    /// Mown grass, a square of `PATCH` meters.
    Lawn,
    /// Knee-high prairie grass, a round clump which fills `PATCH` meters.
    Prairie,
    /// Rabbitbrush and kochia, 1 m tall.
    Brush,
    /// Spreading juniper, 0.8 m tall.
    Juniper,
    /// Feather reed grass, 1.3 m tall.
    Reed,
    /// Broken granite, scattered over `PATCH` meters.
    Stones,
    /// Tufts in a crack along x, `CRACK` meters long.
    Weeds,
    /// A meter of clipped juniper along x, 1 m tall and 0.8 m thick.
    Hedge,
    /// The same of privet, which is bare in winter.
    Privet,
    /// Bunches of straw and gray sage, scattered over `PATCH` meters.
    Scrub,
}

/// Meters across a mesh of grass.
pub const PATCH: f32 = 4.0;
pub const CRACK: f32 = 2.2;
pub const SHAPES: usize = 3;

impl Growth {
    const ALL: [Growth; 10] = [
        Growth::Lawn,
        Growth::Prairie,
        Growth::Brush,
        Growth::Juniper,
        Growth::Reed,
        Growth::Stones,
        Growth::Weeds,
        Growth::Hedge,
        Growth::Privet,
        Growth::Scrub,
    ];

    /// Colors on a day of the year, 1 to 366.
    pub fn colors(self, day: u32) -> [Color; 2] {
        // Green comes in April, and most of it dries by the end of July.
        let ramp = |a: f32, b: f32| ((day as f32 - a) / (b - a)).clamp(0.0, 1.0);
        let fresh = ramp(95.0, 130.0) * (1.0 - ramp(170.0, 215.0));
        let leafy = ramp(110.0, 140.0) * (1.0 - ramp(262.0, 300.0));
        let pair = |a: u32, b: u32| [rgb(a), rgb(b)];
        let blend = |a: [Color; 2], b: [Color; 2], t| [mix(a[0], b[0], t), mix(a[1], b[1], t)];
        match self {
            // Matches the ground below, whose shader fades to straw.
            Growth::Lawn => {
                let green = ramp(85.0, 118.0) * (1.0 - ramp(300.0, 345.0));
                blend(pair(0x8c7c5c, 0x7b6b4a), pair(0x6c8040, 0x5e7238), green)
            }
            Growth::Prairie => {
                // Gold until the snow bleaches the stalks.
                let gold = ramp(185.0, 235.0) * (1.0 - ramp(300.0, 350.0));
                let dry = blend(pair(0xaa9674, 0x8e7c5a), pair(0xa5956e, 0x8a7d58), gold);
                blend(dry, pair(0x7e7c56, 0x988a64), fresh * 0.5)
            }
            Growth::Brush => blend(pair(0xb09272, 0x9c8468), pair(0x8c9a6c, 0x76885a), leafy),
            Growth::Juniper | Growth::Hedge => pair(0x54653f, 0x62724c),
            Growth::Privet => blend(pair(0x8f7a64, 0x76675a), pair(0x5f7340, 0x74874c), leafy),
            Growth::Stones => pair(0xe0dfde, 0xf6e6dc),
            Growth::Weeds => blend(pair(0x90866f, 0x6f6654), pair(0x6c7c44, 0x86904e), leafy),
            Growth::Scrub => blend(pair(0x8f8474, 0x7a7a68), pair(0x86805f, 0x788264), leafy),
            Growth::Reed => blend(pair(0xc4ac78, 0xb09664), pair(0x8a924e, 0xb0a068), leafy),
        }
    }
}

/// Blades that grow from the bottom edge of a card, `high` pixels tall.  `slim`
/// is the card's width over the height.
fn blades(count: usize, high: usize, slim: f32, seed: u64) -> Image {
    const WIDE: usize = 256;
    let (w, n) = (WIDE as f32, high as f32);
    let mut c = Canvas::new(WIDE, high);
    let mut r = Rng::new(seed);
    // Wide at the root, so that the grass does not dissolve into dots from afar.
    let root_width = w / count as f32 * 0.55;
    for i in 0..count {
        let x = (i as f32 + r.unit()) / count as f32;
        let edge = (x * (1.0 - x) * 4.0).powf(0.35);
        let tall = n * 0.94 * edge * (0.45 + 0.55 * r.unit().sqrt());
        let lean = r.range(-0.4, 0.4) * tall * w / (n * slim);
        let v = r.range(0.7, 1.0);
        let color = [v * r.range(0.95, 1.05), v, v * r.range(0.82, 0.96)];
        let root = Vec2::new(w * (0.04 + 0.92 * x), n);
        let bend = root + Vec2::new(lean * 0.3, -tall * 0.6);
        let tip = root + Vec2::new(lean, -tall);
        c.stroke(root, bend, root_width, root_width * 0.6, color);
        c.stroke(bend, tip, root_width * 0.6, 0.8, color);
    }
    c.finish()
}

struct Skins {
    lawn: MaterialId,
    prairie: MaterialId,
    brush: MaterialId,
    juniper: MaterialId,
    rock: MaterialId,
}

/// A square of grass: `count` cards of `size`, width by height.
fn patch(colors: [Color; 2], skin: MaterialId, count: usize, size: Vec2, seed: u64) -> Builder {
    let mut b = Builder::new();
    let mut r = Rng::new(seed);
    let side = (count as f32).sqrt().ceil() as usize;
    let cell = PATCH / side as f32;
    b.sky = 225;
    for i in 0..side * side {
        let spot = Vec2::new(
            (i % side) as f32 + r.range(0.1, 0.9),
            (i / side) as f32 + r.range(0.1, 0.9),
        );
        let at = (spot * cell - PATCH / 2.0).extend(-0.02);
        let turn = Vec2::from_angle(r.range(0.0, TAU));
        let tall = size.y * r.range(0.65, 1.15);
        let grow = Vec3::new(r.range(-0.15, 0.15), r.range(-0.15, 0.15), 1.0) * tall;
        let across = turn.extend(0.0) * size.x * r.range(0.4, 0.6);
        // Lit like the ground, or patches would stand out.
        let n = (Vec3::Z * 2.0 + turn.perp().extend(0.0) * 0.15).normalize();
        let color = mix(colors[0], colors[1], r.unit());
        card(&mut b, skin, color, [at, grow, across], n, true);
    }
    b
}

/// A round patch of prairie grass, thinner and shorter toward the edge, so that
/// patches blend with their neighbors, or stand alone.  Bunches of `cards` stand
/// above `count` cards of lower grass.
fn tussock(colors: [Color; 2], skin: MaterialId, [count, cards]: [usize; 2], seed: u64) -> Builder {
    const BUNCHES: usize = 20;
    const RADIUS: f32 = PATCH * 0.62;
    let mut b = Builder::new();
    let mut r = Rng::new(seed);
    b.sky = 200;
    let wide = (60.0 / count as f32).sqrt() * 0.6;
    for i in 0..count {
        let t = (i as f32 + r.unit()) / count as f32;
        let out = Vec2::from_angle(i as f32 * 2.4 + r.range(-0.4, 0.4)) * t.powf(0.62);
        let at = (out * RADIUS).extend(-0.02);
        let turn = Vec2::from_angle(r.range(0.0, TAU));
        let tall = 0.36 * r.range(0.65, 1.15) * (1.1 - 0.5 * t * t);
        let grow = Vec3::new(r.range(-0.15, 0.15), r.range(-0.15, 0.15), 1.0) * tall;
        let across = turn.extend(0.0) * wide * r.range(0.4, 0.6) * (1.0 - 0.35 * t);
        let n = (Vec3::Z * 2.0 + turn.perp().extend(0.0) * 0.15).normalize();
        let color = mix(colors[1], colors[0], 0.7 * r.unit());
        card(&mut b, skin, color, [at, grow, across], n, true);
    }
    b.sky = 235;
    let wide = (5.0 / cards as f32).sqrt() * 0.22;
    for i in 0..BUNCHES {
        // Bunches stay in place when the number of cards changes.
        let mut r = Rng::new(seed << 8 | i as u64);
        let t = (i as f32 + r.unit()) / BUNCHES as f32;
        let out = Vec2::from_angle(i as f32 * 2.4 + r.range(-0.6, 0.6)) * t.sqrt();
        let at = (out * RADIUS * 0.95).extend(-0.02);
        let tall = 0.62 * r.range(0.45, 1.1) * (1.0 - 0.35 * t);
        let color = mix(colors[0], colors[1], 0.6 * r.unit());
        let start = r.range(0.0, TAU);
        for k in 0..cards {
            let a = Vec2::from_angle(start + k as f32 * 2.4).extend(0.0);
            let lean = (k as f32 + 0.5) / cards as f32;
            let grow = (a * 0.55 * lean + Vec3::Z).normalize() * tall * (1.1 - 0.3 * lean);
            let across = a.truncate().perp().extend(0.0) * wide * r.range(0.8, 1.2);
            let n = (Vec3::Z * 2.0 + a * 0.4).normalize();
            card(
                &mut b,
                skin,
                color,
                [at + a * 0.09 * lean, grow, across],
                n,
                true,
            );
        }
    }
    b
}

/// Tufts of `size`, width by height, most of them small.
fn crack(colors: [Color; 2], skin: MaterialId, count: usize, size: Vec2, seed: u64) -> Builder {
    let mut b = Builder::new();
    let mut r = Rng::new(seed);
    b.sky = 200;
    for i in 0..count {
        let x = ((i as f32 + r.unit()) / count as f32 - 0.5) * CRACK;
        let at = Vec3::new(x, r.range(-0.06, 0.06), -0.01);
        let k = 0.35 + 0.8 * r.unit().powi(2);
        let turn = Vec2::from_angle(r.range(0.0, TAU));
        let grow = Vec3::new(r.range(-0.3, 0.3), r.range(-0.3, 0.3), 1.0) * size.y * k;
        let across = turn.extend(0.0) * size.x * 0.5 * k.sqrt();
        let n = (Vec3::Z * 2.0 + turn.perp().extend(0.0) * 0.15).normalize();
        let color = mix(colors[0], colors[1], r.unit());
        card(&mut b, skin, color, [at, grow, across], n, true);
    }
    b
}

/// Bunches of straw in the first color, and lower mounds of sage in the second.
/// Each has `cards`, whose size grows as the number falls.
fn scrub(colors: [Color; 2], skins: &Skins, count: usize, cards: usize, seed: u64) -> Builder {
    let mut b = Builder::new();
    let wide = (6.0 / cards as f32).sqrt();
    for i in 0..count {
        // Bunches stay in place when the number of cards changes.
        let mut r = Rng::new(seed << 8 | i as u64);
        let out = Vec2::from_angle(i as f32 * 2.4 + r.range(-0.5, 0.5));
        let at = out * ((i as f32 + r.unit()) / count as f32).sqrt() * PATCH * 0.58;
        let size = r.range(0.3, 0.62);
        let sage = r.chance(0.35);
        for k in 0..cards {
            let a = Vec2::from_angle(k as f32 * 2.4 + i as f32).extend(0.0);
            if sage {
                let up = r.range(0.25, 0.75);
                let p = at.extend(0.3 * size * up) + a * size * 0.32;
                let n = (a + Vec3::Z * 1.4).normalize();
                b.sky = (130.0 + 90.0 * up) as u8;
                puff(
                    &mut b,
                    skins.brush,
                    colors[1],
                    p,
                    n,
                    size * 0.7 * wide,
                    &mut r,
                );
            } else {
                let root = at.extend(-0.02) + a * size * 0.08;
                let grow = (a * r.range(0.1, 0.6) + Vec3::Z).normalize() * size * 0.8;
                let across = a.truncate().perp().extend(0.0) * size * 0.36 * wide;
                let n = (Vec3::Z * 2.0 + a * 0.4).normalize();
                b.sky = 210;
                card(
                    &mut b,
                    skins.prairie,
                    colors[0],
                    [root, grow, across],
                    n,
                    true,
                );
            }
        }
    }
    b
}

/// `count` stones, most of them small.
fn stones(colors: [Color; 2], skin: MaterialId, count: usize, seed: u64) -> Builder {
    const RING: usize = 5;
    let mut b = Builder::new();
    let mut r = Rng::new(seed);
    b.sky = 225;
    for i in 0..count {
        let size = 0.42 * (1.0 - i as f32 / 14.0).powi(3).max(0.18) * r.range(0.8, 1.25);
        let c = Vec3::new(r.range(-0.5, 0.5), r.range(-0.5, 0.5), 0.0) * PATCH;
        let start = r.range(0.0, TAU);
        let mut ring = |wide: f32, high: f32| -> [Vec3; RING] {
            std::array::from_fn(|k| {
                let a = Vec2::from_angle(start + k as f32 / RING as f32 * TAU);
                c + (a * wide * r.range(0.7, 1.2)).extend(high * r.range(0.7, 1.2)) * size
            })
        };
        let (low, high) = (ring(1.0, -0.3), ring(0.75, 0.4));
        let top = c + Vec3::new(0.1, 0.05, 0.6) * size;
        let s = Skin::new(skin, mix(colors[0], colors[1], r.unit())).shaded(r.range(0.75, 1.0));
        for k in 0..RING {
            let n = (k + 1) % RING;
            b.tri(s, [low[k], low[n], high[k]]);
            b.tri(s, [low[n], high[n], high[k]]);
            b.tri(s, [high[k], high[n], top]);
        }
    }
    b
}

/// A mound of twigs, `size` by width and height.
fn mound(
    colors: [Color; 2],
    skin: MaterialId,
    count: usize,
    size: Vec2,
    sprig: f32,
    seed: u64,
) -> Builder {
    let mut b = Builder::new();
    let mut r = Rng::new(seed);
    for i in 0..count {
        // Sunflower spacing covers the dome evenly.
        let t = (i as f32 + 0.5) / count as f32;
        let out = Vec2::from_angle(i as f32 * 2.4 + r.range(-0.3, 0.3)) * t.sqrt();
        let up = (1.0 - t).sqrt() * r.range(0.75, 1.0);
        let n = Vec3::new(out.x, out.y, up + 0.35).normalize();
        let p = (out * size.x * 0.42).extend((up * 0.8 + 0.12) * size.y);
        b.sky = (130.0 + 110.0 * up) as u8;
        let color = mix(colors[0], colors[1], r.unit());
        puff(&mut b, skin, color, p, n, sprig * r.range(0.8, 1.2), &mut r);
    }
    b
}

/// `count` sprigs over the sides and the top of a clipped hedge.
fn clipped(colors: [Color; 2], skin: MaterialId, count: usize, sprig: f32, seed: u64) -> Builder {
    /// Half of the thickness, and the height, of the middles of the sprigs.
    const HALF: f32 = 0.34;
    const HIGH: f32 = 0.92;
    let mut b = Builder::new();
    let mut r = Rng::new(seed);
    for i in 0..count {
        let x = (i as f32 + r.unit()) / count as f32 - 0.5;
        // From the foot of one side over the top to the foot of the other.
        let around = (i as f32 * 0.618 + r.range(-0.04, 0.04)).rem_euclid(1.0);
        let v = around * 2.0 * (HIGH + HALF) - HIGH - HALF;
        let y = v.clamp(-HALF, HALF);
        let z = HIGH - (v - y).abs();
        let n = Vec3::new(0.0, (y / HALF).powi(3), (z / HIGH).powi(4) + 0.1).normalize();
        b.sky = (100.0 + 130.0 * z / HIGH) as u8;
        let color = mix(colors[0], colors[1], r.unit());
        let size = sprig * r.range(0.8, 1.2);
        puff(&mut b, skin, color, Vec3::new(x, y, z), n, size, &mut r);
    }
    b
}

/// Cards around a center, which lean out.
fn clump(colors: [Color; 2], skin: MaterialId, count: usize, size: Vec2, seed: u64) -> Builder {
    let mut b = Builder::new();
    let mut r = Rng::new(seed);
    b.sky = 225;
    for i in 0..count {
        let a = Vec2::from_angle(i as f32 * 2.4 + r.range(-0.3, 0.3));
        let out = a.extend(0.0);
        let at = out * size.x * r.range(0.05, 0.25);
        let grow = (out * r.range(0.05, 0.4) + Vec3::Z).normalize() * size.y * r.range(0.7, 1.0);
        let across = a.perp().extend(0.0) * size.x * 0.4;
        let color = mix(colors[0], colors[1], r.unit());
        let n = (out + Vec3::Z).normalize();
        card(&mut b, skin, color, [at, grow, across], n, true);
    }
    b
}

/// Meshes for one day of the year.
pub struct Undergrowth {
    meshes: Vec<[MeshHandle; SHAPES]>,
    images: Vec<TextureId>,
}

impl Undergrowth {
    pub fn new(up: &Uploader, day: u32) -> Self {
        let mut images = Vec::new();
        let mut skin = |image: Image, shading: Shading| {
            images.push(up.create_image(image));
            up.add_material(&Material {
                shading,
                color_map: images.last().copied(),
                double_sided: true,
                alpha_test: true,
                roughness: 0.9,
                ..Material::default()
            })
        };
        let leaves = |translucency, wind| Shading::Foliage { translucency, wind };
        let grass = |translucency, wind| Shading::Grass { translucency, wind };
        let skins = Skins {
            lawn: skin(blades(40, 64, 8.0, 31), grass(0.1, 0.0)),
            prairie: skin(blades(30, 256, 1.5, 32), grass(0.2, 0.1)),
            brush: skin(sprig(Sprig::Feathery), leaves(0.4, 0.06)),
            juniper: skin(sprig(Sprig::Spray), leaves(0.2, 0.03)),
            rock: up.add_material(&Material {
                color: [3.0, 3.5, 4.4],
                ..Material::surface(Surface::Rock).mapped(Mapping::World)
            }),
        };
        let build = |g: Growth, i: u64| {
            let (c, seed) = (g.colors(day), g as u64 * 17 + i + 5);
            let v2 = Vec2::new;
            let lods = match g {
                Growth::Lawn => vec![
                    lod(
                        patch(c, skins.lawn, 256, v2(0.5, 0.06), seed).finish(),
                        0.24,
                    ),
                    lod(
                        patch(c, skins.lawn, 81, v2(0.9, 0.06), seed).finish(),
                        0.075,
                    ),
                ],
                Growth::Prairie => vec![
                    lod(tussock(c, skins.prairie, [60, 5], seed).finish(), 0.2),
                    lod(tussock(c, skins.prairie, [20, 2], seed).finish(), 0.085),
                    lod(tussock(c, skins.prairie, [5, 1], seed).finish(), 0.036),
                ],
                Growth::Brush => {
                    let shrub = |n, k| mound(c, skins.brush, n, v2(1.3, 1.0), k, seed).finish();
                    vec![
                        lod(shrub(90, 0.42), 0.1),
                        lod(shrub(26, 0.68), 0.03),
                        lod(shrub(8, 1.0), 0.008),
                    ]
                }
                Growth::Juniper => {
                    let shrub = |n, k| mound(c, skins.juniper, n, v2(2.3, 0.8), k, seed).finish();
                    vec![
                        lod(shrub(130, 0.5), 0.13),
                        lod(shrub(36, 0.85), 0.04),
                        lod(shrub(10, 1.3), 0.01),
                    ]
                }
                Growth::Hedge | Growth::Privet => {
                    let skin = if g == Growth::Hedge {
                        skins.juniper
                    } else {
                        skins.brush
                    };
                    let plant = |n, k| clipped(c, skin, n, k, seed).finish();
                    vec![
                        lod(plant(170, 0.27), 0.12),
                        lod(plant(56, 0.46), 0.04),
                        lod(plant(16, 0.8), 0.01),
                    ]
                }
                Growth::Reed => {
                    let tuft = |n, w| clump(c, skins.prairie, n, v2(w, 1.3), seed).finish();
                    vec![lod(tuft(26, 0.8), 0.09), lod(tuft(7, 1.1), 0.012)]
                }
                Growth::Stones => vec![
                    lod(stones(c, skins.rock, 11, seed).finish(), 0.1),
                    lod(stones(c, skins.rock, 3, seed).finish(), 0.03),
                ],
                Growth::Weeds => vec![
                    lod(
                        crack(c, skins.prairie, 16, v2(0.24, 0.15), seed).finish(),
                        0.12,
                    ),
                    lod(
                        crack(c, skins.prairie, 6, v2(0.48, 0.14), seed).finish(),
                        0.045,
                    ),
                ],
                Growth::Scrub => vec![
                    lod(scrub(c, &skins, 18, 9, seed).finish(), 0.2),
                    lod(scrub(c, &skins, 18, 3, seed).finish(), 0.085),
                    lod(scrub(c, &skins, 18, 1, seed).finish(), 0.03),
                ],
            };
            up.upload_lods(&lods)
        };
        let meshes = Growth::ALL
            .into_iter()
            .map(|g| std::array::from_fn(|i| build(g, i as u64)))
            .collect();
        Self { meshes, images }
    }

    /// Remove instances of the meshes first.
    pub fn free(&self, up: &Uploader) {
        self.meshes.iter().flatten().for_each(|&m| up.free_mesh(m));
        self.images.iter().for_each(|&i| up.free_image(i));
    }

    pub fn mesh(&self, g: Growth, shape: usize) -> MeshHandle {
        self.meshes[g as usize][shape % SHAPES]
    }
}
