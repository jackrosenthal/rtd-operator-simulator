//! Towers, swings, and the wheel.

use std::f32::consts::{FRAC_PI_3, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Light;

use super::steel::mast;
use super::{BOTH, HOLIDAYS, Park, SUMMER, beacon, strut};
use crate::kit::{Builder, Frame, Skin};
use crate::landmarks::show::{Motion, Stays};
use crate::landmarks::{Glow, Stage};
use crate::palette::{Align, Font, Glass, Text};

fn around(c: Vec3, r: f32, angle: f32, z: f32) -> Vec3 {
    c + (Vec2::from_angle(angle) * r).extend(z)
}

/// Rows of flat panels around an upright with `n` sides.
fn prism(b: &mut Builder, skin: Skin, c: Vec3, n: u32, turn: f32, profile: &[(f32, f32)]) {
    for w in profile.windows(2) {
        let ((r0, z0), (r1, z1)) = (w[0], w[1]);
        for i in 0..n {
            let a = turn + i as f32 / n as f32 * TAU;
            let z = turn + (i + 1) as f32 / n as f32 * TAU;
            let q = [
                around(c, r0, a, z0),
                around(c, r0, z, z0),
                around(c, r1, z, z1),
                around(c, r1, a, z1),
            ];
            if r1 < 0.01 {
                b.tri(skin, [q[0], q[1], q[2]]);
            } else if r0 < 0.01 {
                b.tri(skin, [q[0], q[2], q[3]]);
            } else {
                b.quad(skin, q);
            }
        }
    }
}

pub fn observation_tower(park: &mut Park) {
    const R: f32 = 4.4;
    const TOP: f32 = 68.7;
    let c = park.on(-928.5, -203.0);
    let corner = |i: u32, r: f32, z: f32| around(c, r, 0.3 + i as f32 * FRAC_PI_3, z - c.z);
    for part in 0..2 {
        let (from, to) = ([0.0, TOP / 2.0][part], [TOP / 2.0, TOP][part]);
        park.piece([260.0, 1100.0], |s| {
            let white = s.paint(0xe4e6e4);
            let dark = s.matte(0x3a3f43);
            let (panels, k) = if s.near() {
                (8, 1.0)
            } else if s.far() {
                (3, 2.4)
            } else {
                (8, 1.3)
            };
            for i in 0..6 {
                let post = |z: f32| corner(i, R, z);
                s.b.tube(white, post(from), post(to), 0.25 * k, 0.25 * k, 5, false);
                for j in 0..panels {
                    let z = |j: u32| from + (to - from) * j as f32 / panels as f32;
                    let next = |z: f32| corner(i + 1, R, z);
                    strut(s, white, post(z(j)), next(z(j + 1)), 0.13 * k);
                    if !s.far() {
                        strut(s, white, next(z(j)), post(z(j + 1)), 0.13 * k);
                        strut(s, white, post(z(j + 1)), next(z(j + 1)), 0.15 * k);
                    }
                    if s.near() {
                        s.b.sphere(white, post(z(j + 1)), 0.34, 6);
                    }
                }
            }
            // Spiral stairs between the rails of two elevators.
            let pole = s.paint(0xb4b9b8);
            s.b.tube(pole, c.with_z(from), c.with_z(to), 0.3, 0.3, 5, false);
            for i in [0.0, 1.0] {
                let rail = |z: f32| around(c, 2.7, 0.8 + i * PI, z - c.z);
                s.b.tube(dark, rail(from), rail(to), 0.26, 0.26, 4, false);
            }
            if !s.far() {
                let n = ((to - from) / if s.near() { 0.55 } else { 1.6 }) as u32;
                let step = (to - from) / n as f32;
                let path: Vec<Vec3> = (0..=n)
                    .map(|i| {
                        let z = from + step * i as f32;
                        around(c, 1.3, z * TAU / 4.3, z - c.z)
                    })
                    .collect();
                s.b.pipe(white, &path, if s.near() { 0.2 } else { 0.28 }, 3);
            }
        });
    }
    park.piece([260.0, 1200.0], |s| {
        let white = s.paint(0xe8eae8);
        let red = s.paint(0xc4342c);
        let glass = s.p.glass(Glass::Dark);
        let o = c.with_z(0.0);
        let hex = |s: &mut Stage, skin: Skin, p: &[(f32, f32)]| prism(&mut s.b, skin, o, 6, 0.3, p);
        hex(
            s,
            white,
            &[(0.0, 70.0), (8.4, 70.0), (8.6, 70.2), (8.6, 71.2)],
        );
        hex(s, glass.into(), &[(8.45, 71.2), (8.45, 73.1)]);
        hex(s, white, &[(8.8, 73.1), (8.8, 73.6), (4.9, 74.1)]);
        hex(s, red, &[(4.6, 73.9), (4.3, 76.5), (0.0, 76.7)]);
        for i in 0..6 {
            let at = |r: f32, z: f32| corner(i, r, z);
            strut(s, white, at(8.5, 71.0), at(8.5, 73.3), 0.14);
            strut(s, white, at(R, 66.0), at(8.0, 70.1), 0.13);
            if s.far() {
                continue;
            }
            strut(s, white, at(8.6, 73.5), at(4.5, 76.4), 0.06);
            let rib: Vec<Vec3> = (0..=6)
                .map(|j| {
                    let (sin, cos) = (j as f32 / 6.0 * TAU / 4.0).sin_cos();
                    at(3.9 * cos, 76.5 + 4.3 * sin)
                })
                .collect();
            s.b.pipe(white, &rib, 0.09, 4);
            let sill = |k: f32| at(8.5, 71.2).lerp(corner(i + 1, 8.5, 71.2), k);
            for j in 1..5 {
                let p = sill(j as f32 / 5.0);
                strut(s, white, p, p + Vec3::Z * 1.9, 0.05);
            }
            strut(
                s,
                white,
                sill(0.0) + Vec3::Z * 0.9,
                sill(1.0) + Vec3::Z * 0.9,
                0.05,
            );
        }
        s.b.tube(white, o.with_z(76.5), o.with_z(91.7), 0.26, 0.08, 6, true);
        beacon(s, o.with_z(91.8));
        // The entrance ramp and its roof.
        let deck = s.matte(0x8f9491);
        s.b.cuboid(
            deck,
            c + Vec3::new(2.0, -13.0, 0.0),
            c + Vec3::new(8.0, -2.0, 3.0),
        );
    });
    // Strands of green lamps make the tower a Christmas tree.
    let lamp = |z: f32| {
        let at = c.with_z(z) + Vec3::new(0.0, -14.0, 0.0);
        Light::point(at.as_dvec3(), Glow::Green.color(), 1800.0, 55.0)
    };
    park.glow(HOLIDAYS, [160.0, 700.0], vec![lamp(6.0), lamp(18.0)], |s| {
        let green = s.m.glow(Glow::Green);
        let n = if s.far() { 14 } else { 28 };
        for i in 0..n {
            let a = i as f32 / n as f32 * TAU;
            let head = around(c, 7.4, a, 69.5 - c.z);
            let foot = around(c, 14.5, a, 3.0);
            if s.near() {
                for j in 0..46 {
                    let p = head.lerp(foot, j as f32 / 46.0);
                    s.b.lathe(green, p, &[(0.0, -0.16), (0.16, 0.0), (0.0, 0.16)], 3);
                }
            } else {
                let r = if s.far() { 0.2 } else { 0.1 };
                s.b.tube(green, head, foot, r, r, 3, false);
            }
        }
        let white = s.m.glow(Glow::White);
        prism(
            &mut s.b,
            white.into(),
            c.with_z(0.0),
            6,
            0.3,
            &[(8.62, 70.6), (8.62, 70.85)],
        );
    });
}

pub fn tower_of_doom(park: &mut Park) {
    let c = park.on(-1217.7, -507.0);
    let at = |z: f32| c.with_z(z);
    park.piece([200.0, 900.0], |s| {
        let sides = if s.near() { 14 } else { 7 };
        let bands: [(u32, f32, f32); 4] = [
            (0x8a2f28, 0.0, 8.0),
            (0xd2552a, 8.0, 14.5),
            (0xe3a62c, 14.5, 18.5),
            (0x25304a, 18.5, 57.5),
        ];
        for (color, z0, z1) in bands {
            let skin = s.paint(color);
            s.b.tube(skin, at(z0.max(c.z)), at(z1), 1.35, 1.35, sides, false);
        }
        let cap = s.paint(0xcf4f2a);
        let profile = [
            (1.4, 57.4),
            (3.1, 57.8),
            (3.1, 63.2),
            (2.9, 63.4),
            (0.0, 63.5),
        ];
        s.b.lathe(cap, at(0.0), &profile, sides);
        let rail = s.paint(0x3f6f62);
        let black = s.paint(0x1d1f22);
        let r = if s.far() { 0.16 } else { 0.1 };
        for i in 0..4 {
            let out = |r: f32, z: f32| around(c, r, 0.4 + i as f32 * TAU / 4.0, z - c.z);
            strut(s, black, out(1.75, 2.0), out(1.75, 57.4), r);
            if s.near() {
                for j in 0..18 {
                    let z = 3.0 + j as f32 * 3.0;
                    strut(s, black, out(1.3, z), out(1.75, z), 0.07);
                }
            }
        }
        if !s.far() {
            let n = 12;
            for i in 0..n {
                let (a, b) = (i as f32 / n as f32 * TAU, (i + 1) as f32 / n as f32 * TAU);
                for z in [63.9, 64.5] {
                    let (p, q) = (around(c, 2.9, a, z - c.z), around(c, 2.9, b, z - c.z));
                    strut(s, rail, p, q, 0.04);
                }
                strut(
                    s,
                    rail,
                    around(c, 2.9, a, 63.3 - c.z),
                    around(c, 2.9, a, 64.5 - c.z),
                    0.04,
                );
            }
        }
        strut(s, black, at(63.4), at(66.0), 0.05);
        beacon(s, at(66.1));
        // Octagonal roof over the seats.
        let red = s.paint(0xb23a30);
        prism(&mut s.b, red, c, 8, 0.39, &[(8.2, 3.3), (2.4, 5.6)]);
        if !s.far() {
            prism(&mut s.b, red, c, 8, 0.39, &[(2.4, 5.55), (8.2, 3.25)]);
            for i in 0..8 {
                let a = 0.39 + i as f32 * TAU / 8.0;
                strut(s, red, around(c, 7.4, a, 0.0), around(c, 7.4, a, 3.5), 0.1);
            }
        }
    });
    let drop = Motion::Drop {
        low: c.z + 1.4,
        high: 54.0,
    };
    park.show(BOTH, [120.0, 500.0], drop, vec![0.0], |s| {
        let orange = s.paint(0xc8502c);
        let seat = s.matte(0x222226);
        let o = c.with_z(0.0);
        prism(
            &mut s.b,
            orange,
            o,
            8,
            0.39,
            &[(1.8, 1.9), (2.1, 1.9), (2.1, 2.4), (1.8, 2.4)],
        );
        let n = 12;
        for i in 0..n {
            let p = around(o, 2.35, i as f32 / n as f32 * TAU, 0.9);
            s.b.cuboid(
                seat,
                p - Vec3::new(0.24, 0.24, 0.5),
                p + Vec3::new(0.24, 0.24, 0.8),
            );
        }
    });
    let lights = vec![Light::point(
        (at(9.0) + Vec3::new(6.0, -6.0, 0.0)).as_dvec3(),
        Glow::Bulb.color(),
        900.0,
        35.0,
    )];
    park.glow(BOTH, [120.0, 600.0], lights, |s| {
        let white = s.m.glow(Glow::Bulb);
        let r = if s.near() { 0.07 } else { 0.12 };
        for i in 0..8 {
            let a = 0.39 + i as f32 * TAU / 8.0;
            let next = a + TAU / 8.0;
            strut(
                s,
                white.into(),
                around(c, 8.3, a, 3.3),
                around(c, 8.3, next, 3.3),
                r,
            );
        }
        let blue = s.m.glow(Glow::Blue);
        for a in [0.4, 0.4 + TAU / 2.0] {
            strut(
                s,
                blue.into(),
                around(c, 1.85, a, 5.0),
                around(c, 1.85, a, 57.0 - c.z),
                r,
            );
        }
    });
}

pub fn star_flyer(park: &mut Park) {
    let c = park.on(-1227.0, -581.0);
    park.piece([170.0, 700.0], |s| {
        let (orange, yellow) = (s.paint(0xc8562c), s.paint(0xd9b23c));
        let at = |z: f32| c.with_z(z);
        mast(s, orange, c, at(24.0), 2.0, 14);
        mast(s, yellow, at(24.0), at(52.5), 2.0, 16);
        for z in [51.6, 52.6] {
            let n = if s.far() { 6 } else { 12 };
            for i in 0..n {
                let on = |i: u32| around(c, 2.2, i as f32 / n as f32 * TAU, z - c.z);
                strut(s, yellow, on(i), on(i + 1), 0.09);
                if z < 52.0 {
                    strut(s, yellow, on(i), at(51.0), 0.07);
                }
            }
        }
        strut(s, yellow, at(52.5), at(54.0), 0.06);
        beacon(s, at(54.2));
        let blue = s.paint(0x2f63b4);
        s.b.lathe(
            blue,
            c,
            &[(9.6, 0.0), (9.6, 0.8), (0.0, 0.85)],
            s.sides(9.6).min(28),
        );
    });
    // Parked low; the ride has been out of service since 2025.
    let parked = Motion::Still;
    park.show(SUMMER, [150.0, 600.0], parked, vec![0.0], |s| {
        let dark = s.paint(0x33415f);
        let gold = s.paint(0xd2a83a);
        let hub = c.with_z(c.z + 9.0);
        s.b.lathe(
            gold,
            hub,
            &[(1.5, 0.0), (1.9, 0.4), (1.9, 1.8), (1.5, 2.2)],
            10,
        );
        let n = 12;
        for i in 0..n {
            let a = i as f32 / n as f32 * TAU;
            let r = if s.near() { 0.08 } else { 0.14 };
            strut(
                s,
                dark,
                around(hub, 1.6, a, 0.6),
                around(hub, 7.6, a, 2.0),
                r,
            );
            strut(
                s,
                gold,
                around(hub, 1.6, a, 2.0),
                around(hub, 5.2, a, 1.5),
                r * 0.7,
            );
            if s.far() {
                continue;
            }
            for k in [5.2, 7.4] {
                let seat = around(hub, k, a, -7.2);
                strut(s, dark, around(hub, k, a, 1.6), seat, 0.02);
                let half = Vec3::new(0.5, 0.5, 0.25);
                s.b.cuboid(gold, seat - half, seat + half);
            }
        }
    });
}

pub fn big_wheel(park: &mut Park) {
    const R: f32 = 12.2;
    const CARS: u32 = 20;
    let c = park.on(-1036.0, -312.0);
    let hub = c + Vec3::Z * (R + 1.9);
    // The wheel's plane runs from northwest to southeast.
    let f = Frame::facing(hub, 0.7863);
    let axis = f.n;
    let period = 48.0;
    let spin = Motion::Spin {
        center: hub,
        axis,
        period,
    };
    // Relative to the hub, as the wheel turns about the origin.
    let flat = Frame { o: Vec3::ZERO, ..f };
    let rim = |i: f32, n: u32, r: f32, d: f32| {
        let (sin, cos) = (i / n as f32 * TAU).sin_cos();
        flat.at(sin * r, cos * r, d)
    };
    park.show(BOTH, [130.0, 600.0], spin.clone(), vec![0.0], |s| {
        let white = s.paint(0xe6e9ea);
        let k = if s.near() {
            1.0
        } else if s.far() {
            2.6
        } else {
            1.5
        };
        let n = if s.far() { 14 } else { 40 };
        for d in [-0.95, 0.95] {
            for i in 0..n {
                let (a, b) = (i as f32, i as f32 + 1.0);
                strut(s, white, rim(a, n, R, d), rim(b, n, R, d), 0.08 * k);
                if !s.far() {
                    strut(
                        s,
                        white,
                        rim(a, n, R - 0.7, d),
                        rim(b, n, R - 0.7, d),
                        0.05 * k,
                    );
                    strut(s, white, rim(a, n, R - 0.7, d), rim(b, n, R, d), 0.03 * k);
                }
            }
            let spokes = if s.far() { 10 } else { CARS };
            for i in 0..spokes {
                let i = i as f32;
                let head = rim(i, spokes, R, d);
                strut(s, white, rim(i, spokes, 0.7, d * 1.5), head, 0.035 * k);
            }
        }
        s.b.tube(
            white,
            flat.at(0.0, 0.0, -1.6),
            flat.at(0.0, 0.0, 1.6),
            0.55,
            0.55,
            10,
            true,
        );
        for i in 0..CARS {
            let i = i as f32;
            strut(
                s,
                white,
                rim(i, CARS, R, -0.95),
                rim(i, CARS, R, 0.95),
                0.05 * k,
            );
        }
    });
    let hang = Motion::Hang {
        center: hub,
        axis,
        radius: R,
        period,
    };
    // Groups of cars share a color.
    for (group, color) in [0xd9732c, 0x3f9f4a, 0xd9b92f, 0x3b6fb5, 0xc33d36]
        .into_iter()
        .enumerate()
    {
        let cars = (0..4)
            .map(|i| (group * 4 + i) as f32 / CARS as f32)
            .collect();
        park.show(BOTH, [90.0, 350.0], hang.clone(), cars, move |s| {
            let paint = s.paint(color);
            let shade = s.paint(0xe8e6da);
            let n = if s.near() { 8 } else { 5 };
            let tub = [(0.5, -2.1), (0.85, -1.8), (0.85, -1.15)];
            s.b.lathe(paint, Vec3::ZERO, &tub, n);
            s.b.lathe(shade, Vec3::ZERO, &[(0.95, -0.35), (0.0, 0.05)], n);
            strut(s, shade, Vec3::Z * -1.9, Vec3::ZERO, 0.05);
        });
    }
    park.piece([150.0, 600.0], |s| {
        let (red, orange) = (s.paint(0xb8463a), s.paint(0xd98a3a));
        let r = if s.far() { 0.4 } else { 0.3 };
        for d in [-1.0, 1.0] {
            for u in [-1.0, 1.0] {
                let foot = f.at(u * 6.3, -(R + 1.9), d * 3.4);
                let head = f.at(u * 0.4, 0.0, d * 1.9);
                let knee = foot.lerp(head, 0.45);
                s.b.tube(orange, foot, knee, r, r, 6, false);
                s.b.tube(red, knee, head, r, r * 0.8, 6, false);
            }
            let face = if d > 0.0 { f } else { f.flipped() };
            let black = s.paint(0x22252a);
            let sign = face.moved(0.0, 0.0, 2.15);
            s.b.disc(black, sign.o, sign.n, 1.35, 20);
            if s.near() {
                let sign = sign.moved(0.0, 0.0, 0.03);
                let line = |v: f32, h: f32, t: &str, s: &mut Stage| {
                    let style = Text::new(Font::Sans, h, [240; 4]).align(Align::Center);
                    s.p.write(&mut s.b, &sign, style, [0.0, v, 0.0], t);
                };
                line(0.45, 0.3, "Not to See", s);
                line(-0.1, 0.42, "ELITCH'S", s);
                line(-0.75, 0.3, "Is Not to See DENVER", s);
            }
        }
        let deck = s.matte(0x5a5f63);
        let g = f.moved(0.0, -(R + 1.9), 0.0);
        s.b.bar(deck, &g, -7.5, 7.5, -0.4, 0.7, -4.0, 4.0, 0);
    });
    // Colors chase along the spokes.
    let hues = [
        Glow::Blue,
        Glow::Purple,
        Glow::Pink,
        Glow::White,
        Glow::Gold,
    ];
    park.show(BOTH, [90.0, 500.0], spin, vec![0.0], |s| {
        let spokes = if s.far() { 10 } else { CARS };
        let r = if s.near() {
            0.04
        } else if s.far() {
            0.15
        } else {
            0.08
        };
        for i in 0..spokes {
            let hue = s.m.glow(hues[(i as usize * hues.len()) / spokes as usize]);
            for d in [-1.0, 1.0] {
                let i = i as f32;
                let (a, b) = (rim(i, spokes, 1.6, d * 1.45), rim(i, spokes, R - 0.8, d));
                strut(s, hue.into(), a, b, r);
            }
        }
        let white = s.m.glow(Glow::Bulb);
        let n = if s.far() { 14 } else { 40 };
        for i in 0..n {
            for d in [-1.05, 1.05] {
                strut(
                    s,
                    white.into(),
                    rim(i as f32, n, R, d),
                    rim(i as f32 + 0.6, n, R, d),
                    r,
                );
            }
        }
    });
    let show = park.shows.last_mut().unwrap();
    show.stays = Stays::Lit;
    show.lights = [Glow::Purple, Glow::Blue]
        .into_iter()
        .enumerate()
        .map(|(i, g)| {
            let at = f.at(0.0, 2.0, [5.0, -5.0][i]);
            Light::point(at.as_dvec3(), g.color(), 900.0, 45.0)
        })
        .collect();
}

pub fn xlr8r(park: &mut Park) {
    let legs = [park.on(-1243.0, -417.0), park.on(-1215.0, -438.0)];
    let middle = legs[0].midpoint(legs[1]);
    let across = (legs[1] - legs[0]).with_z(0.0);
    let (half, across) = (across.length() / 2.0, across.normalize());
    let out = across.cross(Vec3::Z);
    // The arch swells above the legs.
    let line = move |t: f32, r: f32| {
        let (sin, cos) = ((t - 0.5) * TAU * 0.62).sin_cos();
        let u = sin * (half * 0.96 + r);
        let z = 34.5 + cos * (19.0 + r);
        (middle + across * u).with_z(z)
    };
    let arch = move |k: f32, r: f32| {
        // Straight legs up to where the curve starts.
        let start = line(0.0, r);
        let end = line(1.0, r);
        if k < 0.25 {
            let foot = legs[0] - across * r;
            foot.lerp(start, k / 0.25)
        } else if k > 0.75 {
            end.lerp(legs[1] + across * r, (k - 0.75) / 0.25)
        } else {
            line((k - 0.25) / 0.5, r)
        }
    };
    park.piece([170.0, 700.0], |s| {
        let steel = s.paint(0x76868f);
        let (n, thick, thin) = if s.near() {
            (56, 0.07, 0.035)
        } else if s.far() {
            (18, 0.45, 0.0)
        } else {
            (32, 0.13, 0.06)
        };
        if s.far() {
            let path: Vec<Vec3> = (0..=n).map(|i| arch(i as f32 / n as f32, 0.0)).collect();
            s.b.pipe(steel, &path, thick, 3);
            return;
        }
        let chord = |r: f32, d: f32| -> Vec<Vec3> {
            (0..=n)
                .map(|i| arch(i as f32 / n as f32, r) + out * d)
                .collect()
        };
        let chords = [chord(-0.8, 0.0), chord(0.6, -0.9), chord(0.6, 0.9)];
        for c in &chords {
            s.b.pipe(steel, c, thick, 4);
        }
        for i in 0..n {
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                strut(s, steel, chords[a][i], chords[b][i], thin);
                strut(s, steel, chords[a][i], chords[b][i + 1], thin);
            }
        }
        beacon(s, arch(0.5, 0.0) + Vec3::Z * 1.2);
    });
    // Two launch masts lean apart beside the service road.
    let masts = [
        (park.on(-1258.0, -462.0), Vec3::new(-3.2, 2.3, 47.0)),
        (park.on(-1254.0, -464.7), Vec3::new(3.2, -2.3, 49.5)),
    ];
    for (foot, lean) in masts {
        park.piece([170.0, 700.0], |s| {
            let steel = s.paint(0x59646b);
            mast(s, steel, foot, foot + lean, 1.7, 26);
            beacon(s, foot + lean + Vec3::Z * 0.5);
        });
    }
}

pub fn sling_shot(park: &mut Park) {
    let feet = [park.on(-1120.0, -338.0), park.on(-1107.0, -364.0)];
    park.piece([150.0, 600.0], |s| {
        let steel = s.paint(0x5a2f3a);
        let white = s.paint(0xd4dade);
        for foot in feet {
            let r = if s.far() { 0.4 } else { 0.26 };
            let mid = foot + Vec3::Z * 30.0;
            s.b.tube(steel, foot, mid, r * 1.2, r, 7, false);
            s.b.tube(steel, mid, foot + Vec3::Z * 49.0, r, r * 0.75, 7, false);
            let tip = foot + Vec3::Z * 49.0;
            s.b.sphere(steel, tip, 0.55, 7);
            if !s.far() {
                for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let stay = foot + Vec3::new(x * 5.0, y * 5.0, 0.0);
                    strut(s, white, stay, foot + Vec3::Z * 28.0, 0.025);
                }
            }
            beacon(s, tip + Vec3::Z * 0.8);
        }
        let middle = feet[0].midpoint(feet[1]);
        let deck = s.matte(0x707a80);
        s.b.cuboid(
            deck,
            middle - Vec3::new(3.5, 3.5, 0.3),
            middle + Vec3::new(3.5, 3.5, 0.9),
        );
    });
    park.glow(BOTH, [120.0, 500.0], Vec::new(), |s| {
        let (red, blue) = (s.m.glow(Glow::Red), s.m.glow(Glow::Blue));
        let r = if s.near() { 0.06 } else { 0.12 };
        for (foot, glow) in feet.into_iter().zip([red, blue]) {
            let a = foot + Vec3::new(0.36, 0.0, 2.0);
            strut(s, glow.into(), a, a.with_z(foot.z + 48.0), r);
        }
    });
}
