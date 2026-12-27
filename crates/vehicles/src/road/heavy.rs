//! Trucks, buses, and emergency vehicles.

use glam::Vec3;

use super::art::Sign;
use super::car::{Car, Rack, plain, tape};
use super::cars;
use super::mesh::Finish;
use super::solid::End;
use super::truck::{
    Coach, at, axle, bar, cargo, flank, flaps, flashers, frame, guard, hull, letter, markers,
    round, slab, stack, stalk, steps, tails, tank,
};
use super::{Kit, Lamp, SHINY};
use crate::palette::Mat;
use crate::parts::{v2, v3};

const AMBER: u32 = 0xb4560c;
const RED: u32 = 0x9c0d12;
const BLUE: u32 = 0x1238a8;

fn seams(at: [f32; 2], sill: f32, belt: f32, top: f32) -> Vec<Vec<(f32, f32)>> {
    let [a, b] = at;
    vec![vec![
        (a, belt),
        (a, sill + 0.05),
        (a + 0.05, sill),
        (b - 0.05, sill),
        (b, sill + 0.05),
        (b, top),
    ]]
}

/// Lamps at the corners of a truck's front.
fn lamps(mut c: Car, z: f32, high: f32, wide: f32) -> Car {
    let w = c.width * 0.5;
    let a = c.ends[0];
    let h = high * 0.5;
    c.head_angle = 0.2;
    c.head = vec![
        (a + 0.05, w - 0.07 - wide, z - h),
        (a + 0.05, w - 0.07 - wide, z + h),
        (a + 0.1, w - 0.07, z + h),
        (a + 0.1, w - 0.07, z - h),
    ];
    c.bulbs = vec![(w - 0.07 - wide * 0.5, z, h.min(wide * 0.5) * 0.75)];
    c.amber = vec![
        (a + 0.05, w - 0.07 - wide, z + h + 0.02),
        (a + 0.05, w - 0.07 - wide, z + h + 0.07),
        (a + 0.1, w - 0.07, z + h + 0.07),
        (a + 0.1, w - 0.07, z + h + 0.02),
    ];
    c.tail_lamp.clear();
    c.turn.clear();
    c.reverse.clear();
    c
}

/// Cab with a short hood, for trucks of medium weight.
fn hooded() -> Car {
    let base = Car {
        ends: [0.0, 2.65],
        width: 2.3,
        axles: vec![0.98],
        wheel: 0.50,
        low: vec![
            (0.03, 0.42, 0.03),
            (0.0, 0.55, 0.05),
            (0.0, 1.36, 0.07),
            (0.10, 1.53, 0.12),
            (1.20, 1.66, 0.10),
            (2.62, 1.66, 0.03),
            (2.65, 0.55, 0.03),
        ],
        top: vec![
            (0.95, 1.3, 0.0),
            (1.20, 1.61, 0.04),
            (1.54, 2.27, 0.10),
            (1.86, 2.41, 0.18),
            (2.56, 2.41, 0.06),
            (2.62, 1.6, 0.03),
            (2.60, 1.3, 0.0),
        ],
        side: vec![
            (0.42, 0.03),
            (0.9, 0.01),
            (1.2, 0.0),
            (1.4, 0.03),
            (1.6, 0.09),
            (1.7, 0.10),
        ],
        cabin: [1.02, 0.12],
        nose: End {
            taper: [0.9, 0.11],
            bow: 0.10,
        },
        tail: End::default(),
        glass_bow: [0.14, 0.0],
        crown: [0.035, 0.03],
        edge: [0.045, 0.06],
        flare: [0.10, 0.05],
        arch: 0.09,
        windshield: [(1.22, 1.645), (1.52, 2.235)],
        backlight: None,
        belt: vec![(1.0, 1.60), (1.6, 1.60), (2.0, 1.63), (2.7, 1.64)],
        rail: 0.06,
        quarter: [(2.42, 1.6), (2.40, 2.36)],
        pillars: Vec::new(),
        privacy: 9.0,
        seams: seams([1.56, 2.50], 0.72, 1.62, 2.3),
        hood: Vec::new(),
        gate: Vec::new(),
        grilles: vec![vec![
            (0.0, 0.80),
            (0.54, 0.80),
            (0.60, 0.86),
            (0.60, 1.36),
            (0.0, 1.38),
        ]],
        bars: vec![(0.92, 0.95), (1.07, 1.10), (1.22, 1.25)],
        bar: 0xa9adb0,
        clad: None,
        plates: [0.60, 0.0],
        handles: vec![(2.36, 1.38)],
        mirror: (1.52, 1.72),
        rack: Rack::None,
        seat: (2.08, 1.24),
        rows: Vec::new(),
        floor: 0.86,
        back: 2.55,
        bumper: Some((0.44, 0.72, 0xffffff)),
        extra: plain,
        ..cars::pickup()
    };
    Car {
        bed: None,
        ..lamps(base, 0.99, 0.2, 0.34)
    }
}

/// Flat-faced cab over the axle.
fn flat() -> Car {
    let base = Car {
        ends: [0.0, 1.85],
        width: 2.1,
        axles: vec![1.05],
        wheel: 0.42,
        low: vec![
            (0.05, 0.36, 0.04),
            (0.0, 0.50, 0.06),
            (0.0, 1.20, 0.10),
            (0.05, 1.40, 0.10),
            (1.82, 1.42, 0.03),
            (1.85, 0.50, 0.03),
        ],
        top: vec![
            (0.0, 1.1, 0.0),
            (0.05, 1.38, 0.05),
            (0.34, 2.18, 0.22),
            (0.66, 2.34, 0.25),
            (1.78, 2.33, 0.08),
            (1.82, 1.4, 0.03),
            (1.80, 1.1, 0.0),
        ],
        side: vec![(0.36, 0.03), (0.9, 0.0), (1.3, 0.0), (1.5, 0.02)],
        cabin: [1.03, 0.10],
        nose: End {
            taper: [0.4, 0.06],
            bow: 0.08,
        },
        glass_bow: [0.10, 0.0],
        flare: [0.08, 0.02],
        arch: 0.07,
        windshield: [(0.06, 1.41), (0.32, 2.14)],
        belt: vec![(0.0, 1.30), (0.5, 1.30), (0.9, 1.40), (1.9, 1.40)],
        quarter: [(1.52, 1.4), (1.50, 2.3)],
        seams: seams([0.42, 1.60], 0.62, 1.3, 2.2),
        grilles: vec![vec![(0.0, 0.80), (0.60, 0.80), (0.66, 0.92), (0.0, 0.92)]],
        bars: vec![(0.85, 0.865)],
        bar: 0x1a1b1d,
        plates: [0.52, 0.0],
        handles: vec![(1.44, 1.16)],
        mirror: (0.44, 1.62),
        seat: (1.10, 1.12),
        floor: 0.9,
        back: 1.72,
        bumper: Some((0.36, 0.62, 0xdededb)),
        ..hooded()
    };
    lamps(base, 0.74, 0.14, 0.34)
}

pub fn plumber(kit: &mut Kit) {
    cars::ladder_van().build(kit);
    letter(kit, Some(Sign::Plumbing), 3.9, 0.985, 1.32, 1.7);
}

/// Frame, rear wheels, bumper, and lamps under a cargo body.
fn chassis(kit: &mut Kit, from: f32, end: f32, rear: &[f32], half: f32, wheel: f32, z: f32) {
    frame(kit, [from, end - 0.1], z, rear, wheel, half - 0.3);
    for &s in rear {
        axle(kit, s, wheel, half);
    }
    if let Some(&s) = rear.last() {
        flaps(&mut kit.b, s + wheel + 0.12, half, [0.22, z + 0.1]);
    }
    tails(kit, -end + 0.02, half - 0.12, z - 0.08);
}

pub fn box_truck(kit: &mut Kit) {
    hooded().build(kit);
    chassis(kit, 1.2, 7.5, &[5.9], 1.15, 0.50, 0.98);
    guard(kit, 7.5, 1.0, 0.60, 0.34);
    tank(&mut kit.b, [2.8, 3.9], 0.78, 0.66, 0.24);
    cargo(kit, [2.78, 7.55], 1.2, [1.02, 3.08], false);
    kit.plate(at(7.5, -0.55, 0.78), false);
    letter(kit, Some(Sign::Movers), 5.2, 1.19, 2.15, 3.3);
}

pub fn cabover(kit: &mut Kit) {
    flat().build(kit);
    chassis(kit, 1.0, 7.5, &[5.7], 1.05, 0.42, 0.86);
    guard(kit, 7.5, 0.95, 0.55, 0.28);
    tank(&mut kit.b, [2.3, 3.2], 0.70, 0.60, 0.2);
    cargo(kit, [1.98, 7.55], 1.15, [0.90, 3.06], true);
    kit.plate(at(7.5, -0.5, 0.70), false);
    letter(kit, Some(Sign::Produce), 4.7, 1.14, 2.0, 3.2);
}

pub fn step_van(kit: &mut Kit) {
    let base = Car {
        ends: [0.0, 7.4],
        width: 2.3,
        axles: vec![1.05, 5.5],
        wheel: 0.44,
        low: vec![
            (0.05, 0.40, 0.04),
            (0.0, 0.52, 0.06),
            (0.0, 1.10, 0.12),
            (0.16, 1.34, 0.14),
            (0.62, 1.46, 0.08),
            (7.38, 1.50, 0.02),
            (7.40, 0.52, 0.03),
        ],
        top: vec![
            (0.40, 1.1, 0.0),
            (0.62, 1.44, 0.04),
            (0.84, 2.52, 0.06),
            (0.92, 2.98, 0.14),
            (7.32, 3.02, 0.06),
            (7.36, 1.4, 0.02),
            (7.35, 1.1, 0.0),
        ],
        side: vec![(0.4, 0.01), (1.0, 0.0), (1.5, 0.0)],
        cabin: [1.125, 0.01],
        nose: End {
            taper: [0.7, 0.12],
            bow: 0.10,
        },
        glass_bow: [0.08, 0.0],
        crown: [0.02, 0.03],
        edge: [0.05, 0.09],
        flare: [0.06, 0.01],
        windshield: [(0.63, 1.50), (0.83, 2.46)],
        belt: vec![(0.4, 1.54), (1.0, 1.54), (1.4, 1.54), (2.0, 1.54)],
        lintel: 2.36,
        quarter: [(1.34, 1.4), (1.34, 2.6)],
        seams: vec![
            vec![
                (1.44, 2.55),
                (1.44, 0.62),
                (2.20, 0.62),
                (2.20, 2.55),
                (1.46, 2.55),
            ],
            vec![(2.3, 1.18), (7.3, 1.18)],
            vec![(3.9, 0.6), (3.9, 2.8)],
            vec![(5.6, 1.2), (5.6, 2.8)],
        ],
        grilles: vec![vec![
            (0.0, 0.76),
            (0.42, 0.76),
            (0.46, 0.84),
            (0.46, 1.08),
            (0.0, 1.08),
        ]],
        bars: vec![(0.85, 0.87), (0.94, 0.96), (1.02, 1.035)],
        bar: 0x1a1b1d,
        gate: vec![(0.92, 0.7), (0.92, 2.6), (0.0, 2.62)],
        plates: [0.56, 0.78],
        handles: vec![(1.52, 1.25)],
        mirror: (0.72, 1.86),
        seat: (1.50, 1.22),
        floor: 0.75,
        back: 2.5,
        bumper: Some((0.40, 0.62, 0x1c1d1f)),
        ..hooded()
    };
    let mut c = lamps(base, 0.92, 0.2, 0.22);
    c.tail_angle = 0.0;
    c.tail_lamp = vec![
        (7.4, 0.96, 1.5),
        (7.4, 0.96, 1.62),
        (7.4, 1.08, 1.62),
        (7.4, 1.08, 1.5),
    ];
    c.turn = vec![
        (7.4, 0.96, 1.34),
        (7.4, 0.96, 1.46),
        (7.4, 1.08, 1.46),
        (7.4, 1.08, 1.34),
    ];
    c.reverse = vec![
        (7.4, 0.96, 1.18),
        (7.4, 0.96, 1.30),
        (7.4, 1.08, 1.30),
        (7.4, 1.08, 1.18),
    ];
    c.ports = vec![vec![(0.08, 1.7), (0.6, 1.7), (0.6, 2.2), (0.08, 2.2)]];
    c.long(7.6).build(kit);
    markers(kit, -0.93, 1.05, 2.88, true);
    letter(kit, Some(Sign::Parcel), 4.75, 1.126, 2.1, 2.1);
}

pub fn refuse(kit: &mut Kit, side_arm: bool) {
    let c = lamps(
        Car {
            wheel: 0.52,
            flare: [0.05, 0.02],
            ..flat().fit(2.1, 2.45, 2.75)
        },
        0.84,
        0.2,
        0.3,
    );
    c.build(kit);
    let end = 9.75;
    chassis(kit, 1.2, end - 0.1, &[6.5, 7.85], 1.24, 0.52, 1.02);
    let paint = Finish::new(Mat::Gloss, 0xffffff);
    let b = [
        (2.5, 1.06, 0.05),
        (2.5, 3.30, 0.20),
        (2.9, 3.52, 0.25),
        (8.1, 3.52, 0.10),
        (8.3, 1.06, 0.05),
    ];
    hull(kit, &b, 1.25, 0.16, 0.05, paint);
    if side_arm {
        let tail = [
            (8.2, 1.10, 0.05),
            (8.2, 3.45, 0.05),
            (9.35, 3.2, 0.3),
            (9.7, 1.2, 0.1),
        ];
        hull(kit, &tail, 1.2, 0.12, 0.04, paint);
        let b = &mut kit.b;
        b.set(Mat::Satin, 0x3a3c40);
        // Lift arm folded against the body, behind the cab on the right.
        slab(b, [2.16, 2.44], 1.15, [1.0, 2.7], 0.02);
        b.block(at(3.1, -1.3, 1.15), at(2.5, -1.2, 1.35), 0.02);
        b.tube(
            &[
                at(2.8, -1.24, 1.25),
                at(2.8, -1.25, 0.85),
                at(3.0, -1.23, 0.7),
            ],
            0.05,
            8,
        );
        b.set(Mat::Matte, 0xc9a227);
        for s in [2.62, 3.12] {
            b.block(at(s + 0.05, -1.31, 0.62), at(s, -1.2, 1.0), 0.01);
        }
    } else {
        // Hopper with an open mouth.
        let tail = [
            (8.2, 0.95, 0.10),
            (8.2, 3.50, 0.05),
            (8.75, 3.45, 0.25),
            (9.35, 2.35, 0.10),
            (9.15, 1.62, 0.05),
            (9.75, 1.30, 0.08),
            (9.7, 0.82, 0.15),
            (8.9, 0.72, 0.2),
        ];
        hull(kit, &tail, 1.25, 0.06, 0.0, paint);
        let b = &mut kit.b;
        b.set(Mat::Matte, 0x121314);
        let (y, o) = (1.08, 0.012);
        b.quad(
            [
                at(9.35 + o, y, 2.32),
                at(9.35 + o, -y, 2.32),
                at(9.16 + o, -y, 1.64),
                at(9.16 + o, y, 1.64),
            ]
            .map(|p| p - Vec3::X * 0.02),
        );
        b.set(Mat::Chrome, 0xc0c2c4);
        b.mirrored(|b| b.tube(&[at(8.45, 1.24, 3.2), at(9.1, 1.24, 1.9)], 0.05, 8));
        round_tails(kit, -9.74, 1.02, 1.32);
    }
    if kit.level == 0 {
        // Ribs around the body.
        kit.b.set(Mat::Gloss, 0xe4e4e4);
        for i in 0..5 {
            let s = 3.2 + i as f32 * 1.1;
            kit.b
                .mirrored(|b| b.block(at(s + 0.07, 1.23, 1.1), at(s, 1.275, 3.3), 0.01));
        }
    }
    letter(kit, Some(Sign::Waste), 5.35, 1.285, 2.3, 1.9);
    if kit.level < 2 {
        tape(
            &mut kit.b,
            [at(end + 0.02, 1.15, 0.78), at(end + 0.02, -1.15, 0.78)],
            Vec3::Z * 0.05,
            0.3,
        );
    }
    guard(kit, end - 0.05, 1.15, 0.85, 0.0);
    kit.plate(at(end + 0.02, -0.5, 0.66), false);
    stalk(kit, at(8.9, 0.6, 3.52));
    stack(&mut kit.b, 2.3, 0.95, [1.1, 3.2]);
}

/// Long-hood cab for the heaviest trucks.
fn heavy_cab() -> Car {
    let base = Car {
        wheel: 0.52,
        width: 2.35,
        ..hooded().fit(3.0, 2.35, 2.7)
    };
    Car {
        grilles: vec![vec![
            (0.0, 0.80),
            (0.46, 0.80),
            (0.52, 0.88),
            (0.52, 1.54),
            (0.0, 1.56),
        ]],
        bars: vec![(0.92, 0.95), (1.07, 1.10), (1.22, 1.25), (1.37, 1.40)],
        bar: 0xc9ccce,
        ..lamps(base, 1.08, 0.24, 0.34)
    }
}

pub fn dump(kit: &mut Kit) {
    heavy_cab().build(kit);
    chassis(kit, 1.3, 8.3, &[6.0, 7.3], 1.24, 0.52, 1.05);
    tank(&mut kit.b, [3.1, 4.3], 0.85, 0.72, 0.28);
    dump_box(kit, [3.2, 8.45]);
    guard(kit, 8.35, 1.1, 0.70, 0.34);
    kit.plate(at(8.35, -0.5, 0.86), false);
    stack(&mut kit.b, 3.08, 1.0, [1.1, 3.0]);
    markers(kit, -2.3, 0.75, 2.72, true);
}

/// Open box with ribs and a shield over the cab.
fn dump_box(kit: &mut Kit, [a, e]: [f32; 2]) {
    let b = &mut kit.b;
    let (z0, z1, half) = (1.15, 2.55, 1.22);
    b.set(Mat::Gloss, 0xffffff);
    b.mirrored(|b| {
        b.block(at(e, half - 0.05, z0), at(a, half, z1), 0.01);
        b.block(at(e, half - 0.10, z1 - 0.12), at(a, half + 0.03, z1), 0.015);
        for i in 0..7 {
            let s = a + 0.05 + i as f32 * (e - a - 0.2) / 6.0;
            b.block(
                at(s + 0.09, half - 0.02, z0),
                at(s, half + 0.04, z1 - 0.08),
                0.01,
            );
        }
    });
    slab(b, [a, a + 0.06], half, [z0, z1 + 0.35], 0.01);
    slab(b, [e - 0.06, e], half, [z0, z1 - 0.1], 0.01);
    slab(
        b,
        [a - 0.75, a + 0.06],
        half - 0.05,
        [z1 + 0.33, z1 + 0.39],
        0.01,
    );
    b.set(Mat::Matte, 0x5d4a38);
    b.sky = 170;
    slab(b, [a + 0.03, e - 0.03], half - 0.04, [z0, z0 + 0.5], 0.0);
    b.sky = 255;
}

fn sleeper_cab(long: bool) -> Car {
    let back = if long { 4.55 } else { 3.25 };
    let roof = if long { 3.75 } else { 2.85 };
    let base = Car {
        ends: [0.0, back],
        width: 2.45,
        axles: vec![1.25],
        wheel: 0.52,
        low: vec![
            (0.08, 0.34, 0.04),
            (0.0, 0.50, 0.06),
            (0.0, 0.88, 0.10),
            (0.10, 1.38, 0.25),
            (0.42, 1.62, 0.25),
            (1.85, 1.92, 0.10),
            (back - 0.04, 1.95, 0.03),
            (back, 0.55, 0.03),
        ],
        top: vec![
            (1.6, 1.5, 0.0),
            (1.86, 1.89, 0.04),
            (2.22, 2.62, 0.12),
            (2.62, if long { 3.35 } else { 2.80 }, 0.30),
            (3.1, roof, if long { 0.4 } else { 0.15 }),
            (back - 0.06, roof + 0.02, 0.08),
            (back - 0.01, 1.8, 0.03),
            (back - 0.03, 1.5, 0.0),
        ],
        side: vec![
            (0.34, 0.06),
            (0.6, 0.02),
            (1.0, 0.0),
            (1.4, 0.05),
            (1.8, 0.10),
            (2.0, 0.10),
        ],
        cabin: [1.13, 0.06],
        nose: End {
            taper: [1.8, 0.26],
            bow: 0.28,
        },
        glass_bow: [0.22, 0.0],
        crown: [0.10, 0.05],
        edge: [0.09, 0.12],
        flare: [0.12, 0.06],
        arch: 0.09,
        windshield: [(1.88, 1.93), (2.20, 2.56)],
        belt: vec![(1.6, 1.86), (2.4, 1.88), (2.9, 1.96), (3.4, 1.98)],
        lintel: 2.60,
        quarter: [(2.92, 1.8), (2.90, 2.8)],
        seams: {
            let mut s = seams([2.10, 3.02], 0.85, 1.92, 2.7);
            s.push(vec![(1.72, 1.90), (1.76, 1.2), (1.90, 0.62)]);
            s
        },
        grilles: vec![
            vec![
                (0.0, 0.70),
                (0.38, 0.72),
                (0.46, 0.84),
                (0.40, 1.36),
                (0.0, 1.38),
            ],
            vec![(0.0, 0.40), (0.5, 0.40), (0.55, 0.52), (0.0, 0.54)],
        ],
        bars: vec![
            (0.80, 0.82),
            (0.91, 0.93),
            (1.02, 1.04),
            (1.13, 1.15),
            (1.24, 1.26),
        ],
        bar: 0xc9ccce,
        plates: [0.47, 0.0],
        handles: vec![(2.88, 1.62)],
        mirror: (2.06, 2.10),
        seat: (2.62, 1.52),
        floor: 1.12,
        back: 3.15,
        bumper: None,
        ..hooded()
    };
    let mut c = lamps(base, 0.92, 0.2, 0.3);
    c.head_angle = 0.75;
    c.head = vec![
        (0.25, 0.68, 0.84),
        (0.25, 0.68, 0.98),
        (0.45, 0.88, 1.10),
        (0.75, 1.0, 1.14),
        (0.7, 1.0, 0.98),
        (0.4, 0.86, 0.84),
    ];
    c.bulbs = vec![(0.80, 0.94, 0.05), (0.90, 0.98, 0.04)];
    c.amber = vec![
        (0.62, 0.98, 1.0),
        (0.75, 1.0, 1.12),
        (0.68, 1.0, 1.12),
        (0.55, 0.96, 1.0),
    ];
    c
}

pub fn semi(kit: &mut Kit, section: usize, long: bool) {
    if section == 0 {
        let c = sleeper_cab(long);
        let back = c.ends[1];
        c.build(kit);
        // The drive axles reach under the trailer's nose.
        frame(kit, [1.4, 7.1], 1.0, &[5.25, 6.55], 0.52, 0.95);
        for s in [5.25, 6.55] {
            axle(kit, s, 0.52, 1.25);
        }
        flaps(&mut kit.b, 7.25, 1.25, [0.18, 0.95]);
        let b = &mut kit.b;
        tank(b, [2.2, back - 0.1], 0.88, 0.66, 0.31);
        b.set(Mat::Matte, 0x1b1c1e);
        b.lathe(
            at(5.9, 0.0, 1.0),
            Vec3::Z,
            &[(0.48, 0.0), (0.48, 0.12), (0.0, 0.13)],
            20,
        );
        steps(b, [2.15, 3.0], 1.18, &[0.62, 0.95]);
        if !long {
            stack(b, back + 0.12, 0.98, [1.0, 3.5]);
        }
        // Air lines to the trailer.
        for (y, c) in [(-0.12, 0xa8201c), (0.0, 0x2a4fa0), (0.12, 0x1f7a40)] {
            b.set(Mat::Matte, c);
            let p = [
                at(back, y, 1.9),
                at(back + 0.5, y * 1.5, 1.45),
                at(5.9, y, 1.75),
            ];
            b.tube(&p, 0.014, 5);
        }
        let z = if long { 3.42 } else { 2.80 };
        let s = if long { -2.68 } else { -2.60 };
        markers(kit, s, 0.85, z, true);
        return;
    }
    let (end, half) = (14.6, 1.29);
    cargo(kit, [0.05, end - 0.05], half, [1.18, 4.08], true);
    letter(
        kit,
        long.then_some(Sign::Freight),
        6.6,
        half - 0.012,
        2.9,
        5.0,
    );
    frame(kit, [10.6, end - 0.1], 1.18, &[12.2, 13.5], 0.52, 0.95);
    for s in [12.2, 13.5] {
        axle(kit, s, 0.52, half);
    }
    flaps(&mut kit.b, 14.2, half, [0.18, 1.1]);
    tails(kit, -end + 0.04, half - 0.12, 1.02);
    guard(kit, end - 0.08, 1.1, 0.62, 0.55);
    let b = &mut kit.b;
    // Landing gear, and skirts between the wheels.
    b.set(Mat::Satin, 0x3a3c3f);
    b.mirrored(|b| {
        b.block(at(2.75, 0.62, 0.32), at(2.6, 0.75, 1.2), 0.0);
        b.block(at(2.82, 0.56, 0.28), at(2.53, 0.82, 0.32), 0.0);
    });
    b.set(Mat::Satin, 0xd8dad9);
    b.mirrored(|b| b.block(at(10.8, half - 0.05, 0.38), at(3.6, half - 0.03, 1.2), 0.0));
    if kit.level < 2 {
        kit.b.mirrored(|b| {
            let y = half + 0.004;
            tape(
                b,
                [at(0.3, y, 1.22), at(end - 0.3, y, 1.22)],
                Vec3::Z * 0.05,
                0.6,
            );
        });
    }
    kit.plate(at(end - 0.02, -0.6, 1.02), false);
}

/// Cycles a lamp on both halves of a flashing pattern.
fn both(p: Vec3, front: bool, color: u32, mat: Mat) -> [(Vec3, bool, u32, Mat, bool); 2] {
    [
        (p, front, color, mat, true),
        (v3(p.x, -p.y, p.z), front, color, mat, false),
    ]
}

/// Brake, turn, and reverse lamps on the flat back of a bus.
fn round_tails(kit: &mut Kit, x: f32, y: f32, z: f32) {
    let r = 0.085;
    let off = kit.pick([0.026, 0.03, 0.045, 0.06]);
    let (stop, turn, back) = (v3(x, y, z), v3(x, y, z - 0.24), v3(x, y, z - 0.46));
    round(kit, stop, r, false, 0x8c0b10);
    round(kit, turn, r, false, AMBER);
    round(kit, back, r * 0.85, false, 0xc9ccce);
    let disc = |b: &mut crate::build::Builder, m: Mat, p: Vec3, r: f32| {
        b.set(m, 0xffffff);
        b.mirrored(|b| {
            let ring = [(r * 0.94, 0.0), (0.0, 0.002)];
            b.lathe_exact(p - Vec3::X * off, Vec3::NEG_X, &ring, 12, 0.0);
        });
    };
    kit.lamp(Lamp::Tail, |b| disc(b, Mat::LampRed, stop, r));
    kit.lamp(Lamp::Reverse, |b| disc(b, Mat::LampWhite, back, r * 0.85));
    flank(kit, |b| disc(b, Mat::LampAmber, turn, r));
    kit.glow = Some(v3(x - 0.4, 0.0, z));
}

pub fn school_bus(kit: &mut Kit) {
    let c = Car {
        ends: [0.0, 2.1],
        width: 2.2,
        axles: vec![1.05],
        low: vec![
            (0.03, 0.42, 0.03),
            (0.0, 0.55, 0.05),
            (0.0, 1.20, 0.12),
            (0.16, 1.44, 0.20),
            (1.5, 1.70, 0.10),
            (2.1, 1.70, 0.02),
            (2.1, 0.55, 0.02),
        ],
        top: Vec::new(),
        nose: End {
            taper: [1.3, 0.20],
            bow: 0.16,
        },
        seams: vec![vec![(1.42, 1.66), (1.42, 1.22), (1.60, 0.95)]],
        handles: Vec::new(),
        mirror: (-1.0, 0.0),
        bumper: Some((0.40, 0.70, 0x17181a)),
        grilles: vec![vec![
            (0.0, 0.82),
            (0.44, 0.82),
            (0.50, 0.90),
            (0.46, 1.24),
            (0.0, 1.26),
        ]],
        bar: 0x1c1d1f,
        ..hooded()
    };
    lamps(c, 1.0, 0.2, 0.3).build(kit);
    let half = 1.21;
    let coach = Coach {
        s: [1.45, 11.55],
        half,
        z: [0.55, 3.12],
        edge: 0.30,
        crown: 0.06,
        windows: [3.0, 11.2, 1.75, 2.45],
        count: 12,
        gap: 0.07,
        doors: vec![[2.05, 2.85]],
        axles: vec![8.4],
        wheel: 0.50,
        front: Some([1.78, 2.55]),
        rails: vec![0.95, 1.28, 1.62],
        rear_window: Some([0.42, 1.75, 2.4]),
        glass: Mat::Glass,
        lean: 0.05,
    };
    coach.build(kit);
    axle(kit, 8.4, 0.50, half);
    flaps(&mut kit.b, 9.05, half, [0.2, 0.6]);
    let b = &mut kit.b;
    if kit.level < 3 {
        // Window by the driver.
        b.set(SHINY, 0x20272a);
        b.block(
            at(2.9, half - 0.03, 1.72),
            at(1.98, half - 0.004, 2.42),
            0.0,
        );
        b.set(Mat::Matte, 0x17181a);
        slab(b, [11.55, 11.66], 1.18, [0.52, 0.80], 0.01);
        // Emergency door in the back.
        b.mirrored(|b| b.block(at(11.565, 0.50, 0.85), at(11.54, 0.515, 2.55), 0.0));
        // Crossover mirrors.
        b.mirrored(|b| {
            b.tube(&[at(0.5, 0.92, 1.4), at(0.15, 1.18, 1.75)], 0.012, 6);
            b.tube(&[at(1.6, 1.12, 2.3), at(1.35, 1.36, 2.2)], 0.012, 6);
            super::mesh::pod(b, at(0.15, 1.2, 1.75), v3(0.07, 0.11, 0.13), 2.2);
            super::mesh::pod(b, at(1.35, 1.38, 2.05), v3(0.05, 0.1, 0.2), 3.0);
        });
    }
    // Stop arm folded against the side below the driver's window.
    kit.sign(Sign::StopArm, at(3.35, half + 0.02, 1.45), Vec3::Y, 0.42);
    letter(kit, Some(Sign::District), 7.2, half - 0.002, 1.46, 3.2);
    kit.sign(Sign::SchoolBus, at(1.66, 0.0, 2.84), Vec3::X, 1.5);
    kit.sign(Sign::SchoolBus, at(11.55, 0.0, 2.72), Vec3::NEG_X, 1.5);
    let mut spots = Vec::new();
    for (s, front) in [(1.66, true), (11.535, false)] {
        spots.extend(both(at(s, 0.98, 2.80), front, RED, Mat::LampRed));
    }
    flashers(kit, &spots, 0.08);
    round_tails(kit, -11.55, 0.94, 1.52);
    markers(kit, -1.68, 0.8, 3.04, true);
    markers(kit, -11.54, 0.8, 2.98, false);
    kit.plate(at(11.56, -0.72, 0.98), false);
    kit.seat = Some(at(2.45, 0.55, 1.35));
    kit.reach = 0.45;
}

pub fn shuttle(kit: &mut Kit) {
    let half = 1.28;
    let end = 10.65;
    let coach = Coach {
        s: [0.0, end],
        half,
        z: [0.34, 3.05],
        edge: 0.16,
        crown: 0.05,
        windows: [1.9, 10.0, 1.35, 2.45],
        count: 6,
        gap: 0.05,
        doors: vec![[0.55, 1.65], [5.55, 6.65]],
        axles: vec![2.55, 8.0],
        wheel: 0.48,
        front: Some([1.05, 2.45]),
        rails: vec![0.62],
        rear_window: Some([0.85, 1.7, 2.45]),
        glass: Mat::Glass,
        lean: 0.05,
    };
    let solid = coach.build(kit);
    kit.wheels.extend([true, false].map(|left| super::Spot {
        at: at(2.55, if left { half - 0.17 } else { 0.17 - half }, 0.48),
        steers: true,
        left,
    }));
    axle(kit, 8.0, 0.48, half);
    let b = &mut kit.b;
    b.set(SHINY, 0x20272a);
    b.block(
        at(1.75, half - 0.03, 1.32),
        at(0.75, half - 0.004, 2.40),
        0.0,
    );
    b.set(Mat::Matte, 0x17181a);
    slab(b, [-0.05, 0.12], half - 0.12, [0.32, 0.60], 0.03);
    slab(b, [end - 0.05, end + 0.05], half - 0.04, [0.34, 0.66], 0.03);
    // Route sign over the windshield.
    let sign = solid.hit(v3(-1.0, 0.0, 2.72), Vec3::X).map_or(0.1, |p| p.x);
    b.set(SHINY, 0x0b0c0e);
    b.block(
        at(sign + 0.1, -0.85, 2.58),
        at(sign - 0.012, 0.85, 2.86),
        0.0,
    );
    b.mirrored(|b| {
        b.tube(&[at(0.2, 1.15, 2.4), at(-0.1, 1.38, 2.35)], 0.016, 6);
        super::mesh::pod(b, at(-0.1, 1.4, 2.1), v3(0.06, 0.1, 0.24), 3.2);
    });
    let nose = solid
        .hit(v3(-1.0, 0.98, 0.80), Vec3::X)
        .map_or(0.1, |p| p.x);
    let (lens, turn) = (at(nose - 0.004, 0.95, 0.80), at(nose + 0.012, 1.12, 0.80));
    round(kit, lens, 0.09, true, 0xd6dce0);
    round(kit, turn, 0.055, true, AMBER);
    let off = kit.pick([0.026, 0.03, 0.045, 0.06]);
    let disc = |b: &mut crate::build::Builder, m: Mat, p: Vec3, r: f32| {
        b.set(m, 0xffffff);
        b.mirrored(|b| {
            b.lathe_exact(
                p + Vec3::X * off,
                Vec3::X,
                &[(r, 0.0), (0.0, 0.002)],
                12,
                0.0,
            );
        });
    };
    kit.lamp(Lamp::Head, |b| disc(b, Mat::LampHeadlight, lens, 0.08));
    flank(kit, |b| disc(b, Mat::LampAmber, turn, 0.05));
    kit.beam = Some(lens);
    round_tails(kit, -end + 0.01, 1.02, 1.5);
    markers(kit, -sign - 0.02, 0.9, 2.95, true);
    markers(kit, -end + 0.02, 0.9, 2.92, false);
    if kit.level < 3 {
        // Stripe below the windows.
        kit.b.set(SHINY, 0x1f4f7a);
        kit.b.mirrored(|b| {
            for [a, e] in [[3.2, 5.45], [6.75, 7.35], [8.65, 10.5]] {
                b.block(at(e, half - 0.02, 0.92), at(a, half + 0.002, 1.2), 0.0);
            }
        });
    }
    kit.sign(Sign::Shuttle, at(4.4, half + 0.004, 1.06), Vec3::Y, 1.3);
    kit.plate(at(end + 0.05, 0.0, 0.8), false);
    kit.seat = Some(at(1.35, 0.6, 1.02));
    kit.reach = 0.45;
}

pub fn police(kit: &mut Kit) {
    let c = Car {
        rack: Rack::None,
        rows: vec![3.1],
        bar: 0x1a1b1d,
        ..cars::hauler().fit(5.0, 1.98, 1.82)
    };
    c.build(kit);
    let b = &mut kit.b;
    // Push bar.
    b.set(Mat::Matte, 0x1a1b1d);
    b.mirrored(|b| b.block(at(0.06, 0.24, 0.42), at(-0.06, 0.29, 1.02), 0.01));
    slab(b, [-0.07, -0.02], 0.55, [0.60, 0.68], 0.015);
    slab(b, [-0.07, -0.02], 0.55, [0.88, 0.95], 0.015);
    bar(
        kit,
        at(2.45, 0.0, 1.86),
        0.62,
        [(BLUE, Mat::LampBlue), (RED, Mat::LampRed)],
    );
    letter(kit, Some(Sign::Police), 2.56, 0.975, 0.86, 1.45);
    kit.sign(Sign::PoliceRear, at(5.0, 0.42, 0.72), Vec3::NEG_X, 0.5);
}

/// Front of a van, open behind the doors.
fn van_cab() -> Car {
    let mut c = cars::pickup().fit(5.9, 2.05, 1.98);
    // Keep the cab, and end the body behind the doors.
    let back = 2.95;
    c.ends[1] = back;
    c.low.truncate(5);
    c.low.extend([(back, 1.35, 0.02), (back, 0.50, 0.03)]);
    c.top = vec![
        (1.1, 1.0, 0.0),
        (1.36, 1.30, 0.05),
        (2.08, 1.90, 0.22),
        (2.5, 1.98, 0.2),
        (back, 1.98, 0.02),
        (back, 1.0, 0.0),
    ];
    c.axles.truncate(1);
    c.backlight = None;
    c.quarter = [(2.72, 1.3), (2.66, 1.9)];
    c.pillars.clear();
    c.privacy = 9.0;
    c.seams = seams([1.68, 2.78], 0.58, 1.32, 1.88);
    c.gate.clear();
    c.handles.truncate(1);
    c.rows.clear();
    c.back = 2.9;
    c.bed = None;
    c.plates[1] = 0.0;
    c.tail_lamp.clear();
    c.turn.clear();
    c.reverse.clear();
    c
}

/// White cutaway, as agencies run for riders with disabilities.
pub fn minibus(kit: &mut Kit) {
    van_cab().build(kit);
    let (half, end, rear) = (1.2, 7.25, 5.3);
    frame(kit, [1.4, end - 0.1], 0.72, &[rear], 0.39, 0.8);
    axle(kit, rear, 0.39, half);
    let body = Coach {
        s: [2.8, end],
        half,
        z: [0.5, 2.9],
        edge: 0.12,
        crown: 0.04,
        windows: [3.85, 6.95, 1.5, 2.45],
        count: 3,
        gap: 0.06,
        doors: vec![[2.92, 3.72]],
        axles: vec![rear],
        wheel: 0.39,
        front: None,
        rails: vec![0.72],
        rear_window: Some([0.5, 1.6, 2.4]),
        glass: Mat::Glass,
        lean: 0.03,
    };
    body.build(kit);
    let b = &mut kit.b;
    // The body reaches over the cab.
    b.set(SHINY, 0xe9e9e6);
    slab(b, [1.8, 2.86], half - 0.1, [1.94, 2.86], 0.12);
    b.set(Mat::Matte, 0x17181a);
    slab(b, [end - 0.02, end + 0.12], half - 0.05, [0.42, 0.62], 0.02);
    round_tails(kit, -end, 1.0, 1.1);
    markers(kit, -end + 0.01, 0.8, 2.78, false);
    kit.plate(at(end + 0.01, -0.7, 0.85), false);
}

pub fn ambulance(kit: &mut Kit) {
    van_cab().build(kit);
    let (half, z, s) = (1.14, [0.62, 2.78], [2.85, 6.7]);
    frame(kit, [1.4, 6.6], 0.72, &[4.95], 0.41, 0.8);
    axle(kit, 4.95, 0.41, half);
    let body = Coach {
        s,
        half,
        z,
        edge: 0.07,
        crown: 0.02,
        windows: [5.5, 6.3, 1.75, 2.2],
        count: 1,
        gap: 0.05,
        doors: Vec::new(),
        axles: vec![4.95],
        wheel: 0.41,
        front: None,
        rails: Vec::new(),
        rear_window: Some([0.75, 1.75, 2.25]),
        glass: Mat::Glass,
        lean: 0.0,
    };
    body.build(kit);
    let b = &mut kit.b;
    if kit.level < 3 {
        b.set(SHINY, 0xc2401a);
        b.mirrored(|b| {
            for [a, e] in [[2.9, 4.42], [5.48, 6.68]] {
                b.block(at(e, half - 0.02, 1.14), at(a, half + 0.003, 1.36), 0.0);
            }
        });
        slab(b, [6.66, 6.703], half - 0.06, [1.14, 1.36], 0.0);
    }
    if kit.level == 0 {
        b.set(Mat::Matte, 0x7c7f80);
        b.mirrored(|b| {
            for s in [3.55, 4.3, 5.42, 6.4] {
                b.block(
                    at(s + 0.008, half - 0.02, 0.75),
                    at(s, half + 0.004, 2.45),
                    0.0,
                );
            }
        });
        b.block(at(6.704, -0.004, 0.75), at(6.68, 0.004, 2.5), 0.0);
    }
    b.set(Mat::Alloy, 0xa9acae);
    slab(b, [6.7, 6.85], 1.0, [0.5, 0.58], 0.01);
    letter(kit, Some(Sign::Ambulance), 4.15, half, 1.72, 1.7);
    kit.both(Sign::Star, 3.3, half, 2.15, 0.45);
    kit.sign(Sign::Star, at(6.7, -0.5, 1.5), Vec3::NEG_X, 0.4);
    let hood = v3(-0.55, 0.0, 1.27);
    kit.sign(Sign::AmbulanceFront, hood, v3(0.12, 0.0, 1.0), 0.95);
    let mut spots = Vec::new();
    for y in [0.95, 0.5] {
        spots.extend(both(at(2.85, y, 2.62), true, RED, Mat::LampRed));
        spots.extend(both(at(6.7, y, 2.62), false, RED, Mat::LampRed));
    }
    flashers(kit, &spots, 0.085);
    round_tails(kit, -6.7, 1.0, 1.05);
    kit.plate(at(6.7, -0.6, 0.72), false);
}

pub fn fire_engine(kit: &mut Kit) {
    let c = Car {
        ends: [0.0, 3.75],
        width: 2.48,
        axles: vec![1.75],
        wheel: 0.54,
        low: vec![
            (0.05, 0.42, 0.04),
            (0.0, 0.55, 0.06),
            (0.0, 1.35, 0.06),
            (0.03, 1.55, 0.06),
            (3.72, 1.58, 0.03),
            (3.75, 0.55, 0.03),
        ],
        top: vec![
            (0.0, 1.2, 0.0),
            (0.03, 1.50, 0.04),
            (0.22, 2.62, 0.16),
            (0.5, 2.86, 0.16),
            (3.68, 2.90, 0.10),
            (3.72, 1.5, 0.03),
            (3.70, 1.2, 0.0),
        ],
        side: vec![(0.42, 0.02), (1.0, 0.0), (1.6, 0.0)],
        cabin: [1.21, 0.05],
        nose: End {
            taper: [0.35, 0.06],
            bow: 0.10,
        },
        glass_bow: [0.12, 0.0],
        flare: [0.07, 0.03],
        arch: 0.08,
        windshield: [(0.04, 1.54), (0.21, 2.54)],
        belt: vec![(0.0, 1.55), (1.0, 1.55), (2.0, 1.55), (3.8, 1.55)],
        lintel: 2.45,
        quarter: [(3.45, 1.4), (3.43, 2.8)],
        pillars: vec![(1.28, 1.30, 0.16), (2.42, 2.42, 0.16)],
        privacy: 1.4,
        seams: {
            let mut s = seams([0.42, 1.28], 0.72, 1.55, 2.6);
            s.extend(seams([2.42, 3.55], 0.72, 1.55, 2.6));
            s
        },
        grilles: vec![vec![(0.0, 0.86), (0.52, 0.86), (0.52, 1.34), (0.0, 1.34)]],
        bars: vec![(0.96, 0.98), (1.06, 1.08), (1.16, 1.18), (1.26, 1.28)],
        bar: 0xc9ccce,
        handles: vec![(1.16, 1.30), (2.56, 1.30)],
        mirror: (0.24, 1.95),
        seat: (1.12, 1.34),
        rows: vec![3.1],
        floor: 1.12,
        back: 3.6,
        bumper: Some((0.42, 0.74, 0xffffff)),
        plates: [0.58, 0.0],
        ..flat()
    };
    lamps(c, 1.10, 0.28, 0.32).build(kit);
    let (end, half) = (9.9, 1.24);
    frame(kit, [2.0, end - 0.2], 1.0, &[7.55], 0.54, 0.95);
    axle(kit, 7.55, 0.54, half);
    // Body with compartments, and a panel for the pump.
    let coach = Coach {
        s: [4.62, end],
        half,
        z: [0.55, 2.55],
        edge: 0.03,
        crown: 0.0,
        windows: [9.0, 9.1, 9.0, 9.1],
        count: 1,
        gap: 0.0,
        doors: Vec::new(),
        axles: vec![7.55],
        wheel: 0.54,
        front: None,
        rails: Vec::new(),
        rear_window: None,
        glass: Mat::Glass,
        lean: 0.0,
    };
    coach.build(kit);
    let level = kit.level;
    let b = &mut kit.b;
    b.set(Mat::Alloy, 0xb9bcbe);
    slab(b, [3.82, 4.56], half - 0.06, [0.6, 2.3], 0.01);
    if level < 3 {
        b.set(Mat::Satin, 0xc6c9cb);
        b.mirrored(|b| {
            for [a, e, z0, z1] in [
                [4.72, 5.65, 0.72, 2.3],
                [5.75, 6.78, 0.72, 2.3],
                [6.95, 8.15, 1.35, 2.3],
                [8.32, 9.75, 0.72, 2.3],
            ] {
                b.block(at(e, half - 0.02, z0), at(a, half + 0.006, z1), 0.0);
            }
        });
        // Stripe of reflective film.
        b.set(super::TAPE, 0xeceae2);
        b.mirrored(|b| {
            b.block(
                at(3.70, half - 0.02, 1.10),
                at(2.42, half + 0.004, 1.24),
                0.0,
            );
            b.block(
                at(1.05, half - 0.02, 1.10),
                at(0.42, half + 0.004, 1.24),
                0.0,
            );
        });
    }
    if level == 0 {
        b.set(Mat::Matte, 0x6f7274);
        b.mirrored(|b| {
            for [a, e, z0] in [
                [4.72, 5.65, 0.72],
                [5.75, 6.78, 0.72],
                [6.95, 8.15, 1.35],
                [8.32, 9.75, 0.72],
            ] {
                let mut z = z0 + 0.08;
                while z < 2.28 {
                    b.block(at(e, half, z), at(a, half + 0.008, z + 0.008), 0.0);
                    z += 0.08;
                }
            }
        });
        // Gauges, ports, and caps on the pump panel.
        b.mirrored(|b| {
            let y = half - 0.06;
            for (s, z, r, c) in [
                (4.0, 1.9, 0.09, 0x16171a),
                (4.35, 1.9, 0.09, 0x16171a),
                (4.0, 1.6, 0.05, 0x16171a),
                (4.18, 1.6, 0.05, 0x16171a),
                (4.36, 1.6, 0.05, 0x16171a),
            ] {
                b.set(SHINY, c);
                b.lathe(
                    at(s, y, z),
                    Vec3::Y,
                    &[(r, 0.0), (r, 0.02), (0.0, 0.021)],
                    14,
                );
            }
            b.set(Mat::Chrome, 0xd8d8d8);
            for (s, z, r) in [(4.02, 1.2, 0.07), (4.36, 1.2, 0.07), (4.19, 0.86, 0.13)] {
                b.lathe(
                    at(s, y, z),
                    Vec3::Y,
                    &[(r, 0.0), (r, 0.08), (0.0, 0.09)],
                    14,
                );
            }
        });
    }
    // Hose bed and ladders.
    b.set(Mat::Matte, 0xb9a878);
    slab(b, [4.8, 9.7], 0.62, [2.5, 2.72], 0.04);
    b.set(Mat::Alloy, 0xc4c7c9);
    for y in [-1.12f32, -0.78] {
        b.block(at(9.8, y - 0.03, 2.75), at(4.7, y + 0.03, 2.86), 0.0);
    }
    if level < 2 {
        for i in 0..16 {
            let s = 4.9 + i as f32 * 0.31;
            b.block(at(s + 0.03, -1.12, 2.79), at(s, -0.78, 2.82), 0.0);
        }
    }
    b.set(Mat::Alloy, 0xa9acae);
    slab(b, [9.88, 10.05], 1.18, [0.55, 0.62], 0.01);
    if level < 3 {
        // Chevrons on the back.
        let x = -9.905;
        for i in 0..9 {
            for (k, y) in [(1.0f32, 1.0f32), (-1.0, -1.0)] {
                let c = if i % 2 == 0 { 0xb5161b } else { 0xd6c21a };
                b.set(super::TAPE, c);
                let z = 0.70 + i as f32 * 0.15;
                let mut q = [
                    v3(x, y * 1.18, z),
                    v3(x, 0.0, z + 0.42),
                    v3(x, 0.0, z + 0.57),
                    v3(x, y * 1.18, z + 0.15),
                ];
                if k < 0.0 {
                    q.reverse();
                }
                b.quad(q);
            }
        }
    }
    bar(
        kit,
        at(0.75, 0.0, 2.93),
        0.95,
        [(RED, Mat::LampRed), (BLUE, Mat::LampBlue)],
    );
    let mut spots = Vec::new();
    spots.extend(both(at(0.06, 0.86, 1.46), true, RED, Mat::LampRed));
    spots.extend(both(at(9.9, 1.05, 2.42), false, RED, Mat::LampRed));
    flashers(kit, &spots, 0.08);
    letter(kit, Some(Sign::Fire), 7.2, half + 0.002, 2.42, 1.6);
    letter(kit, Some(Sign::Engine), 3.0, half, 0.92, 0.42);
    kit.sign(Sign::KeepBack, at(9.91, 0.0, 2.44), Vec3::NEG_X, 1.5);
    round_tails(kit, -9.9, 1.05, 1.35);
    kit.plate(at(9.92, -0.6, 0.8), false);
}

pub fn plow(kit: &mut Kit) {
    heavy_cab().moved(0.95).build(kit);
    chassis(kit, 2.2, 8.5, &[6.55, 7.85], 1.24, 0.52, 1.05);
    tank(&mut kit.b, [4.05, 5.1], 0.85, 0.72, 0.28);
    dump_box(kit, [4.15, 8.6]);
    // Spreader behind the box.
    let b = &mut kit.b;
    b.set(Mat::Satin, 0x8b8e90);
    slab(b, [8.6, 8.95], 1.1, [0.78, 1.48], 0.05);
    b.lathe(
        at(8.8, 0.5, 0.45),
        Vec3::Z,
        &[(0.28, 0.0), (0.28, 0.03), (0.0, 0.05)],
        18,
    );
    b.block(at(8.84, 0.46, 0.5), at(8.76, 0.54, 1.0), 0.0);
    // Blade, angled to the right.
    let blade = glam::Affine3A::from_translation(at(0.62, 0.0, 0.0))
        * glam::Affine3A::from_rotation_z(0.22);
    let n = b.segs(12, 5) as usize;
    let arc: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let a = -1.0 + 2.1 * t;
            (0.62 * (1.0 - a.cos()) - 0.06, 0.62 + 0.62 * a.sin())
        })
        .collect();
    b.within(blade, |b| {
        let half = 1.6;
        b.set(Mat::Gloss, 0xffffff);
        for w in arc.windows(2) {
            let ((x0, z0), (x1, z1)) = (w[0], w[1]);
            for x in [0.0, -0.025] {
                let q = [
                    v3(x0 + x, half, z0),
                    v3(x0 + x, -half, z0),
                    v3(x1 + x, -half, z1),
                    v3(x1 + x, half, z1),
                ];
                if x == 0.0 {
                    b.quad([q[1], q[0], q[3], q[2]]);
                } else {
                    b.quad(q);
                }
            }
        }
        b.set(Mat::Satin, 0x4a4c4f);
        b.block(v3(0.16, -half, 0.03), v3(0.21, half, 0.2), 0.0);
        for i in 0..6 {
            let y = -1.5 + i as f32 * 0.6;
            let path: Vec<Vec3> = arc.iter().map(|&(x, z)| v3(x - 0.06, y, z)).collect();
            let s = [
                v2(-0.015, -0.04),
                v2(0.015, -0.04),
                v2(0.015, 0.04),
                v2(-0.015, 0.04),
            ];
            b.pipe(&path, &s, false);
        }
        b.set(Mat::Matte, 0xe06a1a);
        b.mirrored(|b| {
            b.cylinder(
                v3(0.1, half - 0.05, 1.15),
                v3(0.1, half - 0.05, 1.75),
                0.012,
                6,
            )
        });
    });
    b.set(Mat::Matte, 0x1b1c1e);
    b.mirrored(|b| {
        b.block(at(1.6, 0.42, 0.42), at(0.84, 0.52, 0.56), 0.0);
        b.tube(&[at(0.98, 0.3, 1.15), at(0.8, 0.25, 0.8)], 0.04, 8);
    });
    // Lamps above the blade's shadow.
    b.mirrored(|b| b.block(at(1.35, 0.78, 1.5), at(1.25, 0.95, 1.95), 0.02));
    round(kit, at(1.22, 0.86, 1.88), 0.08, true, 0xd6dce0);
    kit.lamp(Lamp::Head, |b| {
        b.set(Mat::LampHeadlight, 0xffffff);
        b.mirrored(|b| {
            let ring = [(0.075, 0.0), (0.0, 0.002)];
            b.lathe_exact(at(1.19, 0.86, 1.88), Vec3::X, &ring, 12, 0.0);
        });
    });
    kit.beam = Some(at(1.1, 0.86, 1.88));
    stalk(kit, at(3.6, 0.7, 2.80));
    stack(&mut kit.b, 4.03, 1.0, [1.1, 3.0]);
    guard(kit, 8.5, 1.1, 0.72, 0.0);
    round_tails(kit, -8.95, 0.95, 1.36);
    kit.plate(at(8.96, -0.5, 1.2), false);
}
