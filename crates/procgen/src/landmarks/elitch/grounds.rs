//! Buildings, small rides, paths' lamps, and holiday displays.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use rtd_core::assets;
use rtd_render::{Light, Surface, kelvin};
use serde::Deserialize;

use super::{BOTH, HOLIDAYS, Park, SUMMER, strut};
use crate::kit::{self, Frame, Rng, Skin, WHITE, polygon};
use crate::landmarks::massing::{Plane, points, roof_planes};
use crate::landmarks::neon::letters;
use crate::landmarks::show::{Motion, Stays};
use crate::landmarks::style::hex;
use crate::landmarks::{Glow, Stage};
use crate::palette::Font;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Roof {
    Flat,
    Gable,
    Hip,
    /// Flat, with a raised ridge along the middle.
    Ridge,
    Round,
    /// Round plan with a pointed roof.
    Cone,
    /// White canvas peaks.
    Tent,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Building {
    #[serde(rename = "osm")]
    _osm: String,
    #[serde(default)]
    #[serde(rename = "name")]
    _name: String,
    top: i32,
    rise: i32,
    roof: Roof,
    /// Posts instead of walls.
    #[serde(default)]
    open: bool,
    /// Walls and roof.
    colors: [String; 2],
    ring: Vec<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    #[serde(rename = "osm")]
    _osm: String,
    #[serde(default)]
    #[serde(rename = "name")]
    _name: String,
    line: Vec<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    building: Vec<Building>,
    /// Swimming pools, dry outside the season.
    pool: Vec<Line>,
    /// Troughs of the raft ride.
    channel: Vec<Line>,
}

fn file() -> &'static File {
    static FILE: OnceLock<File> = OnceLock::new();
    FILE.get_or_init(|| assets::load("landmarks/elitch/buildings.toml").expect("buildings"))
}

/// Where guests walk on holiday evenings, from the entrance.
const MIDWAY: &[(f32, f32)] = &[
    (-955.0, -246.0),
    (-980.0, -262.0),
    (-1008.0, -280.0),
    (-1030.0, -292.0),
    (-1058.0, -300.0),
    (-1090.0, -315.0),
    (-1108.0, -372.0),
    (-1096.0, -400.0),
    (-1106.0, -440.0),
    (-1130.0, -452.0),
    (-1170.0, -455.0),
    (-1196.0, -472.0),
    (-1205.0, -515.0),
    (-1205.0, -545.0),
    (-1200.0, -575.0),
];

fn surface(s: &Stage, kind: Surface, color: kit::Color) -> Skin {
    Skin::new(s.m.tint(kind, WHITE).mat, color)
}

fn house(s: &mut Stage, b: &Building, ring: &[Vec2]) {
    let c = kit::centroid(ring);
    let g = s.ground(c);
    let (top, rise) = (g + b.top as f32 / 100.0, b.rise as f32 / 100.0);
    let eave = top - rise;
    let [walls, cover] = [&b.colors[0], &b.colors[1]].map(|c| hex(c));
    let wall = surface(s, Surface::Stucco, walls);
    let trim = s.matte(0xe4dfd0);
    let pitched = !matches!(b.roof, Roof::Flat | Roof::Ridge);
    let roof = if pitched {
        surface(s, Surface::MetalPainted, cover)
    } else {
        surface(s, Surface::RoofMembrane, cover)
    };
    let wide = kit::area(ring) > 60.0;
    if s.far() && !wide {
        return;
    }
    if b.open {
        if !s.far() {
            let n = ring.len();
            let step = if n > 12 { n / 6 } else { 1 };
            let post = s.paint(0x8e9699);
            for p in ring.iter().step_by(step) {
                let p = *p + (c - *p).normalize_or_zero() * 0.4;
                strut(s, post, p.extend(g), p.extend(eave), 0.09);
            }
        }
        s.b.band(roof, ring, eave - 0.35, eave);
    } else {
        s.b.band(wall, ring, g - 1.5, eave);
        if s.near() {
            openings(s, b, ring, [g, eave]);
            s.b.band(trim, &kit::inset(ring, -0.06), eave - 0.3, eave);
        }
    }
    let (middle, axis, half) = kit::bounding_box(ring);
    let across = axis.perp();
    let plane = |n: Vec2, p: Vec2, h: f32| Plane { n, c: h - n.dot(p) };
    let skirt = if b.open { roof } else { wall };
    match b.roof {
        Roof::Cone | Roof::Tent if ring.len() > 12 || kit::area(ring) < 300.0 => {
            let peak = c.extend(top);
            for i in 0..ring.len() {
                let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                let out = |p: Vec2| (c + (p - c) * 1.06).extend(eave);
                s.b.tri(roof, [out(p), out(q), peak]);
            }
        }
        Roof::Tent => {
            // Bays about 9 m wide, each with a peak.
            s.b.floor(roof, &polygon(ring), eave, true);
            let [n, m] = [half.x, half.y].map(|h| (h / 4.5).round().max(1.0) as i32);
            for i in 0..n {
                for j in 0..m {
                    let u = |k: i32, n: i32, h: f32| (2.0 * k as f32 / n as f32 - 1.0) * h;
                    let q = |a: i32, b: i32| {
                        middle + axis * u(i + a, n, half.x) + across * u(j + b, m, half.y)
                    };
                    let mid = q(0, 0).midpoint(q(1, 1));
                    if !kit::contains(ring, mid) {
                        continue;
                    }
                    let peak = mid.extend(top);
                    let q = [q(0, 0), q(1, 0), q(1, 1), q(0, 1)];
                    for k in 0..4 {
                        let e = |p: Vec2| p.extend(eave + 0.02);
                        s.b.tri(roof, [e(q[k]), e(q[(k + 1) % 4]), peak]);
                    }
                }
            }
        }
        Roof::Gable | Roof::Hip | Roof::Cone | Roof::Round => {
            let mut planes = Vec::new();
            let round = b.roof == Roof::Round;
            for k in [-1.0, 1.0] {
                let edge = middle + across * k * half.y;
                if round {
                    planes.push(plane(-across * k * rise * 1.4 / half.y, edge, 0.0));
                    planes.push(plane(-across * k * rise * 0.35 / half.y, edge, rise * 0.65));
                } else {
                    planes.push(plane(-across * k * rise / half.y, edge, 0.0));
                }
                if matches!(b.roof, Roof::Hip | Roof::Cone) {
                    let end = middle + axis * k * half.x;
                    planes.push(plane(-axis * k * rise / half.y, end, 0.0));
                }
            }
            roof_planes(&mut s.b, roof, skirt, ring, eave, &planes);
        }
        Roof::Flat | Roof::Ridge => {
            let level = if b.open || s.far() { eave } else { eave - 0.45 };
            s.b.floor(roof, &polygon(ring), level, true);
            if b.open {
                s.b.shaded(110, |b| b.floor(roof, &polygon(ring), eave - 0.35, false));
            } else if !s.far() {
                let inner: Vec<Vec2> = kit::inset(ring, 0.25).into_iter().rev().collect();
                s.b.band(wall, &inner, level, eave);
                units(s, ring, level);
            }
            if b.roof == Roof::Ridge {
                let clear = surface(s, Surface::MetalPainted, kit::rgb(0x9fa6a8));
                let q = |u: f32, v: f32| middle + axis * u * half.x + across * v * half.y;
                let band = [q(-0.96, -0.2), q(0.96, -0.2), q(0.96, 0.2), q(-0.96, 0.2)];
                let planes = [-1.0, 1.0].map(|k| {
                    let n = -across * k * rise / (half.y * 0.2);
                    plane(n, middle + across * k * half.y * 0.2, 0.0)
                });
                roof_planes(&mut s.b, clear, clear, &band, eave, &planes);
            }
        }
    }
}

/// Doors, shutters, and signs.
fn openings(s: &mut Stage, b: &Building, ring: &[Vec2], [g, eave]: [f32; 2]) {
    let shade = kit::mix(hex(&b.colors[0]), [40, 44, 50, 255], 0.55);
    let shutter = s.matte(0x8d9294);
    let dark = Skin::new(s.p.matte, shade);
    let base = Skin::new(s.p.matte, kit::shade(hex(&b.colors[0]), 0.72));
    for i in 0..ring.len() {
        let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = p.distance(q);
        if w < 2.5 {
            continue;
        }
        let f = Frame::wall(p.extend(g), q.extend(g));
        s.b.rect(base, &f, 0.0, w, 0.0, 0.8, 0.02);
        let mut rng = Rng::at(p.x, p.y);
        let n = (w / 4.5) as u32;
        for k in 0..n {
            let u = (k as f32 + 0.5) * w / n as f32;
            let h = eave - g;
            match rng.below(5) {
                0 | 1 => {
                    s.b.bar(dark, &f, u - 0.55, u + 0.55, 0.0, 2.15, 0.0, 0.05, 0)
                }
                2 => {
                    let top = (h - 0.8).min(2.6);
                    s.b.bar(shutter, &f, u - 1.4, u + 1.4, 1.0, top, 0.0, 0.06, 0);
                }
                _ => {}
            }
        }
    }
}

/// Air conditioners.
fn units(s: &mut Stage, ring: &[Vec2], z: f32) {
    let area = kit::area(ring);
    let (c, axis, half) = kit::bounding_box(ring);
    let skin = s.matte(0xaeb3b3);
    let mut rng = Rng::at(c.x, c.y);
    for _ in 0..(area / 130.0).min(6.0) as u32 {
        let p =
            c + axis * half.x * rng.range(-0.8, 0.8) + axis.perp() * half.y * rng.range(-0.8, 0.8);
        if kit::contains(ring, p) {
            let f = Frame::facing(p.extend(z), axis.to_angle());
            s.b.bar(skin, &f, -0.9, 0.9, 0.0, 1.2, -0.7, 0.7, 0);
        }
    }
}

pub fn park(park: &mut Park) {
    let level = |park: &Park, cm: &[i32]| -> Vec<Vec2> {
        points(cm).iter().map(|p| park.at(p.x, p.y)).collect()
    };
    // Neighbors share a mesh.
    type House<'a> = (&'a Building, Vec<Vec2>);
    let mut blocks: Vec<([i32; 2], Vec<House>)> = Vec::new();
    for b in &file().building {
        let ring = level(park, &b.ring);
        let cell = (kit::centroid(&ring) / 110.0).floor().as_ivec2().to_array();
        match blocks.iter_mut().find(|k| k.0 == cell) {
            Some(k) => k.1.push((b, ring)),
            None => blocks.push((cell, vec![(b, ring)])),
        }
    }
    for (_, block) in &blocks {
        park.piece([190.0, 650.0], |s| {
            for (b, ring) in block {
                house(s, b, ring);
            }
        });
    }
    landings(park);
    entrance(park);
    pavilions(park);
    let channels: Vec<_> = file()
        .channel
        .iter()
        .map(|l| level(park, &l.line))
        .collect();
    for line in &channels {
        park.piece([150.0, 500.0], |s| channel(s, line));
    }
    let pools: Vec<_> = file().pool.iter().map(|l| level(park, &l.line)).collect();
    let wet = park.wet;
    park.piece([300.0, 900.0], |s| {
        let coping = s.matte(0xd9d5ca);
        let basin = s.matte(0xe9eef0);
        let water = s.paint(0x4fb4c8);
        for ring in &pools {
            // Clear of the slope that the survey found under the pool.
            let c = kit::centroid(ring);
            let g = ring
                .iter()
                .flat_map(|&p| [1.0, 0.7, 0.35].map(|t| s.ground(c.lerp(p, t))))
                .fold(s.ground(c), f32::max);
            s.b.band(coping, ring, g - 1.6, g + 0.16);
            let floor = if wet { water } else { basin };
            s.b.floor(floor, &polygon(ring), g + 0.13, true);
        }
    });
    flume(park);
    small_rides(park);
    back_lot(park);
    lamps(park);
    holidays(park);
    crowd(park);
}

/// Asphalt midway and yards.
fn landings(park: &mut Park) {
    // Strips along the walks, in the order of the lamps.
    let line: Vec<Vec2> = MIDWAY.iter().map(|&(x, y)| park.at(x, y)).collect();
    park.piece([260.0, 700.0], |s| {
        if s.far() {
            return;
        }
        let skin: Skin = s.m.tint(Surface::AsphaltWorn, kit::rgb(0x77756f));
        let normal = |i: usize| {
            let a = line[i.saturating_sub(1)];
            let b = line[(i + 1).min(line.len() - 1)];
            (b - a).normalize_or(Vec2::X).perp()
        };
        for i in 0..line.len() - 1 {
            let (a, b) = (line[i], line[i + 1]);
            let n = (a.distance(b) / 4.0).ceil() as u32;
            for k in 0..n {
                let at = |k: u32, side: f32| {
                    let t = k as f32 / n as f32;
                    let p = a.lerp(b, t) + normal(i).lerp(normal(i + 1), t) * side * 5.0;
                    p.extend(s.ground(p) + 0.05)
                };
                let quad = [at(k, 1.0), at(k, -1.0), at(k + 1, -1.0), at(k + 1, 1.0)];
                s.b.quad(skin, quad);
            }
        }
    });
}

/// The rotunda's dome and the sign over the gates.
fn entrance(park: &mut Park) {
    let c = park.on(-939.4, -254.4);
    let out = Vec2::new(0.86, -0.51);
    park.piece([220.0, 900.0], |s| {
        let blue = surface(s, Surface::MetalPainted, kit::rgb(0x5f6c96));
        let cream = s.matte(0xeae3cd);
        let red = s.paint(0xb23a34);
        let k = s.sides(13.0).min(40);
        let drum = [(12.6, 7.0), (12.6, 9.6), (13.6, 9.8), (13.6, 10.3)];
        s.b.lathe(cream, c, &drum, k);
        let dome = [
            (13.4, 10.3),
            (11.6, 12.4),
            (8.4, 14.4),
            (4.2, 15.9),
            (1.5, 16.4),
        ];
        s.b.lathe(blue, c, &dome, k);
        let cupola = [
            (1.6, 16.3),
            (1.5, 18.2),
            (2.0, 18.4),
            (1.2, 19.4),
            (0.1, 20.6),
        ];
        s.b.lathe(cream, c, &cupola, 8);
        s.b.lathe(red, c, &[(13.65, 9.9), (13.65, 10.2)], k);
        // Stepped gable over the gates, toward the plaza.
        let f = Frame::facing(c + (out * 24.5).extend(0.0), out.to_angle());
        let yellow = s.matte(0xe2c878);
        s.b.bar(yellow, &f, -9.0, 9.0, 3.6, 9.6, -0.6, 0.0, 0);
        s.b.bar(yellow, &f, -5.5, 5.5, 9.6, 11.6, -0.6, 0.0, 0);
        s.b.bar(cream, &f, -9.3, 9.3, 9.4, 9.8, -0.8, 0.2, 0);
        s.b.bar(red, &f, -9.0, 9.0, 3.6, 4.4, 0.0, 1.6, 0);
    });
    let sign = Frame::facing(c + (out * 24.5).extend(6.0), out.to_angle());
    park.piece([220.0, 500.0], |s| {
        if !s.far() {
            write(s, &sign, None);
        }
    });
    let lamp = c + (out * 32.0).extend(7.0);
    let lights = vec![Light::point(lamp.as_dvec3(), kelvin(2900.0), 1500.0, 40.0)];
    park.glow(BOTH, [220.0, 600.0], lights, |s| {
        if !s.far() {
            write(s, &sign.moved(0.0, 0.0, 0.03), Some(Glow::Red));
        }
        let bulb = s.m.glow(Glow::Bulb);
        let n = if s.near() { 36 } else { 14 };
        for i in 0..n {
            let at = |i: u32| {
                let v = Vec2::from_angle(i as f32 / n as f32 * TAU) * 13.7;
                c + v.extend(10.35)
            };
            strut(
                s,
                bulb.into(),
                at(i),
                at(i + 1),
                if s.near() { 0.05 } else { 0.1 },
            );
        }
    });
}

fn write(s: &mut Stage, f: &Frame, glow: Option<Glow>) {
    letters(
        s,
        f,
        [0.0; 3],
        Font::Sans,
        1.7,
        glow,
        0xb23a34,
        "ELITCH GARDENS",
    );
}

/// Round roofs with their own shapes.
fn pavilions(park: &mut Park) {
    let carousel = park.on(-939.7, -221.5);
    park.piece([200.0, 800.0], |s| {
        let gray = surface(s, Surface::RoofShingle, kit::rgb(0x84878a));
        let cream = s.matte(0xe6dfca);
        let k = 16;
        let roof = [
            (11.2, 5.2),
            (4.6, 8.4),
            (4.3, 8.5),
            (4.3, 10.3),
            (5.0, 10.4),
            (0.0, 13.4),
        ];
        s.b.lathe(gray, carousel, &roof, k);
        s.b.lathe(cream, carousel, &[(11.2, 4.5), (11.2, 5.2)], k);
        if !s.far() {
            for i in 0..16 {
                let v = Vec2::from_angle(i as f32 / 16.0 * TAU) * 10.4;
                let foot = carousel + v.extend(0.0);
                strut(s, cream, foot, foot + Vec3::Z * 4.6, 0.12);
            }
        }
    });
    let cups = park.on(-1070.5, -391.0);
    park.piece([170.0, 700.0], |s| {
        let colors = [s.matte(0x3a66ae), s.matte(0xeeeef0)];
        let n = 16;
        let at = |i: u32, r: f32, z: f32| {
            cups + (Vec2::from_angle(i as f32 / n as f32 * TAU) * r).extend(z)
        };
        for i in 0..n {
            let skin = colors[i as usize % 2];
            s.b.quad(
                skin,
                [
                    at(i, 9.6, 3.6),
                    at(i + 1, 9.6, 3.6),
                    at(i + 1, 3.0, 7.5),
                    at(i, 3.0, 7.5),
                ],
            );
            s.b.tri(
                skin,
                [at(i, 3.0, 7.5), at(i + 1, 3.0, 7.5), cups + Vec3::Z * 12.5],
            );
            s.b.quad(
                skin,
                [
                    at(i, 9.6, 3.0),
                    at(i + 1, 9.6, 3.0),
                    at(i + 1, 9.6, 3.6),
                    at(i, 9.6, 3.6),
                ],
            );
            if i % 2 == 0 && !s.far() {
                strut(s, colors[1], at(i, 9.2, 0.0), at(i, 9.2, 3.4), 0.1);
            }
        }
    });
}

/// Concrete trough between rocks.
fn channel(s: &mut Stage, line: &[Vec2]) {
    let concrete = s.matte(0xa58f72);
    let bed = s.matte(0x7d6a52);
    let rock = surface(s, Surface::Rock, kit::rgb(0xa08663));
    let step = if s.far() { 3 } else { 1 };
    let pts: Vec<Vec2> = line.iter().copied().step_by(step).collect();
    let g = s.ground(pts[0]);
    let normal = |i: usize| {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(pts.len() - 1)];
        (b - a).normalize_or(Vec2::X).perp()
    };
    for i in 0..pts.len() - 1 {
        let at = |i: usize, side: f32, z: f32| (pts[i] + normal(i) * side).extend(g + z);
        for k in [-1.0, 1.0_f32] {
            let (a, b) = if k > 0.0 { (i, i + 1) } else { (i + 1, i) };
            let w = 2.6 * k;
            s.b.quad(
                concrete,
                [at(b, w, -1.0), at(a, w, -1.0), at(a, w, 1.1), at(b, w, 1.1)],
            );
            let v = 2.3 * k;
            s.b.quad(
                concrete,
                [at(a, v, 0.2), at(b, v, 0.2), at(b, v, 1.1), at(a, v, 1.1)],
            );
            s.b.quad(
                concrete,
                [at(a, v, 1.1), at(b, v, 1.1), at(b, w, 1.1), at(a, w, 1.1)],
            );
        }
        s.b.quad(
            bed,
            [
                at(i, 2.3, 0.2),
                at(i, -2.3, 0.2),
                at(i + 1, -2.3, 0.2),
                at(i + 1, 2.3, 0.2),
            ],
        );
        let mut rng = Rng::at(pts[i].x, pts[i].y);
        if rng.chance(0.5) && !s.far() {
            let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
            let r = rng.range(0.8, 1.9);
            let c = at(i, side * (2.9 + r), 0.0);
            let shape = [(r, -0.5), (r * 0.8, r * 0.5), (r * 0.3, r * 0.9), (0.0, r)];
            s.b.lathe(rock, c, &shape, 6);
        }
    }
}

/// Shipwreck Falls: boats climb northeast, turn, and drop into the pool.
fn flume(park: &mut Park) {
    let on = |x: f32, y: f32, z: f32| park.on(x, y) + Vec3::Z * z;
    let mut line = vec![on(-1172.0, -558.0, 3.0), on(-1151.0, -538.0, 11.0)];
    let hub = Vec2::new(-1136.5, -512.0);
    for i in 0..=8 {
        let a = -0.75 + i as f32 / 8.0 * 3.1;
        let p = hub + Vec2::from_angle(a) * 9.2;
        line.push(on(p.x, p.y, 18.8 - i as f32 * 0.08));
    }
    line.extend([
        on(-1150.0, -511.0, 17.6),
        on(-1163.0, -525.5, 8.5),
        on(-1173.0, -537.0, 1.6),
        on(-1180.0, -545.0, 0.9),
    ]);
    park.piece([170.0, 700.0], |s| {
        let rust = s.matte(0x776a5c);
        let wood = s.matte(0x665a4e);
        let width = 1.7;
        let normal = |i: usize| {
            let a = line[i.saturating_sub(1)];
            let b = line[(i + 1).min(line.len() - 1)];
            (b - a).cross(Vec3::Z).normalize_or(Vec3::X)
        };
        for i in 0..line.len() - 1 {
            let at = |j: usize, k: f32, z: f32| line[j] + normal(j) * k * width + Vec3::Z * z;
            let (a, b) = (i, i + 1);
            let up = [
                at(a, -1.0, 0.0),
                at(a, 1.0, 0.0),
                at(b, 1.0, 0.0),
                at(b, -1.0, 0.0),
            ];
            s.b.quad(rust, up);
            s.b.quad(
                rust,
                [up[3], up[2], up[1], up[0]].map(|p| p - Vec3::Z * 0.4),
            );
            for k in [-1.0, 1.0] {
                let q = [at(a, k, -0.4), at(b, k, -0.4), at(b, k, 1.0), at(a, k, 1.0)];
                s.b.quad(rust, q);
                s.b.quad(rust, [q[3], q[2], q[1], q[0]]);
            }
            let n = (line[i].distance(line[i + 1]) / 5.0).ceil() as u32;
            for j in 0..n {
                let p = line[i].lerp(line[i + 1], j as f32 / n as f32);
                let g = s.ground(p.truncate());
                if p.z - g < 2.0 {
                    continue;
                }
                let r = if s.far() { 0.3 } else { 0.15 };
                let feet = [-1.0, 1.0].map(|k| (p + normal(i) * k * 2.4).with_z(g));
                for (foot, k) in feet.into_iter().zip([-1.0, 1.0]) {
                    strut(s, wood, foot, p + normal(i) * k * 1.4 - Vec3::Z * 0.3, r);
                }
                if !s.far() {
                    let stories = ((p.z - g) / 4.0) as u32;
                    for m in 0..stories {
                        let z = |m: u32| (p.z - g) * m as f32 / stories as f32;
                        let side = |k: usize, z: f32| {
                            let head = p + normal(i) * [-1.4, 1.4][k];
                            feet[k].lerp(head, z / (p.z - g))
                        };
                        strut(s, wood, side(0, z(m)), side(1, z(m + 1)), r * 0.7);
                        strut(s, wood, side(0, z(m + 1)), side(1, z(m + 1)), r * 0.7);
                    }
                }
            }
        }
        // The splash pool and the landing.
        let c = s.ground(line[line.len() - 1].truncate());
        let mid = line[line.len() - 1].with_z(c) + Vec3::new(2.0, 6.0, 0.0);
        s.b.lathe(
            rust,
            mid,
            &[(16.0, -0.5), (16.0, 0.6), (15.4, 0.6), (15.4, 0.1)],
            18,
        );
        s.b.disc(rust, mid + Vec3::Z * 0.1, Vec3::Z, 15.4, 18);
    });
}

fn small_rides(park: &mut Park) {
    // Sea Dragon.
    let c = park.on(-1177.0, -512.0);
    let axis = Vec3::new(0.62, 0.78, 0.0);
    let along = axis.cross(Vec3::Z);
    let pivot = c + Vec3::Z * 10.6;
    park.piece([150.0, 550.0], |s| {
        let white = s.paint(0xe6e8e8);
        let r = if s.far() { 0.32 } else { 0.2 };
        for k in [-1.0, 1.0] {
            for u in [-1.0, 1.0] {
                strut(
                    s,
                    white,
                    c + axis * k * 2.6 + along * u * 5.2,
                    pivot + axis * k * 1.6,
                    r,
                );
            }
        }
        strut(s, white, pivot - axis * 1.8, pivot + axis * 1.8, r);
    });
    let rock = Motion::Rock {
        center: pivot,
        axis,
        reach: 0.95,
        period: 5.2,
    };
    park.show(BOTH, [110.0, 400.0], rock, vec![0.0], |s| {
        let (brown, gold) = (s.paint(0x7a3f22), s.paint(0xd9a93a));
        let hull: Vec<Vec3> = (-4..=4)
            .map(|i| {
                let a = i as f32 * 0.16;
                along * a.sin() * 9.4 - Vec3::Z * a.cos() * 9.4
            })
            .collect();
        s.b.pipe(brown, &hull, 0.85, 6);
        for h in [hull[0], hull[8]] {
            strut(s, gold, h, h * 1.02 + Vec3::Z * 2.2, 0.22);
        }
        for i in [2, 6] {
            for k in [-1.0, 1.0] {
                strut(s, gold, axis * k * 0.9, hull[i] + axis * k * 0.8, 0.07);
            }
        }
    });
    // Troika.
    let c = park.on(-1090.0, -471.0);
    park.piece([150.0, 500.0], |s| {
        let deck = s.matte(0xc2b8a4);
        s.b.lathe(deck, c, &[(10.6, -0.4), (10.6, 0.3), (0.0, 0.3)], 24);
    });
    let spin = |center: Vec3, period: f32| Motion::Spin {
        center,
        axis: Vec3::Z,
        period,
    };
    park.show(BOTH, [100.0, 350.0], spin(c, 14.0), vec![0.0], |s| {
        let (white, green) = (s.paint(0xdcdfe0), s.paint(0x3f8f5a));
        s.b.lathe(
            white,
            Vec3::Z * 0.3,
            &[(1.4, 0.0), (0.7, 1.2), (0.6, 3.6), (0.0, 4.2)],
            9,
        );
        for i in 0..3 {
            let v = Vec2::from_angle(i as f32 / 3.0 * TAU);
            let hub = (v * 5.8).extend(2.6);
            strut(s, white, Vec3::Z * 3.4, hub, 0.24);
            for j in 0..7 {
                let w = Vec2::from_angle(j as f32 / 7.0 * TAU) * 2.7;
                let car = hub + w.extend(-0.9);
                if !s.far() {
                    strut(s, white, hub, car + Vec3::Z * 0.4, 0.07);
                }
                let half = Vec3::new(0.5, 0.5, 0.4);
                s.b.cuboid(green, car - half, car + half);
            }
        }
    });
    // Dragonwing.
    let c = park.on(-1190.0, -385.0);
    park.piece([150.0, 600.0], |s| {
        let blue = s.paint(0x2c4f96);
        s.b.tube(
            blue,
            c,
            c + Vec3::Z * 18.0,
            0.7,
            0.55,
            s.sides(0.7).max(6),
            true,
        );
        s.b.lathe(blue, c, &[(3.0, 0.0), (3.0, 0.5), (0.8, 0.8)], 10);
    });
    park.show(
        SUMMER,
        [120.0, 400.0],
        spin(c + Vec3::Z * 16.4, 9.0),
        vec![0.0],
        |s| {
            let (blue, black) = (s.paint(0x35589f), s.paint(0x1c1d22));
            for i in 0..12 {
                let v = Vec2::from_angle(i as f32 / 12.0 * TAU);
                let tip = (v * 6.4).extend(0.4);
                strut(s, blue, (v * 0.7).extend(0.0), tip, 0.11);
                if !s.far() {
                    let seat = (v * 6.6).extend(-6.5);
                    strut(s, black, tip, seat, 0.025);
                    let half = Vec3::new(0.7, 0.7, 0.35);
                    s.b.cuboid(black, seat - half, seat + half);
                }
            }
        },
    );
    // Turn of the Century, a balloon of swings on an island in the pond.
    let c = park.on(-1082.0, -352.5);
    park.show(BOTH, [120.0, 400.0], spin(c, 11.0), vec![0.0], |s| {
        let hues = [0xc33f34, 0xe2b53a, 0x3a66ae].map(|c| s.paint(c));
        let n = 12;
        let at =
            |i: u32, r: f32, z: f32| (Vec2::from_angle(i as f32 / n as f32 * TAU) * r).extend(z);
        for i in 0..n {
            let skin = hues[i as usize % 3];
            let rows = [
                (1.4, 0.4),
                (1.6, 3.9),
                (5.2, 4.9),
                (5.4, 5.6),
                (3.9, 7.4),
                (0.05, 8.4),
            ];
            for w in rows.windows(2) {
                let ((r0, z0), (r1, z1)) = (w[0], w[1]);
                s.b.quad(
                    skin,
                    [
                        at(i, r0, z0),
                        at(i + 1, r0, z0),
                        at(i + 1, r1, z1),
                        at(i, r1, z1),
                    ],
                );
            }
            if !s.far() {
                for r in [4.0, 5.1] {
                    let seat = at(i, r + 0.7, 1.5);
                    strut(s, hues[1], at(i, r, 4.8), seat, 0.02);
                    s.b.cuboid(hues[2], seat - Vec3::splat(0.25), seat + Vec3::splat(0.25));
                }
            }
        }
    });
    // Spider, and Hollywood and Vine.
    for (x, y, arms, reach, color) in [
        (-1103.5, -329.5, 6, 6.2, 0x23252b),
        (-1065.0, -314.0, 8, 6.0, 0xb53a34),
    ] {
        let c = park.on(x, y);
        park.piece([130.0, 400.0], |s| {
            let deck = s.matte(0x9d9a92);
            s.b.lathe(deck, c, &[(8.2, -0.4), (8.2, 0.4), (0.0, 0.4)], 20);
        });
        park.show(BOTH, [100.0, 300.0], spin(c, 8.0), vec![0.0], |s| {
            let skin = s.paint(color);
            s.b.lathe(
                skin,
                Vec3::Z * 0.4,
                &[(1.2, 0.0), (0.9, 1.6), (0.0, 2.2)],
                8,
            );
            for i in 0..arms {
                let v = Vec2::from_angle(i as f32 / arms as f32 * TAU);
                let end = (v * reach).extend(1.3);
                strut(s, skin, Vec3::Z * 1.9, end + Vec3::Z * 0.8, 0.14);
                let half = Vec3::new(0.9, 0.9, 0.45);
                s.b.cuboid(skin, end - half, end + half);
            }
        });
    }
}

/// Storage beside the service road, seen from the trains.
fn back_lot(park: &mut Park) {
    // Place, compass heading, size, and color.
    let boxes = [
        (-1143.0, -585.0, 52.0, [6.1, 2.4, 2.6], 0x9a9d9c),
        (-1121.0, -566.0, 52.0, [6.1, 2.4, 2.6], 0x7c4a36),
        (-1010.0, -492.0, 62.0, [12.2, 2.5, 3.6], 0xe4e5e3),
        (-1006.0, -497.0, 62.0, [12.2, 2.5, 3.6], 0xd8dad8),
        (-1001.0, -455.0, 75.0, [12.2, 2.6, 2.7], 0xb0502f),
        (-1000.0, -448.0, 75.0, [12.2, 2.6, 2.7], 0x4a6a7e),
        (-1021.0, -470.0, 62.0, [6.1, 2.4, 2.6], 0x4f8a4a),
        (-1015.0, -478.0, 62.0, [6.1, 2.4, 2.6], 0xd9b13a),
        (-1031.0, -478.0, 30.0, [9.0, 6.0, 4.2], 0x5d86b0),
        (-1222.0, -748.0, 8.0, [6.1, 2.4, 2.6], 0x9a9d9c),
        (-1228.0, -750.0, 8.0, [6.1, 2.4, 2.6], 0x7c4a36),
        (-1240.0, -745.0, 95.0, [12.2, 2.4, 2.6], 0xc9ccca),
        (-1253.0, -752.0, 95.0, [6.1, 2.4, 2.6], 0x47688a),
        (-1031.0, -432.0, 62.0, [12.2, 2.4, 2.6], 0xc4502f),
        (-1024.0, -424.0, 62.0, [12.2, 2.4, 2.6], 0xc4502f),
        (-1039.0, -441.0, 140.0, [12.2, 2.4, 2.6], 0xb84a2c),
    ];
    let boxes = boxes.map(|(x, y, bearing, size, color)| (park.on(x, y), bearing, size, color));
    park.piece([220.0, 700.0], |s| {
        for (c, bearing, [l, w, h], color) in boxes {
            let skin = surface(s, Surface::MetalPainted, kit::rgb(color));
            let f = Frame::facing(c, (90.0_f32 - bearing).to_radians());
            s.b.bar(skin, &f, -w / 2.0, w / 2.0, 0.0, h, -l / 2.0, l / 2.0, 0);
            if s.near() {
                let rib = Skin::new(skin.mat, kit::shade(kit::rgb(color), 0.8));
                let n = (l / 0.6) as u32;
                for side in [f.turned(TAU / 4.0), f.turned(-TAU / 4.0)] {
                    for i in 0..n {
                        let u = (i as f32 + 0.5) / n as f32 * l - l / 2.0;
                        s.b.rect(
                            rib,
                            &side,
                            u - 0.08,
                            u + 0.08,
                            0.15,
                            h - 0.15,
                            w / 2.0 + 0.01,
                        );
                    }
                }
            }
        }
    });
}

/// Points along the midway about `step` apart, with the direction.
fn along_midway(park: &Park, step: f32) -> Vec<(Vec3, Vec2)> {
    let mut out = Vec::new();
    for w in MIDWAY.windows(2) {
        let (a, b) = (Vec2::from(w[0]), Vec2::from(w[1]));
        let n = (a.distance(b) / step).round().max(1.0) as u32;
        for i in 0..n {
            let p = a.lerp(b, i as f32 / n as f32);
            out.push((park.on(p.x, p.y), (b - a).normalize()));
        }
    }
    out
}

fn lamps(park: &mut Park) {
    let posts: Vec<Vec3> = along_midway(park, 24.0)
        .into_iter()
        .enumerate()
        .map(|(i, (p, d))| p + (d.perp() * if i % 2 == 0 { 5.5 } else { -5.5 }).extend(0.0))
        .collect();
    park.piece([130.0, 260.0], |s| {
        if s.far() {
            return;
        }
        let green = s.paint(0x24443a);
        for p in &posts {
            strut(s, green, *p, *p + Vec3::Z * 4.2, 0.07);
        }
    });
    let lights = posts
        .iter()
        .step_by(2)
        .map(|p| {
            Light::point(
                (*p + Vec3::Z * 4.4).as_dvec3(),
                kelvin(2700.0),
                2800.0,
                36.0,
            )
        })
        .collect();
    park.glow(BOTH, [130.0, 500.0], lights, |s| {
        let bulb = s.m.glow(Glow::Bulb);
        for p in &posts {
            s.b.sphere(bulb, *p + Vec3::Z * 4.4, 0.2, if s.near() { 8 } else { 4 });
        }
    });
}

/// Pinpoints on a cone, or solid threads from afar.
fn strands(s: &mut Stage, glow: Glow, foot: Vec3, r: f32, h: f32, threads: u32, r1: f32) {
    let mat = s.m.glow(glow);
    for i in 0..threads {
        let v = Vec2::from_angle(i as f32 / threads as f32 * TAU);
        let a = foot + (v * r).extend(0.2);
        let b = foot + (v * r1).extend(h);
        if s.near() {
            let n = (a.distance(b) / 0.45) as u32;
            for j in 0..n {
                let p = a.lerp(b, (j as f32 + (i % 2) as f32 * 0.5) / n as f32);
                s.b.lathe(mat, p, &[(0.0, -0.06), (0.06, 0.0), (0.0, 0.06)], 3);
            }
        } else {
            let k = if s.far() { 0.16 } else { 0.08 };
            s.b.tube(mat, a, b, k, k, 3, false);
        }
    }
}

/// Trunk and branches wound with lamps.
fn wrapped(s: &mut Stage, glow: Glow, foot: Vec3, h: f32) {
    let mat = s.m.glow(glow);
    let fork = foot + Vec3::Z * h * 0.35;
    let branches = if s.far() { 4 } else { 8 };
    let mut rng = Rng::at(foot.x, foot.y);
    let mut limbs = vec![(foot, fork, 0.16)];
    for i in 0..branches {
        let v = Vec2::from_angle((i as f32 + rng.unit()) / branches as f32 * TAU);
        let reach = h * rng.range(0.16, 0.36);
        let tip = foot + (v * reach).extend(h * rng.range(0.72, 1.0));
        limbs.push((fork, tip, 0.12));
    }
    for (a, b, r) in limbs {
        if !s.near() {
            let r = if s.far() { r * 1.5 } else { r };
            s.b.tube(mat, a, b, r, r * 0.7, 3, false);
            continue;
        }
        let n = (a.distance(b) / 0.2) as u32;
        for j in 0..n {
            let v = Vec2::from_angle(j as f32 * 2.4) * r;
            let c = a.lerp(b, j as f32 / n as f32) + v.extend(0.0);
            s.b.lathe(mat, c, &[(0.0, -0.08), (0.08, 0.0), (0.0, 0.08)], 3);
        }
    }
}

fn holidays(park: &mut Park) {
    let point = |p: Vec3, z: f32, glow: Glow, candela: f32| {
        Light::point((p + Vec3::Z * z).as_dvec3(), glow.color(), candela, 28.0)
    };
    // Blue tree with golden ornaments.
    let tree = park.on(-1222.0, -531.0);
    let lights = vec![point(
        tree + Vec3::new(0.0, -7.0, 0.0),
        5.0,
        Glow::Blue,
        1100.0,
    )];
    park.glow(HOLIDAYS, [110.0, 500.0], lights, |s| {
        strands(
            s,
            Glow::Blue,
            tree,
            5.4,
            15.0,
            if s.far() { 12 } else { 30 },
            0.4,
        );
        let gold = s.m.glow(Glow::Gold);
        for j in 0..5 {
            let z = 1.6 + j as f32 * 2.6;
            let r = 5.4 * (1.0 - z / 15.6);
            let n = 10 - j * 2;
            for i in 0..n {
                let v = Vec2::from_angle((i as f32 + j as f32 * 0.5) / n as f32 * TAU);
                let c = tree + (v * (r + 0.15)).extend(z);
                let f = Frame::facing(c, v.to_angle());
                let sides = if s.near() { 10 } else { 5 };
                for k in 0..sides {
                    let at = |k: u32| {
                        let w = Vec2::from_angle(k as f32 / sides as f32 * TAU) * 0.75;
                        f.at(w.x, w.y, 0.0)
                    };
                    let t = if s.near() { 0.045 } else { 0.08 };
                    strut(s, gold.into(), at(k), at(k + 1), t);
                }
            }
        }
        let bulb = s.m.glow(Glow::Bulb);
        s.b.sphere(bulb, tree + Vec3::Z * 15.6, 0.4, 6);
    });
    // Snowman to walk through.
    let snowman = park.on(-1098.0, -388.0);
    let lights = vec![point(
        snowman + Vec3::new(5.0, -5.0, 0.0),
        4.0,
        Glow::White,
        700.0,
    )];
    park.glow(HOLIDAYS, [110.0, 500.0], lights, |s| {
        let white = s.m.glow(Glow::White);
        let red = s.m.glow(Glow::Red);
        for (z, r) in [(2.4, 2.9), (6.3, 2.0), (9.2, 1.4)] {
            let n = if s.near() { 14 } else { 8 };
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU;
                let rib: Vec<Vec3> = (0..=8)
                    .map(|j| {
                        let (sin, cos) = (j as f32 / 8.0 * TAU / 2.0).sin_cos();
                        let v = Vec2::from_angle(a) * r * sin;
                        snowman + v.extend(z - cos * r)
                    })
                    .collect();
                s.b.pipe(white, &rib, if s.near() { 0.04 } else { 0.1 }, 3);
            }
        }
        for z in [7.9, 8.15, 10.4] {
            let ring = [(1.5, 0.0), (1.55, 0.12), (1.5, 0.24)];
            s.b.lathe(red, snowman + Vec3::Z * z, &ring, 12);
        }
        s.b.lathe(red, snowman + Vec3::Z * 10.5, &[(1.0, 0.0), (1.0, 1.4)], 12);
    });
    // Orange tunnel.
    let mouth = park.on(-1058.0, -334.0);
    park.glow(
        HOLIDAYS,
        [110.0, 400.0],
        vec![point(mouth, 3.0, Glow::Gold, 700.0)],
        |s| {
            let mats = [s.m.glow(Glow::Orange), s.m.glow(Glow::Bulb)];
            for i in 0..9 {
                let x = i as f32 * 1.4 - 5.6;
                let hoop: Vec<Vec3> = (0..=10)
                    .map(|j| {
                        let (sin, cos) = (j as f32 / 10.0 * TAU / 2.0).sin_cos();
                        mouth + Vec3::new(x, cos * 2.4, sin * 3.6)
                    })
                    .collect();
                s.b.pipe(mats[i % 2], &hoop, if s.near() { 0.05 } else { 0.1 }, 3);
            }
        },
    );
    // Wrapped trees beside the walks, and the hedges of the back lot.
    let mut trees: Vec<(Vec3, f32, Glow)> = Vec::new();
    let hues = [
        Glow::Bulb,
        Glow::Red,
        Glow::Green,
        Glow::Blue,
        Glow::Purple,
        Glow::White,
    ];
    for (i, (p, d)) in along_midway(park, 9.0).into_iter().enumerate() {
        let mut rng = Rng::at(p.x, p.y);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let q = p + (d.perp() * side * rng.range(6.5, 10.0)).extend(0.0);
        trees.push((q, rng.range(3.0, 7.5), rng.pick(&hues)));
    }
    for (x, y) in [
        (-1180.0, -596.0),
        (-1151.0, -590.0),
        (-1137.0, -560.0),
        (-1118.0, -549.0),
        (-1100.0, -538.0),
        (-1084.0, -528.0),
        (-1070.0, -520.0),
        (-1203.0, -622.0),
    ] {
        let mut rng = Rng::at(x, y);
        trees.push((park.on(x, y), rng.range(4.0, 7.0), rng.pick(&hues)));
    }
    for part in trees.chunks(18) {
        park.glow(HOLIDAYS, [60.0, 260.0], Vec::new(), |s| {
            for &(p, h, glow) in part {
                wrapped(s, glow, p, h);
            }
        });
    }
    // Bulbs along the eaves.
    let eaves: Vec<(Vec<Vec2>, f32)> = file()
        .building
        .iter()
        .filter(|b| b.roof != Roof::Tent)
        .map(|b| {
            let ring: Vec<Vec2> = points(&b.ring).iter().map(|p| park.at(p.x, p.y)).collect();
            let g = (park.ground)(kit::centroid(&ring));
            (ring, g + (b.top - b.rise) as f32 / 100.0)
        })
        .filter(|(ring, _)| (90.0..1200.0).contains(&kit::area(ring)) && ring.len() < 20)
        .collect();
    for part in eaves.chunks(10) {
        park.glow(HOLIDAYS, [80.0, 350.0], Vec::new(), |s| {
            let bulb = s.m.glow(Glow::Bulb);
            for (ring, z) in part {
                let ring = kit::inset(ring, -0.1);
                for i in 0..ring.len() {
                    let (a, b) = (ring[i].extend(*z), ring[(i + 1) % ring.len()].extend(*z));
                    if s.near() {
                        let n = (a.distance(b) / 0.5) as u32;
                        for j in 0..n {
                            let p = a.lerp(b, j as f32 / n as f32);
                            s.b.lathe(bulb, p, &[(0.0, -0.08), (0.08, 0.0), (0.0, 0.08)], 3);
                        }
                    } else {
                        strut(s, bulb.into(), a, b, if s.far() { 0.16 } else { 0.08 });
                    }
                }
            }
        });
    }
}

fn crowd(park: &mut Park) {
    let mut people = Vec::new();
    for (p, d) in along_midway(park, 2.6) {
        let mut rng = Rng::at(p.x, p.y);
        let q = p + (d.perp() * rng.range(-4.5, 4.5)).extend(0.0);
        people.push((q, rng.unit() * TAU, rng.range(1.45, 1.85), rng.bits()));
    }
    for part in people.chunks(70) {
        park.show(BOTH, [60.0, 160.0], Motion::Still, vec![0.0], |s| {
            if s.far() {
                return;
            }
            let coats = [
                0x23262c, 0x2c3a57, 0x5a2a2e, 0x4b5548, 0x7a7d80, 0x8a6a45, 0xa33a34,
            ];
            for &(p, heading, h, bits) in part {
                let coat = s.matte(coats[bits as usize % coats.len()]);
                let legs = s.matte(0x2a2c33);
                let skin = s.matte([0xd8a888, 0xb98663, 0x7d5338][(bits >> 8) as usize % 3]);
                let f = Frame::facing(p, heading);
                let k = h / 1.75;
                s.b.bar(legs, &f, -0.17 * k, 0.17 * k, 0.0, 0.85 * k, -0.1, 0.1, 0);
                s.b.bar(
                    coat,
                    &f,
                    -0.25 * k,
                    0.25 * k,
                    0.8 * k,
                    1.48 * k,
                    -0.15,
                    0.15,
                    0,
                );
                let sides = if s.near() { 7 } else { 4 };
                s.b.sphere(skin, p + Vec3::Z * 1.62 * k, 0.12, sides);
            }
        });
        park.shows.last_mut().unwrap().stays = Stays::Open;
    }
}
