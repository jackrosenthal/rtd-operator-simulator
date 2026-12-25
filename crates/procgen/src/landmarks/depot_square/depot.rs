//! Boulder's depot of 1890: sandstone below a deep hipped roof with red eaves
//! and a cupola.  Moved here in 2008, restored, and last used as a restaurant.

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::super::massing::clip;
use super::super::stage::Stage;
use crate::facades::{Fill, Opening, Window, punched};
use crate::kit::{Frame, Skin, area, polygon, rgb, skip};
use crate::palette::{Glass, Lamp};

/// South corner of the main block's axis, and the way along the ridge.
const START: Vec2 = Vec2::new(15.25, 5.7);
const ALONG: Vec2 = Vec2::new(0.643, 0.766);
const LONG: f32 = 28.6;
const HALF: f32 = 5.93;
const FLOOR: f32 = 1.05;
const EAVE: f32 = 4.45;
const OVERHANG: f32 = 1.25;
/// Rise of the roof per meter from the eave.
const PITCH: f32 = 0.6;

const EAVES: u32 = 0xa83a2c;
const GREEN: u32 = 0x3f4b46;

/// `t` meters along the ridge, and `s` meters to the southeast.
fn at(t: f32, s: f32) -> Vec2 {
    START + ALONG * t - ALONG.perp() * s
}

struct Skins {
    stone: Skin,
    slate: Skin,
    eaves: Skin,
    green: Skin,
}

pub fn draw(s: &mut Stage) {
    let k = Skins {
        stone: s.tint(Surface::Stone, 0xb79c7a),
        slate: s.tint(Surface::RoofShingle, 0x54565a),
        eaves: s.paint(EAVES),
        green: s.paint(GREEN),
    };
    walls(s, &k);
    // Main block, bay window to the tracks, and the porch to the northwest.
    let main = [
        at(0.0, HALF),
        at(LONG, HALF),
        at(LONG, -HALF),
        at(0.0, -HALF),
    ];
    let bay = [
        at(6.4, 4.0),
        at(6.4, 6.6),
        at(8.4, 8.5),
        at(12.6, 8.5),
        at(14.6, 6.6),
        at(14.6, 4.0),
    ];
    let porch = [
        at(11.6, -4.0),
        at(18.0, -4.0),
        at(18.0, -12.7),
        at(11.6, -12.7),
    ];
    hip(s, &k, &main, EAVE);
    hip(s, &k, &bay, EAVE - 0.1);
    hip(s, &k, &porch, EAVE - 0.05);
    cupola(s, &k);
    if s.far() {
        return;
    }
    for t in [11.9, 14.8, 17.7] {
        for d in [-9.3, -12.4] {
            let foot = at(t, d);
            let z = s.ground(foot) - 0.2;
            s.b.tube(
                k.green,
                foot.extend(z),
                foot.extend(EAVE),
                0.11,
                0.09,
                8,
                false,
            );
        }
    }
    if s.near() {
        patio(s, &k);
    }
    let warm = rtd_render::kelvin(2900.0);
    for (t, d) in [(-1.0, 0.0), (14.8, -10.5), (-0.5, 6.6)] {
        s.lamp(at(t, d).extend(3.6), warm, 60.0, 8.0);
    }
}

fn walls(s: &mut Stage, k: &Skins) {
    let sash = |across, down| {
        let window = Window::new(Glass::Home, rgb(GREEN), across, down);
        Fill::Window(window.trimmed(k.green))
    };
    let door = Fill::Door {
        color: rgb(GREEN),
        light: true,
    };
    let low = FLOOR + 1.0;
    // Counterclockwise from the south corner.
    let sides: [(Vec2, Vec2, Vec<Opening>); 9] = [
        (
            at(0.0, HALF),
            at(6.4, HALF),
            vec![Opening::new(3.2, 1.3, low, 1.9, sash(2, 2))],
        ),
        (at(6.4, HALF), at(6.4, 6.6), vec![]),
        (
            at(6.4, 6.6),
            at(8.4, 8.5),
            vec![Opening::new(1.38, 1.3, low, 2.0, sash(2, 2))],
        ),
        (
            at(8.4, 8.5),
            at(12.6, 8.5),
            vec![
                Opening::new(1.1, 1.2, low, 2.0, sash(2, 2)),
                Opening::new(3.1, 1.2, low, 2.0, sash(2, 2)),
            ],
        ),
        (
            at(12.6, 8.5),
            at(14.6, 6.6),
            vec![Opening::new(1.38, 1.3, low, 2.0, sash(2, 2))],
        ),
        (
            at(14.6, HALF),
            at(LONG, HALF),
            vec![
                Opening::new(2.2, 1.3, low, 1.9, sash(2, 2)),
                Opening::new(5.8, 2.6, FLOOR, 2.7, door),
                Opening::new(9.0, 1.3, low, 1.9, sash(2, 2)),
                Opening::new(11.8, 1.3, low, 1.9, sash(2, 2)),
            ],
        ),
        (
            at(LONG, HALF),
            at(LONG, -HALF),
            vec![
                Opening::new(3.0, 1.3, low, 1.9, sash(2, 2)),
                Opening::new(5.9, 2.8, FLOOR, 2.8, sash(3, 3)),
                Opening::new(8.9, 1.3, low, 1.9, sash(2, 2)),
            ],
        ),
        (
            at(LONG, -HALF),
            at(0.0, -HALF),
            vec![
                Opening::new(3.0, 1.3, low, 1.9, sash(2, 2)),
                Opening::new(7.0, 1.3, low, 1.9, sash(2, 2)),
                Opening::new(12.2, 1.3, FLOOR, 2.7, door),
                Opening::new(15.4, 1.4, low, 1.9, sash(2, 2)),
                Opening::new(20.4, 1.3, low, 1.9, sash(2, 2)),
                Opening::new(25.0, 1.3, low, 1.9, sash(2, 2)),
            ],
        ),
        (
            at(0.0, -HALF),
            at(0.0, HALF),
            vec![
                Opening::new(2.2, 0.95, low + 0.55, 1.25, sash(2, 1)),
                Opening::new(3.9, 0.95, low + 0.55, 1.25, sash(2, 1)),
                Opening::new(6.4, 1.05, FLOOR, 2.9, door),
                Opening::new(8.4, 1.05, low + 0.55, 1.25, sash(2, 1)),
            ],
        ),
    ];
    let detail = s.detail;
    for (a, z, open) in sides {
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        let len = a.distance(z);
        punched(
            &mut s.b,
            s.p,
            &f,
            k.stone,
            [0.0, len, -0.6, EAVE],
            &open,
            detail,
        );
        if s.near() {
            // Rough blocks stand out at the foot and the corners.
            s.b.bar(k.stone, &f, 0.0, len, -0.6, FLOOR, 0.0, 0.12, skip::BACK);
            for (u0, u1) in [(0.0, 0.55), (len - 0.55, len)] {
                for i in 0..5 {
                    let v = FLOOR + 0.7 * i as f32;
                    s.b.bar(
                        k.stone,
                        &f,
                        u0,
                        u1,
                        v + 0.03,
                        v + 0.6,
                        0.0,
                        0.09,
                        skip::BACK,
                    );
                }
            }
        }
    }
}

/// Hipped roof whose planes all rise at [`PITCH`] from eaves beyond the walls.
fn hip(s: &mut Stage, k: &Skins, ring: &[Vec2], eave: f32) {
    let n = ring.len();
    let wide: Vec<Vec2> = crate::kit::inset(ring, -OVERHANG);
    // Distance into the roof from the eave of side `i`.
    let planes: Vec<(Vec2, f32)> = (0..n)
        .map(|i| {
            let (a, z) = (wide[i], wide[(i + 1) % n]);
            let inward = (z - a).normalize().perp();
            (inward, -inward.dot(a))
        })
        .collect();
    for i in 0..n {
        let (normal, c) = planes[i];
        let mut piece = wide.clone();
        for (j, (m, d)) in planes.iter().enumerate() {
            if i != j {
                piece = clip(&piece, *m - normal, d - c);
            }
        }
        if piece.len() < 3 || area(&piece).abs() < 0.01 {
            continue;
        }
        let rise = |p: Vec2| eave + PITCH * (normal.dot(p) + c);
        s.b.sloped(k.slate, &polygon(&piece), rise, true);
    }
    s.b.floor(k.green, &polygon(&wide), eave - 0.02, false);
    s.b.band(k.eaves, &wide, eave - 0.28, eave);
    if s.near() {
        let gutter = crate::kit::inset(&wide, -0.14);
        s.b.band(k.eaves, &gutter, eave - 0.12, eave + 0.02);
        for i in 0..n {
            let j = (i + 1) % n;
            let q = [gutter[i], gutter[j], wide[j], wide[i]];
            s.b.quad(k.eaves, q.map(|p| p.extend(eave)));
            let q = [wide[i], wide[j], gutter[j], gutter[i]];
            s.b.quad(k.eaves, q.map(|p| p.extend(eave - 0.12)));
        }
    }
}

fn cupola(s: &mut Stage, k: &Skins) {
    let c = at(10.5, 0.0);
    let square = |half: f32| -> Vec<Vec2> {
        [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
            .map(|(t, d)| at(10.5 + t * half, d * half))
            .into()
    };
    // Shingles flare out from the box to the roof.
    let flare = |s: &mut Stage, skin: Skin, [h0, h1]: [f32; 2], [z0, z1]: [f32; 2]| {
        let (low, high) = (square(h0), square(h1));
        for i in 0..4 {
            let j = (i + 1) % 4;
            let q = [
                low[i].extend(z0),
                low[j].extend(z0),
                high[j].extend(z1),
                high[i].extend(z1),
            ];
            s.b.quad(skin, q);
        }
    };
    flare(s, k.slate, [2.5, 1.7], [6.6, 8.1]);
    flare(s, k.slate, [1.7, 1.5], [8.1, 8.9]);
    s.b.band(k.green, &square(1.5), 8.9, 9.75);
    s.b.floor(k.green, &polygon(&square(2.35)), 9.75, false);
    s.b.band(k.eaves, &square(2.35), 9.75, 9.95);
    flare(s, k.eaves, [2.35, 2.2], [9.95, 10.0]);
    flare(s, k.slate, [2.2, 1.35], [10.0, 10.6]);
    flare(s, k.slate, [1.35, 0.2], [10.6, 11.3]);
    let sides = s.sides(0.3);
    let spire = [
        (0.22, 11.25),
        (0.1, 11.5),
        (0.13, 11.65),
        (0.05, 11.8),
        (0.0, 13.1),
    ];
    s.b.lathe(k.green, c.extend(0.0), &spire, sides);
    if s.near() {
        let panel = s.paint(0x5b6b64);
        let ring = square(1.5);
        for i in 0..4 {
            let f = Frame::wall(ring[i].extend(0.0), ring[(i + 1) % 4].extend(0.0));
            for j in 0..4 {
                let u = 0.18 + 0.68 * j as f32;
                s.b.rect(panel, &f, u, u + 0.55, 9.1, 9.6, 0.012);
            }
        }
    }
}

/// Fence with lamps on wires around the terrace, which stands empty.
fn patio(s: &mut Stage, k: &Skins) {
    let black = s.paint(0x232527);
    let line = [
        at(-1.2, 7.0),
        at(-5.0, 7.0),
        at(-5.0, -8.0),
        at(8.5, -13.5),
        at(10.4, -13.5),
    ];
    for w in line.windows(2) {
        let len = w[0].distance(w[1]);
        let n = (len / 2.4).ceil();
        for i in 0..n as u32 {
            let [a, z] = [i, i + 1].map(|i| {
                let p = w[0].lerp(w[1], i as f32 / n);
                p.extend(s.ground(p) + 0.05)
            });
            let up = Vec3::Z;
            for v in [0.12, 0.98] {
                s.b.pipe(black, &[a + up * v, z + up * v], 0.02, 4);
            }
            let bars = 14;
            for j in 1..bars {
                let p = a.lerp(z, j as f32 / bars as f32);
                s.b.pipe(black, &[p + up * 0.12, p + up * 0.98], 0.007, 3);
            }
            s.b.tube(black, a, a + up * 2.9, 0.035, 0.035, 6, true);
            let bulb = s.p.lamp(Lamp::Warm);
            let wire = |t: f32| a.lerp(z, t) + up * (2.85 - 0.35 * (1.0 - (2.0 * t - 1.0).powi(2)));
            let path: Vec<Vec3> = (0..=6).map(|j| wire(j as f32 / 6.0)).collect();
            s.b.pipe(black, &path, 0.006, 3);
            for j in 1..4 {
                s.b.sphere(bulb, wire(j as f32 / 4.0) - up * 0.06, 0.035, 6);
            }
        }
    }
    // Lamps over the end where the restaurant's sign hung.
    let end = Frame::wall(at(0.0, -HALF).extend(0.0), at(0.0, HALF).extend(0.0));
    for u in [4.9, 7.0] {
        let path = [
            end.at(u, EAVE + 0.5, 0.3),
            end.at(u, EAVE + 1.5, 0.6),
            end.at(u, EAVE + 1.55, 1.1),
        ];
        s.b.pipe(k.green, &path, 0.025, 6);
    }
}
