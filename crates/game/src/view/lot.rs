//! What stands in the training lot, or beside a practice track: cones, posts,
//! paint, and a bus stop.

use glam::{DVec2, DVec3, Quat, Vec3};
use rtd_procgen::kit::{Builder, Frame, Skin, rgb};
use rtd_procgen::palette::{Align, Font, Lamp, Palette, Text};
use rtd_render::{Instance, InstanceId, MeshHandle, Scene, Transform};
use rtd_traffic::PropKind;

use super::props;
use crate::sim::Sim;
use crate::training::lot::{self, Ground, Piece};

/// Paint lies this far above the ground.
const PAINT: f64 = 0.025;
const STRIPE: f32 = 0.12;

struct Meshes {
    cone: MeshHandle,
    post: MeshHandle,
    arrow: MeshHandle,
    /// One meter of a line.
    line: MeshHandle,
    curb: MeshHandle,
    sign: MeshHandle,
}

#[derive(Default)]
pub struct Lot {
    meshes: Option<Meshes>,
    shown: Option<(Vec<Piece>, Ground)>,
    placed: Vec<InstanceId>,
}

impl Lot {
    /// Draws the pieces, and the practice curb with them.  Without pieces to
    /// draw, `stage` is `None`.
    pub fn update(
        &mut self,
        scene: &mut Scene,
        p: &Palette,
        sim: &Sim,
        stage: Option<(&[Piece], Ground)>,
    ) {
        // The height of the ground is unknown while the ground loads.
        let Some((stage, ground)) = stage.filter(|_| sim.settled()) else {
            self.clear(scene);
            return;
        };
        let same = |s: &(Vec<Piece>, Ground)| s.0 == stage && s.1 == ground;
        if self.shown.as_ref().is_some_and(same) {
            return;
        }
        self.clear(scene);
        let label = std::mem::replace(&mut scene.label, "training lot");
        let m = self.meshes.get_or_insert_with(|| meshes(p));
        self.shown = Some((stage.to_vec(), ground));
        let on_line = matches!(ground, Ground::Track(_));
        let turn = |at: DVec2, heading: f64| {
            Quat::from_rotation_z((ground.place(sim, at).1 + heading) as f32)
        };
        let ground = |at: DVec2| ground.place(sim, at).0;
        // Lies on the slope between two points.
        let along = |a: DVec2, b: DVec2| {
            let (a, b) = (ground(a), ground(b));
            let d = (b - a).as_vec3();
            let side = Vec3::Z.cross(d).normalize_or(Vec3::Y);
            let ahead = d.normalize_or(Vec3::X);
            let q = Quat::from_mat3(&glam::Mat3::from_cols(ahead, side, ahead.cross(side)));
            (a + DVec3::Z * PAINT, q, d.length())
        };
        for piece in stage {
            let (mesh, transform) = match *piece {
                Piece::Cone { at, fallen: None } => {
                    (m.cone, Transform::new(ground(at), turn(at, 0.0)))
                }
                Piece::Cone {
                    at,
                    fallen: Some(away),
                } => {
                    // Lies on the edge of the foot, a step away from the bus.
                    let out = DVec2::from_angle(away) * 0.5;
                    let tip = Quat::from_rotation_y(1.4);
                    let foot = ground(at + out) + DVec3::Z * 0.18;
                    (m.cone, Transform::new(foot, turn(at, away) * tip))
                }
                Piece::Post(at) => (m.post, Transform::new(ground(at), turn(at, 0.0))),
                Piece::Arrow(at, heading) => {
                    let half = DVec2::from_angle(heading);
                    let (a, q, _) = along(at - half, at + half);
                    (m.arrow, Transform::new(a, q))
                }
                Piece::Line(a, b) => {
                    // Follows the ground in pieces.
                    let n = ((b - a).length() / 10.0).ceil().max(1.0) as usize;
                    for i in 0..n {
                        let at = |k: usize| a.lerp(b, k as f64 / n as f64);
                        let (from, q, length) = along(at(i), at(i + 1));
                        let mut t = Transform::new(from, q);
                        t.scale = Vec3::new(length, 1.0, 1.0);
                        self.placed.push(scene.add(Instance::new(m.line, t)));
                    }
                    continue;
                }
            };
            self.placed.push(scene.add(Instance::new(mesh, transform)));
        }
        if on_line {
            scene.label = label;
            return;
        }
        let [from, to] = lot::CURB_ENDS;
        let n = ((to - from) / 5.0).round().max(1.0);
        for i in 0..n as usize {
            let u = |k: f64| from + (to - from) * k / n;
            let (a, b) = (u(i as f64), u(i as f64 + 1.0));
            let v = lot::CURB_FACE;
            let (mut at, q, length) = along(DVec2::new(a, v), DVec2::new(b, v));
            at.z -= PAINT;
            let mut t = Transform::new(at, q);
            t.scale = Vec3::new(length, 1.0, 1.0);
            self.placed.push(scene.add(Instance::new(m.curb, t)));
        }
        let foot = ground(lot::SIGN) + DVec3::Z * 0.15;
        self.placed.push(scene.add(Instance::new(
            m.sign,
            Transform::new(foot, turn(lot::SIGN, 0.0)),
        )));
        scene.label = label;
    }

    pub fn clear(&mut self, scene: &mut Scene) {
        for id in self.placed.drain(..) {
            scene.remove(id);
        }
        self.shown = None;
    }
}

fn meshes(p: &Palette) -> Meshes {
    let load = |b: Builder| p.uploader().upload_mesh(&b.finish());
    let concrete = Skin::new(p.matte, rgb(0xb9b5ab));
    let edge = Skin::new(p.matte, rgb(0xe3c33a));
    let paint = Skin::new(p.sheeting, rgb(0xf4f2ea));
    let yellow = Skin::new(p.sheeting, rgb(0xffc61a));

    let mut post = Builder::new();
    let green = Skin::new(p.sheeting, rgb(0x1f9d55));
    let black = Skin::new(p.matte, rgb(0x1a1a1c));
    post.cuboid(black, Vec3::new(-0.2, -0.2, 0.0), Vec3::new(0.2, 0.2, 0.06));
    post.tube(green, Vec3::Z * 0.06, Vec3::Z * 2.3, 0.06, 0.06, 14, true);
    for z in [1.0f32, 1.5, 2.0] {
        let (a, b) = (Vec3::Z * z, Vec3::Z * (z + 0.12));
        post.tube(paint, a, b, 0.063, 0.063, 14, false);
    }
    post.sphere(p.lamp(Lamp::PanelGreen), Vec3::Z * 2.42, 0.13, 14);

    let mut arrow = Builder::new();
    let flat = |x: f32, y: f32| Vec3::new(x, y, 0.0);
    arrow.quad(
        yellow,
        [
            flat(0.0, -0.16),
            flat(1.3, -0.16),
            flat(1.3, 0.16),
            flat(0.0, 0.16),
        ],
    );
    arrow.tri(yellow, [flat(1.3, -0.5), flat(2.3, 0.0), flat(1.3, 0.5)]);

    let mut line = Builder::new();
    line.quad(
        paint,
        [
            flat(0.0, -STRIPE / 2.0),
            flat(1.0, -STRIPE / 2.0),
            flat(1.0, STRIPE / 2.0),
            flat(0.0, STRIPE / 2.0),
        ],
    );

    let mut curb = Builder::new();
    let wide = lot::CURB_WIDTH as f32;
    curb.cuboid(
        concrete,
        Vec3::new(0.0, -wide, -0.3),
        Vec3::new(1.0, 0.0, 0.15),
    );
    curb.cuboid(
        edge,
        Vec3::new(0.0, -0.15, 0.0),
        Vec3::new(1.0, 0.004, 0.154),
    );

    let mut sign = Builder::new();
    let steel = Skin::new(p.matte, rgb(0x9aa0a4));
    sign.tube(steel, Vec3::ZERO, Vec3::Z * 2.95, 0.03, 0.03, 10, true);
    let maroon = p.sheeted(rgb(0x9a1b33));
    let white = rgb(0xffffff);
    for facing in [std::f32::consts::PI, 0.0] {
        let f = Frame::facing(Vec3::Z * 2.25, facing).moved(0.0, 0.0, 0.035);
        // The plate hangs toward the bus, from either side.
        let way = if facing > 1.0 { -1.0 } else { 1.0 };
        let (a, b) = (0.02f32, 0.52f32);
        let (u0, u1) = if way < 0.0 { (-b, -a) } else { (a, b) };
        sign.rect(maroon, &f, u0, u1, 0.0, 0.62, 0.0);
        let middle = way * (a + b) / 2.0;
        for (text, v) in [("BUS", 0.36), ("STOP", 0.2)] {
            let style = Text::new(Font::Highway, 0.12, white).align(Align::Center);
            p.write(&mut sign, &f, style, [middle, v, 0.004], text);
        }
        let style = Text::new(Font::Highway, 0.05, white).align(Align::Center);
        p.write(&mut sign, &f, style, [middle, 0.08, 0.004], "PRACTICE");
    }

    Meshes {
        cone: props::meshes(p, PropKind::Cone)[0].0,
        post: load(post),
        arrow: load(arrow),
        line: load(line),
        curb: load(curb),
        sign: load(sign),
    }
}
