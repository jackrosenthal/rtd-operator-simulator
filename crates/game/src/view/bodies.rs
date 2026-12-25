//! Plain vehicles and people, built from specifications.

use glam::{Affine3A, Quat, Vec3};
use rtd_core::vehicle::{VehicleClass, VehicleSpec};
use rtd_procgen::kit::{Builder, Frame, Skin, rgb};
use rtd_procgen::palette::{Align, Font, Palette, Text};
use rtd_render::{Lod, MeshData, MeshHandle};
use rtd_traffic::{Activity, Kind, Vehicle};
use rtd_vehicles::road;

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

/// The models' name for a kind of vehicle, or `None` for RTD's.
pub fn on_road(kind: Kind) -> Option<road::Kind> {
    use road::Kind as Road;
    Some(match kind {
        Kind::Sedan => Road::Sedan,
        Kind::Hatchback => Road::Hatchback,
        Kind::Suv => Road::Suv,
        Kind::Pickup => Road::Pickup,
        Kind::Minivan => Road::Minivan,
        Kind::CargoVan => Road::CargoVan,
        Kind::DeliveryTruck => Road::DeliveryTruck,
        Kind::GarbageTruck => Road::GarbageTruck,
        Kind::DumpTruck => Road::DumpTruck,
        Kind::Semi => Road::Semi,
        Kind::SchoolBus => Road::SchoolBus,
        Kind::Motorcycle => Road::Motorcycle,
        Kind::Scooter => Road::Scooter,
        Kind::Bicycle => Road::Bicycle,
        Kind::PoliceCar => Road::PoliceCar,
        Kind::FireEngine => Road::FireEngine,
        Kind::Ambulance => Road::Ambulance,
        Kind::Snowplow => Road::Snowplow,
        Kind::OtherBus => Road::Shuttle,
        Kind::Bus | Kind::Train => return None,
    })
}

/// Model of a vehicle on the road, or `None` for RTD's.
pub fn model(v: &Vehicle, cold: bool) -> Option<usize> {
    let kind = on_road(v.kind)?;
    Some(if v.activity == Activity::Parked {
        road::pick_parked(Some(kind), v.look)
    } else {
        road::pick(kind, v.look, cold)
    })
}
