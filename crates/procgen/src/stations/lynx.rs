//! LYNX stations in the middle of East Colfax: a platform to the right of the
//! bus lane, under a white arch.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rtd_render::{Light, Surface, kelvin};

use super::Stop;
use crate::kit::{Builder, Color, Frame, Rng, Skin, WHITE, rgb, skip};
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::props::{Site, galvanized};

const NAVY: Color = rgb(0x2b2a5e);
const ORANGE: Color = rgb(0xe0602a);
const PANEL: Color = rgb(0xa9ada8);
const WALL: Color = rgb(0xc3c7c2);
const DARK: Color = rgb(0x25282b);

/// Height of the platform, and its ends ahead of and behind the stop.
const TOP: f32 = 0.33;
const AHEAD: f32 = 8.0;
const BEHIND: f32 = -40.0;
const WIDTH: f32 = 3.2;
/// The stop's position lies in the bus lane, this far from the platform.
const EDGE: f32 = 1.5;

pub(super) fn serves(stop: &Stop) -> bool {
    stop.name.starts_with("Colfax & ")
        && stop.name.ends_with(" Station")
        && !stop.name.contains("Broadway")
}

/// Local axes: `x` along the bus's travel, `y` toward the bus lane from the
/// platform's edge, and `z` above the street.
struct Place {
    o: Vec3,
    x: Vec3,
    y: Vec3,
}

impl Place {
    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.o + self.x * x + self.y * y + Vec3::Z * z
    }

    /// Frame that faces against travel, i.e., toward an approaching driver.
    fn oncoming(&self, x: f32, y: f32, z: f32) -> Frame {
        Frame {
            o: self.at(x, y, z),
            r: -self.y,
            up: Vec3::Z,
            n: -self.x,
        }
    }

    /// Frame that faces the bus lane.
    fn lane(&self, x: f32, y: f32, z: f32) -> Frame {
        Frame {
            o: self.at(x, y, z),
            r: -self.x,
            up: Vec3::Z,
            n: self.y,
        }
    }
}

pub(super) fn station(s: &mut Site, stop: &Stop, travel: f32) {
    let t = Vec2::from_angle(travel);
    let edge = stop.pos.truncate() - t.perp() * EDGE;
    let z = s.ground(edge, stop.pos.z);
    let place = Place {
        o: s.local(edge.extend(z)),
        x: t.extend(0.0),
        y: t.perp().extend(0.0),
    };
    let lib = s.lib;
    let p = &lib.palette;
    let name = stop.name.trim_end_matches(" Station").to_owned();
    for fine in [true, false] {
        let b = if fine { &mut s.near } else { &mut s.far };
        platform(b, p, &place);
        barrier(b, p, &place, fine);
        arch(b, p, &place, fine);
        for x in [BEHIND + 5.5, BEHIND + 13.0, AHEAD - 4.0] {
            blade(b, p, &place, x, &name, fine);
        }
        furniture(b, p, &place, &name, stop, fine);
    }
    for x in [-20.0, -14.0, -8.0, -2.0] {
        let at = place.at(x, -1.5, 3.1) + s.origin.as_vec3();
        s.light(Light::point(at.as_dvec3(), kelvin(4000.0), 320.0, 12.0));
    }
}

fn platform(b: &mut Builder, p: &Palette, f: &Place) {
    let deck = Skin::new(Surface::Sidewalk.into(), rgb(0xf4f1e8));
    let curb = Skin::new(Surface::Sidewalk.into(), rgb(0xe9e6dd));
    let brick = Skin::new(Surface::TactilePaving.into(), rgb(0xa5533c));
    // Ramps lead up from the crosswalk and the far end.
    let line = [
        (BEHIND, 0.15),
        (BEHIND + 9.0, 0.15),
        (BEHIND + 13.0, TOP),
        (AHEAD - 5.5, TOP),
        (AHEAD, 0.12),
    ];
    for w in line.windows(2) {
        let ((a, za), (e, ze)) = (w[0], w[1]);
        let top = |y0: f32, y1: f32, lift: f32| {
            [
                f.at(a, y0, za + lift),
                f.at(e, y0, ze + lift),
                f.at(e, y1, ze + lift),
                f.at(a, y1, za + lift),
            ]
        };
        b.quad(deck, top(-WIDTH - 0.5, 0.0, 0.0));
        if za == TOP && ze == TOP {
            b.quad(brick, top(-0.75, -0.12, 0.006));
        }
        b.quad(
            curb,
            [
                f.at(e, 0.0, -0.3),
                f.at(a, 0.0, -0.3),
                f.at(a, 0.0, za),
                f.at(e, 0.0, ze),
            ],
        );
        let y = -WIDTH - 0.5;
        b.quad(
            curb,
            [
                f.at(a, y, -0.3),
                f.at(e, y, -0.3),
                f.at(e, y, ze),
                f.at(a, y, za),
            ],
        );
    }
    let y = -WIDTH - 0.5;
    b.quad(
        curb,
        [
            f.at(BEHIND, 0.0, -0.3),
            f.at(BEHIND, y, -0.3),
            f.at(BEHIND, y, 0.15),
            f.at(BEHIND, 0.0, 0.15),
        ],
    );
    b.quad(
        curb,
        [
            f.at(AHEAD, y, -0.3),
            f.at(AHEAD, 0.0, -0.3),
            f.at(AHEAD, 0.0, 0.12),
            f.at(AHEAD, y, 0.12),
        ],
    );
    // Red pad where riders may leave through the gap in the wall.
    let red = p.painted(rgb(0xa93a35));
    let q = [
        f.at(BEHIND + 4.6, -WIDTH - 0.45, 0.156),
        f.at(BEHIND + 6.0, -WIDTH - 0.45, 0.156),
        f.at(BEHIND + 6.0, -0.2, 0.156),
        f.at(BEHIND + 4.6, -0.2, 0.156),
    ];
    b.quad(red, q);
}

/// Grooved concrete wall between riders and car traffic.
fn barrier(b: &mut Builder, p: &Palette, f: &Place, fine: bool) {
    let wall = Skin::new(Surface::ConcreteWall.into(), WALL);
    let groove = p.painted(rgb(0x7d827e));
    let y = -WIDTH;
    let mut piece = |x0: f32, x1: f32, h0: f32, h1: f32| {
        // Faces cars, and then riders, the top, and the ends.
        let (out, inn) = (y - 0.34, y - 0.08);
        let q = |yy: f32, lean: f32| {
            [
                f.at(x0, yy + lean, 0.0),
                f.at(x1, yy + lean, 0.0),
                f.at(x1, yy, h1),
                f.at(x0, yy, h0),
            ]
        };
        b.quad(wall, q(out, -0.1));
        let r = q(inn, 0.0);
        b.quad(wall, [r[1], r[0], r[3], r[2]]);
        b.quad(
            wall,
            [
                f.at(x0, out, h0),
                f.at(x1, out, h1),
                f.at(x1, inn, h1),
                f.at(x0, inn, h0),
            ],
        );
        b.quad(
            wall,
            [
                f.at(x0, inn, 0.0),
                f.at(x0, out - 0.1, 0.0),
                f.at(x0, out, h0),
                f.at(x0, inn, h0),
            ],
        );
        b.quad(
            wall,
            [
                f.at(x1, out - 0.1, 0.0),
                f.at(x1, inn, 0.0),
                f.at(x1, inn, h1),
                f.at(x1, out, h1),
            ],
        );
        if fine {
            for i in 0..4 {
                let v = 0.42 + i as f32 * 0.14;
                if v + 0.05 > h0.min(h1) {
                    break;
                }
                let yy = |v: f32| out - 0.1 * (1.0 - v / h0) - 0.004;
                b.quad(
                    groove,
                    [
                        f.at(x0 + 0.1, yy(v), v),
                        f.at(x1 - 0.1, yy(v), v),
                        f.at(x1 - 0.1, yy(v + 0.035), v + 0.035),
                        f.at(x0 + 0.1, yy(v + 0.035), v + 0.035),
                    ],
                );
            }
        }
    };
    piece(BEHIND + 1.5, BEHIND + 4.6, 1.05, 0.95);
    piece(BEHIND + 6.0, BEHIND + 13.0, 0.9, 1.05);
    let mut x = BEHIND + 13.0;
    while x < AHEAD - 5.0 {
        piece(x, x + 3.0, 1.05, 1.05);
        x += 3.0;
    }
    piece(AHEAD - 5.0, AHEAD - 1.0, 1.05, 0.55);
    // Rounded nose.
    let n = if fine { 10 } else { 4 };
    let c = Vec2::new(BEHIND + 1.5, -WIDTH / 2.0 - 0.2);
    let nose = |i: usize, z: f32| {
        let a = PI / 2.0 + PI * i as f32 / n as f32;
        let r = WIDTH / 2.0 - 0.1;
        f.at(c.x + a.cos() * 1.1, c.y + a.sin() * r, z)
    };
    for i in 0..n {
        b.quad(
            wall,
            [
                nose(i + 1, 0.0),
                nose(i, 0.0),
                nose(i, 1.05),
                nose(i + 1, 1.05),
            ],
        );
        let mid = f.at(c.x, c.y, 1.05);
        b.tri(wall, [nose(i, 1.05), nose(i + 1, 1.05), mid]);
        b.quad(
            wall,
            [
                nose(i, 0.0),
                nose(i + 1, 0.0),
                nose(i + 1, 1.05),
                nose(i, 1.05),
            ],
        );
    }
    // White pipe rail on the wall at both ends, and glass fins between.
    let white = p.painted(rgb(0xeceeed));
    let yy = y - 0.2;
    let sides = if fine { 14 } else { 6 };
    for (a, z) in [(BEHIND + 6.6, BEHIND + 15.5), (1.5, AHEAD - 3.0)] {
        b.tube(
            white,
            f.at(a, yy, 1.22),
            f.at(z, yy, 1.22),
            0.13,
            0.13,
            sides,
            true,
        );
        if fine {
            let mut x = a + 0.6;
            while x < z {
                b.tube(
                    p.steel,
                    f.at(x, yy, 1.0),
                    f.at(x, yy, 1.12),
                    0.025,
                    0.025,
                    6,
                    false,
                );
                x += 1.5;
            }
        }
    }
    let mut x = BEHIND + 16.0;
    while x < 0.8 {
        b.bar(
            white,
            &f.lane(x, yy, 0.0),
            -0.03,
            0.03,
            1.0,
            2.65,
            -0.12,
            0.05,
            0,
        );
        if fine {
            let g = f.lane(x, yy, 0.0);
            b.rect(p.clear, &g, -1.05, -0.08, 1.12, 2.55, 0.0);
            // Frit in short dashes.
            let mut r = Rng::new((x * 7.0) as i64 as u64);
            for _ in 0..7 {
                let (u, v) = (r.range(-1.0, -0.3), r.range(1.2, 2.4));
                let k = p.sheeted(rgb(r.pick(&[0xf4f4f0, 0xf4f4f0, 0xe58a3a])));
                b.rect(k, &g, u, u + 0.16, v, v + 0.035, 0.004);
                b.rect(k, &g.flipped(), -u - 0.16, -u, v, v + 0.035, 0.004);
            }
        }
        x += 1.12;
    }
}

fn arch(b: &mut Builder, p: &Palette, f: &Place, fine: bool) {
    let white = p.painted(rgb(0xeff0ee));
    let sides = if fine { 16 } else { 6 };
    let n = if fine { 40 } else { 12 };
    let (x0, x1) = (1.6, -24.0);
    // The arch crosses the platform from the lane side to the wall.
    let on = |t: f32| {
        let a = PI * t;
        let x = (x0 + x1) / 2.0 + (x0 - x1) / 2.0 * a.cos();
        f.at(x, -0.95 - 2.0 * t, TOP + 6.6 * a.sin().powf(0.85))
    };
    let path: Vec<Vec3> = (0..=n).map(|i| on(i as f32 / n as f32)).collect();
    b.pipe(white, &path, 0.27, sides);
    // Roof, higher toward the bus.
    let (r0, r1) = (-1.5, -19.5);
    let (front, back) = ((-0.1, 3.95), (-WIDTH - 0.1, 3.25));
    let along = |x: f32, k: f32, lift: f32| {
        f.at(
            x,
            front.0 + (back.0 - front.0) * k,
            front.1 + (back.1 - front.1) * k + lift,
        )
    };
    let edge = if fine { 8 } else { 4 };
    for k in [0.0, 1.0] {
        b.pipe(white, &[along(r0, k, 0.0), along(r1, k, 0.0)], 0.09, edge);
    }
    b.tube(
        white,
        along(r0 + 1.2, 1.0, -0.3),
        along(r1 - 1.2, 1.0, -0.3),
        0.17,
        0.17,
        sides,
        true,
    );
    let bays = 9;
    let step = (r1 - r0) / bays as f32;
    let mut rng = Rng::new(f.o.x.to_bits() as u64);
    let glass = [0xe0662a, 0xc23b2c, 0xf0a63c, 0x2f8f8a, 0xd9d6c8, 0x8d9a94];
    for i in 0..=bays {
        let x = r0 + step * i as f32;
        b.pipe(
            white,
            &[along(x, 0.0, 0.0), along(x, 1.0, -0.05)],
            0.055,
            edge.min(6),
        );
        if i == bays {
            break;
        }
        b.pipe(
            white,
            &[
                along(x, (i % 2) as f32, -0.02),
                along(x + step, ((i + 1) % 2) as f32, -0.02),
            ],
            0.04,
            4,
        );
        let (m, k) = if fine { (4, 5) } else { (1, 1) };
        for j in 0..m {
            for l in 0..k {
                let (xa, xb) = (
                    x + step * j as f32 / m as f32,
                    x + step * (j + 1) as f32 / m as f32,
                );
                let (ka, kb) = (l as f32 / k as f32, (l + 1) as f32 / k as f32);
                let tint = rgb(if fine { rng.pick(&glass) } else { 0xc4683f });
                let q = [
                    along(xb, ka, 0.12),
                    along(xa, ka, 0.12),
                    along(xa, kb, 0.12),
                    along(xb, kb, 0.12),
                ];
                b.quad(Skin::new(p.frosted, tint), q);
            }
        }
        let lamp = p.lamp(Lamp::Ceiling);
        let c = |dx: f32, k: f32| along(x + step / 2.0 + dx, k, -0.06);
        b.quad(
            lamp,
            [c(-0.45, 0.42), c(0.45, 0.42), c(0.45, 0.45), c(-0.45, 0.45)],
        );
        b.quad(
            lamp,
            [c(0.45, 0.42), c(-0.45, 0.42), c(-0.45, 0.45), c(0.45, 0.45)],
        );
    }
    for x in [r0 - 1.5, (r0 + r1) / 2.0, r1 + 1.5] {
        b.tube(
            white,
            f.at(x, -WIDTH + 0.15, TOP),
            along(x, 0.93, -0.1),
            0.08,
            0.07,
            sides.min(10),
            false,
        );
    }
    if fine {
        // Cables hang the roof from the arch.
        for i in 1..bays * 2 {
            let x = r0 + step * i as f32 / 2.0;
            let t = ((2.0 * x - x0 - x1) / (x0 - x1)).clamp(-1.0, 1.0).acos() / PI;
            b.tube(p.steel, on(t), along(x, 0.5, 0.1), 0.012, 0.012, 4, false);
        }
    }
}

/// Tilted panel on a white pole with a lamp.
fn blade(b: &mut Builder, p: &Palette, f: &Place, x: f32, name: &str, fine: bool) {
    let white = p.painted(rgb(0xeceeed));
    let y = -WIDTH + 0.12;
    let g = f.oncoming(x, y, 0.0);
    b.bar(white, &g, -0.06, 0.06, 0.1, 5.6, -0.1, 0.1, skip::BOTTOM);
    // Lamp arm that tapers toward the lane.
    let arm = [
        g.at(0.06, 5.35, 0.0),
        g.at(0.06, 5.62, 0.0),
        g.at(-1.55, 5.82, 0.0),
    ];
    for d in [0.06, -0.06] {
        let q = arm.map(|v| v + g.n * d);
        b.tri(
            white,
            if d > 0.0 {
                [q[1], q[2], q[0]]
            } else {
                [q[0], q[2], q[1]]
            },
        );
    }
    let lamp = p.lamp(Lamp::Street);
    b.quad(
        lamp,
        [
            g.at(-0.3, 5.42, 0.05),
            g.at(-1.2, 5.7, 0.05),
            g.at(-1.2, 5.7, -0.05),
            g.at(-0.3, 5.42, -0.05),
        ],
    );
    let (u0, u1) = (-0.98, -0.1);
    let v0 = 3.05;
    for g in [
        g,
        Frame {
            r: -g.r,
            n: -g.n,
            ..g
        },
    ] {
        let sign = if g.n == f.oncoming(x, y, 0.0).n {
            1.0
        } else {
            -1.0
        };
        let (u0, u1) = if sign > 0.0 { (u0, u1) } else { (-u1, -u0) };
        let slant: f32 = 0.16 * sign;
        // The bottom and the top slope.
        b.quad(
            p.painted(PANEL),
            [
                g.at(u0, v0 + slant.max(0.0), 0.05),
                g.at(u1, v0 + (-slant).max(0.0), 0.05),
                g.at(u1, v0 + 1.95 + (-slant).max(0.0), 0.05),
                g.at(u0, v0 + 1.95 + slant.max(0.0), 0.05),
            ],
        );
        if !fine {
            continue;
        }
        let h = g.moved((u0 + u1) / 2.0, v0, 0.053);
        lynx(b, p, &h.moved(0.0, 1.22, 0.0), 0.66);
        let t = Text::new(Font::Sans, 0.2, NAVY);
        let w = p.label_within(b, &h.moved(-0.34, 0.9, 0.0), "LYN", &t, 0.46);
        let t = Text::new(Font::Sans, 0.2, ORANGE);
        p.label_within(b, &h.moved(-0.33 + w, 0.9, 0.0), "X", &t, 0.2);
        b.rect(p.sheeted(ORANGE), &h, -0.34, 0.02, 0.8, 0.815, 0.0);
        b.rect(p.sheeted(rgb(0x2f8f9a)), &h, 0.02, 0.34, 0.8, 0.815, 0.0);
        let t = Text::new(Font::Sans, 0.095, NAVY).align(Align::Center);
        let cross = name.trim_start_matches("Colfax & ");
        p.label(b, &h.moved(0.0, 0.62, 0.0), "Colfax &", &t);
        p.label_within(b, &h.moved(0.0, 0.48, 0.0), cross, &t, 0.76);
        p.logo(b, &h.moved(0.22, 0.27, 0.0), Logo::White, 0.07);
    }
}

/// Leaping cat, `w` meters wide, centered on the frame's origin.
fn lynx(b: &mut Builder, p: &Palette, f: &Frame, w: f32) {
    let ink = p.sheeted(NAVY);
    // Head with tufted ears, chest, back, haunch, tail, and legs.
    let shapes: [&[(f32, f32)]; 7] = [
        &[
            (0.04, 0.24),
            (0.2, 0.2),
            (0.33, 0.27),
            (0.3, 0.42),
            (0.17, 0.46),
            (0.05, 0.4),
        ],
        &[(0.06, 0.38), (0.14, 0.44), (0.05, 0.62)],
        &[(0.2, 0.44), (0.29, 0.41), (0.29, 0.6)],
        &[
            (-0.36, 0.1),
            (-0.18, 0.02),
            (0.1, 0.12),
            (0.2, 0.22),
            (0.08, 0.36),
            (-0.12, 0.3),
            (-0.32, 0.26),
        ],
        &[(-0.36, 0.1), (-0.32, 0.26), (-0.43, 0.32), (-0.5, 0.24)],
        &[
            (0.02, 0.1),
            (0.18, 0.2),
            (0.4, 0.1),
            (0.46, 0.03),
            (0.36, 0.02),
        ],
        &[
            (-0.36, 0.12),
            (-0.16, 0.04),
            (-0.2, -0.08),
            (-0.44, -0.14),
            (-0.5, -0.09),
            (-0.3, -0.02),
        ],
    ];
    for s in shapes {
        for i in 1..s.len() - 1 {
            let q = [s[0], s[i], s[i + 1]].map(|(x, y)| f.at(x * w, y * w, 0.0));
            b.tri(ink, q);
        }
    }
    for x in [0.13, 0.25] {
        b.rect(
            p.sheeted(PANEL),
            f,
            x * w - 0.012,
            x * w + 0.012,
            0.33 * w,
            0.35 * w,
            0.002,
        );
    }
}

fn furniture(b: &mut Builder, p: &Palette, f: &Place, name: &str, stop: &Stop, fine: bool) {
    let orange = p.painted(rgb(0xd9631f));
    for x in [-13.5, -10.8] {
        let g = f.lane(x, -WIDTH + 0.45, TOP);
        b.bar(orange, &g, -0.95, 0.95, 0.38, 0.47, -0.05, 0.42, 0);
        for u in [-0.95f32, -0.02, 0.91] {
            b.bar(orange, &g, u, u + 0.04, 0.0, 0.38, -0.05, 0.42, skip::CAPS);
        }
    }
    // Help column with a blue light.
    let g = f.oncoming(-0.2, -WIDTH + 0.45, TOP);
    b.bar(
        p.painted(DARK),
        &g,
        -0.14,
        0.14,
        0.0,
        2.35,
        -0.14,
        0.14,
        skip::BOTTOM,
    );
    b.sphere(p.lamp(Lamp::PanelBlue), g.at(0.0, 2.42, 0.0), 0.09, 10);
    // Cabinet at the end away from the crosswalk, and a trash can.
    let c = f.oncoming(BEHIND + 7.4, -1.9, 0.15);
    b.bar(
        p.steel,
        &c,
        -0.42,
        0.42,
        0.0,
        1.95,
        -0.35,
        0.35,
        skip::BOTTOM,
    );
    b.bar(
        p.steel,
        &c,
        -0.95,
        -0.46,
        0.0,
        1.15,
        -0.3,
        0.3,
        skip::BOTTOM,
    );
    b.tube(
        p.steel,
        f.at(0.6, -WIDTH + 0.5, TOP),
        f.at(0.6, -WIDTH + 0.5, TOP + 0.95),
        0.26,
        0.26,
        14,
        true,
    );
    // Keep-right sign over a striped marker on the nose.
    let n = f.oncoming(BEHIND + 1.0, -WIDTH / 2.0 - 0.2, 1.0);
    b.tube(
        galvanized(),
        n.at(0.0, 0.0, 0.0),
        n.at(0.0, 2.55, 0.0),
        0.03,
        0.03,
        6,
        true,
    );
    b.rect(p.sheeted(rgb(0x17181a)), &n, -0.15, 0.15, 0.2, 1.1, 0.04);
    for i in 0..6 {
        let v = 0.2 + i as f32 * 0.15;
        // Stripes slope down toward the side where traffic passes.
        b.quad(
            p.sheeted(rgb(0xf3b31c)),
            [
                n.at(-0.15, (v + 0.15).min(1.1), 0.043),
                n.at(0.15, v, 0.043),
                n.at(0.15, v + 0.075, 0.043),
                n.at(-0.15, (v + 0.225).min(1.1), 0.043),
            ],
        );
    }
    b.rect(p.sheeted(rgb(0x17181a)), &n, -0.31, 0.31, 1.75, 2.52, 0.04);
    b.rect(p.sheeted(WHITE), &n, -0.295, 0.295, 1.765, 2.505, 0.043);
    let ink = p.sheeted(rgb(0x17181a));
    b.rect(ink, &n, -0.2, -0.06, 2.2, 2.42, 0.045);
    b.tri(
        ink,
        [
            n.at(-0.2, 2.2, 0.045),
            n.at(-0.13, 2.06, 0.045),
            n.at(-0.06, 2.2, 0.045),
        ],
    );
    b.quad(
        ink,
        [
            n.at(-0.1, 1.82, 0.045),
            n.at(0.0, 1.82, 0.045),
            n.at(0.16, 2.1, 0.045),
            n.at(0.07, 2.13, 0.045),
        ],
    );
    b.rect(ink, &n, 0.07, 0.16, 2.1, 2.28, 0.045);
    b.tri(
        ink,
        [
            n.at(0.0, 2.27, 0.045),
            n.at(0.23, 2.27, 0.045),
            n.at(0.115, 2.45, 0.045),
        ],
    );
    if !fine {
        return;
    }
    for g in [g, g.flipped()] {
        let v = Frame {
            o: g.at(0.05, 2.1, 0.143),
            r: -g.up,
            up: g.r,
            n: g.n,
        };
        let t = Text::new(Font::Sans, 0.13, WHITE);
        p.label(b, &v, "EMERGENCY", &t);
    }
    // The name reads down a panel beside the arch.
    let q = f.oncoming(-22.8, -WIDTH + 0.1, TOP);
    b.bar(p.painted(PANEL), &q, -0.2, 0.2, 0.7, 3.4, -0.04, 0.04, 0);
    for g in [q, q.flipped()] {
        let v = Frame {
            o: g.at(-0.06, 3.3, 0.043),
            r: -g.up,
            up: g.r,
            n: g.n,
        };
        p.label_within(b, &v, name, &Text::new(Font::Sans, 0.2, NAVY), 2.5);
    }
    // Next bus, below the roof.
    let h = f.oncoming(-6.0, -1.6, 2.95);
    b.bar(p.painted(DARK), &h, -0.75, 0.75, 0.0, 0.32, -0.08, 0.08, 0);
    let t = Text::new(Font::Highway, 0.13, rgb(0xffa21e)).ink(Ink::Lit);
    for g in [h, h.flipped()] {
        if let Some(c) = stop.routes.first() {
            let line = format!("{} {}", c.route, super::stops::title(&c.headsign));
            p.label_within(b, &g.moved(-0.68, 0.1, 0.083), &line, &t, 1.0);
        }
        p.label(
            b,
            &g.moved(0.68, 0.1, 0.083),
            "7 min",
            &t.align(Align::Right),
        );
    }
    // Map case on the wall.
    let m = f.lane(-17.0, -WIDTH + 0.02, TOP);
    b.bar(
        p.painted(PANEL),
        &m,
        -0.55,
        0.55,
        0.75,
        2.25,
        -0.03,
        0.03,
        0,
    );
    let t = Text::new(Font::Sans, 0.09, NAVY);
    p.label_within(b, &m.moved(-0.48, 2.08, 0.033), name, &t, 0.95);
    b.rect(p.sheeted(rgb(0xb98a5a)), &m, -0.45, 0.42, 1.74, 1.75, 0.033);
    for i in 0..9 {
        let u = -0.42 + i as f32 * 0.1;
        b.rect(p.sheeted(NAVY), &m, u, u + 0.008, 1.62, 1.9, 0.034);
    }
    b.rect(p.sheeted(rgb(0xeef0f0)), &m, -0.5, 0.2, 0.8, 1.45, 0.033);
    b.rect(p.sheeted(NAVY), &m, 0.22, 0.5, 0.8, 1.45, 0.033);
}
