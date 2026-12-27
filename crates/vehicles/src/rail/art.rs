//! Textures and signs inside trains.

use std::collections::HashMap;
use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rtd_render::Image;

use crate::build::Builder;
use crate::canvas::{Align, Art, Atlas, Face, Uv};
use crate::palette::{Mat, Noise};
use crate::parts::v2;

fn image(w: usize, h: usize, mut f: impl FnMut(usize, usize) -> [f32; 3]) -> Image {
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            rgba.extend(f(x, y).map(|c| c.clamp(0.0, 255.0) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: w as u32,
        height: h as u32,
        rgba,
    }
}

fn hex(c: u32) -> [f32; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8].map(f32::from)
}

/// The wool of the original benches, 0..1 across one bench: charcoal at the
/// sides, gray in the middle, and stripes from red to gold between.
pub fn striped() -> Image {
    let mut rng = Noise::new(5);
    image(512, 128, |x, y| {
        let u = (x as f32 + 0.5) / 512.0;
        let d = (u - 0.5).abs();
        // Stripes start 12% and end 27% of the width from the middle.
        let stripes = [
            (0.128, 0.150, 0xa52234),
            (0.150, 0.158, 0x3a2a30),
            (0.158, 0.177, 0xc02a34),
            (0.177, 0.184, 0x3a2a30),
            (0.184, 0.200, 0xd2442c),
            (0.200, 0.207, 0x3a2a30),
            (0.207, 0.220, 0xdd6a2a),
            (0.220, 0.227, 0x35292e),
            (0.227, 0.238, 0xe08a30),
            (0.238, 0.247, 0x302a30),
            (0.247, 0.256, 0xe2a63c),
        ];
        let base = if d < 0.128 {
            0x77737c
        } else if d < 0.262 {
            stripes
                .iter()
                .find(|s| d >= s.0 && d < s.1)
                .map_or(0x2c2a30, |s| s.2)
        } else {
            0x2b2a30
        };
        let weave = match (x % 3, y % 2) {
            (0, _) => 0.84,
            (_, 0) => 1.05,
            _ => 0.96,
        };
        let k = weave * (0.90 + 0.18 * rng.unit());
        hex(base).map(|c| c * k)
    })
}

/// Blue vinyl with flecks, which replaced the wool on some cars.
pub fn flecked() -> Image {
    let mut rng = Noise::new(23);
    let mut dots = vec![0u32; 256 * 256];
    for _ in 0..210 {
        let (x, y) = ((rng.unit() * 255.0) as usize, (rng.unit() * 255.0) as usize);
        let c = rng.pick(&[0xd9b04a, 0xc96a4a, 0xd8dce2, 0x5fb4c8, 0x27354f]);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            dots[((y + dy) % 256) * 256 + (x + dx) % 256] = c;
        }
    }
    image(256, 256, |x, y| {
        let d = dots[y * 256 + x];
        let base = if d != 0 { d } else { 0x56708f };
        let grid = if x % 6 == 0 || y % 6 == 0 { 0.84 } else { 1.0 };
        let k = grid * (0.92 + 0.14 * rng.unit());
        hex(base).map(|c| c * k)
    })
}

/// Ribs that run along the car; the tint gives the color.
pub fn ribbed_floor() -> Image {
    let mut rng = Noise::new(9);
    image(512, 512, |x, y| {
        // Ribs repeat along y, across the car: 48 to 0.6 m.
        let t = (y as f32 / 512.0 * 48.0).fract();
        let rib = if t < 0.62 { 1.06 } else { 0.70 };
        let edge = if (t - 0.62).abs() < 0.08 { 0.82 } else { 1.0 };
        let worn = 0.94 + 0.06 * ((x as f32 * 0.021).sin() * (y as f32 * 0.013).cos());
        [192.0 * rib * edge * worn * (0.95 + 0.1 * rng.unit()); 3]
    })
}

/// Reddish-brown laminate, with the grain along x; 0.5 m on a side.
pub fn wood() -> Image {
    // Clouds, bands, grain, and pores: cells along and across, and strength.
    const LAYERS: [(usize, usize, f32); 4] =
        [(2, 3, 0.20), (2, 10, 0.18), (3, 38, 0.16), (18, 170, 0.16)];
    let mut rng = Noise::new(31);
    let cells = LAYERS.map(|(along, across, _)| {
        let mut cell = || rng.unit() - 0.5;
        (0..along * across).map(|_| cell()).collect::<Vec<f32>>()
    });
    let near = |t: f32, n: usize| {
        let p = t * n as f32;
        let f = p.fract();
        let i = p as usize;
        (i % n, (i + 1) % n, f * f * (3.0 - 2.0 * f))
    };
    image(512, 512, |x, y| {
        let u = x as f32 / 512.0;
        let bend = 0.005 * (std::f32::consts::TAU * u).sin();
        let v = (y as f32 / 512.0 + bend).rem_euclid(1.0);
        let mut k = 1.0;
        for ((along, across, strength), cell) in LAYERS.iter().zip(&cells) {
            let (x0, x1, fx) = near(u, *along);
            let (y0, y1, fy) = near(v, *across);
            let row = |y: usize| {
                let (a, b) = (cell[y * along + x0], cell[y * along + x1]);
                a + (b - a) * fx
            };
            k += strength * (row(y0) + (row(y1) - row(y0)) * fy);
        }
        hex(0x552a1e).map(|c| c * k)
    })
}

type Signs = (Image, HashMap<&'static str, (Uv, Vec2)>);

static SIGNS: LazyLock<Signs> = LazyLock::new(draw);

pub fn sign_image() -> Image {
    SIGNS.0.clone()
}

pub fn sign_size(name: &str) -> Vec2 {
    SIGNS.1[name].1
}

/// Posters that fit the coves above the windows.
pub const POSTERS: [&str; 5] = [
    "poster.zoo",
    "poster.college",
    "poster.report",
    "poster.map",
    "poster.bakery",
];

/// Sign centered on `at`, facing `normal`, at its natural size times `k`.
pub fn sign(b: &mut Builder, name: &str, at: Vec3, normal: Vec3, k: f32) {
    let up = if normal.z.abs() > 0.9 {
        Vec3::X
    } else {
        Vec3::Z
    };
    let right = up.cross(normal).normalize();
    let up = normal.cross(right).normalize();
    let half = sign_size(name) * 0.5 * k;
    let q = |x: f32, y: f32| at + normal * 0.0015 + right * (half.x * x) + up * (half.y * y);
    b.set(Mat::Sign, 0xffffff);
    b.picture(
        [q(-1.0, -1.0), q(1.0, -1.0), q(1.0, 1.0), q(-1.0, 1.0)],
        SIGNS.1[name].0,
    );
}

/// Sign spanned by its lower-left, lower-right, upper-right, and upper-left
/// corners.
pub fn sign_on(b: &mut Builder, name: &str, corners: [Vec3; 4]) {
    b.set(Mat::Sign, 0xffffff);
    b.picture(corners, SIGNS.1[name].0);
}

fn person(a: &mut Art, c: Vec2, r: f32, color: u32) {
    a.circle(c + v2(0.0, -0.62 * r), 0.16 * r, color);
    a.line(
        &[c + v2(0.0, -0.45 * r), c + v2(0.05 * r, 0.10 * r)],
        0.18 * r,
        color,
    );
    a.line(
        &[
            c + v2(-0.28 * r, 0.62 * r),
            c + v2(0.05 * r, 0.05 * r),
            c + v2(0.30 * r, 0.62 * r),
        ],
        0.12 * r,
        color,
    );
}

/// The access symbol, with the wheel toward the left.
fn wheelchair(a: &mut Art, c: Vec2, r: f32, color: u32) {
    let at = |x: f32, y: f32| c + v2(x, y) * r;
    a.circle(at(-0.05, -0.80), 0.14 * r, color);
    let w = 0.13 * r;
    a.line(
        &[
            at(-0.05, -0.62),
            at(0.0, 0.05),
            at(0.42, 0.05),
            at(0.62, 0.62),
            at(0.78, 0.55),
        ],
        w,
        color,
    );
    a.line(&[at(-0.02, -0.28), at(0.36, -0.28)], w * 0.9, color);
    let arc: Vec<Vec2> = (0..=22)
        .map(|i| {
            let t = 0.65 + i as f32 / 22.0 * 3.9;
            at(-0.06 + 0.50 * t.cos(), 0.36 + 0.50 * t.sin())
        })
        .collect();
    a.line(&arc, w * 0.9, color);
}

fn draw() -> Signs {
    let mut atlas = Atlas::new(1024, 0xffb0b0b0);
    let mut map = HashMap::new();
    let mut add = |name: &'static str, w: f32, h: f32, scale: f32, f: &dyn Fn(&mut Art)| {
        let uv = atlas.draw(v2(w, h), scale, |a| f(a));
        map.insert(name, (uv, v2(w, h)));
    };
    let lines = |a: &mut Art, top: f32, size: f32, color: u32, text: &[&str]| {
        for (i, t) in text.iter().enumerate() {
            a.text(
                Face::Condensed,
                v2(a.size.x * 0.08, top + size * 1.6 * i as f32),
                Align::Left,
                size,
                color,
                t,
            );
        }
    };
    let bullets = |a: &mut Art, mut y: f32, size: f32, items: &[&[&str]]| {
        let x = a.size.x * 0.12;
        for item in items {
            a.circle(v2(x - size * 0.8, y - size * 0.45), size * 0.2, 0xffffff);
            for line in *item {
                a.text(Face::Print, v2(x, y), Align::Left, size, 0xffffff, line);
                y += size * 1.7;
            }
            y += size * 0.9;
        }
    };
    // Posters: made-up advertisers.
    let poster = |a: &mut Art, bg: u32, band: u32, ink: u32, head: &str, sub: &str| {
        a.fill(bg);
        let s = a.size;
        a.polygon(
            &[
                v2(0.0, s.y),
                v2(0.0, s.y * 0.62),
                v2(s.x * 0.34, s.y * 0.40),
                v2(s.x * 0.62, s.y * 0.74),
                v2(s.x, s.y * 0.52),
                v2(s.x, s.y),
            ],
            band,
        );
        a.label(v2(s.x * 0.5, s.y * 0.30), s.x * 0.86, s.y * 0.26, ink, head);
        a.label(
            v2(s.x * 0.5, s.y * 0.80),
            s.x * 0.80,
            s.y * 0.13,
            0xffffff,
            sub,
        );
    };
    for (name, colors, head, sub) in [
        (
            "poster.zoo",
            [0xf1ead2, 0x3c7a4a, 0x24502f],
            "MEET THE OTTERS",
            "Prairie Zoo  ·  open every day",
        ),
        (
            "poster.college",
            [0x233a63, 0x4f7fc0, 0xf6f2df],
            "FINISH YOUR DEGREE",
            "Evening classes near the station",
        ),
        (
            "poster.report",
            [0xf6f6f2, 0xb3262d, 0xb3262d],
            "SEE IT?  SAY IT.",
            "Tell the operator or a transit officer",
        ),
        (
            "poster.bakery",
            [0xf4d9a0, 0x8c4a2a, 0x5a2c18],
            "HOT ROLLS BY SIX",
            "Larimer Bread Company",
        ),
    ] {
        let [bg, band, ink] = colors;
        add(name, 0.70, 0.27, 360.0, &|a| {
            poster(a, bg, band, ink, head, sub)
        });
    }
    add("poster.map", 0.70, 0.27, 360.0, &|a| {
        a.fill(0xf8f8f5);
        a.rect(v2(0.0, 0.0), v2(0.70, 0.035), 0x1b4a97);
        a.label(v2(0.12, 0.018), 0.20, 0.020, 0xffffff, "Light Rail");
        // Schematic of the lines, with a dot at every few stations.
        let route = |a: &mut Art, pts: &[(f32, f32)], c: u32| {
            let p: Vec<Vec2> = pts.iter().map(|&(x, y)| v2(x, y)).collect();
            a.line(&p, 0.007, c);
            for w in p.windows(2) {
                for k in 0..=3 {
                    let q = w[0].lerp(w[1], k as f32 / 3.0);
                    a.circle(q, 0.0048, 0x1d1d1d);
                    a.circle(q, 0.0030, 0xffffff);
                }
            }
        };
        route(a, &[(0.05, 0.08), (0.19, 0.08), (0.27, 0.12)], 0x0a8fa8);
        route(
            a,
            &[(0.27, 0.10), (0.31, 0.15), (0.31, 0.22), (0.29, 0.255)],
            0x0a7d43,
        );
        route(
            a,
            &[(0.28, 0.08), (0.33, 0.14), (0.52, 0.17), (0.60, 0.25)],
            0x5b2d82,
        );
        route(
            a,
            &[(0.29, 0.10), (0.35, 0.13), (0.55, 0.15), (0.63, 0.24)],
            0xe0641e,
        );
        route(a, &[(0.64, 0.06), (0.63, 0.14), (0.61, 0.22)], 0xc9a400);
    });
    // Beside the doors and in the bicycle spaces.
    add("bike_zone", 0.20, 0.23, 700.0, &|a| {
        let (green, white) = (0x4fb848, 0xffffff);
        a.fill(green);
        a.label_in(
            Face::Print,
            v2(0.10, 0.034),
            0.126,
            0.0165,
            white,
            "BIKE ZONE",
        );
        bullets(
            a,
            0.067,
            0.0092,
            &[
                &["Stand and hold your bike", "at all times"],
                &["Do NOT leave your bike", "unattended"],
                &["Only 2 bikes per bike zone"],
                &["Bikes are not allowed", "behind the train operator"],
            ],
        );
        a.rect(v2(0.0, 0.205), v2(0.20, 0.23), 0xf4f4f0);
        a.label(
            v2(0.042, 0.215),
            0.056,
            0.0028,
            0x2a2a2a,
            "Regional Transportation District",
        );
        a.label(
            v2(0.042, 0.221),
            0.056,
            0.0028,
            0x2a2a2a,
            "303.299.6000  rtd-denver.com/bike",
        );
        let black = include_str!("../../../../assets/liveries/rtd/current-red.svg")
            .replace("#CE0E2D", "#1a1a1a");
        a.svg(&black, v2(0.117, 0.2135), 0.0165);
        a.label_in(
            Face::Print,
            v2(0.166, 0.2175),
            0.046,
            0.0068,
            green,
            "Bike-n-Ride",
        );
    });
    add("bike_zone_b", 0.20, 0.28, 700.0, &|a| {
        let (blue, white) = (0x23378b, 0xffffff);
        a.fill(blue);
        a.label_in(
            Face::Print,
            v2(0.10, 0.030),
            0.140,
            0.0150,
            white,
            "BIKE ZONE B",
        );
        bullets(
            a,
            0.062,
            0.0047,
            &[
                &[
                    "RTD is currently allowing passengers with",
                    "bikes to use this area when unoccupied.",
                ],
                &[
                    "This will provide a safer riding experience, allow us",
                    "to serve more riders with bikes, and limit crowding",
                    "in the stairwell areas.",
                ],
                &[
                    "Persons with disabilities always have priority in this",
                    "area. If priority seating is needed, return to Bike",
                    "Zone A with your bike.",
                ],
                &[
                    "Please yield access to passengers with disabilities",
                    "so they can get on and off the train safely.",
                ],
            ],
        );
        for x in [0.153, 0.179] {
            a.circle(v2(x, 0.228), 0.0095, white);
            a.circle(v2(x, 0.228), 0.0080, blue);
        }
        a.circle(v2(0.172, 0.198), 0.0042, white);
        a.circle(v2(0.172, 0.198), 0.0028, blue);
        let rider = [(0.166, 0.230), (0.166, 0.219), (0.161, 0.214)];
        let back = [
            (0.161, 0.214),
            (0.168, 0.205),
            (0.172, 0.211),
            (0.178, 0.211),
        ];
        a.line(&rider.map(Vec2::from), 0.0022, white);
        a.line(&back.map(Vec2::from), 0.0022, white);
        a.rect(v2(0.0, 0.246), v2(0.20, 0.28), 0xf4f0ea);
        for x in [0.026, 0.045] {
            a.circle(v2(x, 0.246), 0.0080, blue);
            a.circle(v2(x, 0.246), 0.0045, white);
        }
        a.label(
            v2(0.045, 0.264),
            0.052,
            0.0050,
            0x4a4a4c,
            "rtd-denver.com/bike",
        );
        a.label(v2(0.143, 0.2625), 0.036, 0.0060, blue, "Bike-n-Ride");
        a.svg(
            include_str!("../../../../assets/liveries/rtd/current-badge.svg"),
            v2(0.170, 0.252),
            0.0160,
        );
    });
    add("access", 0.10, 0.10, 700.0, &|a| {
        a.fill(0x1b57a6);
        wheelchair(a, v2(0.046, 0.056), 0.040, 0xffffff);
    });
    add("securement", 0.17, 0.11, 700.0, &|a| {
        a.fill(0xe9b927);
        lines(
            a,
            0.024,
            0.0085,
            0x1c1c1c,
            &[
                "Wheelchair and scooter space",
                "Set your brakes.",
                "Turn off power.",
                "Hold the rail.",
            ],
        );
        a.rect(v2(0.0, 0.082), v2(0.17, 0.11), 0x1c1c1c);
        a.label(v2(0.085, 0.096), 0.14, 0.010, 0xe9b927, "PRIORITY AREA");
    });
    add("priority", 0.26, 0.09, 600.0, &|a| {
        a.fill(0xf4f4f0);
        a.rect(v2(0.0, 0.0), v2(0.26, 0.022), 0x1b57a6);
        a.label(v2(0.13, 0.011), 0.22, 0.012, 0xffffff, "PRIORITY SEATING");
        a.label(
            v2(0.13, 0.042),
            0.23,
            0.013,
            0x1c1c1c,
            "Seniors and people with disabilities",
        );
        a.label(
            v2(0.13, 0.068),
            0.22,
            0.011,
            0x1c1c1c,
            "Asientos reservados",
        );
    });
    add("siemens", 0.12, 0.034, 900.0, &|a| {
        a.fill(0x7d817c);
        a.rounded(v2(0.004, 0.004), v2(0.116, 0.030), 0.002, 0x23504a);
        a.label(v2(0.06, 0.017), 0.10, 0.013, 0xe6e8e2, "SIEMENS");
    });
    add("emergency_door", 0.09, 0.12, 700.0, &|a| {
        a.fill(0xf4f4f0);
        a.rect(v2(0.0, 0.0), v2(0.09, 0.03), 0xc8242a);
        a.label(v2(0.045, 0.015), 0.08, 0.012, 0xffffff, "EMERGENCY");
        a.circle(v2(0.045, 0.062), 0.022, 0xc8242a);
        a.circle(v2(0.045, 0.062), 0.014, 0xf4f4f0);
        a.label(
            v2(0.045, 0.100),
            0.08,
            0.009,
            0x1c1c1c,
            "Pull to open the door",
        );
    });
    add("intercom", 0.11, 0.16, 700.0, &|a| {
        a.fill(0x9a968c);
        for i in 0..7 {
            for j in 0..5 {
                a.circle(
                    v2(0.034 + 0.007 * i as f32, 0.030 + 0.007 * j as f32),
                    0.0021,
                    0x1c1c1c,
                );
            }
        }
        a.circle(v2(0.055, 0.092), 0.010, 0xb3202a);
        a.label(
            v2(0.055, 0.120),
            0.09,
            0.008,
            0x1c1c1c,
            "EMERGENCY INTERCOM",
        );
        a.label(
            v2(0.055, 0.136),
            0.08,
            0.007,
            0x1c1c1c,
            "Push button to talk",
        );
    });
    add("no_smoking", 0.10, 0.10, 600.0, &|a| {
        a.fill(0xf4f4f0);
        a.circle(v2(0.05, 0.05), 0.042, 0xc8242a);
        a.circle(v2(0.05, 0.05), 0.034, 0xf4f4f0);
        a.rect(v2(0.024, 0.046), v2(0.070, 0.054), 0x1c1c1c);
        a.line(&[v2(0.024, 0.024), v2(0.076, 0.076)], 0.008, 0xc8242a);
    });
    add("do_not_cross", 0.26, 0.085, 700.0, &|a| {
        a.fill(0xf4f4f0);
        for (x, k) in [(0.040, 1.0), (0.220, -1.0)] {
            a.circle(v2(x, 0.0425), 0.034, 0xc8242a);
            a.circle(v2(x, 0.0425), 0.028, 0xf4f4f0);
            person(a, v2(x, 0.044), 0.028, 0x1c1c1c);
            a.line(
                &[v2(x - 0.022 * k, 0.0205), v2(x + 0.022 * k, 0.0645)],
                0.005,
                0xc8242a,
            );
        }
        a.label(v2(0.13, 0.030), 0.10, 0.017, 0x1c1c1c, "DO NOT");
        a.label(v2(0.13, 0.057), 0.10, 0.017, 0x1c1c1c, "CROSS");
    });
    add("exit_arrows", 0.40, 0.055, 700.0, &|a| {
        a.fill(0xf1eed8);
        a.label(v2(0.20, 0.0275), 0.27, 0.030, 0xc0262c, "EMERGENCY EXIT");
        for k in [-1.0, 1.0] {
            let x = |d: f32| 0.20 + k * d;
            a.polygon(
                &[
                    v2(x(0.19), 0.0275),
                    v2(x(0.168), 0.014),
                    v2(x(0.168), 0.041),
                ],
                0xc0262c,
            );
            a.line(
                &[v2(x(0.15), 0.0275), v2(x(0.172), 0.0275)],
                0.007,
                0xc0262c,
            );
        }
    });
    add("exit_window", 0.32, 0.10, 600.0, &|a| {
        a.fill(0xf1ecc4);
        a.outline(
            &[
                v2(0.004, 0.004),
                v2(0.316, 0.004),
                v2(0.316, 0.096),
                v2(0.004, 0.096),
            ],
            0.003,
            0xc0262c,
        );
        a.label(v2(0.16, 0.028), 0.28, 0.030, 0xc0262c, "EMERGENCY EXIT");
        a.label(
            v2(0.16, 0.060),
            0.28,
            0.010,
            0x2a2a2a,
            "Pull red handle to remove rubber strip.",
        );
        a.label(
            v2(0.16, 0.078),
            0.26,
            0.010,
            0x2a2a2a,
            "Pull window in by its handle.",
        );
    });
    add("cab_door", 0.20, 0.06, 600.0, &|a| {
        a.fill(0xf4f4f0);
        a.label(
            v2(0.10, 0.020),
            0.18,
            0.013,
            0xb3202a,
            "AUTHORIZED PERSONNEL ONLY",
        );
        a.label(
            v2(0.10, 0.043),
            0.17,
            0.010,
            0x1c1c1c,
            "Solo personal autorizado",
        );
    });
    let mut img = atlas.image();
    // Keeps the mip levels opaque.
    for p in img.rgba.as_chunks_mut::<4>().0 {
        p[3] = 255;
    }
    (img, map)
}

/// Outline of the access symbol painted on floors, 1 m across.
pub fn floor_symbol(b: &mut Builder, at: Vec3, turn: f32, size: f32) {
    use crate::build::rim;
    use crate::patch::Flat;
    use crate::region::Region;
    let f = Flat(
        glam::Affine3A::from_translation(at)
            * crate::parts::turn_z(turn)
            * glam::Affine3A::from_scale(Vec3::splat(size)),
    );
    b.set(Mat::Matte, 0xd9d6c4);
    let mut bar = |pts: &[(f32, f32)], w: f32| {
        for q in pts.windows(2) {
            let (a, c) = (v2(q[0].0, q[0].1), v2(q[1].0, q[1].1));
            let d = (c - a).normalize_or_zero() * w * 0.5;
            let n = v2(-d.y, d.x);
            b.sheet(
                &f,
                &Region::polygon([a - d - n, c + d - n, c + d + n, a - d + n]),
                0.002,
                rim(0.0, 0.0),
            );
        }
    };
    let arc: Vec<(f32, f32)> = (0..=16)
        .map(|i| {
            let t = -0.65 - i as f32 / 16.0 * 3.9;
            (-0.03 + 0.25 * t.cos(), -0.18 + 0.25 * t.sin())
        })
        .collect();
    bar(&arc, 0.05);
    bar(
        &[
            (-0.03, 0.30),
            (0.0, -0.03),
            (0.21, -0.03),
            (0.31, -0.31),
            (0.39, -0.28),
        ],
        0.06,
    );
    bar(&[(-0.01, 0.13), (0.18, 0.13)], 0.05);
    b.sheet(
        &f,
        &Region::circle(v2(-0.03, 0.40), 0.065, 14),
        0.002,
        rim(0.0, 0.0),
    );
}
