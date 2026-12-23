//! Wade Blank Civic Center Station: the bus level below a deck, the glass
//! front on the plaza, and the white canopy around the shuttle loop.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rtd_core::world::{Building, RoadClass};
use rtd_render::{Light, Surface, kelvin};

use super::shell::{Shell, outline, shell};
use crate::kit::{Builder, Frame, Skin, WHITE, bounding_box, rgb, ring, skip};
use crate::palette::{Font, Ink, Lamp, Palette, Text};
use crate::props::Site;

/// Bus level, plaza, underside of the deck, and top of the deck.
const BUSES: f32 = 1593.7;
const PLAZA: f32 = 1596.2;
const DECK: [f32; 2] = [1599.7, 1600.7];

/// Station below the deck, counterclockwise from the end of the front by
/// Cheyenne Place.
const OUTLINE: [[f32; 2]; 27] = [
    [1149.8, -1335.2],
    [1175.6, -1335.9],
    [1176.0, -1324.2],
    [1176.2, -1300.2],
    [1171.4, -1305.8],
    [1164.4, -1305.7],
    [1147.1, -1288.9],
    [1147.1, -1284.7],
    [1142.9, -1284.8],
    [1135.9, -1277.9],
    [1131.4, -1282.4],
    [1130.7, -1285.1],
    [1129.3, -1291.0],
    [1127.9, -1297.0],
    [1127.3, -1303.3],
    [1127.8, -1309.6],
    [1129.0, -1313.8],
    [1129.5, -1315.7],
    [1130.9, -1318.5],
    [1132.3, -1321.4],
    [1134.2, -1323.9],
    [1136.2, -1326.4],
    [1139.3, -1329.2],
    [1140.9, -1330.7],
    [1143.6, -1332.3],
    [1146.3, -1333.9],
    [1148.0, -1334.6],
];
/// Glass front: from the first to the last of these points of `OUTLINE`.
const FRONT: std::ops::Range<usize> = 10..19;

/// Middle of the canopy, from 16th Street around the loop.
const CANOPY: [[f32; 2]; 10] = [
    [1101.5, -1252.5],
    [1111.5, -1262.5],
    [1121.0, -1272.2],
    [1129.0, -1282.0],
    [1134.0, -1291.5],
    [1135.4, -1301.0],
    [1133.2, -1310.0],
    [1127.0, -1317.2],
    [1118.5, -1320.7],
    [1109.0, -1321.0],
];

pub(super) fn replaces(b: &Building) -> bool {
    if b.name.as_deref() == Some("Civic Center Station") {
        return true;
    }
    let (c, _, half) = bounding_box(&ring(&b.footprint.outer));
    b.name.is_none()
        && (1090.0..1145.0).contains(&c.x)
        && (-1330.0..-1245.0).contains(&c.y)
        && (half.x > 8.0 || b.height < 4.0)
}

pub(super) fn build(site: &mut Site) {
    let id = site.input.tile.id;
    if rtd_core::geo::TileId::containing(Vec2::new(1130.0, -1300.0).as_dvec2()) != id {
        return;
    }
    hall(site);
    canopy(site);
}

fn hall(site: &mut Site) {
    let shift = site.origin.truncate().as_vec2();
    let z = |world: f32| world - site.origin.z as f32;
    let points: Vec<Vec2> = OUTLINE.iter().map(|p| Vec2::from(*p)).collect();
    let line = outline(&points, shift);
    let front: Vec<Vec2> = points[FRONT].iter().map(|q| *q - shift).collect();
    let on_front = |q: Vec2| {
        front
            .windows(2)
            .any(|w| crate::kit::segment(q, w[0], w[1]).0 < 0.4)
    };
    let streets = site.streets;
    let bus = |q: Vec2| {
        streets
            .nearest(q + shift, 5.6, |c| c == RoadClass::Busway)
            .is_some()
    };
    let floor = z(BUSES);
    let cuts = |a: Vec2, d: Vec2, len: f32| {
        if on_front(a + d * len / 2.0) {
            return std::iter::once(0.0..len).collect();
        }
        let mut out: Vec<std::ops::Range<f32>> = Vec::new();
        let mut u = 0.0;
        while u < len {
            let e = (u + 0.8).min(len);
            if bus(a + d * (u + e) / 2.0) {
                match out.last_mut().filter(|r| (r.end - u).abs() < 0.01) {
                    Some(r) => r.end = e,
                    None => out.push(u..e),
                }
            }
            u = e;
        }
        out
    };
    let p = &site.lib.palette;
    let hall = Shell {
        ring: &line,
        floor,
        roof: [z(DECK[0]), z(DECK[1])],
        wall: Skin::new(Surface::ConcreteWall.into(), rgb(0xa39c8e)),
        axis: Vec2::Y,
        bays: [9.0, 9.0],
        round: true,
        post: line[0],
        lane: &|q| {
            let q = q + shift;
            streets
                .nearest(q, 2.6, |c| c == RoadClass::Busway)
                .is_some()
        },
    };
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        shell(b, p, &hall, DECK[0] - BUSES, &cuts, fine);
        for w in front.windows(2) {
            face(b, p, w[0], w[1], z(PLAZA), z(DECK[0]) - z(PLAZA), fine);
        }
        // White capitals stand along the front, large under small.
        for (text, size, up, from) in [
            ("WADE BLANK", 0.62, 4.28, 9.4f32),
            ("CIVIC CENTER STATION", 0.95, 3.2, 6.6),
        ] {
            letters(b, p, &front, z(PLAZA) + up, from, text, size);
        }
        // Railing around the deck.
        for w in front.windows(2) {
            let f = wall(w[0], w[1], z(DECK[1]));
            let len = w[0].distance(w[1]);
            b.rect(p.clear, &f, 0.0, len, 0.08, 1.02, -0.15);
            b.bar(p.steel, &f, 0.0, len, 1.02, 1.07, -0.18, -0.12, 0);
        }
    }
    for q in [
        [1137.0, -1300.0],
        [1137.0, -1312.0],
        [1152.0, -1300.0],
        [1158.0, -1312.0],
        [1148.0, -1322.0],
        [1165.0, -1326.0],
    ] {
        let at = Vec2::from(q).extend(DECK[0] - 0.7);
        site.out
            .always
            .push(Light::point(at.as_dvec3(), kelvin(4300.0), 260.0, 14.0));
    }
    // Gates 1 and 2, under Civic Center Plaza.
    for q in [
        [1122.0, -1243.0],
        [1123.3, -1256.7],
        [1132.0, -1265.0],
        [1142.5, -1275.8],
        [1154.2, -1287.2],
    ] {
        let at = Vec2::from(q).extend(DECK[0]);
        site.out
            .always
            .push(Light::point(at.as_dvec3(), kelvin(4300.0), 260.0, 14.0));
    }
}

/// Wall with the loop on the outside.
fn wall(a: Vec2, e: Vec2, z: f32) -> Frame {
    // The front's points run with the station on their left.
    Frame::wall(a.extend(z), e.extend(z))
}

fn face(b: &mut Builder, p: &Palette, a: Vec2, e: Vec2, z: f32, h: f32, fine: bool) {
    let f = wall(a, e, z);
    let len = a.distance(e);
    let dark = p.painted(rgb(0x2a2d30));
    let fascia = Skin::new(Surface::MetalPanel.into(), rgb(0x5a5e62));
    b.rect(p.clear, &f, 0.0, len, 0.1, h, -0.4);
    b.bar(dark, &f, 0.0, len, 0.0, 0.12, -0.48, -0.32, 0);
    b.bar(dark, &f, 0.0, len, 2.25, 2.33, -0.46, -0.34, 0);
    let n = (len / 1.4).ceil().max(1.0) as usize;
    for i in 0..n {
        let u = len * i as f32 / n as f32;
        b.bar(
            dark,
            &f,
            u - 0.03,
            u + 0.03,
            0.0,
            h,
            -0.46,
            -0.34,
            skip::CAPS,
        );
    }
    b.bar(
        fascia,
        &f,
        -0.02,
        len + 0.02,
        h - 0.15,
        h + 2.0,
        -0.5,
        0.6,
        0,
    );
    if fine {
        for v in [h + 0.55, h + 1.25] {
            b.rect(p.painted(rgb(0x43474b)), &f, 0.0, len, v, v + 0.015, 0.602);
        }
    }
    // Hall floor behind the glass, above the buses.
    let floor = p.painted(rgb(0xdedcd4));
    b.quad(
        floor,
        [
            f.at(0.0, 0.02, 0.6),
            f.at(len, 0.02, 0.6),
            f.at(len, 0.02, -4.4),
            f.at(0.0, 0.02, -4.4),
        ],
    );
    b.bar(
        Surface::ConcreteWall,
        &f,
        0.0,
        len,
        -2.7,
        0.0,
        -4.4,
        -4.1,
        0,
    );
}

/// Raised letters that follow a line of walls, starting `from` meters along.
fn letters(b: &mut Builder, p: &Palette, line: &[Vec2], z: f32, from: f32, text: &str, size: f32) {
    let mut pen = from;
    for c in text.chars() {
        let glyph = c.to_string();
        let w = p.text_width(Font::Sans, size, &glyph);
        let mut at = pen + w / 2.0;
        pen += w + 0.2 * size;
        for s in line.windows(2) {
            let len = s[0].distance(s[1]);
            if at > len {
                at -= len;
                continue;
            }
            let f = wall(s[0], s[1], z).moved(at - w / 2.0, 0.0, 0.66);
            for d in [0.0, 0.03, 0.06] {
                let shade = if d < 0.05 { rgb(0xb9bab8) } else { WHITE };
                let t = Text::new(Font::Sans, size, shade).ink(if d < 0.05 {
                    Ink::Paint
                } else {
                    Ink::Lit
                });
                p.label(b, &f.moved(0.0, 0.0, d), &glyph, &t);
            }
            break;
        }
    }
}

fn canopy(site: &mut Site) {
    let shift = site.origin.truncate().as_vec2();
    let z = PLAZA - site.origin.z as f32;
    let line: Vec<Vec2> = CANOPY.iter().map(|q| Vec2::from(*q) - shift).collect();
    let p = &site.lib.palette;
    let mut length = 0.0;
    let mut marks = vec![0.0];
    for w in line.windows(2) {
        length += w[0].distance(w[1]);
        marks.push(length);
    }
    // Point and direction `s` meters along, on a smooth curve.
    let on = |s: f32| {
        let i = marks
            .iter()
            .rposition(|m| *m <= s)
            .unwrap_or(0)
            .min(line.len() - 2);
        let t = (s - marks[i]) / (marks[i + 1] - marks[i]);
        let at = |k: i32| line[(i as i32 + k).clamp(0, line.len() as i32 - 1) as usize];
        let (a, c, d, e) = (at(-1), at(0), at(1), at(2));
        let q = |t: f32| {
            0.5 * (2.0 * c
                + (d - a) * t
                + (2.0 * a - 5.0 * c + 4.0 * d - e) * t * t
                + (3.0 * c - a - 3.0 * d + e) * t * t * t)
        };
        let dir = (q((t + 0.02).min(1.0)) - q((t - 0.02).max(0.0))).normalize_or(Vec2::X);
        (q(t), dir)
    };
    let bay = 7.6;
    let bays = (length / bay).floor() as i32;
    let bay = length / bays as f32;
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        let steel = p.painted(rgb(0xeceeed));
        let (n, m) = if fine { (8, 10) } else { (2, 4) };
        // The fabric peaks over each frame, and sags and pulls in between.
        let point = |i: i32, k: i32| {
            let s = (i as f32 / n as f32 * bay).min(length);
            let (q, d) = on(s);
            let phase = (i as f32 / n as f32 * PI).sin().abs();
            let half = 5.2 - 0.7 * phase;
            let w = k as f32 / m as f32 * 2.0 - 1.0;
            let up =
                4.9 + 1.0 * (1.0 - w * w) * (1.0 - 0.45 * phase) - 0.25 * phase + s / length * 0.9;
            (q + d.perp() * w * half).extend(z + up)
        };
        for i in 0..bays * n {
            for k in 0..m {
                let q = [
                    point(i, k),
                    point(i + 1, k),
                    point(i + 1, k + 1),
                    point(i, k + 1),
                ];
                b.quad(p.fabric, q);
            }
        }
        let sides = if fine { 10 } else { 4 };
        for k in [0, m] {
            let edge: Vec<Vec3> = (0..=bays * n).map(|i| point(i, k)).collect();
            b.pipe(steel, &edge, 0.05, 5);
        }
        for i in 0..=bays {
            let rib: Vec<Vec3> = (0..=m).map(|k| point(i * n, k) - Vec3::Z * 0.12).collect();
            b.pipe(steel, &rib, 0.1, sides.min(8));
            let (q, d) = on(i as f32 * bay);
            // Columns stand toward the loop.
            let foot = (q - d.perp() * 1.6).extend(z);
            b.tube(steel, foot, foot + Vec3::Z * 4.6, 0.17, 0.14, sides, false);
            for w in [-3.4f32, -0.2, 2.2] {
                let head = (q + d.perp() * w).extend(z + 5.3);
                b.tube(
                    steel,
                    foot + Vec3::Z * 4.0,
                    head,
                    0.07,
                    0.06,
                    sides.min(6),
                    false,
                );
            }
        }
        disk(b, p, (on(length).0 + Vec2::new(-5.0, 1.0)).extend(z), fine);
    }
    for i in 0..bays {
        let (q, _) = on((i as f32 + 0.5) * bay);
        let at = (q + shift).extend(PLAZA + 4.3);
        site.light(Light::point(at.as_dvec3(), kelvin(3800.0), 420.0, 14.0));
    }
}

/// Round canopy at the end by Broadway, on one branching column and a few
/// slim ones.
fn disk(b: &mut Builder, p: &Palette, foot: Vec3, fine: bool) {
    let steel = p.painted(rgb(0xeceeed));
    let (rings, around) = if fine { (6, 48) } else { (2, 16) };
    let radius = 8.6;
    let at = |i: usize, j: usize| {
        let a = TAU * i as f32 / around as f32;
        let t = j as f32 / rings as f32;
        // Twelve panels scallop the edge.
        let r = radius * t * (1.0 - 0.035 * t * (a * 6.0).sin().abs());
        foot + Vec3::new(a.cos() * r, a.sin() * r, 7.9 + 1.5 * (1.0 - t).powf(1.4))
    };
    for i in 0..around {
        for j in 0..rings {
            let q = [at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)];
            b.quad(p.fabric, q);
        }
    }
    let sides = if fine { 14 } else { 5 };
    let rim: Vec<Vec3> = (0..=around).map(|i| at(i, rings)).collect();
    b.pipe(steel, &rim, 0.09, 6);
    b.tube(steel, foot, foot + Vec3::Z * 5.4, 0.32, 0.26, sides, false);
    for k in 0..12 {
        let a = TAU * k as f32 / 12.0;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let path = [
            foot + Vec3::Z * 5.2,
            foot + out * 2.6 + Vec3::Z * 7.6,
            foot + out * 8.3 + Vec3::Z * 7.85,
        ];
        b.pipe(steel, &path, 0.08, sides.min(6));
    }
    for k in 0..4 {
        let a = 0.6 + TAU * k as f32 / 4.0;
        let q = foot + Vec3::new(a.cos(), a.sin(), 0.0) * 6.4;
        b.tube(steel, q, q + Vec3::Z * 7.9, 0.16, 0.14, sides, false);
    }
    b.disc(
        p.lamp(Lamp::Ceiling),
        foot + Vec3::Z * 7.7,
        -Vec3::Z,
        0.35,
        12,
    );
}
