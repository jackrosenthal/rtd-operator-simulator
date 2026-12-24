//! What goes behind a cab: frames, cargo bodies, and buses.

use glam::{Affine3A, Vec3};
use rtd_render::MeshData;

use super::art::Sign;
use super::car::{half, tape, well};
use super::mesh::{Finish, cover, pod};
use super::solid::{End, Mass, Outline, Solid, Tag, View, strip};
use super::{Kit, Lamp, SHINY, Spot};
use crate::build::Builder;
use crate::palette::Mat;
use crate::parts::{v2, v3};
use crate::patch::Curve;
use crate::region::Region;

const DARK: u32 = 0x17181a;

/// Box between two distances behind the front, on both sides of the center.
pub fn slab(b: &mut Builder, s: [f32; 2], half: f32, z: [f32; 2], round: f32) {
    b.block(v3(-s[1], -half, z[0]), v3(-s[0], half, z[1]), round);
}

/// Frame rails, axles, and tanks.
pub fn frame(kit: &mut Kit, s: [f32; 2], z: f32, axles: &[f32], wheel: f32, half: f32) {
    let near = kit.level < 2;
    let b = &mut kit.b;
    b.set(Mat::Matte, DARK);
    b.mirrored(|b| {
        b.block(v3(-s[1], 0.36, z - 0.24), v3(-s[0], 0.45, z), 0.0);
    });
    if !near {
        return;
    }
    for &a in axles {
        b.tube(&[v3(-a, -half, wheel), v3(-a, half, wheel)], 0.08, 8);
        pod(b, v3(-a, 0.0, wheel), v3(0.2, 0.19, 0.2), 2.4);
        b.mirrored(|b| {
            let leaf = [
                v3(-a - 0.55, 0.52, z - 0.1),
                v3(-a, 0.52, wheel + 0.12),
                v3(-a + 0.55, 0.52, z - 0.1),
            ];
            b.pipe(
                &leaf,
                &[
                    v2(-0.04, -0.03),
                    v2(0.04, -0.03),
                    v2(0.04, 0.03),
                    v2(-0.04, 0.03),
                ],
                false,
            );
        });
    }
}

/// Fuel tank under the frame's side, on the left or right.
pub fn tank(b: &mut Builder, s: [f32; 2], y: f32, z: f32, r: f32) {
    b.set(Mat::Alloy, 0xd8dadc);
    b.cylinder(v3(-s[1], y, z), v3(-s[0], y, z), r, 18);
    b.set(Mat::Matte, 0x202124);
    for f in [0.25, 0.75] {
        let x = -(s[0] + (s[1] - s[0]) * f);
        b.cylinder(v3(x - 0.025, y, z), v3(x + 0.025, y, z), r + 0.008, 18);
    }
}

/// Pairs of rear wheels.
pub fn axle(kit: &mut Kit, s: f32, wheel: f32, half: f32) {
    for left in [true, false] {
        let y = (half - 0.15) * if left { 1.0 } else { -1.0 };
        kit.wheels.push(Spot {
            at: v3(-s, y, wheel),
            steers: false,
            left,
        });
    }
}

/// Flaps behind the wheels.
pub fn flaps(b: &mut Builder, s: f32, half: f32, z: [f32; 2]) {
    b.set(Mat::Rubber, 0x161617);
    b.mirrored(|b| {
        b.block(
            v3(-s - 0.01, half - 0.62, z[0]),
            v3(-s, half - 0.02, z[1]),
            0.0,
        )
    });
}

/// Row of small clearance lamps facing forward or back.
pub fn markers(kit: &mut Kit, x: f32, half: f32, z: f32, front: bool) {
    if kit.level > 2 {
        return;
    }
    let color = if front { 0xa84f10 } else { 0x7d0a0e };
    let mat = if front { Mat::LampAmber } else { Mat::LampRed };
    let out = if front { 1.0 } else { -1.0 };
    let at = [-half + 0.06, -0.16, 0.0, 0.16, half - 0.06];
    let grow = kit.pick([0.0, 0.004, 0.015, 0.0]);
    for y in at {
        kit.b.set(SHINY, color);
        kit.b.block(
            v3(x - 0.012, y - 0.045, z - 0.014),
            v3(x + 0.012, y + 0.045, z + 0.014),
            0.0,
        );
    }
    kit.lamp(Lamp::Marker, |b| {
        b.set(mat, 0xffffff);
        for y in at {
            let x = x + out * (0.0135 + grow);
            let (h, t) = (0.04 * out, 0.011 + grow);
            b.quad([
                v3(x, y - h, z - t),
                v3(x, y + h, z - t),
                v3(x, y + h, z + t),
                v3(x, y - h, z + t),
            ]);
        }
    });
}

/// Square tail lamps on a bracket: brake and turn beside a clear reverse
/// lamp.
pub fn tails(kit: &mut Kit, x: f32, y: f32, z: f32) {
    let grow = kit.pick([0.0, 0.004, 0.02, 0.03]);
    let lens = |b: &mut Builder, c: Vec3, w: f32, h: f32| {
        b.block(c - v3(0.012, w, h), c + v3(0.03, w, h), 0.004);
    };
    let face = move |b: &mut Builder, c: Vec3, w: f32, h: f32| {
        let x = c.x - 0.014 - grow;
        b.quad([
            v3(x, c.y + w, c.z - h),
            v3(x, c.y - w, c.z - h),
            v3(x, c.y - w, c.z + h),
            v3(x, c.y + w, c.z + h),
        ]);
    };
    let (stop, turn, back) = (v3(x, y, z), v3(x, y - 0.15, z), v3(x, y - 0.28, z));
    kit.b.mirrored(|b| {
        b.set(Mat::Matte, 0x101112);
        b.block(
            v3(x + 0.004, y - 0.36, z - 0.07),
            v3(x + 0.05, y + 0.08, z + 0.07),
            0.0,
        );
        b.set(SHINY, 0x8c0b10);
        lens(b, stop, 0.065, 0.05);
        lens(b, turn, 0.065, 0.05);
        b.set(SHINY, 0xc9ccce);
        lens(b, back, 0.05, 0.05);
    });
    kit.lamp(Lamp::Tail, |b| {
        b.set(Mat::LampRed, 0xffffff);
        b.mirrored(|b| face(b, stop, 0.06, 0.045));
    });
    kit.lamp(Lamp::Reverse, |b| {
        b.set(Mat::LampWhite, 0xffffff);
        b.mirrored(|b| face(b, back, 0.045, 0.045));
    });
    for (lamp, side) in [(Lamp::Left, 1.0), (Lamp::Right, -1.0)] {
        kit.lamp(lamp, |b| {
            b.set(Mat::LampAmber, 0xffffff);
            face(b, v3(turn.x, turn.y * side, turn.z), 0.06, 0.045);
        });
    }
    kit.glow = Some(v3(x - 0.4, 0.0, z));
}

/// Van body with a door that rolls up.
pub fn cargo(kit: &mut Kit, s: [f32; 2], w: f32, z: [f32; 2], swing: bool) {
    let level = kit.level;
    let b = &mut kit.b;
    b.set(Mat::Satin, 0xe4e4e0);
    slab(b, s, w - 0.012, [z[0], z[1] - 0.006], 0.02);
    if level < 3 {
        // Aluminum rails and corner posts.
        b.set(Mat::Satin, 0xc4c7c9);
        slab(b, s, w, [z[0], z[0] + 0.13], 0.012);
        b.mirrored(|b| {
            b.block(v3(-s[1], w - 0.05, z[1] - 0.09), v3(-s[0], w, z[1]), 0.012);
        });
        for s in [[s[0] - 0.003, s[0] + 0.05], [s[1] - 0.05, s[1] + 0.003]] {
            slab(b, s, w - 0.02, [z[1] - 0.09, z[1] - 0.002], 0.0);
        }
        b.mirrored(|b| {
            for (a, c) in [(s[0] - 0.004, s[0] + 0.09), (s[1] - 0.09, s[1] + 0.004)] {
                b.block(v3(-c, w - 0.08, z[0]), v3(-a, w, z[1]), 0.012);
            }
        });
    }
    if level == 0 {
        // Panel joints with rivets, read as fine lines.
        b.set(Mat::Matte, 0x9a9c9c);
        let n = ((s[1] - s[0]) / 1.22) as i32;
        b.mirrored(|b| {
            for i in 1..=n {
                let x = -(s[0] + i as f32 * (s[1] - s[0]) / (n + 1) as f32);
                b.block(
                    v3(x - 0.012, w - 0.02, z[0] + 0.13),
                    v3(x + 0.012, w - 0.009, z[1] - 0.09),
                    0.0,
                );
            }
        });
    }
    let x = -s[1] - 0.004;
    let (y0, z0, z1) = (w - 0.09, z[0] + 0.1, z[1] - 0.16);
    b.set(Mat::Satin, 0xd9dbda);
    b.block(v3(x - 0.004, -y0, z0), v3(x + 0.02, y0, z1), 0.0);
    if level == 0 {
        b.set(Mat::Matte, 0x6c6f71);
        if swing {
            b.block(v3(x - 0.007, -0.006, z0), v3(x, 0.006, z1), 0.0);
            b.set(Mat::Alloy, 0xbfc2c4);
            b.mirrored(|b| {
                for y in [0.2, y0 - 0.25] {
                    b.tube(&[v3(x - 0.03, y, z0), v3(x - 0.03, y, z1)], 0.014, 6);
                    b.block(
                        v3(x - 0.05, y - 0.16, z0 + 0.45),
                        v3(x - 0.035, y + 0.02, z0 + 0.48),
                        0.0,
                    );
                }
            });
        } else {
            for i in 1..8 {
                let z = z0 + (z1 - z0) * i as f32 / 8.0;
                b.block(v3(x - 0.006, -y0, z - 0.006), v3(x, y0, z + 0.006), 0.0);
            }
            b.set(Mat::Alloy, 0xbfc2c4);
            b.block(v3(x - 0.04, -0.08, z0 + 0.1), v3(x, 0.08, z0 + 0.16), 0.01);
        }
    }
    if level < 2 {
        let o = x - 0.007;
        tape(
            b,
            [v3(o, y0, z[0] + 0.03), v3(o, -y0, z[0] + 0.03)],
            Vec3::Z * 0.05,
            0.3,
        );
    }
    markers(kit, -s[0], w, z[1] - 0.05, true);
    markers(kit, -s[1], w, z[1] - 0.05, false);
}

/// Steel bumper that keeps cars from sliding under.
pub fn guard(kit: &mut Kit, s: f32, half: f32, z: f32, drop: f32) {
    let b = &mut kit.b;
    b.set(Mat::Satin, 0x26272a);
    b.block(v3(-s - 0.06, -half, z - 0.1), v3(-s + 0.04, half, z), 0.01);
    if drop > 0.0 {
        b.mirrored(|b| b.block(v3(-s - 0.03, 0.4, z), v3(-s + 0.03, 0.48, z + drop), 0.0));
        if kit.level < 2 {
            let x = -s - 0.064;
            tape(
                &mut kit.b,
                [v3(x, half, z - 0.075), v3(x, -half, z - 0.075)],
                Vec3::Z * 0.05,
                0.3,
            );
        }
    }
}

/// Light bar with two halves that flash in turn, across the roof.
pub fn bar(kit: &mut Kit, at: Vec3, half: f32, colors: [(u32, Mat); 2]) {
    if kit.level > 2 {
        kit.b.set(SHINY, colors[0].0);
        kit.b
            .block(at - v3(0.12, half, 0.0), at + v3(0.12, half, 0.1), 0.0);
    } else {
        kit.b.set(Mat::Matte, 0x101113);
        kit.b
            .block(at - v3(0.13, half, 0.035), at + v3(0.13, half, 0.02), 0.01);
        for (i, (c, _)) in colors.iter().enumerate() {
            let y = half * 0.52 * if i == 0 { 1.0 } else { -1.0 };
            kit.b.set(SHINY, *c);
            let h = v3(0.12, half * 0.45, 0.04);
            kit.b
                .block(at + v3(0.0, y, 0.06) - h, at + v3(0.0, y, 0.06) + h, 0.02);
        }
    }
    let grow = kit.pick([0.003, 0.006, 0.02, 0.03]);
    for (i, lamp) in [Lamp::BeaconA, Lamp::BeaconB].into_iter().enumerate() {
        let y = half * 0.52 * if i == 0 { 1.0 } else { -1.0 };
        kit.lamp(lamp, |b| {
            b.set(colors[i].1, 0xffffff);
            let h = v3(0.12, half * 0.45, 0.034) + Vec3::splat(grow);
            let c = at + v3(0.0, y, 0.06);
            b.block(c - h, c + h, 0.0);
        });
    }
}

/// Small flashing lamps that face forward or back.
pub fn flashers(kit: &mut Kit, spots: &[(Vec3, bool, u32, Mat, bool)], r: f32) {
    let grow = kit.pick([0.003, 0.006, 0.02, 0.03]);
    for &(at, front, color, mat, first) in spots {
        let axis = if front { Vec3::X } else { Vec3::NEG_X };
        if kit.level < 3 {
            kit.b.set(SHINY, color);
            kit.b
                .lathe(at, axis, &[(r, 0.0), (r * 0.92, 0.012), (0.0, 0.02)], 16);
        }
        let lamp = if first { Lamp::BeaconA } else { Lamp::BeaconB };
        kit.lamp(lamp, |b| {
            b.set(mat, 0xffffff);
            b.lathe_exact(
                at + axis * (0.02 + grow),
                axis,
                &[(r * 0.95, 0.0), (0.0, 0.003)],
                12,
                0.0,
            );
        });
    }
}

const WINDOW: Tag = 1;
const DOOR: Tag = 2;
const EDGE: Tag = 3;
const FRONT: Tag = 4;
const OPEN: Tag = 11;
const FLOOR: Tag = 13;

/// Body of a bus behind the driver's seat, or a whole bus with a flat front.
pub struct Coach {
    pub s: [f32; 2],
    pub half: f32,
    pub z: [f32; 2],
    /// Radius of the roof's edges.
    pub edge: f32,
    pub crown: f32,
    /// Side windows: from, to, sill, and head, and their number.
    pub windows: [f32; 4],
    pub count: usize,
    pub gap: f32,
    /// Doors on the right: from, to.
    pub doors: Vec<[f32; 2]>,
    pub axles: Vec<f32>,
    pub wheel: f32,
    /// Windshield: sill and head, if the body has a flat front.
    pub front: Option<[f32; 2]>,
    /// Black rub rails at these heights.
    pub rails: Vec<f32>,
    pub rear_window: Option<[f32; 3]>,
    pub glass: Mat,
    /// How far the sides draw in by the roof.
    pub lean: f32,
}

impl Coach {
    pub fn build(&self, kit: &mut Kit) -> Solid {
        let [a, e] = self.s;
        let [z0, z1] = self.z;
        let lean = if self.front.is_some() { 0.16 } else { 0.0 };
        let solid = Solid::new(
            vec![Mass {
                outline: Outline::new(&[
                    (a, z0, 0.02),
                    (a, z0 + (z1 - z0) * 0.4, 0.3),
                    (a + lean, z1, 0.16),
                    (e, z1, 0.14),
                    (e, z0, 0.02),
                ]),
                half: self.half,
                side: Curve::new(&[(z0, 0.0), (z0 + 1.2, 0.0), (z1, self.lean)]),
                front: End {
                    taper: [0.3, 0.03],
                    bow: if self.front.is_some() { 0.12 } else { 0.0 },
                },
                rear: End {
                    taper: [0.3, 0.02],
                    bow: 0.02,
                },
                crown: self.crown,
                edge: self.edge,
                flares: Vec::new(),
                folds: Vec::new(),
                shelf: None,
            }],
            0.03,
        );
        let near = kit.level == 0;
        let mut k = solid.skin(kit.pick([0.075, 0.11, 0.16, 0.22]));
        for &s in &self.axles {
            let r = self.wheel + 0.07;
            let arch = Region::circle(v2(s, self.wheel), r, kit.pick([32, 18, 12, 8]));
            let foot = Region::rect(v2(s - r, -1.0), v2(s + r, self.wheel));
            k.cut(&View::SIDE, &arch.union(&foot), &[0], OPEN);
        }
        k.mark(0, FLOOR, |p, n| p.z < z0 + 0.03 && n.z < -0.8);
        if kit.level < 2 {
            let r = Region::rect(v2(a - 1.0, z0 - 1.0), v2(e + 1.0, z0 + 0.06));
            k.cut(&View::AROUND, &r, &[0], FLOOR);
        }
        let [w0, w1, sill, head] = self.windows;
        let step = (w1 - w0) / self.count as f32;
        if kit.level < 2 {
            for i in 0..self.count {
                let s = w0 + step * i as f32;
                let r = Region::rounded(
                    v2(s + self.gap * 0.5, sill),
                    v2(s + step - self.gap * 0.5, head),
                    0.05,
                    3,
                );
                k.cut(&View::SIDE, &r, &[0], WINDOW);
                if near {
                    let r = Region::rounded(
                        v2(s + self.gap * 0.5 - 0.02, sill - 0.02),
                        v2(s + step - self.gap * 0.5 + 0.02, head + 0.02),
                        0.06,
                        3,
                    );
                    k.cut(&View::SIDE, &r, &[0], EDGE);
                }
            }
        } else {
            let r = Region::rect(v2(w0, sill), v2(w1, head));
            k.cut(&View::SIDE, &r, &[0], WINDOW);
        }
        if let Some([sill, head]) = self.front {
            let w = self.half - 0.12;
            let r = Region::rounded(v2(-w, sill), v2(w, head), 0.12, 4);
            k.cut(&View::FRONT, &r, &[0], FRONT);
        }
        if let Some([w, sill, head]) = self.rear_window
            && kit.level < 3
        {
            let r = Region::rounded(v2(-w, sill), v2(w, head), 0.08, 3);
            k.cut(&View::REAR, &r, &[0], WINDOW);
        }
        if near {
            for &z in &self.rails {
                let path = [v2(a + 0.05, z), v2(e - 0.05, z)];
                k.cut(&View::SIDE, &strip(&path, 0.05), &[0], EDGE);
            }
        }
        let b = &mut kit.b;
        cover(b, &k, &[0], Finish::new(Mat::Gloss, 0xffffff), None);
        let pane = |m: Mat, c: u32| {
            if near {
                Finish::new(m, 0xffffff)
            } else {
                Finish::new(SHINY, c)
            }
        };
        cover(b, &k, &[WINDOW], pane(self.glass, 0x1b2022), None);
        cover(b, &k, &[FRONT], pane(Mat::Windshield, 0x22282a), None);
        cover(
            b,
            &k,
            &[EDGE, DOOR],
            Finish::new(Mat::Satin, 0x111214),
            None,
        );
        cover(b, &k, &[FLOOR], Finish::new(Mat::Matte, 0x101112), None);
        for &s in &self.axles {
            well(b, &solid, s, self.wheel, self.wheel + 0.07);
        }
        self.doors(kit);
        if near {
            self.inside(kit, &k);
        }
        solid
    }

    fn doors(&self, kit: &mut Kit) {
        if kit.level > 2 {
            return;
        }
        let b = &mut kit.b;
        let y = -self.half - 0.012;
        let top = self.windows[3] + 0.04;
        for &[s0, s1] in &self.doors {
            b.set(Mat::Satin, 0x14161a);
            b.block(v3(-s1, y, self.z[0] + 0.03), v3(-s0, y + 0.05, top), 0.0);
            b.set(SHINY, 0x262d30);
            let mid = (s0 + s1) * 0.5;
            for (a, e) in [(s0 + 0.05, mid - 0.025), (mid + 0.025, s1 - 0.05)] {
                b.block(
                    v3(-e, y - 0.004, self.z[0] + 0.14),
                    v3(-a, y + 0.01, top - 0.06),
                    0.0,
                );
            }
        }
    }

    /// Ceiling, floor, and rows of seats.
    fn inside(&self, kit: &mut Kit, k: &super::solid::Skin) {
        let floor = self.wheel * 2.0 + 0.05;
        let b = &mut kit.b;
        b.sky = 110;
        b.set(Mat::Matte, 0xffffff);
        super::mesh::line(
            b,
            k,
            0.04,
            |n| if n.z > 0.7 { 0xa9aba8 } else { 0x7d8080 },
            |p, t| t != WINDOW && t != FRONT && t != OPEN && p.z > floor,
        );
        let half = self.half - 0.06;
        b.sky = 70;
        b.set(Mat::Matte, 0x2a2b2d);
        slab(
            b,
            [self.s[0] + 0.1, self.s[1] - 0.1],
            half,
            [floor - 0.05, floor],
            0.0,
        );
        b.sky = 110;
        b.set(Mat::Matte, 0x2c3a4d);
        let mut s = self.windows[0] + 0.6;
        while s < self.windows[1] - 0.5 {
            b.mirrored(|b| {
                b.block(
                    v3(-s - 0.12, 0.28, floor + 0.35),
                    v3(-s, half - 0.05, floor + 1.05),
                    0.04,
                );
            });
            s += 0.85;
        }
        b.sky = 255;
    }
}

/// Rounded container, e.g., a refuse body or a dump box.
pub fn hull(
    kit: &mut Kit,
    side: &[(f32, f32, f32)],
    half: f32,
    edge: f32,
    crown: f32,
    finish: Finish,
) -> Solid {
    let z = side.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let solid = Solid::new(
        vec![Mass {
            outline: Outline::new(side),
            half,
            side: Curve::new(&[(z, 0.0), (z + 1.0, 0.0)]),
            front: End::default(),
            rear: End::default(),
            crown,
            edge,
            flares: Vec::new(),
            folds: Vec::new(),
            shelf: None,
        }],
        0.02,
    );
    let k = solid.skin(kit.pick([0.09, 0.13, 0.18, 0.25]));
    cover(&mut kit.b, &k, &[0], finish, None);
    solid
}

/// Amber lamps that sweep, on a stalk.
pub fn stalk(kit: &mut Kit, at: Vec3) {
    kit.b.set(Mat::Matte, DARK);
    kit.b
        .block(at - v3(0.05, 0.05, 0.1), at + v3(0.05, 0.05, 0.0), 0.0);
    let spots = [
        (
            at + v3(0.0, 0.0, 0.07),
            true,
            0xb4560c,
            Mat::LampAmber,
            true,
        ),
        (
            at + v3(0.0, 0.0, 0.07),
            false,
            0xb4560c,
            Mat::LampAmber,
            false,
        ),
    ];
    flashers(kit, &spots, 0.07);
}

/// Copies a mesh that spans the vehicle to the side of one turn signal.
pub fn flank(kit: &mut Kit, f: impl Fn(&mut Builder)) {
    for (lamp, side) in [(Lamp::Left, 1.0), (Lamp::Right, -1.0)] {
        kit.lamp(lamp, |b| {
            let mut both = Builder::new(b.detail);
            f(&mut both);
            let part: MeshData = half(both.mesh, side);
            b.mesh.append(&part, Affine3A::IDENTITY);
        });
    }
}

/// Round amber or red lamps on both sides, facing forward or back.
pub fn round(kit: &mut Kit, at: Vec3, r: f32, front: bool, color: u32) {
    let axis = if front { Vec3::X } else { Vec3::NEG_X };
    kit.b.mirrored(|b| {
        b.set(SHINY, color);
        b.lathe(at, axis, &[(r, 0.0), (r * 0.92, 0.015), (0.0, 0.022)], 16);
    });
}

/// Vertical exhaust with a perforated guard.
pub fn stack(b: &mut Builder, s: f32, y: f32, z: [f32; 2]) {
    b.set(Mat::Chrome, 0xe0e0e0);
    b.cylinder(v3(-s, y, z[0]), v3(-s, y, z[1]), 0.065, 14);
    b.set(Mat::Alloy, 0xb0b2b4);
    let mid = z[0] + (z[1] - z[0]) * 0.55;
    b.cylinder(v3(-s, y, z[0] + 0.15), v3(-s, y, mid), 0.1, 14);
}

/// Steps and grab bars under a high cab's door.
pub fn steps(b: &mut Builder, s: [f32; 2], half: f32, z: &[f32]) {
    b.set(Mat::Alloy, 0x8e9194);
    b.mirrored(|b| {
        for &z in z {
            b.block(v3(-s[1], half - 0.22, z - 0.03), v3(-s[0], half, z), 0.0);
        }
    });
}

/// Lettering placed on a flat side, unless the variant goes unmarked.
pub fn letter(kit: &mut Kit, sign: Option<Sign>, s: f32, y: f32, z: f32, width: f32) {
    if let Some(sign) = sign {
        kit.both(sign, s, y, z, width);
    }
}

pub fn at(s: f32, y: f32, z: f32) -> Vec3 {
    v3(-s, y, z)
}
