//! Plain vehicles and people, built from specifications.

use glam::{Affine3A, Quat, Vec3};
use rtd_core::vehicle::{VehicleClass, VehicleSpec};
use rtd_procgen::kit::{Builder, Frame, Skin, rgb};
use rtd_procgen::palette::{Align, Font, Palette, Text};
use rtd_render::{Lod, MeshData, MeshHandle};
use rtd_traffic::{Kind, Vehicle};

pub struct Body {
    /// One mesh per rigid section, with the front at the origin.
    pub sections: Vec<MeshHandle>,
    pub wheel: MeshHandle,
}

const WHITE: u32 = 0xeeeeea;
const BLUE: u32 = 0x1c4f9c;
const RED: u32 = 0xc8202f;

/// Extents behind the front bumper of each rigid part.
pub fn sections(spec: &VehicleSpec) -> Vec<(f32, f32)> {
    match spec.articulation {
        Some(joint) if !crate::sim::is_rail(spec.class) => {
            vec![(0.0, joint), (0.0, spec.length - joint)]
        }
        _ => vec![(0.0, spec.length)],
    }
}

pub fn body(palette: &Palette, spec: &VehicleSpec) -> Body {
    let up = palette.uploader();
    let parts = sections(spec);
    let n = parts.len();
    let meshes = parts
        .iter()
        .enumerate()
        .map(|(i, &(_, length))| {
            let mesh = shell(palette, spec, length, i == 0, i + 1 == n);
            up.upload_lods(&[Lod {
                mesh,
                screen_size: 0.004,
            }])
        })
        .collect();
    let mut wheel = Builder::new();
    let r = spec.axles.first().map_or(0.48, |a| a.wheel_radius);
    let (a, b) = (Vec3::new(0.0, -0.14, 0.0), Vec3::new(0.0, 0.14, 0.0));
    let tire = Skin::new(palette.matte, rgb(0x1d1d1f));
    wheel.tube(tire, a, b, r, r, 18, false);
    for (c, n) in [(a, Vec3::NEG_Y), (b, Vec3::Y)] {
        wheel.disc(tire, c, n, r, 18);
        wheel.disc(palette.steel, c + n * 0.005, n, r * 0.58, 14);
    }
    Body {
        sections: meshes,
        wheel: up.upload_mesh(&wheel.finish()),
    }
}

fn shell(p: &Palette, spec: &VehicleSpec, length: f32, front: bool, rear: bool) -> MeshData {
    let mut b = Builder::new();
    let half = spec.width / 2.0;
    let rail = crate::sim::is_rail(spec.class);
    let paint = |c| Skin::new(p.paint, rgb(c));
    let glass = Skin::new(p.glass(rtd_procgen::palette::Glass::Dark), [255; 4]);
    let base = 0.32;
    let sill = spec.floor_height + if rail { 0.85 } else { 0.75 };
    let head = (spec.height - 0.55).max(sill + 0.6);
    let top = spec.height - 0.06;
    let lower = if rail { 0xd9dcde } else { WHITE };
    for side in [-1.0f32, 1.0] {
        let y = side * half;
        let (from, to) = if side < 0.0 {
            (-length, 0.0)
        } else {
            (0.0, -length)
        };
        let f = Frame::wall(Vec3::new(from, y, 0.0), Vec3::new(to, y, 0.0));
        b.rect(paint(lower), &f, 0.0, length, base, sill, 0.0);
        b.rect(
            paint(BLUE),
            &f,
            0.0,
            length,
            sill - 0.34,
            sill - 0.16,
            0.004,
        );
        b.rect(paint(RED), &f, 0.0, length, sill - 0.13, sill - 0.05, 0.004);
        b.rect(glass, &f, 0.0, length, sill, head, 0.0);
        b.rect(paint(WHITE), &f, 0.0, length, head, top, 0.0);
        let mut x = 1.6;
        while x < length - 0.6 {
            b.rect(paint(0x2a2d30), &f, x, x + 0.09, sill, head, 0.006);
            x += 1.55;
        }
        for d in spec.doors.iter().filter(|d| d.right_side == (side < 0.0)) {
            let c = d.offset + d.width / 2.0;
            if c > length {
                continue;
            }
            let u = if side < 0.0 { length - c } else { c };
            let w = d.width / 2.0;
            b.rect(
                paint(0x202326),
                &f,
                u - w - 0.05,
                u + w + 0.05,
                base,
                head + 0.06,
                0.008,
            );
            b.rect(glass, &f, u - w, u - 0.03, base + 0.12, head, 0.014);
            b.rect(glass, &f, u + 0.03, u + w, base + 0.12, head, 0.014);
        }
    }
    let ends = [
        (
            front,
            Frame::wall(Vec3::new(0.0, -half, 0.0), Vec3::new(0.0, half, 0.0)),
            true,
        ),
        (
            rear,
            Frame::wall(
                Vec3::new(-length, half, 0.0),
                Vec3::new(-length, -half, 0.0),
            ),
            false,
        ),
    ];
    let w = spec.width;
    for (real, f, ahead) in ends {
        if !real {
            b.rect(paint(0x2a2a2c), &f, 0.1, w - 0.1, base, top, -0.02);
            continue;
        }
        let bottom = if ahead {
            spec.floor_height + 0.45
        } else {
            sill
        };
        b.rect(paint(lower), &f, 0.0, w, base, bottom, 0.0);
        b.rect(glass, &f, 0.08, w - 0.08, bottom, head, 0.0);
        b.rect(paint(0x17191b), &f, 0.0, w, head, top, 0.0);
        let lamp = if ahead {
            p.lamp(rtd_procgen::palette::Lamp::PanelWhite)
        } else {
            p.lamp(rtd_procgen::palette::Lamp::PanelRed)
        };
        for u in [0.22, w - 0.5] {
            b.rect(lamp, &f, u, u + 0.28, 0.62, 0.8, 0.012);
        }
        if ahead {
            let text = Text::new(Font::Sans, 0.2, rgb(0xffb52e)).align(Align::Center);
            p.write_within(
                &mut b,
                &f,
                text,
                [w / 2.0, head + 0.12, 0.012],
                w - 0.4,
                "RTD",
            );
        }
    }
    let roof = [
        Vec3::new(-length, -half, top),
        Vec3::new(0.0, -half, top),
        Vec3::new(0.0, half, top),
        Vec3::new(-length, half, top),
    ];
    b.quad(paint(WHITE), roof);
    let floor = roof.map(|v| v.with_z(base));
    b.quad(paint(0x222426), [floor[3], floor[2], floor[1], floor[0]]);
    if !rail && spec.class != VehicleClass::Cutaway {
        let (a, c) = (-length * 0.62, -length * 0.3);
        b.cuboid(
            paint(0xe2e2de),
            Vec3::new(a, -half * 0.7, top),
            Vec3::new(c, half * 0.7, top + 0.18),
        );
    }
    b.finish()
}

/// What the operator sees of the cab: dash, wheel, pillars, and header.
pub fn cab(p: &Palette, spec: &VehicleSpec, eye: Vec3) -> (MeshHandle, MeshHandle, Affine3A) {
    let mut b = Builder::new();
    let half = spec.width / 2.0;
    let dark = Skin::new(p.matte, rgb(0x26282b));
    let gray = Skin::new(p.matte, rgb(0x55595d));
    let floor = spec.floor_height;
    let dash = eye.z - 0.62;
    b.cuboid(
        dark,
        Vec3::new(-0.62, -half + 0.05, floor),
        Vec3::new(-0.04, half - 0.05, dash),
    );
    b.cuboid(
        gray,
        Vec3::new(-0.72, eye.y - 0.42, dash - 0.16),
        Vec3::new(-0.5, eye.y + 0.42, dash + 0.06),
    );
    for y in [-half + 0.02, half - 0.12] {
        b.cuboid(
            dark,
            Vec3::new(-0.12, y, dash),
            Vec3::new(-0.0, y + 0.1, spec.height - 0.1),
        );
    }
    let top = spec.height - 0.5;
    b.cuboid(
        dark,
        Vec3::new(-0.35, -half, top),
        Vec3::new(-0.0, half, spec.height - 0.08),
    );
    b.cuboid(
        gray,
        Vec3::new(-spec.length.min(12.0), -half, floor - 0.05),
        Vec3::new(-0.62, half, floor),
    );
    for s in super::switches::switches(spec, eye) {
        let size = if s.command == crate::input::Command::Terminal {
            Vec3::new(0.02, 0.13, 0.09)
        } else {
            Vec3::splat(0.017)
        };
        b.cuboid(Skin::new(p.matte, rgb(s.color)), s.at - size, s.at + size);
    }
    let fixed = p.uploader().upload_mesh(&b.finish());

    let mut w = Builder::new();
    let rim: Vec<Vec3> = (0..=28)
        .map(|i| {
            let a = i as f32 / 28.0 * std::f32::consts::TAU;
            Vec3::new(0.0, a.cos() * 0.235, a.sin() * 0.235)
        })
        .collect();
    w.pipe(dark, &rim, 0.016, 8);
    for a in [0.0f32, 2.1, 4.2] {
        w.tube(
            gray,
            Vec3::ZERO,
            Vec3::new(0.0, a.sin(), a.cos()) * 0.23,
            0.02,
            0.014,
            6,
            false,
        );
    }
    w.sphere(dark, Vec3::ZERO, 0.055, 10);
    let wheel = p.uploader().upload_mesh(&w.finish());
    // Tilted toward the operator.
    let seat = Affine3A::from_rotation_translation(
        Quat::from_rotation_y(-1.05),
        Vec3::new(eye.x + 0.52, eye.y, eye.z - 0.5),
    );
    (fixed, wheel, seat)
}

/// Colors of cars on the road, most common first.
const PAINTS: [u32; 12] = [
    0xe9e9e6, 0xe9e9e6, 0x1b1c1e, 0x1b1c1e, 0x6d7175, 0x6d7175, 0xa9adb0, 0xa9adb0, 0x24456e,
    0x7c1d1f, 0x34423a, 0xb5a78c,
];

/// Linear color of a car.
pub fn car_paint(v: &Vehicle) -> [f32; 3] {
    let c = match v.kind {
        Kind::SchoolBus => 0xf2a900,
        Kind::Snowplow | Kind::DumpTruck => 0xd9761a,
        Kind::FireEngine => 0xb0161c,
        Kind::Ambulance | Kind::CargoVan | Kind::DeliveryTruck | Kind::GarbageTruck => 0xe9e9e6,
        Kind::OtherBus => 0x2f7f4f,
        _ => PAINTS[v.look as usize % PAINTS.len()],
    };
    [c >> 16, c >> 8, c].map(|c| ((c & 0xff) as f32 / 255.0).powf(2.2))
}

/// One mesh per section of a car, truck, or bicycle, to be tinted.
pub fn traffic(p: &Palette, v: &Vehicle) -> Vec<MeshHandle> {
    let n = v.sections.len();
    v.sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let size = Vec3::new(s.length as f32, s.width as f32, s.height as f32);
            let mesh = match v.kind {
                Kind::Bicycle | Kind::Scooter | Kind::Motorcycle => cycle(p, size),
                Kind::Sedan
                | Kind::Hatchback
                | Kind::Suv
                | Kind::Pickup
                | Kind::Minivan
                | Kind::PoliceCar => car(p, v.kind, size),
                _ => truck(p, size, i == 0, i + 1 == n),
            };
            p.uploader().upload_lods(&[Lod {
                mesh,
                screen_size: 0.004,
            }])
        })
        .collect()
}

fn wheels(b: &mut Builder, p: &Palette, axles: &[f32], half: f32, r: f32) {
    let tire = Skin::new(p.matte, rgb(0x18181a));
    for &x in axles {
        for side in [-1.0f32, 1.0] {
            let outer = Vec3::new(x, side * (half + 0.005), r);
            let inner = Vec3::new(x, side * (half - 0.22), r);
            b.tube(tire, inner, outer, r, r, 14, false);
            b.disc(tire, outer, Vec3::Y * side, r, 14);
            let hub = outer + Vec3::Y * side * 0.006;
            b.disc(p.steel, hub, Vec3::Y * side, r * 0.62, 10);
        }
    }
}

/// Extrudes a side view, given as heights at positions behind the front, and
/// narrows the part above the waist.
fn hull(b: &mut Builder, skin: Skin, top: &[(f32, f32)], base: f32, half: [f32; 2], waist: f32) {
    let y = |z: f32| if z > waist { half[1] } else { half[0] };
    for w in top.windows(2) {
        let ((x0, z0), (x1, z1)) = (w[0], w[1]);
        let p = |x: f32, side: f32, z: f32| Vec3::new(x, side * y(z), z);
        if x0 != x1 {
            b.quad(
                skin,
                [
                    p(x1, -1.0, z1),
                    p(x0, -1.0, z0),
                    p(x0, 1.0, z0),
                    p(x1, 1.0, z1),
                ],
            );
            b.quad(
                skin,
                [
                    p(x1, -1.0, base),
                    p(x0, -1.0, base),
                    p(x0, -1.0, z0),
                    p(x1, -1.0, z1),
                ],
            );
            b.quad(
                skin,
                [
                    p(x0, 1.0, base),
                    p(x1, 1.0, base),
                    p(x1, 1.0, z1),
                    p(x0, 1.0, z0),
                ],
            );
        } else {
            let (lo, hi) = (z0.min(z1), z0.max(z1));
            let q = [
                p(x0, -1.0, lo),
                p(x0, 1.0, lo),
                p(x0, 1.0, hi),
                p(x0, -1.0, hi),
            ];
            b.quad(skin, if z1 > z0 { q } else { [q[1], q[0], q[3], q[2]] });
        }
    }
}

fn car(p: &Palette, kind: Kind, size: Vec3) -> MeshData {
    let mut b = Builder::new();
    let (l, half, h) = (size.x, size.y / 2.0, size.z);
    let paint = Skin::new(p.paint, [255; 4]);
    let glass = Skin::new(p.glass(rtd_procgen::palette::Glass::Dark), [255; 4]);
    let waist = h * 0.58;
    let base = 0.22;
    let nose = waist - 0.16;
    hull(
        &mut b,
        paint,
        &[
            (0.0, base),
            (0.0, nose - 0.12),
            (-0.12, nose),
            (-l * 0.27, waist),
            (-l + 0.1, waist),
            (-l, waist - 0.12),
            (-l, base),
        ],
        base,
        [half, half],
        waist,
    );
    // Windshield, roof, and rear window, from the front.
    let [a, c, d, e] = match kind {
        Kind::Pickup => [0.27, 0.36, 0.55, 0.58],
        Kind::Hatchback | Kind::Suv => [0.27, 0.40, 0.90, 0.98],
        Kind::Minivan => [0.18, 0.34, 0.93, 0.99],
        _ => [0.29, 0.43, 0.70, 0.86],
    };
    let roof = [half - 0.06, half - 0.2];
    let cabin = |x: f32, side: f32, z: f32| {
        let k = ((z - waist) / (h - waist)).clamp(0.0, 1.0);
        Vec3::new(-l * x, side * (roof[0] + (roof[1] - roof[0]) * k), z)
    };
    let quad = |b: &mut Builder, s: Skin, q: [(f32, f32, f32); 4]| {
        b.quad(s, q.map(|(x, y, z)| cabin(x, y, z)));
    };
    quad(
        &mut b,
        glass,
        [(a, -1.0, waist), (a, 1.0, waist), (c, 1.0, h), (c, -1.0, h)],
    );
    quad(
        &mut b,
        glass,
        [(e, 1.0, waist), (e, -1.0, waist), (d, -1.0, h), (d, 1.0, h)],
    );
    quad(
        &mut b,
        glass,
        [
            (e, -1.0, waist),
            (a, -1.0, waist),
            (c, -1.0, h),
            (d, -1.0, h),
        ],
    );
    quad(
        &mut b,
        glass,
        [(a, 1.0, waist), (e, 1.0, waist), (d, 1.0, h), (c, 1.0, h)],
    );
    quad(
        &mut b,
        paint,
        [(d, -1.0, h), (c, -1.0, h), (c, 1.0, h), (d, 1.0, h)],
    );
    wheels(&mut b, p, &[-l * 0.19, -l * 0.79], half, 0.34);
    b.finish()
}

fn truck(p: &Palette, size: Vec3, front: bool, rear: bool) -> MeshData {
    let mut b = Builder::new();
    let (l, half, h) = (size.x, size.y / 2.0, size.z);
    let paint = Skin::new(p.paint, [255; 4]);
    let glass = Skin::new(p.glass(rtd_procgen::palette::Glass::Dark), [255; 4]);
    let base = 0.45;
    b.cuboid(paint, Vec3::new(-l, -half, base), Vec3::new(0.0, half, h));
    if front {
        let f = Frame::wall(Vec3::new(0.0, -half, 0.0), Vec3::new(0.0, half, 0.0));
        b.rect(glass, &f, 0.12, half * 2.0 - 0.12, h * 0.5, h * 0.78, 0.01);
    }
    let r = 0.46;
    let mut axles = Vec::new();
    if front {
        axles.push(-0.9f32.max(l * 0.12));
    }
    if rear {
        axles.push(-l * 0.8);
    }
    wheels(&mut b, p, &axles, half, r);
    b.finish()
}

fn cycle(p: &Palette, size: Vec3) -> MeshData {
    let mut b = Builder::new();
    let l = size.x;
    let paint = Skin::new(p.paint, [255; 4]);
    let dark = Skin::new(p.matte, rgb(0x202224));
    let skin = Skin::new(p.matte, rgb(0xa9805f));
    let r = 0.33;
    let (front, back) = (Vec3::new(-r, 0.0, r), Vec3::new(-l + r, 0.0, r));
    for c in [front, back] {
        for side in [-1.0f32, 1.0] {
            b.disc(dark, c + Vec3::Y * side * 0.015, Vec3::Y * side, r, 14);
        }
    }
    let saddle = Vec3::new(-l * 0.62, 0.0, 0.92);
    let bars = Vec3::new(-l * 0.28, 0.0, 1.0);
    let crank = Vec3::new(-l * 0.5, 0.0, 0.32);
    for (a, c) in [
        (back, saddle),
        (saddle, crank),
        (crank, bars),
        (bars, front),
        (back, crank),
    ] {
        b.tube(paint, a, c, 0.02, 0.02, 6, false);
    }
    let hip = saddle + Vec3::Z * 0.08;
    let neck = Vec3::new(-l * 0.42, 0.0, 1.45);
    b.tube(paint, hip, neck, 0.15, 0.17, 8, true);
    b.sphere(skin, neck + Vec3::new(0.05, 0.0, 0.22), 0.11, 10);
    for side in [-0.09f32, 0.09] {
        let y = Vec3::Y * side;
        b.tube(
            dark,
            hip + y,
            crank + y + Vec3::new(0.12, 0.0, 0.25),
            0.07,
            0.05,
            6,
            true,
        );
        b.tube(paint, neck + y * 1.6, bars + y * 2.0, 0.045, 0.035, 6, true);
    }
    b.finish()
}
