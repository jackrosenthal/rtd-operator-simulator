//! Cones, signs, and flares around closed lanes, sized after the MUTCD.

use glam::{Quat, Vec3};
use rtd_procgen::kit::{Builder, Frame, Skin, rgb};
use rtd_procgen::palette::{Align, Font, Ink, Lamp, Palette, Text};
use rtd_render::{Instance, InstanceId, Lod, MeshHandle, Scene, Transform, Uploader};
use rtd_traffic::{Prop, PropKind};
use rustc_hash::FxHashMap;

const ORANGE: u32 = 0xff6a13;
/// An arrow board flashes this many times a second.
const FLASH: f64 = 0.6;

#[derive(Default)]
pub struct Props {
    /// The parts of each kind, and whether they flash.
    meshes: FxHashMap<PropKind, Vec<(MeshHandle, bool)>>,
    placed: Vec<(Prop, Vec<(InstanceId, bool)>)>,
}

impl Props {
    pub fn update(&mut self, scene: &mut Scene, p: &Palette, props: &[Prop], time: f64) {
        let same = |a: &Prop, b: &Prop| a.kind == b.kind && a.position == b.position;
        let moved = self.placed.len() != props.len()
            || self.placed.iter().zip(props).any(|(a, b)| !same(&a.0, b));
        if moved {
            self.clear(scene);
            for prop in props {
                let meshes = self
                    .meshes
                    .entry(prop.kind)
                    .or_insert_with(|| meshes(p, prop.kind));
                let turn = Quat::from_rotation_z(prop.heading as f32);
                let at = Transform::new(prop.position, turn);
                let ids = meshes
                    .iter()
                    .map(|&(m, flashes)| (scene.add(Instance::new(m, at)), flashes));
                self.placed.push((*prop, ids.collect()));
            }
        }
        let on = (time * FLASH).fract() < 0.5;
        for (id, flashes) in self.placed.iter().flat_map(|p| &p.1) {
            if *flashes {
                scene.instance_mut(*id).visible = on;
            }
        }
    }

    /// Frees the meshes too.
    pub fn dispose(mut self, scene: &mut Scene, up: &Uploader) {
        self.clear(scene);
        for (mesh, _) in self.meshes.into_values().flatten() {
            up.free_mesh(mesh);
        }
    }

    pub fn clear(&mut self, scene: &mut Scene) {
        for (id, _) in self.placed.drain(..).flat_map(|p| p.1) {
            scene.remove(id);
        }
    }
}

pub fn meshes(p: &Palette, kind: PropKind) -> Vec<(MeshHandle, bool)> {
    let mut b = Builder::new();
    let mut lit = Builder::new();
    let orange = Skin::new(p.matte, rgb(ORANGE));
    let bright = Skin::new(p.sheeting, rgb(ORANGE));
    let white = Skin::new(p.sheeting, rgb(0xf2f2ee));
    let black = Skin::new(p.matte, rgb(0x1a1a1c));
    let gray = Skin::new(p.matte, rgb(0x8c9094));
    let foot = |b: &mut Builder, half: f32, high: f32| {
        b.cuboid(
            black,
            Vec3::new(-half, -half, 0.0),
            Vec3::new(half, half, high),
        );
    };
    match kind {
        PropKind::Cone => {
            foot(&mut b, 0.18, 0.04);
            let r = |z: f32| 0.135 - 0.105 * (z - 0.04) / 0.67;
            for (skin, lo, hi) in [
                (orange, 0.04, 0.35),
                (white, 0.35, 0.45),
                (orange, 0.45, 0.5),
                (white, 0.5, 0.65),
                (orange, 0.65, 0.71),
            ] {
                b.tube(skin, Vec3::Z * lo, Vec3::Z * hi, r(lo), r(hi), 14, hi > 0.7);
            }
        }
        PropKind::Barrel => {
            foot(&mut b, 0.3, 0.06);
            for i in 0..6 {
                let (lo, hi) = (0.06 + 0.15 * i as f32, 0.21 + 0.15 * i as f32);
                let skin = if i % 2 == 0 { bright } else { white };
                let r = 0.29 - 0.008 * i as f32;
                b.tube(skin, Vec3::Z * lo, Vec3::Z * hi, r, r, 18, i == 5);
            }
            b.cuboid(
                orange,
                Vec3::new(-0.03, -0.12, 0.96),
                Vec3::new(0.03, 0.12, 1.04),
            );
        }
        PropKind::ArrowLeft | PropKind::ArrowRight => {
            b.cuboid(
                bright,
                Vec3::new(-1.1, -0.65, 0.45),
                Vec3::new(0.9, 0.65, 0.7),
            );
            b.cuboid(bright, Vec3::new(-0.7, -0.4, 0.7), Vec3::new(0.3, 0.4, 1.1));
            for y in [-0.75f32, 0.75] {
                let (a, c) = (
                    Vec3::new(-0.1, y - 0.1, 0.33),
                    Vec3::new(-0.1, y + 0.1, 0.33),
                );
                b.tube(black, a, c, 0.33, 0.33, 16, true);
            }
            for y in [-0.5f32, 0.5] {
                let post = Vec3::new(0.0, y, 0.7);
                b.tube(gray, post, post.with_z(2.1), 0.04, 0.04, 8, false);
            }
            b.cuboid(
                black,
                Vec3::new(0.0, -1.22, 2.05),
                Vec3::new(0.08, 1.22, 3.27),
            );
            // The board faces +x, so the left of whoever reads the board is -y.
            let side = if kind == PropKind::ArrowLeft {
                -1.0
            } else {
                1.0
            };
            let shaft = (0..6).map(|i| (-0.95 + 0.32 * i as f32, 0.0));
            let head = (1..4).flat_map(|i| {
                let d = 0.16 * i as f32;
                [(0.97 - d, d), (0.97 - d, -d)]
            });
            for (along, up) in shaft.chain([(0.97, 0.0)]).chain(head) {
                let c = Vec3::new(0.085, side * along, 2.66 + up);
                lit.disc(p.lamp(Lamp::SignalYellow), c, Vec3::X, 0.06, 12);
            }
        }
        PropKind::RoadWorkSign => {
            let (low, half) = (0.45, 0.862);
            let middle = low + half;
            for y in [-0.5f32, 0.5] {
                let top = Vec3::new(-0.02, 0.0, low + 0.25);
                b.tube(gray, Vec3::new(-0.5, y, 0.0), top, 0.018, 0.018, 6, false);
                b.tube(gray, Vec3::new(0.4, y, 0.0), top, 0.018, 0.018, 6, false);
            }
            let diamond = |x: f32, r: f32| {
                [
                    Vec3::new(x, 0.0, middle - r),
                    Vec3::new(x, r, middle),
                    Vec3::new(x, 0.0, middle + r),
                    Vec3::new(x, -r, middle),
                ]
            };
            b.quad(black, diamond(0.0, half - 0.02));
            b.quad(bright, diamond(0.002, half - 0.045));
            let mut back = diamond(-0.002, half);
            back.reverse();
            b.quad(gray, back);
            b.quad(bright, diamond(-0.001, half));
            let f = Frame::facing(Vec3::ZERO, 0.0);
            for (line, up) in [("ROAD", 0.2), ("WORK", -0.07), ("AHEAD", -0.34)] {
                let text = Text {
                    ink: Ink::Paint,
                    ..Text::new(Font::Highway, 0.18, rgb(0x101012)).align(Align::Center)
                };
                p.write(&mut b, &f, text, [0.0, middle + up, 0.006], line);
            }
        }
        PropKind::Flare => {
            let (a, c) = (Vec3::new(-0.12, 0.0, 0.015), Vec3::new(0.1, 0.0, 0.03));
            let red = Skin::new(p.matte, rgb(0xa8201c));
            b.tube(red, a, c, 0.012, 0.012, 8, true);
            lit.sphere(p.lamp(Lamp::SignalRed), c + Vec3::X * 0.03, 0.035, 8);
        }
        PropKind::Reflector => {
            // A federal warning triangle: sides of 20 inches, with an orange
            // band inside a red one.
            let red = Skin::new(p.sheeting, rgb(0xd0201c));
            let middle = Vec3::Z * 0.22;
            let corners = |r: f32, x: f32| {
                [90.0f32, 210.0, 330.0].map(|a| {
                    let (sin, cos) = a.to_radians().sin_cos();
                    middle + Vec3::new(x, cos * r, sin * r)
                })
            };
            for (skin, outer, inner) in [(red, 0.293, 0.22), (bright, 0.22, 0.15)] {
                for x in [0.004f32, -0.004] {
                    let (a, c) = (corners(outer, x), corners(inner, x));
                    for i in 0..3 {
                        let j = (i + 1) % 3;
                        let mut face = [a[i], a[j], c[j], c[i]];
                        if x < 0.0 {
                            face.reverse();
                        }
                        b.quad(skin, face);
                    }
                }
            }
            for turn in [0.6f32, -0.6] {
                let along = Vec3::new(turn.sin(), turn.cos(), 0.0) * 0.27;
                let up = Vec3::Z * 0.02;
                b.tube(black, up - along, up + along, 0.012, 0.012, 6, true);
            }
        }
    }
    let up = p.uploader();
    let load = |b: Builder| {
        up.upload_lods(&[Lod {
            mesh: b.finish(),
            screen_size: 0.002,
        }])
    };
    let mut out = vec![(load(b), false)];
    match kind {
        PropKind::ArrowLeft | PropKind::ArrowRight => out.push((load(lit), true)),
        PropKind::Flare => out.push((load(lit), false)),
        _ => {}
    }
    out
}
