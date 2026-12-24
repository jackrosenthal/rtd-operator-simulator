//! What stands around the airport's buildings: jet bridges, aircraft, signs,
//! and the timbers beside the station.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::stage::{Stage, plan};
use crate::buildings::airport::bands;
use crate::kit::{Frame, Rng, Skin, WHITE, polygon, rgb, skip};
use crate::palette::{Align, Font, Ink, Text};

/// Jet bridge from lidar: where the bridge leaves the wall and where the cab
/// stands, in meters east; and whether an aircraft that needs a long bridge
/// parks there.
type Gate = (i16, i16, bool);

struct Concourse {
    /// Colors of fins, and of the bodies below.
    tails: &'static [[u32; 2]],

    /// Walls that face south and north, in meters north.
    walls: [f32; 2],
    south: &'static [Gate],
    north: &'static [Gate],
}

const A: Concourse = Concourse {
    tails: &[
        [0x2f7a4a, 0xf2f3f2],
        [0x2f7a4a, 0xf2f3f2],
        [0x1d3f8f, 0xf2f3f2],
    ],
    walls: [-24.0, 21.0],
    south: &[
        (-580, -572, true),
        (-530, -522, true),
        (-480, -472, true),
        (-430, -422, true),
        (-380, -372, true),
        (-330, -322, true),
        (-235, -211, true),
        (-164, -152, true),
        (-132, -121, false),
        (-91, -78, false),
        (64, 61, true),
        (128, 147, true),
        (230, 240, false),
        (260, 275, false),
    ],
    north: &[
        (-580, -588, true),
        (-530, -538, true),
        (-480, -488, true),
        (-430, -438, true),
        (-380, -388, true),
        (-330, -338, true),
        (-229, -238, true),
        (-151, -189, true),
        (-116, -116, false),
        (-82, -86, false),
        (86, 78, true),
        (147, 129, true),
        (244, 241, false),
    ],
};

const B: Concourse = Concourse {
    tails: &[
        [0x1d3f8f, 0xf2f3f2],
        [0x1d3f8f, 0xf2f3f2],
        [0x1f4fae, 0xe9ebec],
    ],
    walls: [-23.0, 22.0],
    south: &[
        (-496, -497, true),
        (-447, -453, false),
        (-425, -413, true),
        (-379, -368, false),
        (-357, -359, false),
        (-303, -304, true),
        (-271, -262, false),
        (-215, -214, true),
        (-166, -161, false),
        (-98, -73, true),
        (63, 77, true),
        (136, 146, true),
        (177, 191, true),
        (251, 247, true),
        (283, 282, true),
        (319, 322, true),
        (339, 354, true),
        (422, 426, true),
        (492, 496, true),
    ],
    north: &[
        (-473, -481, false),
        (-439, -439, false),
        (-379, -388, false),
        (-329, -339, true),
        (-283, -297, true),
        (-245, -257, false),
        (-215, -213, true),
        (-151, -159, true),
        (-81, -104, true),
        (-53, -60, true),
        (101, 74, true),
        (131, 116, true),
        (177, 159, true),
        (225, 215, false),
        (273, 259, true),
        (303, 297, false),
        (336, 333, true),
        (385, 366, true),
        (407, 404, true),
        (470, 467, true),
    ],
};

const C: Concourse = Concourse {
    tails: &[
        [0xe2592c, 0x2c4c9c],
        [0xe2592c, 0x2c4c9c],
        [0xa32a30, 0xd9dcde],
    ],
    walls: [-23.0, 22.0],
    south: &[
        (-314, -306, true),
        (-276, -273, false),
        (-218, -215, true),
        (-164, -168, false),
        (-138, -134, false),
        (-64, -52, true),
        (70, 62, true),
        (117, 130, true),
        (173, 191, true),
        (238, 266, true),
    ],
    north: &[
        (-296, -296, false),
        (-247, -263, true),
        (-214, -221, true),
        (-152, -157, false),
        (-112, -122, true),
        (-76, -82, true),
        (107, 99, true),
        (178, 190, true),
        (231, 231, true),
    ],
};

/// Boxes of Concourse C, which the map leaves out: west, east, south, and
/// north sides, and the height over the apron.
const HALLS: [[f32; 5]; 9] = [
    [-345.0, 560.0, -23.0, 22.0, 13.0],
    [-225.0, -155.0, -25.0, 25.0, 15.5],
    [-58.0, -34.0, -28.0, 28.0, 16.0],
    [45.0, 65.0, -28.0, 28.0, 16.0],
    [-34.0, 45.0, -46.0, 52.0, 14.5],
    [-22.0, 34.0, -26.0, 26.0, 19.0],
    [-12.0, 26.0, -16.0, 16.0, 23.0],
    [168.0, 235.0, -25.0, 25.0, 16.0],
    [332.0, 384.0, -25.0, 24.0, 17.5],
];

pub fn concourse(s: &mut Stage) {
    let which = match s.entry.id.as_str() {
        "dia-concourse-a" => A,
        "dia-concourse-b" => B,
        _ => {
            for [w, e, a, z, h] in HALLS {
                hall(s, [w, e, a, z], h);
            }
            C
        }
    };
    let mut rng = Rng::new(0xde4);
    for (gates, side) in [(which.south, -1.0f32), (which.north, 1.0)] {
        let wall = which.walls[usize::from(side > 0.0)];
        apron(s, wall, side);
        for &(root, cab, long) in gates {
            let reach = if long { 28.0 } else { 19.0 };
            let from = Vec2::new(root.into(), wall);
            let to = Vec2::new(cab.into(), wall + side * reach);
            jet_bridge(s, from, to, side);
            // Some gates stand empty.
            if rng.chance(0.84) {
                let k = if long { rng.range(1.0, 1.12) } else { 0.74 };
                // The left front door meets the cab.
                let nose = to + Vec2::new(side * -3.4 * k, side * -4.5 * k);
                let z = s.ground(nose);
                let at = Frame::facing(nose.extend(z), side * FRAC_PI_2);
                aircraft(s, &at, k, rng.pick(which.tails));
            }
        }
    }
}

/// Concrete beside a concourse, which the map leaves as grass.
fn apron(s: &mut Stage, wall: f32, side: f32) {
    let concrete = s.tint(Surface::ConcreteRoad, 0xb5afa3);
    let step = if s.far() { 80.0 } else { 20.0 };
    let half = s.entry.size[0] / 2.0;
    let across = [0.0, 30.0, 60.0, 90.0].map(|d| wall + side * d);
    let at = |s: &Stage, x: f32, y: f32| {
        let p = Vec2::new(x, y);
        p.extend(s.ground(p) + 0.3)
    };
    let mut x = -half;
    while x < half {
        for w in across.windows(2) {
            let (a, b) = (w[0].min(w[1]), w[0].max(w[1]));
            let q = [(x, a), (x + step, a), (x + step, b), (x, b)].map(|(x, y)| at(s, x, y));
            s.b.quad(concrete, q);
        }
        x += step;
    }
}

fn hall(s: &mut Stage, [w, e, a, z]: [f32; 4], h: f32) {
    let f = Frame::facing(Vec3::ZERO, -FRAC_PI_2);
    let ring = plan(&f, [w, e], [-z, -a]);
    for i in 0..4 {
        let (p, q) = (ring[i], ring[(i + 1) % 4]);
        let wall = Frame::wall(p.extend(0.0), q.extend(0.0));
        bands(&mut s.b, s.p, &wall, p.distance(q), -1.0, h);
    }
    let roof = s.tint(Surface::RoofMembrane, 0xe8e6df);
    s.b.floor(roof, &polygon(&ring), h, true);
}

/// Covered bridge that turns toward the aircraft's door.
fn jet_bridge(s: &mut Stage, from: Vec2, to: Vec2, side: f32) {
    let skin = s.paint(0xdfe0dd);
    let dark = s.matte(0x3a3d40);
    let elbow = from + Vec2::Y * side * (to.y - from.y).abs() * 0.4;
    let z = |p: Vec2, v: f32| p.extend(s.ground(p) + v);
    let path = [z(from, 4.9), z(elbow, 4.6), z(to, 3.9)];
    let mut tube = |a: Vec3, b: Vec3, half: f32, tall: f32| {
        let r = (b - a).truncate().normalize_or(Vec2::X).perp().extend(0.0) * half;
        let up = Vec3::Z * tall;
        let [p, q] = [a, b].map(|c| [c - r, c + r, c + r + up, c - r + up]);
        s.b.quad(skin, [q[0], p[0], p[3], q[3]]);
        s.b.quad(skin, [p[1], q[1], q[2], p[2]]);
        s.b.quad(skin, [p[3], p[2], q[2], q[3]]);
        s.b.quad(dark, [p[1], p[0], q[0], q[1]]);
        s.b.quad(dark, [q[0], q[3], q[2], q[1]]);
    };
    tube(path[0], path[1], 1.4, 2.7);
    tube(path[1], path[2], 1.6, 2.9);
    if s.far() {
        return;
    }
    let steel = s.paint(0x9a9ea0);
    for (p, r) in [(elbow, 0.45), (elbow.lerp(to, 0.75), 0.3)] {
        let g = s.ground(p);
        s.b.tube(steel, p.extend(g), p.extend(g + 4.4), r, r, 6, false);
    }
}

/// Narrow-body airliner, 38 m long at scale 1, with the nose at the frame's
/// origin, and the tail toward `n`.
fn aircraft(s: &mut Stage, at: &Frame, k: f32, [fin, body]: [u32; 2]) {
    let (skin, fin) = (s.paint(body), s.paint(fin));
    let wing = s.paint(0xc3c7ca);
    let engine = s.paint(body);
    let p = |u: f32, v: f32, d: f32| at.at(u * k, v * k, d * k);
    let sides = if s.far() { 5 } else { 10 };
    // Height and radius of the body behind the nose.
    let hull: &[[f32; 3]] = if s.far() {
        &[
            [0.0, 3.1, 0.3],
            [4.0, 3.6, 2.0],
            [26.0, 3.6, 2.0],
            [37.5, 4.7, 0.35],
        ]
    } else {
        &[
            [0.0, 3.1, 0.15],
            [0.9, 3.2, 0.95],
            [2.4, 3.4, 1.6],
            [4.6, 3.6, 2.0],
            [25.5, 3.6, 2.0],
            [31.5, 4.0, 1.4],
            [37.5, 4.7, 0.35],
        ]
    };
    for w in hull.windows(2) {
        let [[d0, v0, r0], [d1, v1, r1]] = [w[0], w[1]];
        s.b.tube(
            skin,
            p(0.0, v0, d0),
            p(0.0, v1, d1),
            r0 * k,
            r1 * k,
            sides,
            false,
        );
    }
    // Upper and lower faces of a thin surface.
    let mut slab = |c: Skin, q: [[f32; 3]; 4], t: Vec3| {
        let [a, b, d, e] = q.map(|[u, v, d]| p(u, v, d));
        s.b.quad(c, [a + t, b + t, d + t, e + t]);
        s.b.quad(c, [e - t, d - t, b - t, a - t]);
    };
    for m in [-1.0f32, 1.0] {
        let turn = |mut q: [[f32; 3]; 4]| {
            if m < 0.0 {
                q.reverse();
            }
            q
        };
        let up = Vec3::Z * 0.18;
        slab(
            wing,
            turn([
                [m * 1.6, 2.7, 19.6],
                [m * 17.6, 3.9, 22.4],
                [m * 17.6, 3.9, 20.8],
                [m * 1.6, 2.7, 12.4],
            ]),
            up,
        );
        slab(
            wing,
            turn([
                [m * 0.6, 4.8, 36.6],
                [m * 6.8, 5.2, 37.4],
                [m * 6.8, 5.2, 35.8],
                [m * 0.6, 4.8, 32.6],
            ]),
            up * 0.6,
        );
        let side = at.r * 0.12;
        let winglet = [
            [m * 17.6, 3.9, 20.8],
            [m * 17.6, 3.9, 22.4],
            [m * 18.0, 6.2, 23.4],
            [m * 18.0, 6.2, 22.4],
        ];
        slab(fin, turn(winglet).map(|q| q), side);
    }
    let tail = [
        [0.0, 5.4, 30.2],
        [0.0, 5.2, 36.4],
        [0.0, 12.0, 38.4],
        [0.0, 12.0, 36.2],
    ];
    slab(fin, tail, -at.r * 0.15);
    let dark = s.matte(0x24272a);
    for m in [-1.0f32, 1.0] {
        let (a, b) = (p(m * 5.6, 1.7, 11.6), p(m * 5.6, 1.9, 15.8));
        s.b.tube(engine, a, b, 1.05 * k, 0.7 * k, sides, true);
        if s.far() {
            continue;
        }
        s.b.disc(dark, a - at.n * 0.02, -at.n, 0.9 * k, sides);
        s.b.tube(
            dark,
            p(m * 2.6, 0.0, 18.2),
            p(m * 2.6, 2.4, 18.2),
            0.5 * k,
            0.2 * k,
            5,
            false,
        );
    }
    if s.far() {
        return;
    }
    s.b.tube(
        dark,
        p(0.0, 0.0, 4.4),
        p(0.0, 2.0, 4.4),
        0.35 * k,
        0.15 * k,
        5,
        false,
    );
    // Windshield and cabin windows.
    for g in [*at, at.flipped()] {
        let m = g.r.dot(at.r);
        let side = Frame {
            o: at.o,
            r: at.n * m,
            up: at.up,
            n: at.r * -m,
        };
        let (u0, u1) = (5.0 * k, 27.0 * k);
        let r = if m > 0.0 { [u0, u1] } else { [-u1, -u0] };
        s.b.rect(dark, &side, r[0], r[1], 4.0 * k, 4.32 * k, 1.98 * k);
    }
}

/// Patrick Marold's "Shadow Array": beetle-killed spruce logs, two to a line,
/// on both slopes above the tracks.
pub fn shadow_array(s: &mut Stage) {
    /// Meters north, and the west and east ends of the line there.
    type Outline = &'static [[f32; 3]];
    const WEST: Outline = &[
        [59.5, -43.5, -35.5],
        [48.0, -59.0, -31.5],
        [35.5, -68.0, -33.0],
        [18.0, -74.0, -34.0],
        [-18.0, -76.5, -38.0],
        [-54.0, -74.0, -40.0],
        [-82.0, -68.0, -36.0],
        [-104.0, -60.5, -31.5],
        [-122.0, -53.5, -31.5],
    ];
    const EAST: Outline = &[
        [35.5, 33.0, 39.5],
        [7.0, 31.0, 55.5],
        [-18.0, 30.5, 68.0],
        [-43.0, 30.5, 72.5],
        [-64.0, 32.0, 75.0],
        [-89.0, 37.5, 76.0],
        [-122.0, 45.0, 76.5],
    ];
    const SPACING: f32 = 3.05;
    let wood = [0x8f8778, 0x9b9282, 0x857c6e].map(|c| s.tint(Surface::WoodPlanks, c));
    let steel = s.matte(0x3c342e);
    let far = s.far();
    for (outline, uphill) in [(WEST, -1.0f32), (EAST, 1.0)] {
        let mut y = outline[0][0];
        let mut i = 0usize;
        while let Some(w) = outline.windows(2).find(|w| y <= w[0][0] && y > w[1][0]) {
            let t = (w[0][0] - y) / (w[0][0] - w[1][0]);
            let [x0, x1] = [1, 2].map(|k| w[0][k] + (w[1][k] - w[0][k]) * t);
            let (low, high) = if uphill < 0.0 { (x1, x0) } else { (x0, x1) };
            let ground: [f32; 9] = std::array::from_fn(|k| {
                s.ground(Vec2::new(low + (high - low) * k as f32 / 8.0, y))
            });
            // The upper ends stand clear of the ridge.
            let (z0, z1) = (ground[0] + 0.6, ground[8] + 1.7);
            let line = |k: f32| z0 + (z1 - z0) * k;
            let lift = (0..9)
                .map(|k| ground[k] + 0.35 - line(k as f32 / 8.0))
                .fold(0.0, f32::max);
            let at = |k: f32| Vec3::new(low + (high - low) * k, y, line(k) + lift);
            let sides = if far { 3 } else { 6 };
            let skin = wood[i % 3];
            s.b.tube(skin, at(0.0), at(0.5), 0.19, 0.15, sides, !far);
            s.b.tube(skin, at(0.5), at(1.0), 0.19, 0.14, sides, !far);
            if !far {
                for k in [1, 3, 5, 7] {
                    let p = at(k as f32 / 8.0);
                    s.b.tube(steel, p.with_z(ground[k] - 0.2), p, 0.05, 0.05, 4, false);
                }
            }
            y -= SPACING;
            i += 1;
        }
    }
}

/// Blue panel of a guide sign: the left edge, bottom, width, and height, and
/// the lines of text, each with a symbol before.
struct Panel {
    at: [f32; 4],
    lines: &'static [(char, &'static str)],
    /// Arrows along the bottom, in degrees from straight up.
    arrows: &'static [f32],
    note: &'static str,
}

/// Guide signs over the roads to the west side of the terminal.
pub fn guide_signs(s: &mut Stage) {
    let first = [
        Panel {
            at: [6.1, 5.4, 6.7, 4.4],
            lines: &[('A', "Arrivals"), ('P', "Hourly"), (' ', "Premium Reserve")],
            arrows: &[180.0, 180.0],
            note: "CLEARANCE 9'-6\"",
        },
        Panel {
            at: [15.4, 5.3, 6.0, 4.4],
            lines: &[('D', "Departures")],
            arrows: &[45.0, 45.0],
            note: "",
        },
    ];
    gantry(
        s,
        [Vec2::new(14.5, -20.5), Vec2::new(39.6, -19.2)],
        10.4,
        &first,
    );
    let second = [
        Panel {
            at: [1.6, 5.4, 5.6, 2.6],
            lines: &[('P', "Hourly")],
            arrows: &[180.0],
            note: "",
        },
        Panel {
            at: [7.6, 5.4, 5.6, 2.6],
            lines: &[('D', "Departures")],
            arrows: &[180.0],
            note: "",
        },
    ];
    gantry(
        s,
        [Vec2::new(25.3, 204.6), Vec2::new(41.3, 202.0)],
        8.0,
        &second,
    );
    gantry(
        s,
        [Vec2::new(225.6, 119.2), Vec2::new(243.9, 119.2)],
        8.6,
        &[],
    );
}

/// Steel frame across a road, for drivers who come from the south.
fn gantry(s: &mut Stage, ends: [Vec2; 2], top: f32, panels: &[Panel]) {
    let steel = s.paint(0x8b9093);
    let z = ends
        .map(|p| s.ground(p))
        .into_iter()
        .fold(f32::MIN, f32::max);
    let f = Frame::wall(ends[0].extend(z), ends[1].extend(z));
    let len = ends[0].distance(ends[1]);
    let low = top - if len > 20.0 { 3.4 } else { 1.8 };
    for (i, u) in [0.0, len].into_iter().enumerate() {
        let foot = s.ground(ends[i]) - z - 0.3;
        s.b.bar(
            steel,
            &f,
            u - 0.28,
            u + 0.28,
            foot,
            top + 0.3,
            -0.28,
            0.28,
            skip::BOTTOM,
        );
    }
    for v in [low, top] {
        s.b.bar(
            steel,
            &f,
            0.0,
            len,
            v - 0.15,
            v + 0.15,
            -0.15,
            0.15,
            skip::ENDS,
        );
    }
    let bays = (len / 3.0).round() as u32;
    for i in 1..bays {
        let u = len * i as f32 / bays as f32;
        s.b.bar(
            steel,
            &f,
            u - 0.08,
            u + 0.08,
            low,
            top,
            -0.08,
            0.08,
            skip::CAPS,
        );
    }
    let blue = s.paint(0x1c4fa8);
    let white = s.paint(0xf4f6f7);
    for p in panels {
        let [u, v, w, h] = p.at;
        s.b.bar(steel, &f, u, u + w, v, v + h, 0.2, 0.3, 0);
        s.b.rect(white, &f, u, u + w, v, v + h, 0.31);
        s.b.rect(
            blue,
            &f,
            u + 0.07,
            u + w - 0.07,
            v + 0.07,
            v + h - 0.07,
            0.32,
        );
        if s.far() {
            continue;
        }
        let ink = |h: f32, a: Align| {
            Text::new(Font::Sans, h, WHITE)
                .align(a)
                .ink(Ink::Reflective)
        };
        let mut line = v + h - 1.15;
        for (icon, text) in p.lines {
            let tall = if *icon == ' ' { 0.5 } else { 0.68 };
            let g = |x: f32| u + 0.4 + x;
            match icon {
                ' ' => {}
                'P' => {
                    s.b.rect(white, &f, g(0.0), g(0.75), line - 0.08, line + 0.67, 0.33);
                    let t = Text::new(Font::Sans, 0.62, rgb(0x1c4fa8));
                    s.p.write(&mut s.b, &f, t, [g(0.375), line, 0.34], "P");
                }
                _ => {
                    s.b.rect(white, &f, g(0.0), g(0.75), line - 0.08, line + 0.67, 0.33);
                    let down = *icon == 'A';
                    plane_symbol(s, &f, [g(0.375), line + 0.3], down);
                }
            }
            let at = [u + 1.45, line, 0.34];
            s.p.write_within(&mut s.b, &f, ink(tall, Align::Left), at, w - 1.7, text);
            line -= 1.0;
        }
        if !p.note.is_empty() {
            let at = [u + w / 2.0, v + 0.42, 0.34];
            s.p.write_within(&mut s.b, &f, ink(0.42, Align::Center), at, w - 2.4, p.note);
        }
        let n = p.arrows.len();
        for (i, turn) in p.arrows.iter().enumerate() {
            let x = if n == 1 { 0.5 } else { 0.13 + 0.74 * i as f32 };
            arrow(s, &f, [u + w * x, v + 0.55], *turn);
        }
    }
}

/// Quad on a sign from four corners, turned about a point.
fn mark(s: &mut Stage, skin: Skin, f: &Frame, c: [f32; 2], turn: f32, q: [[f32; 2]; 4]) {
    let (sin, cos) = turn.to_radians().sin_cos();
    let at = q.map(|[x, y]| f.at(c[0] + x * cos + y * sin, c[1] + y * cos - x * sin, 0.345));
    s.b.quad(skin, at);
}

fn arrow(s: &mut Stage, f: &Frame, c: [f32; 2], turn: f32) {
    let white = s.paint(0xf4f6f7);
    mark(
        s,
        white,
        f,
        c,
        turn,
        [[-0.05, -0.36], [0.05, -0.36], [0.05, 0.3], [-0.05, 0.3]],
    );
    for m in [-1.0f32, 1.0] {
        let mut q = [[0.0, 0.36], [0.0, 0.22], [m * 0.26, -0.04], [m * 0.26, 0.1]];
        if m > 0.0 {
            q.reverse();
        }
        q.reverse();
        mark(s, white, f, c, turn, q);
    }
}

fn plane_symbol(s: &mut Stage, f: &Frame, c: [f32; 2], down: bool) {
    let blue = s.paint(0x1c4fa8);
    let turn = if down { 115.0 } else { 65.0 };
    mark(
        s,
        blue,
        f,
        c,
        turn,
        [[-0.045, -0.28], [0.045, -0.28], [0.045, 0.3], [-0.045, 0.3]],
    );
    mark(
        s,
        blue,
        f,
        c,
        turn,
        [[-0.04, -0.12], [0.3, -0.12], [0.04, 0.1], [-0.04, 0.1]],
    );
    mark(
        s,
        blue,
        f,
        c,
        turn,
        [[-0.3, -0.12], [0.04, -0.12], [0.04, 0.1], [-0.04, 0.1]],
    );
    mark(
        s,
        blue,
        f,
        c,
        turn,
        [[-0.12, -0.3], [0.12, -0.3], [0.04, -0.18], [-0.04, -0.18]],
    );
}
