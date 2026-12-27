//! Parts that every bus carries.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::{Axle, Door, DoorKind, VehicleClass, VehicleSpec};
use rtd_render::{Pattern, kelvin};

use super::Detail;
use crate::animate::{Input, Key, Path};
use crate::build::{Builder, fillet, rim};
use crate::model::{Beam, Level, Mirror, Screen, VehicleModel, WiperSpec};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Flat, Patch, Shell};
use crate::region::{Region, rounded_rect};
use crate::skin::{Chart, Skin};

/// Node of everything behind an articulation joint.
pub const REAR: &str = "section.rear";

/// Nodes `hub.N.left` and `hub.N.right` steer and follow the suspension, and
/// a child `wheel.N.*` of each spins about y.
pub fn wheels(m: &mut VehicleModel, spec: &VehicleSpec, detail: Detail) {
    let rims = if spec.class == VehicleClass::Cutaway {
        Rims::Steel
    } else {
        Rims::Aluminum
    };
    for (i, a) in spec.axles.iter().enumerate() {
        for (name, side) in [("left", 1.0f32), ("right", -1.0)] {
            let wide = if rims == Rims::Steel { 0.235 } else { 0.285 };
            // `track` runs between the centers of dual pairs.
            let y = if a.dual {
                a.track * 0.5 + (wide + 0.045) * 0.5
            } else {
                a.track * 0.5
            };
            let y = y.min(spec.width * 0.5 - wide * 0.5 - 0.02);
            let parent = spec
                .articulation
                .filter(|&joint| a.offset > joint)
                .and_then(|_| m.find(REAR));
            let hub = m.node(
                &format!("hub.{i}.{name}"),
                parent,
                shift(-a.offset, side * y, a.wheel_radius),
            );
            let node = m.node(&format!("wheel.{i}.{name}"), Some(hub), Affine3A::IDENTITY);
            m.drive(hub, Input::Suspension(i), Path::Slide(Vec3::Z));
            if a.steered {
                m.drive(
                    hub,
                    Input::Steer,
                    Path::Turn {
                        axis: Vec3::Z,
                        gain: 1.0,
                    },
                );
            }
            m.drive(
                node,
                Input::Wheel(i),
                Path::Turn {
                    axis: Vec3::Y,
                    gain: 1.0,
                },
            );
            for &level in detail.levels() {
                m.mesh(node, level, |b| {
                    let xf = if side < 0.0 {
                        turn_z(PI)
                    } else {
                        Affine3A::IDENTITY
                    };
                    b.within(xf, |b| wheel(b, a.wheel_radius, a.dual, rims));
                });
            }
        }
    }
}

/// Adds a lamp node.  `f` runs with the lamp's material selected.  Lamps with
/// the suffix `.rear` belong to the section behind the joint.
pub fn lamp(
    m: &mut VehicleModel,
    detail: Detail,
    name: &str,
    mat: Mat,
    color: u32,
    f: impl Fn(&mut Builder),
) -> usize {
    let parent = name.ends_with(".rear").then(|| m.find(REAR)).flatten();
    let node = m.node(name, parent.or(Some(0)), Affine3A::IDENTITY);
    for &level in detail.levels() {
        if level == Level::Far {
            continue;
        }
        m.mesh(node, level, |b| {
            b.set(mat, color);
            f(b);
        });
    }
    node
}

pub fn headlight(
    node: usize,
    name: &str,
    position: Vec3,
    down: f32,
    toe: f32,
    intensity: f32,
) -> Beam {
    // The pattern of a low beam includes the dip.
    let low = name == "lamp.low_beam";
    Beam {
        lamp: name.into(),
        node,
        position,
        direction: Some(v3(1.0, toe, if low { 0.0 } else { down }).normalize()),
        color: kelvin(4300.0),
        intensity,
        range: 90.0,
        cone: [0.10, 0.42],
        floor: 0.0,
        shadows: false,
        pattern: if low {
            Pattern::LowBeam
        } else {
            Pattern::HighBeam
        },
    }
}

/// Display facing `normal`, with UVs over 0..1.
#[allow(clippy::too_many_arguments)]
pub fn screen(
    m: &mut VehicleModel,
    detail: Detail,
    name: &str,
    center: Vec3,
    normal: Vec3,
    size: Vec2,
    pixels: [u32; 2],
    led: bool,
) -> usize {
    let node = m.node(name, Some(0), aim(center, normal));
    screen_mesh(m, detail, node, name, size, pixels, led);
    node
}

/// Turns `node` into a display in the plane of its y and z axes.
pub fn screen_mesh(
    m: &mut VehicleModel,
    detail: Detail,
    node: usize,
    name: &str,
    size: Vec2,
    pixels: [u32; 2],
    led: bool,
) {
    for &level in detail.levels() {
        if level == Level::Far || (!led && level > Level::Cab) {
            continue;
        }
        m.mesh(node, level, |b| {
            b.set(Mat::Slot, 0xffffff);
            let h = size * 0.5;
            b.picture(
                [
                    v3(0.0, -h.x, -h.y),
                    v3(0.0, h.x, -h.y),
                    v3(0.0, h.x, h.y),
                    v3(0.0, -h.x, h.y),
                ],
                [Vec2::ZERO, Vec2::ONE],
            );
        });
    }
    if !m.screens.iter().any(|s| s.name == name) {
        m.screens.push(Screen {
            name: name.into(),
            node,
            pixels,
            size,
            led,
            also: Vec::new(),
        });
    }
}

/// Motion of a door leaf hinged at the origin.  `along` is the direction of
/// the leaf from the hinge along x, and `width` the length.
pub fn leaf_path(kind: DoorKind, along: f32, width: f32) -> Path {
    let key = |at: f32, x: f32, y: f32, turn: f32| Key {
        at,
        shift: v3(x, y, 0.0),
        turn: Quat::from_rotation_z(turn),
    };
    let quarter = 1.52 * along;
    Path::Keys(match kind {
        // The hinge arm carries the leaf outward while the leaf turns in, so
        // the open leaf stands across the wall.
        DoorKind::SwingIn | DoorKind::Folding => vec![
            key(0.0, 0.0, 0.0, 0.0),
            key(0.5, 0.02 * along, -0.10, quarter * 0.45),
            key(1.0, 0.03 * along, -0.13, quarter),
        ],
        DoorKind::SwingOut => vec![key(0.0, 0.0, 0.0, 0.0), key(1.0, 0.0, 0.0, -quarter)],
        DoorKind::Plug => vec![
            key(0.0, 0.0, 0.0, 0.0),
            key(0.22, -0.01 * along, -0.085, 0.0),
            key(1.0, -width * 0.97 * along, -0.085, 0.0),
        ],
        DoorKind::Slide => vec![
            key(0.0, 0.0, 0.0, 0.0),
            key(1.0, -width * 0.97 * along, 0.0, 0.0),
        ],
    })
}

/// Ramp stowed upside down on the floor: hinged at the sill, at the origin,
/// and extending inward, toward +y.  Turned half around x, the plate reaches
/// the curb.
pub fn ramp(b: &mut Builder, width: f32, length: f32) {
    let h = width * 0.5;
    b.set(Mat::Floor, 0x54585c);
    let f = Flat::new(v3(0.0, 0.0, 0.004), v3(1.0, 0.0, 0.0), Vec3::Y);
    b.sheet(
        &f,
        &Region::rect(v2(-h, 0.0), v2(h, length)),
        0.0,
        rim(0.002, 0.012),
    );
    // Yellow edges, and the traction side, show when deployed.
    b.within(Affine3A::from_quat(Quat::from_rotation_y(PI)), |b| {
        let f = Flat::new(v3(0.0, 0.0, 0.010), v3(1.0, 0.0, 0.0), Vec3::Y);
        b.set(Mat::Matte, 0x2b2c2d);
        b.sheet(
            &f,
            &Region::rect(v2(-h, 0.0), v2(h, length)),
            0.0,
            rim(0.0, 0.0),
        );
        b.set(Mat::Matte, 0xe6b422);
        for x in [-h + 0.02, h - 0.02] {
            b.block(v3(x - 0.02, 0.0, 0.008), v3(x + 0.02, length, 0.035), 0.004);
        }
        b.block(v3(-h, length - 0.05, 0.010), v3(h, length, 0.013), 0.0);
    });
}

pub fn inset(q: Vec2, r: [Vec2; 2], d: f32) -> Vec2 {
    let c = (r[0] + r[1]) * 0.5;
    let h = (r[1] - r[0]) * 0.5;
    c + (q - c) * (h - Vec2::splat(d)) / h
}

/// Raised rubber strip around an opening, `width` wide, ending below the
/// surface.  `path` runs counterclockwise around the opening.
pub fn gasket(b: &mut Builder, p: &dyn Patch, path: &[Vec2], width: f32, proud: f32) {
    let hole: Vec<Vec2> = path.iter().rev().copied().collect();
    let w = width;
    let q = [
        v2(-0.012, 0.0),
        v2(-0.010, proud * 0.8),
        v2(-0.002, proud),
        v2(w * 0.6, proud),
        v2(w * 0.92, proud * 0.4),
        v2(w, -0.012),
    ];
    if b.detail > 0.6 {
        b.bead(p, &hole, true, &q);
    } else {
        b.bead(p, &hole, true, &[q[0], q[2], q[3], q[5]]);
    }
}

/// Windshield, with UVs that span the glass and run to the riders' right.
#[derive(Clone, Copy, Debug)]
pub struct Glazing {
    pub glass: [Vec2; 2],
    /// Of the bottom right, bottom left, top left, and top right corners.
    pub radii: [f32; 4],
    pub gasket: f32,
    /// Rubber strip down the middle.
    pub divided: bool,
    pub shade: f32,
}

impl Glazing {
    pub fn build(&self, b: &mut Builder, front: &dyn Patch) {
        let [lo, hi] = self.glass;
        let edge = rounded_rect(lo, hi, self.radii, b.segs(8, 2));
        if b.detail > 0.2 {
            b.set(Mat::Rubber, RUBBER);
            gasket(b, front, &edge, self.gasket, 0.012);
            if self.divided {
                b.sheet(
                    front,
                    &Region::rect(v2(-0.014, lo.y + 0.03), v2(0.014, hi.y - 0.03)),
                    0.004,
                    rim(0.004, 0.014),
                );
            }
        }
        if b.detail < 0.2 {
            // The far level has no interior to see.
            b.set(Mat::Satin, 0x1d2226);
            b.sheet(front, &Region::polygon(edge), 0.0, rim(0.0, 0.0));
            return;
        }
        let inner = self.gasket * 0.78;
        let glass = Region::polygon(edge.iter().map(|q| inset(*q, self.glass, inner)));
        let shade = Region::rect(v2(-2.0, hi.y - self.shade), v2(2.0, 4.0));
        for (mat, r) in [
            (Mat::Windshield, glass.minus(&shade)),
            (Mat::ShadeBand, glass.intersect(&shade)),
        ] {
            b.set(mat, 0xffffff);
            let start = b.mesh.positions.len();
            b.sheet(front, &r, -0.006, rim(0.0, 0.0));
            for k in start..b.mesh.positions.len() {
                let uv = &mut b.mesh.uvs[k];
                if mat == Mat::ShadeBand {
                    // The tint fades out toward the clear glass.
                    let up = (uv.y - (hi.y - self.shade)) / self.shade;
                    b.mesh.colors[k][3] = (up.clamp(0.0, 1.0) * 255.0) as u8;
                }
                *uv = v2(hi.x - uv.x, uv.y - lo.y) / (hi - lo);
            }
        }
    }

    pub fn size(&self) -> Vec2 {
        self.glass[1] - self.glass[0]
    }
}

/// Axle tubes, differentials, and air springs.
pub fn axles(b: &mut Builder, axles: &[Axle]) {
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Matte, 0x1a1a1b);
    for a in axles {
        let r = a.wheel_radius;
        let y = a.track * 0.5 - 0.1;
        if a.driven {
            b.cylinder(v3(-a.offset, -y, r), v3(-a.offset, y, r), 0.09, 10);
        } else {
            // Dropped between the wheels, below a low floor.
            let c = |y: f32, z: f32| v3(-a.offset, y, z);
            let low = r - 0.26;
            b.tube(
                &fillet(
                    &[
                        c(-y, r),
                        c(-0.70, r),
                        c(-0.66, low),
                        c(0.66, low),
                        c(0.70, r),
                        c(y, r),
                    ],
                    0.03,
                    2,
                ),
                0.05,
                10,
            );
        }
        if a.driven {
            b.lathe(
                v3(-a.offset, -0.15, r),
                Vec3::Y,
                &[(0.09, 0.0), (0.22, 0.08), (0.22, 0.24), (0.09, 0.32)],
                16,
            );
        }
        for y in [-0.75, 0.75] {
            b.lathe(
                v3(-a.offset - 0.28, y, r - 0.05),
                Vec3::Z,
                &[
                    (0.11, 0.0),
                    (0.13, 0.05),
                    (0.13, 0.12),
                    (0.11, 0.17),
                    (0.08, 0.19),
                ],
                14,
            );
        }
    }
}

/// Pair of door leaves `door.N.a`, hinged at the front edge, and `door.N.b`.
/// `parent` is the section's node, and `offset` the section's front.
#[allow(clippy::too_many_arguments)]
pub fn door_pair(
    m: &mut VehicleModel,
    detail: Detail,
    parent: usize,
    offset: f32,
    shell: &Shell,
    index: usize,
    door: &Door,
    leaf: Leaf,
    sill: f32,
) {
    let half = door.width * 0.5;
    let leaf = Leaf {
        width: half - 0.004,
        ..leaf
    };
    let right = door.right_side;
    for (name, flip) in [("a", -1.0f32), ("b", 1.0)] {
        let s = door.offset - offset + flip * half;
        let side = shell.side_patch(right).at(v2(s, 1.0)).y;
        let out = side.signum();
        // Doors on the left are the mirror image, turned half around.
        let turn = if right { 0.0 } else { PI };
        let node = m.node(
            &format!("door.{index}.{name}"),
            Some(parent),
            shift(-s, side - out * 0.035, sill) * turn_z(turn),
        );
        let along = if right { flip } else { -flip };
        m.drive(
            node,
            Input::Door(index),
            leaf_path(door.kind, along, leaf.width),
        );
        for &level in detail.levels() {
            m.mesh(node, level, |b| {
                let chart = if right { Chart::Right } else { Chart::Left };
                b.offset = offset;
                leaf.build(b, along, (chart, v2(s, sill)));
                if b.detail > 0.35 {
                    b.set(Mat::Steel, 0xe0e0dc);
                    let w = leaf.width * along;
                    b.tube(
                        &fillet(
                            &[
                                v3(w * 0.16, 0.02, 0.62),
                                v3(w * 0.16, 0.07, 0.64),
                                v3(w * 0.80, 0.07, 1.25),
                                v3(w * 0.80, 0.02, 1.27),
                            ],
                            0.03,
                            4,
                        ),
                        0.014,
                        10,
                    );
                }
            });
        }
    }
}

/// Slope of a ramp which is out, in radians.
pub const RAMP_PITCH: f32 = 0.20;

/// Ramp node at a door's sill, folding out to the curb.
pub fn ramp_at(m: &mut VehicleModel, detail: Detail, sill: Vec3, width: f32, length: f32) {
    let node = m.node("ramp", Some(0), Affine3A::from_translation(sill));
    m.drive(
        node,
        Input::Ramp,
        Path::Turn {
            axis: Vec3::X,
            gain: PI + RAMP_PITCH,
        },
    );
    for &level in detail.levels() {
        if level <= Level::Near {
            m.mesh(node, level, |b| ramp(b, width, length));
        }
    }
}

/// Outside mirror on an arm: `mirror.<name>`, with the glasses
/// `mirror.<name>.flat` and `mirror.<name>.convex`.  The glasses show the
/// operator the lane beside the bus.
#[allow(clippy::too_many_arguments)]
pub fn outside_mirror(m: &mut VehicleModel, detail: Detail, name: &str, root: Vec3, mount: Vec3) {
    let side = mount.y.signum();
    let glass = mount - Vec3::Z * 0.27;
    let lane = v3(-m.length - 6.0, side * 2.3, 0.6);
    let n = ((m.eye - glass).normalize() + (lane - glass).normalize()).normalize();
    let turn = Affine3A::from_quat(
        Quat::from_rotation_z((-n.y).atan2(-n.x)) * Quat::from_rotation_y(n.z.asin()),
    );
    let arm = m.node(&format!("mirror.{name}.arm"), Some(0), Affine3A::IDENTITY);
    let head = m.node(
        &format!("mirror.{name}"),
        Some(0),
        shift(mount.x, mount.y, mount.z - 0.02) * turn,
    );
    for &level in detail.levels() {
        if level == Level::Far {
            continue;
        }
        m.mesh(arm, level, |b| {
            b.set(Mat::Satin, 0x17181a);
            b.block(
                root - v3(0.05, 0.03, 0.05),
                root + v3(0.05, 0.03, 0.05),
                0.012,
            );
            b.tube(
                &fillet(
                    &[
                        root,
                        root + v3(0.10, side * 0.10, 0.05),
                        v3(mount.x + 0.05, mount.y - side * 0.02, mount.z + 0.06),
                        v3(mount.x + 0.05, mount.y, mount.z - 0.05),
                    ],
                    0.05,
                    4,
                ),
                0.021,
                12,
            );
        });
        m.mesh(head, level, |b| {
            mirror_head(b);
            b.set(Mat::Matte, 0x0c0c0c);
            if level > Level::Cab {
                b.block(v3(-0.002, -0.10, -0.37), v3(0.0, 0.10, -0.09), 0.0);
            }
            b.set(Mat::Satin, 0xe39a18);
            b.block(
                v3(0.02, -side * 0.128 - 0.003, -0.26),
                v3(0.05, -side * 0.128 + 0.003, -0.20),
                0.0,
            );
        });
    }
    if detail != Detail::Player {
        return;
    }
    for (at, size, kind, curvature) in [
        (v3(-0.004, 0.0, -0.23), v2(0.222, 0.312), "flat", 0.0),
        (v3(-0.004, 0.0, -0.51), v2(0.192, 0.152), "convex", 1.0),
    ] {
        let node = m.node(
            &format!("mirror.{name}.{kind}"),
            Some(head),
            Affine3A::from_rotation_translation(Quat::from_rotation_z(PI), at),
        );
        m.mesh(node, Level::Cab, |b| {
            b.within(Affine3A::from_rotation_z(PI), |b| mirror_glass(b, size))
        });
        m.mirrors.push(Mirror {
            name: format!("{name}.{kind}"),
            node,
            size,
            curvature,
        });
    }
}

/// Wiper `wiper.<name>` with the pivot at `at` in the front's layout.
/// `sweep` holds the parked and far angles.
#[allow(clippy::too_many_arguments)]
pub fn front_wiper(
    m: &mut VehicleModel,
    detail: Detail,
    name: &str,
    front: &dyn Patch,
    glass: [Vec2; 2],
    at: Vec2,
    reach: f32,
    blade: f32,
    sweep: [f32; 2],
) {
    let n = front.normal(v2(at.x, (glass[0].y + glass[1].y) * 0.5));
    let node = m.node(
        &format!("wiper.{name}"),
        Some(0),
        aim(front.at(at) + n * 0.012, n),
    );
    for &level in detail.levels() {
        if level < Level::Mid {
            m.mesh(node, level, |b| wiper(b, reach, blade));
        }
    }
    m.wipers.push(WiperSpec {
        node,
        pivot: v2(glass[1].x - at.x, at.y - glass[0].y),
        blade: [reach - blade * 0.5, reach + blade * 0.5],
        sweep,
    });
}

/// Round tail lamp, 14 cm across, in a rubber ring.  Select the material
/// first; the ring belongs to another node.
pub fn tail_lens(b: &mut Builder, rear: &dyn Patch, at: Vec2, lift: f32, radius: f32) {
    let r = radius;
    b.lathe(
        rear.above(at, lift),
        rear.normal(at),
        &[(r, 0.0), (r * 0.96, 0.008), (r * 0.58, 0.012), (0.0, 0.013)],
        24,
    );
}

pub fn tail_ring(b: &mut Builder, rear: &dyn Patch, at: Vec2, lift: f32, radius: f32) {
    let r = radius;
    b.set(Mat::Rubber, RUBBER);
    b.lathe(
        rear.above(at, lift),
        rear.normal(at),
        &[
            (r + 0.014, 0.0),
            (r + 0.012, 0.014),
            (r + 0.003, 0.016),
            (r, 0.004),
        ],
        24,
    );
}

/// Folded bike rack, mounted on the bumper at `at`.  The reading `bike_rack`
/// lowers the rack from 0 to 1.
pub fn front_rack(m: &mut VehicleModel, detail: Detail, at: Vec3, frame: (Mat, u32)) {
    let folded = Affine3A::from_rotation_translation(Quat::from_rotation_y(-FRAC_PI_2), at);
    let node = m.node("bike_rack", Some(0), folded);
    for &level in detail.levels() {
        if level <= Level::Near {
            m.mesh(node, level, |b| bike_rack(b, frame));
        }
    }
    m.drive(
        node,
        Input::Reading("bike_rack".into()),
        Path::Turn {
            axis: Vec3::Y,
            gain: FRAC_PI_2,
        },
    );
}

/// Adds a node, whose mesh `f` builds in body coordinates.
pub fn moving(
    m: &mut VehicleModel,
    levels: &[Level],
    name: &str,
    parent: usize,
    pivot: Vec3,
    f: impl Fn(&mut Builder),
) -> usize {
    let home = m.rest(parent).inverse() * Affine3A::from_translation(pivot);
    let node = m.node(name, Some(parent), home);
    let back = Affine3A::from_translation(-pivot);
    for &level in levels {
        m.mesh(node, level, |b| b.within(back, |b| f(b)));
    }
    node
}

/// Samples a motion at `n` steps.
pub fn keys(n: u32, f: impl Fn(f32) -> (Vec3, Quat)) -> Path {
    Path::Keys(
        (0..=n)
            .map(|i| {
                let at = i as f32 / n as f32;
                let (shift, turn) = f(at);
                Key { at, shift, turn }
            })
            .collect(),
    )
}

/// Samples `f` over the heights that a lift's platform reaches.
pub fn heights(f: impl Fn(f32) -> (Vec3, Quat)) -> Path {
    Path::Keys(
        (0..=34)
            .map(|i| {
                let at = -0.25 + 0.05 * i as f32;
                let (shift, turn) = f(at);
                Key { at, shift, turn }
            })
            .collect(),
    )
}

/// Turns a plate of a lift about its hinge along the vehicle, by `angle` when
/// the reading `name` is 1.
pub fn plate(m: &mut VehicleModel, node: usize, name: &str, angle: f32) {
    m.drive(
        node,
        Input::Reading(name.into()),
        Path::Dial {
            axis: Vec3::X,
            input: [0.0, 1.0],
            angle: [0.0, angle],
        },
    );
}

/// 0 to 1 while `t` goes from `a` to `c`, with soft ends.
pub fn ease(t: f32, a: f32, c: f32) -> f32 {
    let t = ((t - a) / (c - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Solid from `y0` to `y1` with the profile `points` in x and z, seen from the
/// left.
pub fn slab(b: &mut Builder, points: &[(f32, f32)], y0: f32, y1: f32, bevel: f32) {
    let f = Flat::new(v3(0.0, y1, 0.0), Vec3::X, Vec3::Z);
    b.plate(&f, &Region::points(points), y1 - y0, bevel);
    // The far side of the plate is open.
    let f = Flat::new(v3(0.0, y1, 0.0), Vec3::NEG_X, Vec3::Z);
    let back: Vec<(f32, f32)> = points.iter().map(|&(x, z)| (-x, z)).collect();
    b.sheet(&f, &Region::points(&back), 0.0, rim(0.0, 0.0));
}

/// Pocket `depth` deep behind a hole in a panel, in the current material.
pub fn recess(b: &mut Builder, p: &dyn Patch, r: &Region, depth: f32) {
    b.sheet(p, r, -depth, rim(0.0, 0.0));
    for c in r.contours() {
        let hole: Vec<Vec2> = c.iter().rev().copied().collect();
        b.bead(p, &hole, true, &[v2(0.0, 0.0), v2(0.002, -depth)]);
    }
}

/// `n` lights along the ceiling at `z`, over the stretch `ends`, behind the
/// front bumper, for the player's bus.  Traffic gets a third as many.
pub fn cabin_lights(
    m: &mut VehicleModel,
    node: usize,
    detail: Detail,
    ends: [f32; 2],
    z: f32,
    n: usize,
) {
    let row = |m: &mut VehicleModel, n: usize, z: f32, beam: fn(usize, Vec3) -> Beam| {
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let s = ends[0] + (ends[1] - ends[0]) * t;
            m.beams.push(beam(node, v3(-s, 0.0, z)));
        }
    };
    if detail == Detail::Player {
        let first = m.beams.len();
        row(m, n, z, Beam::ceiling);
        row(m, n.div_ceil(2), z - 1.75, Beam::bounce);
        if ends[0] < 3.0 {
            m.beams[first] = m.beams[first].clone().shadowed();
        }
    } else {
        row(m, n.div_ceil(3), z, Beam::ceiling);
    }
}

/// Black panels between the windows of a side, over the ranges `runs` of `s`.
pub fn window_band(b: &mut Builder, skin: &Skin, right: bool, z: [f32; 2], runs: &[[f32; 2]]) {
    let mut r = Region::default();
    for &[a, c] in runs {
        let q = Region::rounded(v2(a, z[0]), v2(c, z[1]), 0.02, 2);
        r.shapes.extend(q.shapes);
    }
    let mut holes = Region::default();
    for w in &skin.layout(right).windows {
        holes.shapes.extend(w.opening(b.segs(6, 1)).shapes);
    }
    b.set(Mat::Gloss, 0x0b0c0d);
    let side = skin.shell.side_patch(right);
    b.sheet(&side, &r.minus(&holes), 0.002, rim(0.0, 0.0));
}

/// Trough in the roof, between raised sides, which holds batteries and the
/// climate unit.
#[derive(Clone, Copy, Debug)]
pub struct Trough {
    /// Front and rear end, in `s`.
    pub s: [f32; 2],
    pub half: f32,
    pub floor: f32,
    /// Whether the trough runs out through the rear face.
    pub open: bool,
}

impl Trough {
    /// Opening in the roof, for `Skin::roof_cuts`.
    pub fn opening(&self) -> Region {
        let rear = if self.open { 9.0 } else { 0.0 };
        Region::rect(v2(-self.s[1] - rear, -self.half), v2(-self.s[0], self.half))
    }

    /// Opening in the rear face, for `Skin::rear_cuts`.
    pub fn notch(&self) -> Region {
        Region::rect(v2(-self.half, self.floor), v2(self.half, 9.0))
    }

    pub fn build(&self, b: &mut Builder, shell: &Shell) {
        let [s0, s1] = self.s;
        let steps = b.segs(24, 6);
        let rear = shell.rear_patch();
        let edge = |y: f32| -> Vec<Vec3> {
            let end = if self.open {
                -rear.at(v2(y, shell.rim())).x
            } else {
                s1
            };
            let mut top: Vec<Vec3> = (0..=steps)
                .map(|i| -(s0 + (end - s0) * i as f32 / steps as f32))
                .map(|x| v3(x, y, shell.roof_height(v2(x, y))))
                .collect();
            if self.open {
                let n = b.segs(8, 3);
                top.extend((1..=n).map(|i| {
                    let t = i as f32 / n as f32;
                    rear.at(v2(y, shell.rim() + (self.floor - shell.rim()) * t))
                }));
            }
            top
        };
        let sides = [edge(self.half), edge(-self.half)];
        b.set(Mat::Satin, 0xd4d2cb);
        let down = |p: Vec3| p.with_z(self.floor);
        for (k, top) in sides.iter().enumerate() {
            for w in top.windows(2) {
                let (fore, aft) = (w[0], w[1]);
                let (p, q) = if k == 0 { (aft, fore) } else { (fore, aft) };
                b.quad([down(p), down(q), q, p]);
            }
        }
        let across = |b: &mut Builder, s: f32, turn: f32| {
            for i in 0..4 {
                let y = |i: i32| turn * self.half * (i as f32 * 0.5 - 1.0);
                let [p, q] = [i, i + 1].map(|i| v3(-s, y(i), shell.roof_height(v2(-s, y(i)))));
                b.quad([down(p), down(q), q, p]);
            }
        };
        across(b, s0, -1.0);
        if !self.open {
            across(b, s1, 1.0);
        }
        b.set(Mat::Satin, 0xe6e5df);
        let end = sides[0].last().expect("points").x;
        let corner = |x: f32, y: f32| v3(x, y, self.floor);
        b.quad([
            corner(end, -self.half),
            corner(-s0, -self.half),
            corner(-s0, self.half),
            corner(end, self.half),
        ]);
    }
}

/// Black trim inside the body, around the windshield and over its pillars,
/// which begin at `x`.
pub fn windshield_trim(b: &mut Builder, shell: &Shell, [lo, hi]: [Vec2; 2], x: f32) {
    // Ahead of the side glass and of the doorway.
    let rear = x - 0.095;
    b.set(Mat::Satin, 0x1c1d1f);
    let gap = Vec2::splat(0.03);
    let hole = rounded_rect(lo + gap, hi - gap, [0.15, 0.15, 0.08, 0.08], b.segs(6, 2));
    let end = -rear - shell.front();
    let ring =
        Region::rect(v2(-end, lo.y - 0.12), v2(end, hi.y + 0.05)).minus(&Region::polygon(hole));
    b.lining(&shell.front_patch(), &ring, -0.016);
    for side in [-1.0f32, 1.0] {
        let (y0, y1) = (side * 1.19, side * 1.272);
        b.block(
            v3(rear, y0.min(y1), lo.y - 0.12),
            v3(x, y0.max(y1), hi.y + 0.05),
            0.01,
        );
    }
}
