//! Materials shared by every vehicle.  Most take their color from the vertex
//! tint, so a whole vehicle needs only a few.

use glam::Vec2;
use rtd_render::{GlassRain, Image, Mapping, Material, Shading, Surface, Uploader, srgb};

use crate::canvas::{Atlas, image_of};

/// Index into the palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Mat {
    /// Clearcoated body paint, colored by the livery image; use a white tint.
    Paint,
    /// Smooth molded plastic, powder coat, and laminate.
    Satin,
    /// Textured plastic and dull paint.
    Matte,
    Rubber,
    /// Brushed stainless steel.
    Steel,
    Chrome,
    /// Machined aluminum.
    Alloy,
    /// Tinted passenger window.
    Glass,
    Windshield,
    /// Shade band at the top of the windshield.
    ShadeBand,
    /// Clear partitions and gauge lenses.
    Clear,
    /// Ribbed lens over a lamp.
    Lens,
    /// Seat fabric, with UVs in meters.
    Fabric,
    /// Speckled vinyl floor, with UVs in meters.
    Floor,
    /// Pebbled aluminum lower wall panels, with UVs in meters.
    Panel,
    /// Cab labels and gauge faces, lit by the panel lamps.
    Dash,
    /// Interior signs and advertisements.
    Sign,
    LampWhite,
    LampHeadlight,
    LampAmber,
    LampRed,
    LampGreen,
    LampBlue,
    /// Ceiling light diffuser.
    LampCeiling,
    /// Lit panel of a device, which dims in the dark as displays do.
    Backlit,
    /// Clearcoated paint in the tint's color, whatever the livery.
    Gloss,
    /// Replaced per instance by a display, mirror, or paint.
    Slot,
    /// Decal of the holes in a wire mesh, with UVs in meters.
    Holes,
    /// Decal of heel marks and spills on a floor, with UVs in meters.
    Scuffs,
}

pub const COUNT: usize = Mat::Scuffs as usize + 1;

/// Sides of the repeating textures, in meters.
const FABRIC: f32 = 0.52;
const FLOOR: f32 = 0.6;
const MESH: f32 = 0.176;
const SCUFFS: f32 = 2.2;

pub const IMAGE_FABRIC: usize = 0;
pub const IMAGE_FLOOR: usize = 1;
pub const IMAGE_PANEL: usize = 2;
pub const IMAGE_DASH: usize = 3;
pub const IMAGE_DASH_GLOW: usize = 4;
pub const IMAGE_SIGNS: usize = 5;
pub const IMAGE_LIVERY: usize = 6;

/// A material whose maps are indices into the model's images.
#[derive(Clone, Debug)]
pub struct Entry {
    pub material: Material,
    pub color_map: Option<usize>,
    pub emissive_map: Option<usize>,
}

fn plain(rough: f32, metal: f32) -> Material {
    Material {
        metallic: metal,
        // Stains move with the vehicle.
        mapping: Mapping::Object,
        ..Material::plain([1.0; 3], rough)
    }
}

fn glass(color: u32, opacity: f32, rain: GlassRain) -> Material {
    Material {
        shading: Shading::Glass { opacity, rain },
        double_sided: true,
        ..Material::plain(srgb(color), 0.03)
    }
}

fn lamp(color: [f32; 3]) -> Material {
    Material {
        emissive: color,
        weathered: false,
        ..plain(0.25, 0.0)
    }
}

/// Molded with a fine grain, whose bumps have `depth`.
fn grained(rough: f32, depth: f32) -> Material {
    Material {
        roughness: rough / 0.55,
        normal_strength: depth,
        mapping: Mapping::Object,
        ..Material::tinted(Surface::Plastic, [1.0; 3])
    }
}

/// Clearcoated body paint.
pub fn coat() -> Material {
    Material {
        shading: Shading::CarPaint { flake: 0.0 },
        grime: 0.05,
        ..plain(0.42, 0.0)
    }
}

pub fn entries() -> Vec<Entry> {
    use Mat::*;
    let all = [
        Paint,
        Satin,
        Matte,
        Rubber,
        Steel,
        Chrome,
        Alloy,
        Glass,
        Windshield,
        ShadeBand,
        Clear,
        Lens,
        Fabric,
        Floor,
        Panel,
        Dash,
        Sign,
        LampWhite,
        LampHeadlight,
        LampAmber,
        LampRed,
        LampGreen,
        LampBlue,
        LampCeiling,
        Backlit,
        Gloss,
        Slot,
        Holes,
        Scuffs,
    ];
    all.iter()
        .enumerate()
        .map(|(i, &m)| {
            assert_eq!(i, m as usize);
            let mut e = Entry {
                material: plain(0.6, 0.0),
                color_map: None,
                emissive_map: None,
            };
            let inside = |m: Material| Material {
                weathered: false,
                ..m
            };
            e.material = match m {
                Paint => {
                    e.color_map = Some(IMAGE_LIVERY);
                    coat()
                }
                Gloss => coat(),
                Satin => grained(0.45, 0.6),
                Matte => grained(0.72, 1.0),
                Rubber => Material {
                    grime: 0.3,
                    ..plain(0.9, 0.0)
                },
                Steel => inside(Material {
                    color: [0.61; 3],
                    ..plain(0.33, 1.0)
                }),
                Chrome => Material {
                    color: [0.75; 3],
                    ..plain(0.08, 1.0)
                },
                Alloy => Material {
                    color: [0.6, 0.6, 0.61],
                    grime: 0.25,
                    ..plain(0.32, 1.0)
                },
                Glass => glass(0x1b211f, 0.52, GlassRain::Drops),
                Windshield => glass(0x9fb0a8, 0.08, GlassRain::Windshield),
                ShadeBand => glass(0x0d4a8c, 0.72, GlassRain::Windshield),
                Clear => inside(glass(0xc8d2d2, 0.06, GlassRain::None)),
                // Polycarbonate yellows and hazes in the sun.
                Lens => Material {
                    grime: 0.5,
                    ..glass(0xe9dcae, 0.20, GlassRain::None)
                },
                Fabric => {
                    e.color_map = Some(IMAGE_FABRIC);
                    inside(Material {
                        grime: 0.4,
                        shading: Shading::Cloth { sheen: 0.35 },
                        ..plain(0.95, 0.0)
                    })
                }
                Floor => {
                    e.color_map = Some(IMAGE_FLOOR);
                    inside(Material {
                        grime: 0.65,
                        ..plain(0.62, 0.0)
                    })
                }
                Panel => {
                    e.color_map = Some(IMAGE_PANEL);
                    inside(Material {
                        grime: 0.12,
                        ..plain(0.5, 0.15)
                    })
                }
                Dash => {
                    e.color_map = Some(IMAGE_DASH);
                    e.emissive_map = Some(IMAGE_DASH_GLOW);
                    inside(Material {
                        emissive: [6.0; 3],
                        ..grained(0.62, 0.7)
                    })
                }
                Sign => {
                    e.color_map = Some(IMAGE_SIGNS);
                    inside(plain(0.45, 0.0))
                }
                LampWhite => lamp([9000.0, 8600.0, 7600.0]),
                LampHeadlight => lamp([90_000.0, 86_000.0, 76_000.0]),
                LampAmber => lamp([9000.0, 3300.0, 150.0]),
                LampRed => lamp([6000.0, 130.0, 60.0]),
                LampGreen => lamp([60.0, 2400.0, 320.0]),
                LampBlue => lamp([60.0, 260.0, 3000.0]),
                LampCeiling => inside(lamp([2100.0, 2050.0, 1900.0])),
                Backlit => inside(Material {
                    shading: Shading::Screen { led: [0.0; 2] },
                    ..lamp([500.0; 3])
                }),
                Slot => plain(0.2, 0.0),
                Holes | Scuffs => Material {
                    shading: Shading::Decal { wear: 0.0 },
                    ..plain(0.9, 0.0)
                },
            };
            e
        })
        .collect()
}

/// Registers the palette; the result is indexed by [`Mat`].
pub fn register(up: &Uploader, images: &[Image]) -> Vec<rtd_render::MaterialId> {
    let maps: Vec<_> = images
        .iter()
        .enumerate()
        .map(|(k, i)| match k {
            // Block artifacts would show on small letters of the dash.
            IMAGE_DASH | IMAGE_DASH_GLOW if i.width <= 1024 => up.share_image(i, false),
            _ => up.share_image(i, true),
        })
        .collect();
    let (holes, scuffs) = (
        up.share_image(&holes(), false),
        up.share_image(&scuffs(), false),
    );
    entries()
        .into_iter()
        .enumerate()
        .map(|(k, e)| {
            let mut m = e.material;
            m.color_map = e.color_map.map(|i| maps[i]);
            if k == Mat::Holes as usize {
                m.color_map = Some(holes);
            }
            if k == Mat::Scuffs as usize {
                m.color_map = Some(scuffs);
            }
            m.emissive_map = e.emissive_map.map(|i| maps[i]);
            up.add_material(&m)
        })
        .collect()
}

/// Scales meters to a repeating texture's UVs.
pub fn texture_scale(mat: Mat) -> f32 {
    match mat {
        Mat::Fabric => 1.0 / FABRIC,
        Mat::Floor => 1.0 / FLOOR,
        Mat::Panel => 1.0 / 0.5,
        Mat::Holes => 1.0 / MESH,
        Mat::Scuffs => 1.0 / SCUFFS,
        _ => 1.0,
    }
}

/// Small deterministic generator for textures.
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9) | 1)
    }

    /// 0..1
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.unit() * items.len() as f32) as usize % items.len()]
    }
}

/// Blends two sRGB colors.
fn mix(colors: [u32; 2], t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |out, &k| {
        let [a, b] = colors.map(|c| (c >> k & 0xff) as f32);
        out | ((a + (b - a) * t) as u32) << k
    })
}

/// RTD's moquette: black, with blue, green, and purple flecks, and triangles
/// that fade between yellow, orange, and red.
pub fn fabric() -> Image {
    const N: usize = 512;
    let mut a = Atlas::new(N as u32 + 4, 0xff17171c);
    let mut rng = Noise::new(7);
    a.draw(Vec2::ONE, N as f32, |art| {
        // Tapering strip from `at` along `run`, with the ends' widths as
        // offsets across, repeated at the tile's edges.
        let mut strip = |at: Vec2, run: Vec2, across: [Vec2; 2], colors: [u32; 2]| {
            let steps = if colors[0] == colors[1] { 1 } else { 9 };
            for k in 0..steps {
                let (t0, t1) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
                let color = mix(colors, (t0 + t1) * 0.5);
                let near = across[0].lerp(across[1], t0);
                let far = across[0].lerp(across[1], t1);
                for ox in [-1.0, 0.0, 1.0] {
                    for oy in [-1.0, 0.0, 1.0] {
                        let c = at + Vec2::new(ox, oy);
                        let p = [
                            c + run * t0,
                            c + run * t1,
                            c + run * t1 + far,
                            c + run * t0 + near,
                        ];
                        art.polygon(&p, color);
                    }
                }
            }
        };
        // Dark ground of long blue, green, purple, and black bands.
        for _ in 0..120 {
            let at = Vec2::new(rng.unit(), rng.unit());
            let turn = rng.pick(&[1.0f32, 1.25, 1.9, 2.2]);
            let run = Vec2::from_angle(turn) * (0.18 + 0.22 * rng.unit());
            let across = Vec2::new(0.05 + 0.06 * rng.unit(), 0.0);
            let color = rng.pick(&[
                0x23305a, 0x1c2a4c, 0x1d3f3a, 0x36234c, 0x141418, 0x101014, 0x16161b, 0x451f40,
                0x1f3f56, 0x4a1c26,
            ]);
            strip(at, run, [across, across], [color; 2]);
        }
        const YELLOW: u32 = 0xf8bd4e;
        const ORANGE: u32 = 0xe8752c;
        const SCARLET: u32 = 0xc92a2c;
        for gy in 0..5 {
            for gx in 0..5 {
                let jitter = Vec2::new(rng.unit(), rng.unit()) * 0.08;
                let shift = if gy % 2 == 0 { 0.0 } else { 0.1 };
                let at = Vec2::new(gx as f32 * 0.2 + shift, gy as f32 * 0.2) + jitter;
                let up = if rng.unit() < 0.5 { 1.0 } else { -1.0 };
                if (gx + 2 * gy) % 5 < 2 {
                    // Long slanted bar.
                    let run = Vec2::from_angle(if up > 0.0 { 1.15 } else { 2.15 }) * 0.25;
                    let across = Vec2::new(0.085, 0.02 * up);
                    strip(at, run, [across; 2], [0xf0923a, SCARLET]);
                } else {
                    // A black tile between two triangles.
                    let run = Vec2::new(0.02, 0.115 * up);
                    let across = Vec2::new(0.105, 0.035);
                    strip(at - run * 0.8, run, [across * 1.1; 2], [0x0d0d10; 2]);
                    strip(at, run, [across, Vec2::ZERO], [YELLOW, ORANGE]);
                    let c = at - run * 0.85 - across * 0.45;
                    strip(c, -run * 0.8, [across * 0.75, Vec2::ZERO], [ORANGE, YELLOW]);
                }
            }
        }
    });
    let mut img = crop(a.image(), 2, N);
    // Woven ribs, two pixels apart.
    for y in 0..N {
        for x in 0..N {
            let k = match (x % 4 < 2, y % 3 == 0) {
                (true, false) => 1.06,
                (false, false) => 0.8,
                _ => 0.62,
            };
            scale_px(&mut img, x, y, k * (0.93 + 0.14 * rng.unit()));
        }
    }
    img
}

/// Slate-blue vinyl with small flecks, on the 16th Street FreeRide.
pub fn vinyl() -> Image {
    const N: usize = 512;
    let mut a = Atlas::new(N as u32 + 4, 0xff17171c);
    let mut rng = Noise::new(23);
    a.draw(Vec2::ONE, N as f32, |art| {
        art.fill(0x4a5674);
        for i in 0..2600 {
            let c = Vec2::new(rng.unit(), rng.unit());
            let color = match i % 13 {
                0 => 0xb9825a,
                1 | 2 => 0xa9b7cf,
                3..=7 => 0x3d4763,
                _ => 0x5c6a8a,
            };
            let r = 0.0016 + 0.0022 * rng.unit();
            art.circle(c, r, color);
        }
    });
    crop(a.image(), 2, N)
}

/// Navy plush of the coaches, with rows of pale rectangular flecks.
pub fn coach_fabric() -> Image {
    const N: usize = 512;
    let mut a = Atlas::new(N as u32 + 4, 0xff17171c);
    let mut rng = Noise::new(19);
    a.draw(Vec2::ONE, N as f32, |art| {
        art.fill(0x16265a);
        const CELLS: usize = 52;
        let cell = 1.0 / CELLS as f32;
        for y in 0..CELLS {
            for x in 0..CELLS {
                let t = rng.unit();
                let color = match t {
                    _ if t < 0.34 => 0x111e4a,
                    _ if t < 0.58 => 0x1d3676,
                    _ if t < 0.72 => 0x3560ac,
                    _ if t < 0.82 => 0x7fa0d8,
                    _ if t < 0.88 => 0xc9d6ee,
                    _ => continue,
                };
                let at = Vec2::new(x as f32, y as f32) * cell;
                let size = Vec2::new(0.35 + 0.45 * rng.unit(), 0.35 + 0.5 * rng.unit()) * cell;
                let at = at + (Vec2::splat(cell) - size) * Vec2::new(rng.unit(), rng.unit());
                art.rect(at, at + size, color);
            }
        }
    });
    let mut img = crop(a.image(), 2, N);
    for y in 0..N {
        for x in 0..N {
            scale_px(&mut img, x, y, 0.82 + 0.3 * rng.unit());
        }
    }
    img
}

fn crop(img: Image, at: usize, n: usize) -> Image {
    let w = img.width as usize;
    let rgba = (0..n)
        .flat_map(|y| {
            let i = ((y + at) * w + at) * 4;
            img.rgba[i..i + n * 4].to_vec()
        })
        .collect();
    Image {
        width: n as u32,
        height: n as u32,
        rgba,
    }
}

fn scale_px(img: &mut Image, x: usize, y: usize, k: f32) {
    let i = (y * img.width as usize + x) * 4;
    for c in &mut img.rgba[i..i + 3] {
        *c = (*c as f32 * k).clamp(0.0, 255.0) as u8;
    }
}

/// Eight by eight rounded holes.
fn holes() -> Image {
    const N: i32 = 256;
    const HOLE: i32 = 32;
    let at = |v: i32| (v % HOLE * 2 + 1 - HOLE).abs() as f32 * 0.5;
    let rgba = (0..N * N)
        .flat_map(|i| {
            let p = glam::Vec2::new(at(i % N), at(i / N)) - 8.0;
            let d = p.max(glam::Vec2::ZERO).length() - 4.0;
            // Alpha averages to the holes' share of the area with distance.
            [8, 8, 8, ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u8]
        })
        .collect();
    Image {
        width: N as u32,
        height: N as u32,
        rgba,
    }
}

fn scuffs() -> Image {
    const N: i32 = 512;
    let mut alpha = vec![0f32; (N * N) as usize];
    let mut rng = Noise::new(23);
    let mut dab = |x: f32, y: f32, r: f32, a: f32| {
        let reach = r.ceil() as i32;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let k = 1.0 - (dx as f32).hypot(dy as f32) / r;
                if k > 0.0 {
                    let (x, y) = ((x as i32 + dx).rem_euclid(N), (y as i32 + dy).rem_euclid(N));
                    let i = (y * N + x) as usize;
                    alpha[i] += a * k * (1.0 - alpha[i]);
                }
            }
        }
    };
    let side = N as f32;
    // Tracked dirt, and a few dried spills.
    for _ in 0..90 {
        let r = 16.0 + 50.0 * rng.unit();
        dab(rng.unit() * side, rng.unit() * side, r, 0.24);
    }
    for _ in 0..9 {
        let r = 4.0 + 9.0 * rng.unit();
        dab(rng.unit() * side, rng.unit() * side, r, 0.5);
    }
    // Heel marks.
    for _ in 0..130 {
        let mut p = Vec2::new(rng.unit(), rng.unit()) * side;
        let mut turn = rng.unit() * std::f32::consts::TAU;
        let bend = (rng.unit() - 0.5) * 0.12;
        let a = 0.12 + 0.3 * rng.unit();
        for _ in 0..(4.0 + 12.0 * rng.unit()) as usize {
            dab(p.x, p.y, 1.7, a);
            p += Vec2::from_angle(turn);
            turn += bend;
        }
    }
    Image {
        width: N as u32,
        height: N as u32,
        rgba: alpha
            .iter()
            .flat_map(|a| [46, 41, 35, (a * 255.0) as u8])
            .collect(),
    }
}

/// White, so that the vertex tint gives the color, with light and dark chips.
pub fn floor() -> Image {
    const N: usize = 512;
    let mut p = tiny_skia::Pixmap::new(N as u32, N as u32).expect("nonzero size");
    p.fill(tiny_skia::Color::from_rgba8(200, 200, 200, 255));
    let mut img = image_of(&p);
    let mut rng = Noise::new(3);
    for y in 0..N {
        for x in 0..N {
            scale_px(&mut img, x, y, 0.95 + 0.1 * rng.unit());
        }
    }
    for _ in 0..2600 {
        let (x, y) = ((rng.unit() * 511.0) as usize, (rng.unit() * 511.0) as usize);
        let k = if rng.unit() > 0.45 { 1.27 } else { 0.72 };
        scale_px(&mut img, x, y, k);
        if rng.unit() > 0.5 {
            scale_px(&mut img, (x + 1) % N, y, k);
        }
    }
    img
}

/// Pebbled aluminum: soft bright and dark grains.
pub fn panel() -> Image {
    const N: usize = 256;
    let mut rng = Noise::new(11);
    let mut h = vec![0f32; N * N];
    for _ in 0..5200 {
        let (cx, cy) = (
            (rng.unit() * N as f32) as i32,
            (rng.unit() * N as f32) as i32,
        );
        let a = rng.unit() - 0.5;
        for dy in -3i32..=3 {
            for dx in -3i32..=3 {
                let w = (-((dx * dx + dy * dy) as f32) / 3.0).exp();
                let x = (cx + dx).rem_euclid(N as i32) as usize;
                let y = (cy + dy).rem_euclid(N as i32) as usize;
                h[y * N + x] += a * w;
            }
        }
    }
    let rgba = h
        .iter()
        .flat_map(|v| {
            let c = (205.0 + v * 46.0).clamp(120.0, 255.0) as u8;
            [c, c, c, 255]
        })
        .collect();
    Image {
        width: N as u32,
        height: N as u32,
        rgba,
    }
}

/// Images shared by every vehicle, indexed by the `IMAGE_*` constants.
///
/// Vehicles without a working cab pass `None`.
pub fn images(cab: Option<&crate::cab::Artwork>) -> Vec<Image> {
    let [dash, glow] = cab.map_or_else(crate::cab::blank, |a| a.images.clone());
    vec![
        fabric(),
        floor(),
        panel(),
        dash,
        glow,
        crate::interior::sign_image(),
        bare(),
    ]
}

/// Plain white, until a livery covers the paint.
pub fn bare() -> Image {
    Image {
        width: 4,
        height: 4,
        rgba: [0xf4, 0xf4, 0xf0, 0xff].repeat(16),
    }
}
