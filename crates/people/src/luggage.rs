//! Suitcases, duffels, and ski gear.  Long gear stands upright, with the wide
//! side along x, and any bindings toward +y.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Quat, Vec2, Vec3};
use rtd_passengers::BagKind;
use rtd_render::MaterialId;

use crate::kit::{Kit, bent, v};
use crate::materials::Fabric;
use crate::noise::{lerp, smoothstep};
use crate::props::{Joint, Made, piece};

const BLACK: [u8; 3] = [30, 30, 33];
const STEEL: [u8; 3] = [186, 188, 192];
const Q: Quat = Quat::IDENTITY;

/// Where a hand holds long gear: the height above the lower end, and the
/// distance from the middle.
pub(crate) fn grasp(kind: BagKind, size: Vec3) -> Option<(f32, f32)> {
    let (l, w) = (size.x, size.y);
    match kind {
        BagKind::Skis => Some((l * 0.66, 0.030)),
        BagKind::Snowboard => Some((l * 0.73, w * 0.43)),
        BagKind::SkiPoles => Some((l - 0.065, 0.0)),
        BagKind::SkiBag => Some((l * 0.60, w * 0.5 + 0.032)),
        BagKind::BoardBag => Some((l * 0.62, w * 0.5 + 0.032)),
        _ => None,
    }
}

/// A lighter or darker shade of the same color.
fn shade(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|c| (f32::from(c) * k).min(255.0) as u8)
}

/// A second color for graphics, which differs between sizes.
fn accent(color: [u8; 3], size: Vec3) -> [u8; 3] {
    const LIST: [[u8; 3]; 5] = [
        [226, 224, 216],
        [214, 120, 34],
        [58, 158, 176],
        [222, 190, 60],
        [168, 172, 178],
    ];
    let k = (size.x * 1000.0) as usize + usize::from(color[2]);
    LIST[k % LIST.len()]
}

pub(crate) fn bag(k: &mut Kit, out: &mut Vec<Made>, kind: BagKind, color: [u8; 3], size: Vec3) {
    match kind {
        BagKind::CarryOn | BagKind::Checked => suitcase(k, out, color, size),
        BagKind::Duffel => duffel(k, color, size),
        BagKind::BootBag => boot_bag(k, color, size),
        BagKind::Skis => skis(k, color, size),
        BagKind::SkiPoles => poles(k, color, size),
        BagKind::Snowboard => snowboard(k, color, size),
        BagKind::SkiBag => {
            let thick = size.z;
            long_bag(k, color, size, |t| {
                let mid = smoothstep(0.0, 0.34, t) * (1.0 - smoothstep(0.62, 1.0, t));
                [lerp(0.66, 1.0, mid), lerp(0.42, 1.0, mid) * thick * 0.5]
            });
        }
        BagKind::BoardBag => {
            let thick = size.z;
            long_bag(k, color, size, |t| {
                let mid = smoothstep(0.06, 0.32, t) * (1.0 - smoothstep(0.68, 0.94, t));
                [lerp(0.97, 1.0, mid), lerp(0.36, 1.0, mid) * thick * 0.5]
            });
        }
    }
}

/// A padded bag for one pair of skis or one board.  `profile` gives the share
/// of the width, and half of the thickness, along the bag from 0 to 1.
fn long_bag(k: &mut Kit, color: [u8; 3], size: Vec3, profile: impl Fn(f32) -> [f32; 2]) {
    let (l, w) = (size.x, size.y);
    let nylon = k.fabric(Fabric::Nylon);
    let half = |z: f32| {
        let [a, b] = profile((z / l).clamp(0.0, 1.0));
        // Corners round off over the last few centimeters.
        let cap = (w * 0.42).min(0.12);
        let end = (z.min(l - z) / cap).clamp(0.0, 1.0);
        let round = (1.0 - (1.0 - end) * (1.0 - end)).sqrt();
        // The cloth hangs a little loose between the straps.
        let loose = 1.0 + 0.030 * (z * 23.0 + l * 9.0).sin() * end;
        Vec2::new(
            (a * w * 0.5 * lerp(0.40, 1.0, round)).max(0.004),
            (b * loose * lerp(0.25, 1.0, round)).max(0.004),
        )
    };
    let n = 34;
    let mut rows = vec![(0.0, Vec2::splat(0.002))];
    rows.extend((0..=n).map(|i| {
        let u = i as f32 / n as f32;
        // Closer together near the ends.
        let z = l * (0.5 - 0.5 * (u * PI).cos());
        (z, half(z))
    }));
    rows.push((l, Vec2::splat(0.002)));
    let trim = accent(color, size);
    let dark = shade(color, 0.55);
    k.shell(nylon, Vec3::ZERO, Q, &rows, 28, 2.7, |d, z| {
        if z < l * 0.07 {
            BLACK
        } else if d.y < -0.05 {
            dark
        } else {
            color
        }
    });
    // Zipper around the edge, and the pull.
    let edge = |z: f32, x: f32| v(x * (half(z).x + 0.0015), 0.0, z);
    for s in [1.0, -1.0f32] {
        let line: Vec<Vec3> = (0..=20)
            .map(|i| edge(l * lerp(0.05, 0.992, i as f32 / 20.0), s))
            .collect();
        k.tube(nylon, BLACK, &line, 0.0045);
    }
    k.block(
        k.m.metal,
        STEEL,
        edge(l * 0.86, 1.0) + v(0.006, 0.0, 0.0),
        v(0.003, 0.004, 0.014),
        0.002,
        Q,
    );
    // Webbing around the bag.
    for z in [l * 0.24, l * 0.50, l * 0.76] {
        let h = half(z) + 0.0035;
        let rows = [(-0.019, h), (0.019, h)];
        k.shell(nylon, Vec3::Z * z, Q, &rows, 28, 2.7, |_, _| BLACK);
        k.block(
            k.m.plastic,
            [52, 52, 56],
            v(-w * 0.18, h.y + 0.004, z),
            v(0.022, 0.006, 0.026),
            0.004,
            Q,
        );
    }
    // A stripe down the face, in place of a maker's name.
    let (a, b) = (l * 0.55, l * 0.72);
    let deep = half((a + b) * 0.5).y;
    k.block(
        nylon,
        trim,
        v(w * 0.10, deep - 0.002, (a + b) * 0.5),
        v(0.014, 0.004, (b - a) * 0.5),
        0.003,
        Q,
    );
    // The shoulder strap hangs over the face.
    let strap: Vec<Vec3> = (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let z = l * lerp(0.25, 0.75, t);
            let sway = (t * PI).sin();
            v(w * 0.24 * sway - w * 0.10, half(z).y + 0.006, z)
        })
        .collect();
    k.webbing(BLACK, &strap, Vec3::X, 0.019, 0.002);
    let handle = |k: &mut Kit, z: f32| {
        let x = half(z).x;
        let line = bent(
            &[
                v(x - 0.004, 0.0, z - 0.085),
                v(x + 0.032, 0.0, z - 0.060),
                v(x + 0.032, 0.0, z + 0.060),
                v(x - 0.004, 0.0, z + 0.085),
            ],
            0.030,
        );
        k.webbing(BLACK, &line, Vec3::Y, 0.014, 0.003);
        k.tube(
            nylon,
            [46, 46, 50],
            &[v(x + 0.032, 0.0, z - 0.050), v(x + 0.032, 0.0, z + 0.050)],
            0.011,
        );
    };
    handle(k, if w > 0.25 { l * 0.62 } else { l * 0.60 });
    // A loop at the top, to pull the bag from a bay.
    k.strap(
        BLACK,
        v(-0.04, 0.0, l - 0.012),
        v(0.04, 0.0, l - 0.012),
        0.035,
        0.006,
    );
}

fn skis(k: &mut Kit, color: [u8; 3], size: Vec3) {
    let (l, w) = (size.x, size.y);
    let trim = accent(color, size);
    let wide = |z: f32| {
        let t = z / l;
        // Sidecut, from a wide tail through the waist to a wider shovel.
        let side = if t < 0.45 {
            lerp(0.86, 0.66, smoothstep(0.03, 0.45, t))
        } else {
            lerp(0.66, 0.94, smoothstep(0.45, 0.88, t))
        };
        let nose = ((l - z) / 0.17).clamp(0.0, 1.0);
        let tail = (z / 0.035).clamp(0.0, 1.0);
        w * 0.5
            * side
            * (1.0 - (1.0 - nose).powf(2.4)).max(0.0).sqrt().max(0.10)
            * lerp(0.80, 1.0, (1.0 - (1.0 - tail) * (1.0 - tail)).sqrt())
    };
    let lift = |z: f32| {
        let tip = ((z - (l - 0.24)) / 0.24).max(0.0);
        let mid = (z / l - 0.46) / 0.46;
        0.0065 + 0.050 * tip * tip + 0.007 * (1.0 - mid * mid).max(0.0)
    };
    let mut at: Vec<f32> = (0..=26).map(|i| i as f32 / 26.0 * l).collect();
    at.extend([l - 0.02, l - 0.008]);
    let bands = [l * 0.10, l * 0.13, l * 0.70, l * 0.86];
    at.extend(bands.iter().flat_map(|z| [z - 0.001, z + 0.001]));
    at.sort_by(f32::total_cmp);
    for s in [1.0, -1.0f32] {
        let rows: Vec<_> = at.iter().map(|&z| (z, s * lift(z), wide(z))).collect();
        k.plank(&rows, 0.0052, s, &[-1.0, -0.36, 0.36, 1.0], |x, z| {
            let name = (bands[2]..bands[3]).contains(&z);
            if z < bands[0] || (name && x.abs() < 0.3) {
                trim
            } else if (bands[0]..bands[1]).contains(&z) {
                [236, 236, 232]
            } else if x.abs() < 0.3 {
                shade(color, 0.72)
            } else {
                color
            }
        });
        let face = |z: f32| s * (lift(z) + 0.0052);
        ski_binding(k, s, l * 0.44, &face);
    }
    for z in [l * 0.17, l * 0.80] {
        let h = Vec2::new(wide(z) + 0.004, lift(z) + 0.0105);
        let nylon = k.fabric(Fabric::Nylon);
        let rows = [(-0.021, h), (0.021, h)];
        k.shell(nylon, Vec3::Z * z, Q, &rows, 28, 6.0, |_, _| BLACK);
    }
}

/// Toe piece, heel piece with the lever, and the brake.  `face` is the height
/// of the ski's top along the ski.
fn ski_binding(k: &mut Kit, s: f32, boot: f32, face: &dyn Fn(f32) -> f32) {
    let (plastic, metal) = (k.m.plastic, k.m.metal);
    let up = Quat::from_rotation_x(-s * FRAC_PI_2);
    let dark = [38, 38, 42];
    let base = |z: f32| v(0.0, face(z), z);
    let (toe, heel) = (boot + 0.165, boot - 0.150);
    for (z, long) in [(toe, 0.062), (heel - 0.005, 0.085)] {
        k.block(
            plastic,
            [58, 58, 62],
            base(z) + v(0.0, s * 0.005, 0.0),
            v(0.030, 0.007, long),
            0.004,
            Q,
        );
    }
    // Local x stays across the ski, and local z leaves the ski's face.
    let shape = |k: &mut Kit, z: f32, tint: [u8; 3], rows: &[(f32, Vec2)]| {
        k.shell(plastic, base(z), up, rows, 16, 3.4, |_, _| tint);
    };
    shape(
        k,
        toe,
        dark,
        &[
            (0.0, Vec2::new(0.024, 0.040)),
            (0.022, Vec2::new(0.026, 0.040)),
            (0.040, Vec2::new(0.022, 0.030)),
            (0.047, Vec2::new(0.014, 0.018)),
            (0.047, Vec2::splat(0.002)),
        ],
    );
    // Wings around the toe of the boot.
    for x in [1.0, -1.0f32] {
        k.block(
            plastic,
            [206, 206, 204],
            base(toe - 0.040) + v(x * 0.027, s * 0.030, 0.0),
            v(0.008, 0.011, 0.020),
            0.005,
            Quat::from_rotation_y(x * 0.45),
        );
    }
    shape(
        k,
        heel,
        dark,
        &[
            (0.0, Vec2::new(0.025, 0.046)),
            (0.030, Vec2::new(0.027, 0.044)),
            (0.056, Vec2::new(0.024, 0.030)),
            (0.068, Vec2::new(0.015, 0.018)),
            (0.068, Vec2::splat(0.002)),
        ],
    );
    k.block(
        plastic,
        [206, 206, 204],
        base(heel - 0.050) + v(0.0, s * 0.058, 0.0),
        v(0.014, 0.006, 0.036),
        0.004,
        Quat::from_rotation_x(s * 0.35),
    );
    // Brake arms, held up along the edges.
    for x in [1.0, -1.0f32] {
        let p = |y: f32, z: f32| base(heel) + v(x * 0.054, s * y, z);
        let line = [
            base(heel) + v(x * 0.024, s * 0.016, 0.052),
            p(0.014, 0.046),
            p(0.010, -0.030),
        ];
        k.tube(metal, STEEL, &bent(&line, 0.012), 0.0024);
        k.block(
            plastic,
            dark,
            p(0.008, -0.052),
            v(0.0045, 0.007, 0.026),
            0.004,
            Q,
        );
    }
}

fn poles(k: &mut Kit, color: [u8; 3], size: Vec3) {
    let l = size.x;
    let (plastic, rubber) = (k.m.plastic, k.m.rubber);
    for s in [1.0, -1.0f32] {
        // The grips touch, and the baskets keep the tips apart.
        let y = |z: f32| s * lerp(0.026, 0.0155, z / l);
        let p = |z: f32| v(0.0, y(z), z);
        k.tube(k.m.metal, STEEL, &[p(0.0), p(0.035)], 0.0035);
        k.tube(k.m.metal, color, &[p(0.030), p(l * 0.45)], 0.0060);
        k.tube(k.m.metal, color, &[p(l * 0.45), p(l - 0.12)], 0.0080);
        k.tube(
            plastic,
            accent(color, size),
            &[p(l * 0.62), p(l * 0.72)],
            0.0083,
        );
        let grip: Vec<(f32, Vec2)> = [
            (0.0, 0.009),
            (0.004, 0.0125),
            (0.030, 0.0130),
            (0.050, 0.0148),
            (0.066, 0.0132),
            (0.084, 0.0148),
            (0.102, 0.0138),
            (0.118, 0.0175),
            (0.130, 0.0170),
            (0.137, 0.0100),
            (0.138, 0.001),
        ]
        .map(|(z, r)| (z, Vec2::new(r * 1.12, r)))
        .into();
        k.shell(rubber, p(l - 0.138), Q, &grip, 14, 2.0, |_, _| BLACK);
        k.turned(
            plastic,
            BLACK,
            p(0.055),
            Vec3::Z,
            &[
                (0.007, -0.012),
                (0.012, 0.0),
                (0.034, 0.005),
                (0.034, 0.008),
                (0.007, 0.012),
            ],
            14,
        );
        let line = bent(
            &[
                p(l - 0.016) + v(0.014, 0.0, 0.0),
                p(l - 0.060) + v(0.046, s * 0.006, 0.0),
                p(l - 0.200) + v(0.040, s * 0.010, 0.0),
                p(l - 0.190) + v(0.026, s * 0.010, 0.0),
                p(l - 0.026) + v(0.014, 0.0, 0.0),
            ],
            0.03,
        );
        k.webbing(BLACK, &line, Vec3::Y, 0.009, 0.0012);
    }
}

fn snowboard(k: &mut Kit, color: [u8; 3], size: Vec3) {
    let (l, w) = (size.x, size.y);
    let trim = accent(color, size);
    let tip = l * 0.125;
    let wide = |z: f32| {
        let end = (z.min(l - z) / tip).clamp(0.0, 1.0);
        let mid = ((z / l - 0.5) / 0.5).powi(2);
        w * 0.5 * lerp(0.86, 1.0, mid) * (1.0 - (1.0 - end).powf(2.2)).max(0.0).sqrt().max(0.06)
    };
    let lift = |z: f32| {
        let e = (1.0 - z.min(l - z) / (tip * 1.15)).max(0.0);
        0.048 * e * e
    };
    let bands = [0.23, 0.45, 0.52, 0.77].map(|t| t * l);
    let mut at: Vec<f32> = (0..=22).map(|i| i as f32 / 22.0 * l).collect();
    at.extend([0.006, 0.02, 0.045, l - 0.045, l - 0.02, l - 0.006]);
    at.extend(bands.iter().flat_map(|z| [z - 0.001, z + 0.001]));
    at.sort_by(f32::total_cmp);
    let rows: Vec<_> = at.iter().map(|&z| (z, lift(z), wide(z))).collect();
    k.plank(
        &rows,
        0.005,
        1.0,
        &[-1.0, -0.62, -0.40, 0.10, 1.0],
        |x, z| {
            let line = (-0.62..-0.40).contains(&x);
            if (bands[1]..bands[2]).contains(&z) {
                trim
            } else if z < bands[0] || z > bands[3] {
                if line { trim } else { shade(color, 0.60) }
            } else if x > 0.10 {
                shade(color, 0.82)
            } else {
                color
            }
        },
    );
    let (plastic, metal) = (k.m.plastic, k.m.metal);
    let leather = k.fabric(Fabric::Leather);
    for (z, turn) in [(l * 0.335, -0.10), (l * 0.625, 0.24)] {
        // Local x runs from heel to toe, y leaves the board, and z is along.
        let q = Quat::from_rotation_y(turn);
        let c = v(0.0, 0.005, z);
        let p = |x: f32, y: f32, z: f32| c + q * v(x, y, z);
        k.turned(
            plastic,
            [70, 70, 74],
            c,
            Vec3::Y,
            &[(0.052, 0.0), (0.052, 0.013), (0.040, 0.017), (0.0, 0.017)],
            20,
        );
        for (x, half) in [(-0.066, 0.050), (0.070, 0.046)] {
            k.block(
                plastic,
                BLACK,
                p(x, 0.012, 0.0),
                v(half, 0.011, 0.054),
                0.008,
                q,
            );
        }
        for s in [1.0, -1.0f32] {
            // Side rails.
            k.block(
                plastic,
                BLACK,
                p(-0.010, 0.022, s * 0.056),
                v(0.098, 0.020, 0.006),
                0.005,
                q,
            );
        }
        // Heel hoop, and the highback folded down for travel.
        let hoop: Vec<Vec3> = (0..=8)
            .map(|i| {
                let a = lerp(-FRAC_PI_2, FRAC_PI_2, i as f32 / 8.0);
                p(-0.085 - 0.034 * a.cos(), 0.045, 0.057 * a.sin())
            })
            .collect();
        k.tube(metal, [92, 94, 98], &hoop, 0.007);
        let fold = q * Quat::from_rotation_z(-1.30);
        k.shell(
            plastic,
            p(-0.108, 0.048, 0.0),
            fold * Quat::from_rotation_x(-FRAC_PI_2) * Quat::from_rotation_z(FRAC_PI_2),
            &[
                (0.0, Vec2::splat(0.002)),
                (0.0, Vec2::new(0.052, 0.009)),
                (0.060, Vec2::new(0.054, 0.012)),
                (0.140, Vec2::new(0.046, 0.011)),
                (0.170, Vec2::new(0.034, 0.008)),
                (0.178, Vec2::new(0.012, 0.004)),
            ],
            18,
            3.0,
            |_, z| if z > 0.09 { trim } else { [44, 44, 48] },
        );
        // Ankle and toe straps, with ratchets.
        for (x, high, broad) in [(-0.020, 0.082, 0.022), (0.082, 0.052, 0.016)] {
            let line: Vec<Vec3> = (0..=10)
                .map(|i| {
                    let a = i as f32 / 10.0 * PI;
                    p(x + 0.012 * a.sin(), 0.030 + high * a.sin(), 0.062 * a.cos())
                })
                .collect();
            k.webbing_of(leather, [58, 58, 64], &line, q * Vec3::X, broad, 0.005);
            k.block(
                metal,
                STEEL,
                p(x + 0.010, 0.030 + high * 0.72, 0.050),
                v(0.012, 0.018, 0.006),
                0.004,
                q * Quat::from_rotation_x(0.6),
            );
        }
    }
}

fn duffel(k: &mut Kit, color: [u8; 3], size: Vec3) {
    // The loops at the ends count toward the length.
    let (l, w, h) = (size.x - 0.04, size.y, size.z);
    let nylon = k.fabric(Fabric::Nylon);
    let top = -0.10;
    let c = v(0.0, 0.0, top - h / 2.0);
    // Local z along the bag, x up, and y to the side.
    let along = Quat::from_mat3(&glam::Mat3::from_cols(Vec3::Z, Vec3::Y, Vec3::NEG_X));
    let half = |z: f32| {
        let end = ((l * 0.5 - z.abs()) / 0.055).clamp(0.0, 1.0);
        let round = lerp(0.80, 1.0, (1.0 - (1.0 - end) * (1.0 - end)).sqrt());
        let soft = 1.0 + 0.018 * (z * 31.0).sin();
        // Contents settle, so the middle droops from the handles.
        Vec2::new(h * 0.5 * round, w * 0.5 * round * soft)
    };
    let mut rows = vec![(-l * 0.5, Vec2::splat(0.002))];
    rows.extend((0..=22).map(|i| {
        let z = -l * 0.5 * (i as f32 / 22.0 * PI).cos();
        (z, half(z))
    }));
    rows.push((l * 0.5, Vec2::splat(0.002)));
    let dark = shade(color, 0.55);
    k.shell(nylon, c, along, &rows, 28, 2.5, |d, z| {
        if z.abs() > l * 0.485 || d.x < -0.80 {
            dark
        } else {
            color
        }
    });
    for x in [1.0, -1.0f32] {
        // Piping around the ends, and a loop to grab.
        let z = x * l * 0.462;
        let r = half(z) + 0.001;
        k.shell(
            nylon,
            c,
            along,
            &[(z - 0.004, r), (z, r + 0.004), (z + 0.004, r)],
            28,
            2.5,
            |_, _| BLACK,
        );
        let end = c + v(x * (l * 0.5 - 0.004), 0.0, 0.05);
        let line = bent(
            &[
                end + v(0.0, 0.06, 0.0),
                end + v(x * 0.022, 0.045, 0.0),
                end + v(x * 0.022, -0.045, 0.0),
                end + v(0.0, -0.06, 0.0),
            ],
            0.02,
        );
        k.webbing(BLACK, &line, Vec3::Z, 0.013, 0.002);
    }
    // Zipper along the top, with two pulls.
    let ridge = |x: f32| c + v(x, 0.0, half(x).x + 0.001);
    let zip: Vec<Vec3> = (0..=12)
        .map(|i| ridge(l * lerp(-0.42, 0.42, i as f32 / 12.0)))
        .collect();
    k.webbing(BLACK, &zip, Vec3::Y, 0.012, 0.0015);
    k.tube(k.m.metal, [120, 122, 126], &zip, 0.0028);
    for x in [0.05, 0.085] {
        k.block(
            k.m.metal,
            STEEL,
            ridge(x) + v(0.0, 0.010, 0.004),
            v(0.004, 0.014, 0.002),
            0.001,
            Q,
        );
    }
    // Webbing under the bag and up both sides, which joins at the grip.
    for y in [1.0, -1.0f32] {
        for x in [1.0, -1.0f32] {
            let at = x * l * 0.19;
            let r = half(at) + 0.0025;
            // From the keel, up the side, and to the hand.
            let mut line: Vec<Vec3> = (0..=8)
                .map(|i| {
                    let a = lerp(-FRAC_PI_2, 0.62, i as f32 / 8.0);
                    let (s, co) = a.sin_cos();
                    let e = |x: f32| x.signum() * x.abs().powf(2.0 / 2.5);
                    c + v(at, y * r.y * e(co), r.x * e(s))
                })
                .collect();
            line.push(v(x * 0.105, y * 0.030, -0.045));
            line.push(v(x * 0.062, y * 0.012, -0.004));
            line.push(v(0.0, y * 0.008, 0.0));
            let out = Vec3::X;
            k.webbing(BLACK, &line, out, 0.019, 0.002);
        }
        // Side pocket.
        let deep = half(0.0).y;
        k.block(
            nylon,
            shade(color, 0.86),
            c + v(0.0, y * (deep - 0.004), -h * 0.06),
            v(l * 0.155, 0.013, h * 0.24),
            0.012,
            Q,
        );
        k.tube(
            nylon,
            BLACK,
            &[
                c + v(-l * 0.14, y * (deep + 0.009), h * 0.13),
                c + v(l * 0.14, y * (deep + 0.009), h * 0.13),
            ],
            0.0035,
        );
    }
    // The wrap that holds both handles together.
    k.tube(
        nylon,
        [48, 48, 52],
        &[v(-0.055, 0.0, -0.001), v(0.055, 0.0, -0.001)],
        0.015,
    );
}

fn boot_bag(k: &mut Kit, color: [u8; 3], size: Vec3) {
    let (l, w, h) = (size.x, size.y, size.z);
    let nylon = k.fabric(Fabric::Nylon);
    let c = v(0.0, 0.0, -0.08 - h);
    // Boots make the bottom wide.
    let half = |t: f32| {
        let low = (t / 0.12).clamp(0.0, 1.0);
        let high = ((1.0 - t) / 0.22).clamp(0.0, 1.0);
        let round = |e: f32| (1.0 - (1.0 - e) * (1.0 - e)).sqrt();
        let k = lerp(0.82, 1.0, round(low)) * lerp(0.62, 1.0, round(high));
        Vec2::new(l * 0.5 * lerp(1.0, 0.88, t), w * 0.5 * lerp(1.0, 0.80, t)) * k
    };
    let mut rows = vec![(0.0, Vec2::splat(0.002))];
    rows.extend((0..=16).map(|i| {
        let t = 0.5 - 0.5 * (i as f32 / 16.0 * PI).cos();
        (t * h, half(t))
    }));
    rows.push((h, Vec2::splat(0.002)));
    k.shell(nylon, c, Q, &rows, 28, 3.2, |_, z| {
        if z < h * 0.17 { BLACK } else { color }
    });
    for y in [1.0, -1.0f32] {
        let deep = half(0.45).y;
        k.block(
            nylon,
            shade(color, 0.78),
            c + v(0.0, y * (deep - 0.004), h * 0.45),
            v(l * 0.33, 0.016, h * 0.22),
            0.014,
            Q,
        );
        k.tube(
            nylon,
            BLACK,
            &[
                c + v(-l * 0.30, y * (deep + 0.012), h * 0.62),
                c + v(l * 0.30, y * (deep + 0.012), h * 0.62),
            ],
            0.0035,
        );
    }
    let arch: Vec<Vec3> = (0..=14)
        .map(|i| {
            let a = i as f32 / 14.0 * PI;
            let t = lerp(0.45, 0.99, a.sin());
            c + v(half(t).x * a.cos().clamp(-1.0, 1.0), 0.0, t * h + 0.002)
        })
        .collect();
    k.tube(nylon, BLACK, &arch, 0.0045);
    let line = bent(
        &[
            v(-0.085, 0.0, -0.085),
            v(-0.062, 0.0, 0.0),
            v(0.062, 0.0, 0.0),
            v(0.085, 0.0, -0.085),
        ],
        0.035,
    );
    k.webbing(BLACK, &line, Vec3::Y, 0.016, 0.003);
    k.tube(
        nylon,
        [48, 48, 52],
        &[v(-0.045, 0.0, 0.0), v(0.045, 0.0, 0.0)],
        0.012,
    );
}

/// Stands on wheels, with the wide side toward y.  The pull-up handle is
/// outside the size.
fn suitcase(k: &mut Kit, out: &mut Vec<Made>, color: [u8; 3], size: Vec3) {
    let (l, w, h) = (size.x, size.y, size.z);
    let hard = color[0] > 60;
    let (plastic, metal) = (k.m.plastic, k.m.metal);
    let nylon = k.fabric(Fabric::Nylon);
    let body = if hard { plastic } else { nylon };
    let r = 0.030;
    let foot = 2.0 * r - 0.006;
    let tall = (h - foot) * 0.5;
    let c = v(0.0, 0.0, foot + tall);
    let dark = shade(color, 0.70);
    let face = w * 0.5;
    if hard {
        // Two shells, with the zipper between, and ribs pressed in.
        let half = v(face * 0.5 - 0.003, l * 0.5, tall);
        for s in [1.0, -1.0f32] {
            k.block(body, color, c + v(s * face * 0.5, 0.0, 0.0), half, 0.052, Q);
            for i in 0..7 {
                let y = (i as f32 - 3.0) * l * 0.118;
                let tint = if i % 2 == 0 { dark } else { shade(color, 0.88) };
                k.block(
                    body,
                    tint,
                    c + v(s * (face - 0.004), y, 0.0),
                    v(0.0075, l * 0.030, tall - 0.058),
                    0.007,
                    Q,
                );
            }
        }
        k.block(
            nylon,
            BLACK,
            c,
            v(0.0075, l * 0.5 - 0.004, tall - 0.004),
            0.007,
            Q,
        );
        k.block(
            metal,
            [120, 122, 126],
            c + v(0.0, l * 0.5 + 0.001, tall * 0.28),
            v(0.016, 0.006, 0.030),
            0.004,
            Q,
        );
    } else {
        k.block(body, color, c, v(face, l * 0.5, tall), 0.046, Q);
        // Piping around both faces.
        for s in [1.0, -1.0f32] {
            let (y, z) = (l * 0.5 - 0.012, tall - 0.012);
            let corner = |a: f32, b: f32| c + v(s * (face - 0.010), a * y, b * z);
            let loop_: Vec<Vec3> = bent(
                &[
                    corner(0.0, 1.0),
                    corner(1.0, 1.0),
                    corner(1.0, -1.0),
                    corner(-1.0, -1.0),
                    corner(-1.0, 1.0),
                    corner(0.0, 1.0),
                ],
                0.045,
            );
            k.tube(nylon, BLACK, &loop_, 0.0055);
        }
        for (z, high, deep) in [(-0.27, 0.54, 0.017), (0.60, 0.24, 0.014)] {
            let at = c + v(face, 0.0, z * tall);
            k.block(
                body,
                shade(color, 0.88),
                at,
                v(deep, l * 0.39, high * tall),
                0.013,
                Q,
            );
            let top = at + v(deep - 0.001, 0.0, high * tall - 0.026);
            k.tube(
                nylon,
                BLACK,
                &[top - Vec3::Y * l * 0.35, top + Vec3::Y * l * 0.35],
                0.0038,
            );
            k.block(
                metal,
                STEEL,
                top + v(0.004, l * 0.30, -0.012),
                v(0.0015, 0.004, 0.014),
                0.001,
                Q,
            );
        }
    }
    // Corner guards at the wheels.
    for sy in [1.0, -1.0f32] {
        k.block(
            plastic,
            BLACK,
            c + v(0.0, sy * (l * 0.5 - 0.048), 0.030 - tall),
            v(face - 0.012, 0.050, 0.034),
            0.024,
            Q,
        );
    }
    // Handles on the top and one side.
    let top = c + Vec3::Z * (tall - 0.002);
    let handle = bent(
        &[
            top + v(0.03, -0.085, 0.0),
            top + v(0.03, -0.068, 0.026),
            top + v(0.03, 0.068, 0.026),
            top + v(0.03, 0.085, 0.0),
        ],
        0.018,
    );
    k.webbing(BLACK, &handle, Vec3::X, 0.013, 0.004);
    let side = c + v(0.0, -l * 0.5 + 0.002, 0.0);
    let handle = bent(
        &[
            side + v(0.0, 0.0, -0.085),
            side + v(0.0, -0.022, -0.068),
            side + v(0.0, -0.022, 0.068),
            side + v(0.0, 0.0, 0.085),
        ],
        0.018,
    );
    k.webbing(BLACK, &handle, Vec3::X, 0.013, 0.004);
    // Telescoping handle, out of a recess.
    let pull = 0.98f32.max(h + 0.28);
    let x = -w * 0.30;
    k.block(
        plastic,
        BLACK,
        v(x, 0.0, h - 0.002),
        v(0.017, l * 0.25, 0.005),
        0.004,
        Q,
    );
    for s in [1.0, -1.0f32] {
        let y = s * l * 0.20;
        let mid = lerp(h, pull, 0.52);
        k.tube(metal, STEEL, &[v(x, y, h - 0.03), v(x, y, mid)], 0.0080);
        k.tube(metal, STEEL, &[v(x, y, mid), v(x, y, pull - 0.004)], 0.0062);
    }
    k.sweep(
        plastic,
        BLACK,
        &[
            (v(x, -l * 0.20, pull - 0.010), [0.011, 0.013]),
            (v(x, -l * 0.12, pull), [0.0125, 0.0135]),
            (v(x, l * 0.12, pull), [0.0125, 0.0135]),
            (v(x, l * 0.20, pull - 0.010), [0.011, 0.013]),
        ],
        12,
    );
    // A name tag, and the airline's label around the handle.
    k.block(
        k.fabric(Fabric::Leather),
        [92, 62, 40],
        top + v(face * 0.5 + 0.018, 0.045, -0.052),
        v(0.0025, 0.020, 0.036),
        0.002,
        Quat::from_rotation_x(0.12),
    );
    for sx in [1.0, -1.0f32] {
        for sy in [1.0, -1.0f32] {
            let at = v(sx * (face - 0.040), sy * (l * 0.5 - 0.048), r);
            k.block(
                plastic,
                BLACK,
                at + v(0.0, 0.0, r * 0.75),
                v(0.022, 0.016, r * 0.55),
                0.009,
                Q,
            );
            piece(k, out, Joint::Wheel(r), at, |k| {
                for y in [0.011, -0.011] {
                    k.wheel(Vec3::Y * y, r, 0.009, 0, [82, 82, 86]);
                }
            });
        }
    }
}

impl Kit<'_> {
    /// Cross sections of half sizes, stacked along the local z from
    /// `(height, half)`.  A `power` of 2 makes ellipses, and higher powers
    /// make boxes with soft corners.  `tint` colors a direction and height.
    #[allow(clippy::too_many_arguments)]
    fn shell(
        &mut self,
        material: MaterialId,
        origin: Vec3,
        turn: Quat,
        rows: &[(f32, Vec2)],
        sides: u32,
        power: f32,
        tint: impl Fn(Vec2, f32) -> [u8; 3],
    ) {
        let start = self.mesh.vertices.len();
        let mut length = 0.0;
        for (i, &(z, half)) in rows.iter().enumerate() {
            if i > 0 {
                let (z0, h0) = rows[i - 1];
                length += Vec2::new(z - z0, half.max_element() - h0.max_element()).length();
            }
            for k in 0..=sides {
                let u = k as f32 / sides as f32;
                let (s, c) = (u * TAU).sin_cos();
                let e = |x: f32| x.signum() * x.abs().powf(2.0 / power);
                let d = Vec2::new(e(c), e(s));
                let p = d * half;
                let n = Vec2::new(c, s);
                let uv = Vec2::new(u * (half.x + half.y) * 4.0, length) * 6.0;
                let at = origin + turn * v(p.x, p.y, z);
                let q = self.vertex(at, turn * n.extend(0.0), uv, tint(d, z));
                self.mesh.push(q);
            }
        }
        self.weave(material, start as u32, rows.len() as u32, sides);
        self.mesh.smooth(start);
    }

    /// Joins rows of `sides + 1` vertices.
    fn weave(&mut self, material: MaterialId, first: u32, rows: u32, sides: u32) {
        for i in 0..rows - 1 {
            for k in 0..sides {
                let a = first + i * (sides + 1) + k;
                let b = a + sides + 1;
                self.mesh.quad(material, [a, a + 1, b + 1, b]);
            }
        }
    }

    /// A flat strip along z, from rows of `(height, middle, half width)`, with
    /// a black base, steel edges, and a top toward `face`.  `tint` colors
    /// the stripes between `cuts` of the width.
    fn plank(
        &mut self,
        rows: &[(f32, f32, f32)],
        half: f32,
        face: f32,
        cuts: &[f32],
        tint: impl Fn(f32, f32) -> [u8; 3],
    ) {
        let slope = |i: usize| {
            let (a, b) = (rows[i.saturating_sub(1)], rows[(i + 1).min(rows.len() - 1)]);
            (b.1 - a.1) / (b.0 - a.0).max(1e-4)
        };
        let strip = |k: &mut Self,
                     material,
                     side: [(f32, f32); 2],
                     normal: Vec3,
                     tint: &dyn Fn(f32) -> [u8; 3]| {
            let first = k.mesh.vertices.len() as u32;
            for (i, &(z, y, wide)) in rows.iter().enumerate() {
                let n = if normal.x == 0.0 {
                    v(0.0, normal.y, -normal.y * slope(i)).normalize()
                } else {
                    normal
                };
                for (x, deep) in side {
                    let at = v(x * wide, y + face * deep * half, z);
                    let p = k.vertex(at, n, Vec2::new(x * wide, z) * 2.2, tint(z));
                    k.mesh.push(p);
                }
            }
            k.weave(material, first, rows.len() as u32, 1);
        };
        let (plastic, metal) = (self.m.plastic, self.m.metal);
        // Winding follows the normal.
        let order = |a, b| if face > 0.0 { [b, a] } else { [a, b] };
        for w in cuts.windows(2) {
            let mid = (w[0] + w[1]) * 0.5;
            strip(
                self,
                plastic,
                order((w[0], 1.0), (w[1], 1.0)),
                Vec3::Y * face,
                &|z| tint(mid, z),
            );
        }
        strip(
            self,
            plastic,
            order((1.0, -1.0), (-1.0, -1.0)),
            Vec3::NEG_Y * face,
            &|_| [24, 24, 27],
        );
        for x in [1.0, -1.0f32] {
            let (a, b) = ((x, -x * face), (x, x * face));
            strip(self, metal, [a, b], Vec3::X * x, &|_| [150, 152, 156]);
        }
    }

    /// Flat webbing along a line.  `across` is the direction of the width.
    fn webbing(&mut self, tint: [u8; 3], line: &[Vec3], across: Vec3, half: f32, thick: f32) {
        let nylon = self.fabric(Fabric::Nylon);
        self.webbing_of(nylon, tint, line, across, half, thick);
    }

    fn webbing_of(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        line: &[Vec3],
        across: Vec3,
        half: f32,
        thick: f32,
    ) {
        let last = line.len() - 1;
        let first = self.mesh.vertices.len() as u32;
        let mut length = 0.0;
        for (i, &p) in line.iter().enumerate() {
            if i > 0 {
                length += p.distance(line[i - 1]);
            }
            let along = (line[(i + 1).min(last)] - line[i.saturating_sub(1)]).normalize_or(Vec3::Z);
            let side = (across - along * across.dot(along)).normalize_or(Vec3::X);
            let up = along.cross(side);
            for (a, b, n) in [
                (1.0, 1.0, up),
                (-1.0, 1.0, up),
                (-1.0, 1.0, -side),
                (-1.0, -1.0, -side),
                (-1.0, -1.0, -up),
                (1.0, -1.0, -up),
                (1.0, -1.0, side),
                (1.0, 1.0, side),
            ] {
                let at = p + side * a * half + up * b * thick;
                let uv = Vec2::new(a * half, length) * 2.2;
                let q = self.vertex(at, n, uv, tint);
                self.mesh.push(q);
            }
        }
        for i in 0..last as u32 {
            for k in [0, 2, 4, 6] {
                let a = first + i * 8 + k;
                self.mesh.quad(material, [a, a + 1, a + 9, a + 8]);
            }
        }
    }
}
