//! What stands around the canopy: the starter's booth, walls, planters,
//! signs, seats, and shafts.

use glam::DVec2;

use super::*;
use crate::kit::{WHITE, centroid, inset, mix, polygon, shade};
use crate::palette::{Align, Font, Lamp, Logo, Text};
use crate::stations::signs;

/// Teardrop beds behind stone seat walls: the outer edge, counterclockwise.
pub(super) const BEDS: [&[[f32; 2]]; 8] = [
    &[
        [27.0, 0.3],
        [27.2, 1.0],
        [26.5, 2.0],
        [24.0, 4.2],
        [22.0, 5.4],
        [20.8, 5.6],
        [19.8, 5.0],
        [19.4, 3.9],
        [20.0, 2.7],
        [21.8, 1.5],
        [24.0, 0.6],
        [26.3, 0.2],
    ],
    &[
        [44.5, -3.5],
        [44.5, -2.2],
        [41.8, 1.2],
        [39.0, 4.8],
        [36.8, 6.9],
        [35.0, 7.4],
        [33.5, 7.0],
        [32.4, 5.8],
        [32.2, 4.0],
        [33.1, 2.0],
        [34.8, 0.6],
        [39.0, -1.7],
        [42.4, -3.7],
        [43.7, -4.0],
    ],
    &[
        [53.7, -6.0],
        [54.0, -5.2],
        [52.6, -2.0],
        [51.2, 0.4],
        [50.2, 1.0],
        [49.2, 0.8],
        [48.2, -0.8],
        [49.0, -2.6],
        [51.0, -4.8],
        [52.8, -6.1],
    ],
    &[
        [71.0, -2.0],
        [73.0, 2.0],
        [74.0, 6.5],
        [74.0, 9.0],
        [72.8, 11.0],
        [70.6, 11.7],
        [68.3, 10.6],
        [67.4, 8.5],
        [67.1, 4.0],
        [67.5, 0.0],
        [68.1, -2.6],
        [69.4, -3.3],
    ],
    &[
        [79.5, 5.2],
        [83.0, 9.5],
        [83.9, 12.0],
        [83.2, 14.0],
        [81.3, 14.7],
        [79.2, 13.2],
        [78.0, 10.0],
        [76.7, 6.0],
        [76.5, 4.2],
        [77.5, 3.5],
    ],
    &[
        [79.5, -8.0],
        [83.0, -4.5],
        [86.5, -1.0],
        [87.3, 2.0],
        [86.0, 4.5],
        [83.5, 5.3],
        [81.0, 4.0],
        [79.0, 1.5],
        [77.6, -4.0],
        [76.8, -6.8],
        [77.5, -8.1],
    ],
    &[
        [92.6, 2.9],
        [94.5, 3.9],
        [97.0, 5.9],
        [99.6, 8.3],
        [101.3, 10.3],
        [102.1, 12.3],
        [101.9, 14.0],
        [100.8, 15.4],
        [99.2, 16.0],
        [97.4, 15.7],
        [96.0, 14.9],
        [93.6, 10.9],
        [92.2, 7.7],
        [91.0, 5.0],
        [91.0, 3.7],
        [91.6, 3.0],
    ],
    &[
        [102.3, 2.7],
        [104.5, 3.2],
        [106.9, 4.1],
        [107.0, 5.2],
        [109.9, 6.5],
        [112.1, 7.5],
        [112.5, 8.5],
        [111.9, 9.8],
        [111.0, 10.5],
        [109.9, 10.8],
        [107.8, 10.2],
        [104.8, 7.7],
        [102.6, 5.3],
        [101.6, 4.0],
        [101.7, 3.1],
    ],
];
/// Trees in the beds: place, height, and whether a pine.
const TREES: [([f32; 2], f32, bool); 14] = [
    ([22.2, 3.6], 5.2, false),
    ([35.2, 4.6], 6.4, false),
    ([38.4, 1.6], 6.8, true),
    ([41.4, -1.4], 5.6, true),
    ([50.2, -1.2], 5.0, false),
    ([71.6, 8.0], 6.5, false),
    ([69.4, 1.6], 5.6, false),
    ([81.4, 11.6], 5.4, false),
    ([84.2, 2.2], 5.8, true),
    ([99.8, 14.0], 4.9, true),
    ([100.4, 11.0], 4.2, true),
    ([96.6, 9.4], 5.2, false),
    ([93.6, 6.0], 5.8, false),
    ([109.4, 9.0], 5.6, false),
];
/// Carved concrete shafts over the ventilation of the garage: place, radius,
/// height, and whether the top is white.
pub(super) const SHAFTS: [([f32; 2], f32, f32, bool); 3] = [
    ([50.3, 6.5], 2.9, 5.6, false),
    ([60.0, 9.4], 1.95, 5.0, false),
    ([59.0, -2.6], 2.6, 5.2, true),
];
/// Tall slim lights with a glowing band.
const COLUMNS: [[f32; 2]; 10] = [
    [44.7, 1.2],
    [53.7, 0.2],
    [64.0, 3.8],
    [74.2, -1.1],
    [73.6, -8.8],
    [88.0, -2.5],
    [88.5, 9.2],
    [98.1, 4.1],
    [105.1, 11.3],
    [100.2, -7.4],
];
const BOLLARDS: [[f32; 2]; 3] = [[29.4, 3.3], [30.6, 3.7], [46.2, 5.3]];
/// Tall plain pole beside the bollards.
const POLE: Vec2 = Vec2::new(28.2, 2.8);

const BOOTH: Vec2 = Vec2::new(-16.6, 5.1);
const WALL_TOP: f32 = 0.95;

type Ground<'a> = &'a dyn Fn(&Site, Vec2) -> f32;

pub(super) fn build(s: &mut Site, y: &mut Yard, ground: Ground) {
    let z = ground(s, BOOTH);
    y.draw(3, z, booth);
    let z = ground(s, Vec2::new(-14.0, 6.0));
    y.draw(3, z, wall);
    let bench = Vec2::new(-8.4, 8.05);
    let z = ground(s, bench);
    y.draw(2, z, |b, p, level| seats(b, p, bench, level));
    let base = s.ground(world(bench), 1579.9);
    for i in 0..6 {
        let q = bench + Vec2::new(0.985, 0.174) * (i as f32 - 2.5) * 0.66;
        s.out.rests.push(Rest {
            kind: RestKind::Seat,
            pos: world(q).extend(base).as_dvec3(),
            heading: f64::from(TURN + 0.175 - FRAC_PI_2),
        });
    }
    for (q, size, h) in [
        (Vec2::new(-8.9, 16.6), Vec2::new(1.35, 1.15), 2.3),
        (Vec2::new(-14.3, 15.6), Vec2::new(0.8, 1.35), 1.7),
    ] {
        let z = ground(s, q);
        y.draw(3, z, |b, p, level| shed(b, p, q, size, h, level));
    }
    signs(s, y, ground);
    parapets(s, y, ground);
    for (i, bed) in BEDS.iter().enumerate() {
        let edge: Vec<Vec2> = bed.iter().map(|q| (*q).into()).collect();
        let z = ground(s, centroid(&edge));
        y.draw(3, z, |b, _, level| planter(b, &edge, i, level));
    }
    for (q, height, pine) in TREES {
        let q = world(q.into());
        let at = q.extend(s.ground(q, base) + 0.3);
        let species = if pine {
            Species::Ponderosa
        } else {
            Species::Honeylocust
        };
        plant(s, at, height, 1.0, species, &mut Rng::at(q.x, q.y));
    }
    for (q, r, h, white) in SHAFTS {
        let q = Vec2::from(q);
        let z = ground(s, q);
        y.draw(3, z, |b, p, level| shaft(b, p, q, [r, h], white, level));
    }
    for q in COLUMNS {
        let q = Vec2::from(q);
        let z = ground(s, q);
        y.draw(3, z, |b, p, level| column(b, p, q, level));
        let at = world(q).extend(base + 3.0);
        s.light(Light::point(at.as_dvec3(), kelvin(3800.0), 130.0, 11.0));
    }
    for q in BOLLARDS {
        let q = Vec2::from(q);
        let z = ground(s, q);
        y.draw(2, z, |b, p, level| {
            let sides = [10, 5][level];
            let steel = Skin::new(p.steel, rgb(0xc4c6c6));
            b.tube(
                steel,
                q.extend(-0.1),
                q.extend(0.92),
                0.055,
                0.055,
                sides,
                true,
            );
        });
    }
    let z = ground(s, POLE);
    y.draw(3, z, |b, p, level| {
        let sides = [12, 6, 4][level];
        let gray = p.painted(rgb(0x8f9394));
        b.tube(
            gray,
            POLE.extend(-0.1),
            POLE.extend(3.75),
            0.07,
            0.07,
            sides,
            true,
        );
    });
    let q = world(Vec2::new(-6.4, 6.5));
    let at = q.extend(s.ground(q, base));
    s.add(Item::TrashCan, at, TURN);
}

/// Where the starter works: a white drum with a window all around and a wide
/// brim.
fn booth(b: &mut Builder, p: &Palette, level: usize) {
    const R: f32 = 1.45;
    /// Direction of the door.
    const DOOR: f32 = PI + 0.35;
    let sides = [40, 20, 10][level];
    let white = p.painted(rgb(0xd6d6d4));
    let o = BOOTH.extend(0.0);
    let drum = |b: &mut Builder, s: Skin, profile: &[(f32, f32)]| b.lathe(s, o, profile, sides);
    drum(
        b,
        p.painted(rgb(0x8c8e8e)),
        &[(R + 0.03, -0.15), (R + 0.03, 0.1), (R, 0.1)],
    );
    drum(
        b,
        white,
        &[
            (R, 0.1),
            (R, 0.99),
            (R + 0.06, 1.01),
            (R + 0.06, 1.1),
            (R - 0.03, 1.12),
        ],
    );
    drum(
        b,
        white,
        &[(R, 2.06), (R, 2.24), (R + 0.34, 2.26), (R + 0.36, 2.32)],
    );
    drum(
        b,
        white,
        &[(R + 0.36, 2.32), (R + 0.34, 2.38), (R - 0.06, 2.4)],
    );
    drum(
        b,
        white,
        &[
            (R - 0.06, 2.38),
            (R - 0.06, 3.21),
            (R - 0.14, 3.23),
            (R - 0.14, 3.0),
        ],
    );
    b.disc(
        p.painted(rgb(0xbdbdb8)),
        o + Vec3::Z * 3.0,
        Vec3::Z,
        R - 0.14,
        sides,
    );
    let at = |angle: f32, r: f32, z: f32| o + Vec3::new(angle.cos() * r, angle.sin() * r, z);
    // The window runs around the drum, and the wall fills the part with the
    // door.
    let glass = Skin::new(p.film, rgb(0x202427));
    let behind = p.flat(rgb(0x26282a));
    let half = 0.92;
    for i in 0..sides {
        let turn = |i: u32| DOOR + std::f32::consts::TAU * i as f32 / sides as f32;
        let (a, e) = (turn(i), turn(i + 1));
        let mid = (a + e) / 2.0 - DOOR;
        let solid = mid.min(std::f32::consts::TAU - mid) < half;
        let r = if solid { R } else { R - 0.03 };
        let q = [at(a, r, 1.1), at(e, r, 1.1), at(e, r, 2.08), at(a, r, 2.08)];
        if solid {
            b.quad(white, q);
        } else {
            let d = 0.06 / r;
            let inner = q.map(|v| v + (o - v).with_z(0.0) * d);
            b.quad(behind, inner);
            b.quad(glass, q);
        }
    }
    if level == 2 {
        return;
    }
    let f = Frame::facing(at(DOOR, R + 0.03, 0.0), DOOR);
    b.bar(
        p.painted(rgb(0xbfc2c4)),
        &f,
        -0.53,
        0.53,
        0.06,
        2.07,
        -0.1,
        0.05,
        0,
    );
    b.bar(white, &f, -0.46, 0.46, 0.08, 2.0, 0.0, 0.065, 0);
    b.rect(p.painted(rgb(0x23282b)), &f, -0.3, 0.3, 1.3, 1.84, 0.067);
    if level == 0 {
        let steel = p.steel;
        b.bar(steel, &f, 0.34, 0.41, 0.98, 1.14, 0.065, 0.075, 0);
        b.bar(steel, &f, 0.28, 0.4, 1.05, 1.08, 0.1, 0.12, 0);
        b.bar(p.painted(BLACK), &f, 0.6, 0.78, 1.38, 1.5, -0.12, -0.03, 0);
        // Downpipe from the roof.
        let q = |z: f32| at(DOOR - 0.62, R + 0.07, z);
        b.tube(white, q(0.12), q(2.7), 0.045, 0.045, 10, false);
        b.tube(white, q(0.0), q(0.14), 0.08, 0.08, 10, true);
        b.bar(
            white,
            &Frame::facing(q(2.7), DOOR - 0.62),
            -0.1,
            0.1,
            0.0,
            0.14,
            -0.1,
            0.08,
            0,
        );
    }
}

/// Concrete walls with cable fences on top: on both sides of the ramp to the
/// bus concourse, and between the plaza and Track 11.
fn parapets(s: &mut Site, y: &mut Yard, ground: Ground) {
    /// Meters along a wall between heights taken from the plaza.
    const STEP: f32 = 4.0;
    /// The coarse terrain sinks beside the ramp's far end.
    const LOWEST: f32 = 1580.2;
    let base = s.ground(world(Vec2::new(2.0, 3.0)), 1581.0);
    let line = |w: &[[f64; 2]]| -> Vec<Vec2> {
        let q = |p: [f64; 2]| DVec2::from(p).as_vec2();
        let mut out = vec![q(w[0])];
        for w in w.windows(2) {
            let n = ((w[1][0] - w[0][0]) as f32 / STEP).ceil();
            out.extend((1..=n as usize).map(|i| q(w[0]).lerp(q(w[1]), i as f32 / n)));
        }
        out
    };
    let track = |a: f32| {
        let q = world(Vec2::new(a, rail_side(a)));
        let t = *s.streets.tracks(q, 5.0).first()?;
        let v = place(t.point.truncate()).y;
        Some(Vec2::new(a, v - ground::PARAPET as f32 + 0.1))
    };
    let from = ground::SLAB[1] as f32;
    let beside: Vec<Vec2> = (0..=10)
        .filter_map(|i| track(from + STEP * i as f32))
        .collect();
    let [near, far] = ground::RAMP.map(line);
    // The side of the plaza, the top above the plaza, the depth below, and the
    // posts: how tall, and how far apart.
    for (path, side, high, deep, fence, pitch) in [
        (near, 0.4, 1.2, 5.0, 1.2, 1.25),
        (far, -0.4, 1.15, 5.0, 1.35, 1.25),
        (beside, -0.4, 0.65, 1.2, 0.45, 1.8),
    ] {
        let plaza: Vec<[f64; 2]> = path
            .iter()
            .map(|&q| {
                let z = ground(s, q + Vec2::Y * side).max(LOWEST - base);
                [q.x.into(), z.into()]
            })
            .collect();
        y.draw(3, 0.0, |b, p, level| {
            let from = b.mark();
            for w in path.windows(2) {
                let f = Frame::wall(w[0].extend(0.0), w[1].extend(0.0));
                let len = w[0].distance(w[1]);
                parapet(b, p, &f, len, [high, deep, fence, pitch], level);
            }
            b.raise(from, |q| ground::along(&plaza, q.x.into()) as f32);
        });
    }
}

fn parapet(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    len: f32,
    [high, deep, fence, pitch]: [f32; 4],
    level: usize,
) {
    let stone = Skin::new(Surface::ConcreteWall.into(), rgb(0xc9c1b1));
    let steel = p.painted(WHITE_STEEL);
    let caps = crate::kit::skip::BOTTOM;
    b.bar(stone, f, 0.0, len, -deep, high, -0.17, 0.17, caps);
    let top = high + fence;
    b.bar(steel, f, 0.0, len, top - 0.05, top, -0.03, 0.03, 0);
    if level == 2 {
        return;
    }
    let n = (len / pitch).round().max(1.0);
    for i in 0..n as usize {
        let u = len * (i as f32 + 0.5) / n;
        b.bar(steel, f, u - 0.012, u + 0.012, high, top, -0.05, 0.05, 0);
    }
    if level == 0 {
        let cables = (fence / 0.1) as usize;
        for i in 1..cables {
            let v = high + fence * i as f32 / cables as f32;
            b.tube(
                steel,
                f.at(0.0, v, 0.0),
                f.at(len, v, 0.0),
                0.004,
                0.004,
                3,
                false,
            );
        }
    }
}

/// Low concrete wall with a cable fence on top.
fn wall(b: &mut Builder, p: &Palette, level: usize) {
    let stone = Skin::new(Surface::ConcreteWall.into(), rgb(0x8f877b));
    let cap = Skin::new(Surface::Sidewalk.into(), rgb(0xd8d4ca));
    let steel = p.painted(rgb(0xb7b9b7));
    for w in ground::WALL.windows(2) {
        let [a, e] = [w[0], w[1]].map(|q| Vec2::new(q[0] as f32, q[1] as f32));
        let len = a.distance(e);
        let f = Frame::wall(a.extend(0.0), e.extend(0.0));
        b.bar(
            stone,
            &f,
            0.0,
            len,
            -0.4,
            WALL_TOP,
            -0.28,
            0.0,
            crate::kit::skip::CAPS,
        );
        b.bar(
            cap,
            &f,
            -0.02,
            len + 0.02,
            WALL_TOP,
            WALL_TOP + 0.07,
            -0.31,
            0.03,
            0,
        );
        if level == 2 {
            continue;
        }
        let n = (len / 1.7).round() as usize;
        for i in 0..=n {
            let u = 0.1 + (len - 0.2) * i as f32 / n as f32;
            b.bar(
                steel,
                &f,
                u - 0.022,
                u + 0.022,
                WALL_TOP,
                WALL_TOP + 0.5,
                -0.17,
                -0.13,
                0,
            );
        }
        b.bar(
            steel,
            &f,
            0.0,
            len,
            WALL_TOP + 0.48,
            WALL_TOP + 0.52,
            -0.175,
            -0.125,
            0,
        );
        if level == 0 {
            for z in [0.16, 0.27, 0.38] {
                let q = |u: f32| f.at(u, WALL_TOP + z, -0.15);
                b.tube(steel, q(0.0), q(len), 0.005, 0.005, 3, false);
            }
        }
    }
}

/// Black bench of steel straps, in three lengths.
fn seats(b: &mut Builder, p: &Palette, at: Vec2, level: usize) {
    let black = p.painted(rgb(0x2a2c2e));
    let f = Frame::facing(at.extend(0.0), 0.175 - FRAC_PI_2);
    let slats: &[(f32, f32)] = &[(0.24, 0.42), (0.12, 0.42), (0.0, 0.425), (-0.12, 0.43)];
    let half = 2.0;
    for (d, z) in slats {
        b.bar(black, &f, -half, half, *z, z + 0.02, d - 0.05, d + 0.05, 0);
    }
    for (d, z) in [(-0.2, 0.5), (-0.225, 0.61), (-0.25, 0.72), (-0.275, 0.83)] {
        b.bar(
            black,
            &f,
            -half,
            half,
            z,
            z + 0.085,
            d - 0.012,
            d + 0.012,
            0,
        );
    }
    if level > 0 {
        return;
    }
    for i in 0..4 {
        let u = -half + 0.05 + (2.0 * half - 0.1) * i as f32 / 3.0;
        b.bar(black, &f, u - 0.03, u + 0.03, 0.0, 0.42, 0.18, 0.24, 0);
        b.bar(black, &f, u - 0.03, u + 0.03, 0.0, 0.9, -0.31, -0.27, 0);
        b.bar(black, &f, u - 0.03, u + 0.03, 0.36, 0.42, -0.29, 0.24, 0);
        b.bar(black, &f, u - 0.025, u + 0.025, 0.62, 0.65, -0.24, 0.24, 0);
        b.bar(black, &f, u - 0.025, u + 0.025, 0.42, 0.63, 0.2, 0.24, 0);
    }
}

/// Gray steel box for the signals' equipment, with a low gable.
fn shed(b: &mut Builder, p: &Palette, at: Vec2, half: Vec2, h: f32, level: usize) {
    let steel = Skin::new(Surface::MetalPanel.into(), rgb(0xa9adad));
    let f = Frame::facing(at.extend(0.0), 0.12 - FRAC_PI_2);
    let (w, d) = (half.x, half.y);
    b.bar(
        Skin::from(Surface::ConcreteWall),
        &f,
        -w - 0.1,
        w + 0.1,
        -0.3,
        0.12,
        -d - 0.1,
        d + 0.1,
        0,
    );
    b.bar(steel, &f, -w, w, 0.12, h, -d, d, crate::kit::skip::CAPS);
    let rise = 0.22;
    let ridge = [
        f.at(-w - 0.05, h + rise, 0.0),
        f.at(w + 0.05, h + rise, 0.0),
    ];
    for side in [1.0f32, -1.0] {
        let e = [
            f.at(-w - 0.05, h - 0.01, side * (d + 0.05)),
            f.at(w + 0.05, h - 0.01, side * (d + 0.05)),
        ];
        let q = [e[0], e[1], ridge[1], ridge[0]];
        b.quad(
            steel,
            if side > 0.0 {
                q
            } else {
                [q[1], q[0], q[3], q[2]]
            },
        );
        let end = [
            f.at(side * w, h, d),
            f.at(side * w, h, -d),
            f.at(side * w, h + rise, 0.0),
        ];
        b.tri(
            steel,
            if side > 0.0 {
                end
            } else {
                [end[1], end[0], end[2]]
            },
        );
    }
    if level == 0 {
        let dark = p.painted(rgb(0x7e8384));
        b.bar(steel, &f, 0.1, w - 0.15, 0.2, h - 0.25, d, d + 0.03, 0);
        b.bar(dark, &f, 0.18, 0.24, 1.0, 1.2, d + 0.03, d + 0.07, 0);
        b.bar(steel, &f, -w * 0.7, -w * 0.3, 1.1, 1.75, d, d + 0.18, 0);
        b.tube(
            steel,
            f.at(-w * 0.5, 0.1, d + 0.06),
            f.at(-w * 0.5, 1.1, d + 0.06),
            0.025,
            0.025,
            6,
            false,
        );
    }
}

fn signs(s: &mut Site, y: &mut Yard, ground: Ground) {
    let post = |row: usize, i: usize| Vec2::from(POSTS[row][i]);
    let z = |q: Vec2| ground(s, q);
    // Rules on the first post, seen on the way in from the southwest.
    let q = post(0, 0);
    y.draw(2, z(q), |b, p, level| {
        let f = Frame::facing(q.extend(2.33), PI).moved(-0.05, 0.0, 0.14);
        b.bar(p.painted(BLACK), &f, -0.17, 0.17, 0.0, 0.52, -0.02, 0.0, 0);
        if level > 0 {
            return;
        }
        let t = Text::new(Font::Sans, 0.032, WHITE).align(Align::Left);
        for (i, line) in [
            "NO",
            "SKATEBOARDING",
            "NO",
            "ROLLERBLADING",
            "NO BICYCLE",
            "RIDING",
        ]
        .into_iter()
        .enumerate()
        {
            let v = 0.44 - 0.055 * i as f32 - 0.03 * (i / 2) as f32;
            p.label_within(b, &f.moved(-0.13, v, 0.002), line, &t, 0.27);
        }
    });
    for (q, facing) in [(post(0, 1), PI), (post(1, 6), 0.2)] {
        y.draw(1, z(q), |b, p, _| {
            let f = Frame::facing(q.extend(2.42), facing).moved(0.0, 0.0, 0.13);
            no_smoking(b, p, &f);
        });
    }
    // Cameras like those at every station.
    for (q, out) in [(post(0, 0), -0.45), (post(1, 6), 0.0)] {
        y.draw(1, z(q), |b, p, _| {
            let gray = p.painted(rgb(0x77797a));
            let f = Frame::facing(q.extend(3.05), out);
            b.pipe(
                gray,
                &[
                    f.at(0.0, 0.1, 0.1),
                    f.at(0.0, 0.32, 0.45),
                    f.at(0.0, 0.3, 0.75),
                    f.at(0.0, 0.18, 0.82),
                ],
                0.02,
                6,
            );
            let o = f.at(0.0, -0.22, 0.82);
            b.lathe(
                gray,
                o,
                &[(0.1, 0.0), (0.1, 0.18), (0.05, 0.32), (0.02, 0.4)],
                12,
            );
            b.sphere(p.painted(rgb(0x141516)), o, 0.085, 10);
        });
    }
    // Signals for Track 11, one under the canopy, and one on a pole.
    let hung = Vec2::new(12.9, 11.3);
    let pole = beside_track(s, Vec2::new(-11.8, 8.8));
    for (q, facing, foot) in [(hung, 0.1, false), (pole, 0.1, true)] {
        y.draw(3, z(q), |b, p, level| {
            let black = p.painted(BLACK);
            let f = Frame::facing(q.extend(2.1), facing);
            b.bar(black, &f, -0.14, 0.14, 0.0, 0.52, -0.1, 0.1, 0);
            if foot {
                let gray = p.painted(rgb(0x9a9d9e));
                b.tube(gray, f.at(0.0, -2.2, 0.0), f.o, 0.055, 0.055, 6, false);
                b.bar(gray, &f, -0.22, 0.22, -1.25, -0.95, -0.12, 0.12, 0);
            } else {
                let roof = super::canopy::FREERIDE.under(q.x, q.y).z;
                b.tube(black, f.o, q.extend(roof), 0.025, 0.025, 6, false);
            }
            if level < 2 {
                let at = |v: f32| f.at(0.0, v, 0.11);
                b.disc(p.lamp(Lamp::SignalRed), at(0.38), f.n, 0.085, 14);
                b.disc(p.painted(rgb(0x2a2c2d)), at(0.14), f.n, 0.085, 14);
            }
        });
    }
    // Way to the trains, and transit apps' stickers below.
    let q = post(0, 6);
    y.draw(2, z(q), |b, p, level| {
        let f = Frame::facing(q.extend(0.0), 0.0).moved(0.02, 0.0, 0.14);
        b.bar(
            p.painted(rgb(0x1d3a63)),
            &f,
            -0.17,
            0.17,
            2.3,
            2.94,
            -0.02,
            0.0,
            0,
        );
        b.bar(
            p.painted(rgb(0x3f9fd0)),
            &f,
            -0.13,
            0.13,
            1.86,
            2.26,
            -0.02,
            0.0,
            0,
        );
        b.bar(
            p.painted(rgb(0x6a2f86)),
            &f,
            -0.13,
            0.13,
            1.34,
            1.78,
            -0.02,
            0.0,
            0,
        );
        if level > 0 {
            return;
        }
        let t = Text::new(Font::Sans, 0.05, WHITE);
        p.label(b, &f.moved(0.0, 2.81, 0.002), "AMTRAK", &t);
        signs::arrow(b, p.painted(WHITE), &f.moved(0.0, 2.54, 0.003), 0.28, 0.0);
        let t = Text::new(Font::Sans, 0.035, WHITE);
        p.label_within(b, &f.moved(0.0, 2.04, 0.002), "FreeRide", &t, 0.22);
        p.label_within(b, &f.moved(0.0, 1.54, 0.002), "MyRide", &t, 0.22);
    });
    // Information between two gray poles.
    let (l, r) = (Vec2::new(17.3, 8.07), Vec2::new(18.53, 8.32));
    y.draw(3, z(l), |b, p, level| information(b, p, l, r, level));
    // No bicycles or skates on the platform.
    let q = beside_track(s, Vec2::new(18.4, 11.1));
    y.draw(2, z(q), |b, p, level| {
        let sides = [12, 5][level];
        b.tube(
            p.painted(WHITE_STEEL),
            q.extend(-0.1),
            q.extend(2.9),
            0.075,
            0.075,
            sides,
            true,
        );
        let f = Frame::facing(q.extend(2.05), 0.1).moved(0.0, 0.0, 0.085);
        for (i, g) in [f, f.flipped().moved(0.0, 0.0, 0.17)].iter().enumerate() {
            b.bar(
                p.sheeted(rgb(0xf1f1ee)),
                g,
                -0.17,
                0.17,
                0.0,
                0.62,
                -0.006,
                0.0,
                0,
            );
            if level == 0 && i == 0 {
                bicycle(b, p, &g.moved(0.0, 0.16, 0.002));
                prohibited(b, p, &g.moved(0.0, 0.16, 0.004), 0.13);
                b.rect(p.painted(BLACK), g, -0.08, 0.08, 0.45, 0.465, 0.002);
                for u in [-0.055, 0.055] {
                    b.disc(p.painted(BLACK), g.at(u, 0.435, 0.002), g.n, 0.015, 8);
                }
                prohibited(b, p, &g.moved(0.0, 0.46, 0.004), 0.13);
            }
        }
    });
}

fn information(b: &mut Builder, p: &Palette, l: Vec2, r: Vec2, level: usize) {
    let sides = [14, 6, 4][level];
    let steel = Skin::new(p.steel, rgb(0xb9bcbd));
    for q in [l, r] {
        b.tube(
            steel,
            q.extend(0.0),
            q.extend(2.95),
            0.05,
            0.05,
            sides,
            true,
        );
        if level < 2 {
            b.tube(
                steel,
                q.extend(-0.05),
                q.extend(0.13),
                0.1,
                0.095,
                sides,
                true,
            );
        }
    }
    let len = l.distance(r);
    let f = Frame::wall(l.extend(0.0), r.extend(0.0));
    b.bar(
        p.painted(BLACK),
        &f,
        0.12,
        len - 0.12,
        0.72,
        2.78,
        -0.035,
        0.035,
        0,
    );
    if level > 0 {
        return;
    }
    for (g, u) in [(f, 0.0), (f.flipped(), -len)] {
        let g = g.moved(u, 0.0, 0.037);
        let left = 0.18;
        p.logo(b, &g.moved(left + 0.1, 2.66, 0.0), Logo::OlderRed, 0.07);
        let t = Text::new(Font::Black, 0.075, WHITE).align(Align::Left);
        p.label_within(b, &g.moved(left, 2.48, 0.0), "INFORMATION", &t, 0.8);
        // Map of the station.
        b.rect(
            p.painted(rgb(0xd9dcd8)),
            &g,
            left,
            len - 0.18,
            1.45,
            2.4,
            0.0,
        );
        let line = |c: u32, r: [f32; 4], b: &mut Builder| {
            b.rect(p.painted(rgb(c)), &g, r[0], r[1], r[2], r[3], 0.002);
        };
        line(0xb9c9b0, [left + 0.05, left + 0.3, 1.5, 1.8], b);
        line(0xbfc6cf, [left + 0.36, left + 0.8, 1.5, 1.95], b);
        line(0xbfc6cf, [left + 0.05, left + 0.5, 2.05, 2.33], b);
        for (c, v) in [(0x2f6f3a, 1.97), (0xe58a1f, 1.99), (0x2a62a8, 2.01)] {
            line(c, [left + 0.02, len - 0.2, v, v + 0.012], b);
        }
        let t = Text::new(Font::Sans, 0.04, WHITE).align(Align::Left);
        for (i, text) in [
            "Light Rail  Tracks 11-12",
            "FreeRide",
            "Bus Concourse",
            "Commuter Rail",
            "Amtrak",
        ]
        .into_iter()
        .enumerate()
        {
            let v = 1.33 - 0.085 * i as f32;
            p.label_within(b, &g.moved(left + 0.12, v, 0.0), text, &t, 0.74);
            let at = g.moved(left + 0.04, v + 0.018, 0.001);
            signs::arrow(b, p.painted(WHITE), &at, 0.07, 0.0);
        }
    }
}

/// Red ring with a bar from the upper left.
fn prohibited(b: &mut Builder, p: &Palette, f: &Frame, r: f32) {
    let red = p.sheeted(rgb(0xc3232b));
    let at = |angle: f32, r: f32| f.at(angle.cos() * r, angle.sin() * r, 0.0);
    let n = 24;
    for i in 0..n {
        let a = |i: u32| std::f32::consts::TAU * i as f32 / n as f32;
        let (s, e) = (a(i), a(i + 1));
        b.quad(red, [at(s, r * 0.85), at(s, r), at(e, r), at(e, r * 0.85)]);
    }
    let (d, w) = (Vec2::from_angle(-PI / 4.0) * r * 0.88, r * 0.06);
    let o = d.perp().normalize() * w;
    let q = |v: Vec2| f.at(v.x, v.y, 0.0);
    b.quad(red, [q(-d - o), q(d - o), q(d + o), q(-d + o)]);
}

/// Sign with the wheelchair symbol, on the rail at the end of the ramp.
pub(super) fn access(b: &mut Builder, p: &Palette, at: Vec2, turn: f32, level: usize) {
    let f = Frame::facing(at.extend(0.95), turn);
    let steel = Skin::new(p.steel, rgb(0xb4b7b7));
    for u in [-0.72, 0.72] {
        b.bar(steel, &f, u - 0.03, u + 0.03, -0.25, 0.85, -0.08, -0.03, 0);
    }
    for v in [-0.05, 0.4, 0.83] {
        b.bar(steel, &f, -0.72, 0.72, v, v + 0.04, -0.07, -0.04, 0);
    }
    b.bar(
        p.sheeted(rgb(0x1a6fb8)),
        &f,
        -0.27,
        0.27,
        0.0,
        0.7,
        -0.03,
        0.0,
        0,
    );
    if level > 0 {
        return;
    }
    let white = p.sheeted(WHITE);
    let g = f.moved(0.0, 0.4, 0.003);
    let mut line = |a: [f32; 2], e: [f32; 2], wide: f32| {
        let (a, e) = (Vec2::from(a), Vec2::from(e));
        let o = (e - a).normalize().perp() * wide / 2.0;
        let q = [a - o, e - o, e + o, a + o].map(|q| g.at(q.x, q.y, 0.0));
        b.quad(white, q);
    };
    let wheel = |i: u32| {
        let a = (100.0 + 24.0 * i as f32).to_radians();
        [-0.02 + 0.12 * a.cos(), -0.05 + 0.12 * a.sin()]
    };
    for i in 0..11 {
        line(wheel(i), wheel(i + 1), 0.026);
    }
    line([-0.045, 0.16], [-0.03, 0.02], 0.044);
    line([-0.04, 0.09], [0.08, 0.09], 0.026);
    line([-0.03, 0.03], [0.1, 0.03], 0.035);
    line([0.093, 0.035], [0.14, -0.105], 0.035);
    b.disc(white, g.at(-0.05, 0.215, 0.0), g.n, 0.037, 12);
    let t = Text::new(Font::Sans, 0.05, WHITE);
    p.label_within(b, &f.moved(0.0, 0.12, 0.003), "ACCESSIBLE", &t, 0.44);
    p.label_within(b, &f.moved(0.0, 0.05, 0.003), "RAMP", &t, 0.44);
}

fn no_smoking(b: &mut Builder, p: &Palette, f: &Frame) {
    b.bar(
        p.sheeted(rgb(0xf1f1ee)),
        f,
        -0.13,
        0.13,
        0.0,
        0.38,
        -0.01,
        0.0,
        0,
    );
    let g = f.moved(0.0, 0.24, 0.002);
    b.rect(p.painted(BLACK), &g, -0.06, 0.035, -0.012, 0.012, 0.0);
    b.rect(
        p.painted(rgb(0xc3232b)),
        &g,
        0.037,
        0.05,
        -0.012,
        0.012,
        0.0,
    );
    prohibited(b, p, &g.moved(0.0, 0.0, 0.002), 0.095);
    let t = Text::new(Font::Sans, 0.026, rgb(0xc3232b));
    p.label_within(b, &f.moved(0.0, 0.07, 0.002), "NO SMOKING", &t, 0.22);
}

fn bicycle(b: &mut Builder, p: &Palette, f: &Frame) {
    let black = p.painted(BLACK);
    let at = |v: Vec2| f.at(v.x, v.y, 0.0);
    for x in [-0.055f32, 0.055] {
        let c = Vec2::new(x, -0.025);
        for i in 0..14 {
            let a = |i: u32| Vec2::from_angle(std::f32::consts::TAU * i as f32 / 14.0);
            let (s, e) = (a(i), a(i + 1));
            b.quad(
                black,
                [
                    at(c + s * 0.031),
                    at(c + s * 0.037),
                    at(c + e * 0.037),
                    at(c + e * 0.031),
                ],
            );
        }
    }
    let mut bar = |a: [f32; 2], e: [f32; 2]| {
        let (a, e) = (Vec2::from(a), Vec2::from(e));
        let o = (e - a).normalize().perp() * 0.0035;
        b.quad(black, [at(a - o), at(e - o), at(e + o), at(a + o)]);
    };
    bar([-0.055, -0.025], [-0.01, -0.025]);
    bar([-0.055, -0.025], [-0.03, 0.02]);
    bar([-0.01, -0.025], [-0.035, 0.035]);
    bar([-0.01, -0.025], [0.035, 0.02]);
    bar([-0.03, 0.02], [0.035, 0.02]);
    bar([0.055, -0.025], [0.03, 0.045]);
    bar([-0.05, 0.036], [-0.02, 0.036]);
    bar([0.03, 0.045], [0.05, 0.045]);
}

/// Bed behind a wall with a stone cap wide enough to sit on.
fn planter(b: &mut Builder, edge: &[Vec2], index: usize, level: usize) {
    let edge = round(edge, [3, 1, 1][level]);
    let stone = Skin::new(Surface::ConcretePanel.into(), rgb(0xb3a48c));
    let cap = Skin::new(Surface::Sidewalk.into(), rgb(0xd9d2c2));
    let inner = inset(&edge, 0.5);
    let foot = inset(&edge, 0.05);
    b.band(stone, &foot, -0.3, 0.34);
    b.band(cap, &edge, 0.34, 0.47);
    b.band(
        cap,
        &{
            let mut r = inner.clone();
            r.reverse();
            r
        },
        0.2,
        0.47,
    );
    let n = edge.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let q = [edge[i], edge[j], inner[j], inner[i]].map(|q| q.extend(0.47));
        b.quad(cap, q);
    }
    let soil: Skin = if index == 5 {
        Surface::Grass.into()
    } else {
        Skin::new(Surface::Mulch.into(), rgb(0xe6d8c4))
    };
    b.floor(soil, &polygon(&inner), 0.36, true);
    if level > 0 {
        return;
    }
    // Clumps of dry grass.
    let mut r = Rng::at(edge[0].x, edge[0].y);
    let c = centroid(&inner);
    let reach = edge.iter().map(|q| q.distance(c)).fold(0.0, f32::max);
    for _ in 0..(reach * 7.0) as usize {
        let q = c + Vec2::from_angle(r.range(0.0, 2.0 * PI)) * reach * r.unit().sqrt();
        if !contains(&inner, q) || crate::kit::edge_distance(&inner, q) < 0.25 {
            continue;
        }
        let h = r.range(0.16, 0.42);
        let color = mix(rgb(0xb7a673), rgb(0x7f8a55), r.unit());
        for _ in 0..6 {
            let d = Vec2::from_angle(r.range(0.0, 2.0 * PI));
            let (o, side) = (q.extend(0.34), d.perp().extend(0.0) * 0.022);
            let tip = o + (d * h * r.range(0.25, 0.7)).extend(h);
            let blade = Skin::new(Surface::GrassDry.into(), shade(color, r.range(0.8, 1.1)));
            b.tri(blade, [o - side, o + side, tip]);
            b.tri(blade, [o + side, o - side, tip]);
        }
    }
}

/// Smooths a closed line with `n` points on each side.
fn round(ring: &[Vec2], n: usize) -> Vec<Vec2> {
    let k = ring.len();
    let mut out = Vec::with_capacity(k * n);
    for i in 0..k {
        let p = [i + k - 1, i, i + 1, i + 2].map(|j| ring[j % k]);
        for s in 0..n {
            let t = s as f32 / n as f32;
            out.push(
                (p[1] * 2.0
                    + (p[2] - p[0]) * t
                    + (p[0] * 2.0 - p[1] * 5.0 + p[2] * 4.0 - p[3]) * t * t
                    + (p[1] * 3.0 - p[0] - p[2] * 3.0 + p[3]) * t * t * t)
                    / 2.0,
            );
        }
    }
    out
}

/// Round concrete shaft with branches in relief and louvers around the top.
fn shaft(b: &mut Builder, p: &Palette, at: Vec2, [r, h]: [f32; 2], white: bool, level: usize) {
    let sides = [36, 18, 10][level];
    let o = at.extend(0.0);
    let stone = Skin::new(Surface::ConcreteWall.into(), rgb(0xdccfb8));
    let louver = h - 0.75;
    b.lathe(
        stone,
        o,
        &[
            (r + 0.42, -0.2),
            (r + 0.3, 0.5),
            (r + 0.02, 1.5),
            (r, louver),
        ],
        sides,
    );
    let dark = p.painted(rgb(0x3a3d3f));
    b.lathe(dark, o, &[(r - 0.12, louver), (r - 0.12, h - 0.1)], sides);
    let top = if white { rgb(0xf0efe9) } else { rgb(0x9ba0a2) };
    b.lathe(
        p.painted(top),
        o,
        &[(r + 0.03, h - 0.12), (r + 0.03, h), (r - 0.1, h)],
        sides,
    );
    let lid = if white { rgb(0xf0efe9) } else { rgb(0x3c4246) };
    b.disc(
        p.painted(lid),
        o + Vec3::Z * (h - 0.02),
        Vec3::Z,
        r - 0.08,
        sides,
    );
    if level == 2 {
        return;
    }
    if level == 0 {
        let blade = p.painted(rgb(0x6d7274));
        for k in 0..5 {
            let z = louver + 0.06 + k as f32 * 0.12;
            b.lathe(blade, o, &[(r - 0.02, z), (r - 0.1, z + 0.07)], sides);
        }
    }
    // Trunks fork twice on the way up.
    let relief = shade(stone.color, 0.88);
    let limb = Skin::new(stone.mat, relief);
    let mut rng = Rng::at(at.x, at.y);
    let on = |a: f32, z: f32| {
        let k = ((z - 0.5) / 1.0).clamp(0.0, 1.0);
        let out = r + 0.3 * (1.0 - k) + 0.03;
        o + Vec3::new(a.cos() * out, a.sin() * out, z)
    };
    let trunks = (r * 4.0) as u32;
    for i in 0..trunks {
        let a = (i as f32 + rng.range(-0.2, 0.2)) / trunks as f32 * 2.0 * PI;
        let fork = rng.range(1.3, 2.0);
        b.tube(limb, on(a, 0.0), on(a, fork), 0.09, 0.07, 5, false);
        for d in [-1.0f32, 1.0] {
            let a1 = a + d * rng.range(0.25, 0.45) / r;
            let z1 = fork + rng.range(0.8, 1.2);
            b.tube(limb, on(a, fork), on(a1, z1), 0.07, 0.05, 5, false);
            for e in [-1.0f32, 1.0] {
                let a2 = a1 + e * rng.range(0.15, 0.4) / r;
                b.tube(
                    limb,
                    on(a1, z1),
                    on(a2, louver - 0.05),
                    0.05,
                    0.025,
                    4,
                    false,
                );
            }
        }
    }
}

/// Slim gray column with a lamp near the top.
fn column(b: &mut Builder, p: &Palette, at: Vec2, level: usize) {
    let sides = [14, 6, 4][level];
    let gray = Skin::new(p.steel, rgb(0xa7abad));
    b.tube(
        gray,
        at.extend(-0.1),
        at.extend(2.75),
        0.09,
        0.09,
        sides,
        false,
    );
    b.tube(
        p.lamp(Lamp::PanelWhite),
        at.extend(2.75),
        at.extend(3.35),
        0.082,
        0.082,
        sides,
        false,
    );
    b.tube(
        gray,
        at.extend(3.35),
        at.extend(3.6),
        0.09,
        0.09,
        sides,
        true,
    );
}
