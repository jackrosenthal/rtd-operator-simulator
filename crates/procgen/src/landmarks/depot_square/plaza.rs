//! Plaza over the station, from the entrance to Junction Place: concrete
//! crossed by brick bands, planters, lamps, and trees of bent aluminum.

use std::f32::consts::TAU;

use glam::{DVec2, Quat, Vec2, Vec3};
use rtd_render::{Surface, kelvin};

use super::super::cheesman::plants::{FOUNTAIN_GRASS, MILLET};
use super::super::massing::clip;
use super::super::stage::Stage;
use super::ring;
use crate::kit::{Frame, Rng, Skin, WHITE, contains, inset, polygon, skip};
use crate::palette::{Align, Font, Lamp, Text};
use crate::stations::junction::ORIGIN;

const MAIN: [[f32; 2]; 34] = [
    [-43.0, -16.6],
    [-38.6, -16.6],
    [-38.6, -11.4],
    [-34.4, -6.1],
    [-28.6, -8.4],
    [-28.3, -10.3],
    [-26.5, -12.9],
    [-23.5, -14.9],
    [-20.0, -15.9],
    [-17.0, -15.6],
    [-14.0, -13.5],
    [-6.8, -16.5],
    [11.6, -16.5],
    [11.6, -10.8],
    [41.6, -10.5],
    [28.0, -4.5],
    [19.8, 1.9],
    [14.0, 4.5],
    [8.0, 4.2],
    [4.8, 14.0],
    [0.4, 13.0],
    [-3.0, 21.5],
    [-3.6, 26.0],
    [-4.2, 26.6],
    [-10.2, 22.1],
    [-20.1, 16.3],
    [-27.0, 12.4],
    [-33.2, 8.2],
    [-38.2, 1.7],
    [-41.3, -1.7],
    [-42.0, -5.0],
    [-42.6, -8.5],
    [-43.2, -12.0],
    [-43.3, -14.0],
];
const ALLEY: [[f32; 2]; 7] = [
    [-6.8, -16.5],
    [-6.7, -90.0],
    [0.0, -90.0],
    [0.0, -27.6],
    [11.0, -27.6],
    [11.6, -24.4],
    [11.6, -16.5],
];
/// Between the alley and the parapet above the bus doors.
const BEHIND: [[f32; 2]; 4] = [[-9.2, -16.5], [-9.2, -28.8], [-6.7, -28.8], [-6.8, -16.5]];
/// Brick around the depot.
const TERRACE: [[f32; 2]; 13] = [
    [0.4, 13.0],
    [4.8, 14.0],
    [8.0, 4.2],
    [14.0, 4.5],
    [20.0, 1.0],
    [40.0, 24.0],
    [33.0, 31.0],
    [22.0, 36.0],
    [10.0, 37.3],
    [5.0, 33.4],
    [0.0, 30.0],
    [-3.6, 26.0],
    [-3.0, 21.5],
];
/// Sidewalk across Junction Place.
const ACROSS: [[f32; 2]; 12] = [
    [-45.3, 10.3],
    [-38.2, 16.9],
    [-27.2, 25.3],
    [-15.2, 33.4],
    [-8.0, 38.2],
    [-12.5, 40.3],
    [-19.5, 39.6],
    [-38.5, 22.3],
    [-40.0, 20.5],
    [-47.5, 15.0],
    [-52.5, 9.0],
    [-51.0, 7.3],
];
const OVERLOOK: [[f32; 2]; 8] = [
    [-8.6, 38.6],
    [-1.5, 43.0],
    [-2.0, 44.2],
    [-4.0, 44.5],
    [-6.0, 45.0],
    [-8.5, 43.5],
    [-9.5, 41.0],
    [-12.0, 40.3],
];
const ROAD: [[f32; 2]; 11] = [
    [-42.9, -12.0],
    [-41.0, -1.5],
    [-38.0, 2.0],
    [-33.0, 8.5],
    [-20.0, 16.7],
    [-10.0, 22.5],
    [-8.0, 38.2],
    [-15.2, 33.4],
    [-27.2, 25.3],
    [-38.2, 16.9],
    [-45.3, 10.3],
];

/// Walk between the ramp and the hotel.
const WALK: [[f32; 2]; 4] = [[-44.0, -34.2], [-6.8, -34.1], [-6.8, -28.9], [-44.0, -28.9]];

/// Planting between the plaza and the ramp, behind a low curved wall.
const GARDEN: [[f32; 2]; 12] = [
    [-38.5, -16.8],
    [-6.8, -16.8],
    [-14.0, -13.4],
    [-17.0, -15.5],
    [-20.0, -15.8],
    [-23.5, -14.8],
    [-26.5, -12.8],
    [-28.3, -10.3],
    [-28.5, -8.3],
    [-34.3, -5.9],
    [-35.6, -7.5],
    [-38.5, -11.4],
];

/// Planting between the plaza and Junction Place.
const BED: [[f32; 2]; 14] = [
    [-43.9, -11.5],
    [-42.5, -11.7],
    [-41.3, -10.8],
    [-41.8, -10.2],
    [-40.8, -7.8],
    [-40.3, -5.0],
    [-39.6, -2.9],
    [-39.5, -1.6],
    [-40.4, -0.24],
    [-41.0, -0.5],
    [-41.6, -1.8],
    [-42.6, -3.6],
    [-42.9, -5.8],
    [-43.2, -7.8],
];
/// Where the bed's tree stands, and blocks of stone along the street.
pub(crate) const BED_TREE: [f32; 2] = [-42.2, -8.1];
const STONES: [[f32; 2]; 6] = [
    [-40.4, -0.9],
    [-41.0, -1.8],
    [-41.9, -3.8],
    [-42.3, -4.6],
    [-42.4, -5.9],
    [-42.4, -9.9],
];

/// Middles of the planters in rows.
const ROWS: [[f32; 2]; 6] = [
    [-5.75, 12.1],
    [-16.0, 5.35],
    [-3.25, 4.4],
    [-21.25, 0.9],
    [-27.35, -3.25],
    [-13.25, -3.5],
];
const PLANTERS: [[[f32; 2]; 4]; 6] = [
    [[0.4, 12.6], [3.6, 2.7], [8.0, 4.05], [4.7, 13.8]],
    [[9.9, 25.5], [6.5, 21.7], [11.4, 17.1], [14.9, 21.2]],
    [[6.7, -5.9], [8.7, -11.9], [12.85, -10.5], [11.0, -4.85]],
    [[15.5, -6.2], [16.6, -9.7], [20.0, -9.0], [18.7, -5.4]],
    [[21.5, -6.0], [22.6, -9.6], [25.8, -8.4], [24.7, -5.1]],
    [[29.0, -6.4], [29.0, -9.0], [37.6, -9.0], [37.6, -6.4]],
];
/// Round grates with trees.
pub(crate) const WELLS: [[f32; 2]; 9] = [
    [-23.3, 28.0],
    [-30.8, 21.9],
    [-45.6, 9.9],
    [-11.5, 16.6],
    [-20.9, 12.4],
    [-25.0, 7.6],
    [-33.7, 1.6],
    [-5.7, 41.5],
    [6.6, 30.0],
];
const POTS: [[f32; 2]; 10] = [
    [-9.4, 29.8],
    [-11.8, 27.1],
    [-27.4, 21.7],
    [-31.2, 13.4],
    [-11.7, 18.6],
    [-29.2, 8.1],
    [-31.7, 5.8],
    [0.1, 41.9],
    [0.6, 30.4],
    [-44.5, 11.7],
];
const LAMPS: [[f32; 2]; 16] = [
    [-15.1, 34.6],
    [-24.5, 22.7],
    [-19.6, 15.4],
    [-5.0, 19.85],
    [-4.35, 15.6],
    [-14.35, 8.55],
    [-44.5, 7.0],
    [-25.4, 0.5],
    [0.3, 1.3],
    [-9.85, -7.9],
    [-33.9, -7.3],
    [-13.1, -14.5],
    [6.3, 13.8],
    [9.3, -1.7],
    [26.3, -3.1],
    [34.1, 6.4],
];
const BOLLARDS: [[f32; 2]; 19] = [
    [-12.3, 36.1],
    [-18.2, 32.1],
    [-1.3, 40.0],
    [-22.3, 24.9],
    [-28.3, 20.7],
    [-31.7, 19.6],
    [-34.8, 17.6],
    [-37.7, 15.5],
    [-17.3, 17.4],
    [-13.5, 18.7],
    [-8.9, 19.0],
    [-3.0, 23.0],
    [-23.0, 13.2],
    [-25.3, 10.5],
    [-27.9, 8.2],
    [-30.5, 6.1],
    [-33.1, 4.5],
    [1.5, 30.8],
    [4.5, 33.3],
];
/// Benches, with the way that a person on the bench faces.
pub(crate) const BENCHES: [([f32; 2], f32); 6] = [
    ([-22.2, 11.2], -0.86),
    ([-23.8, 9.0], -0.86),
    ([-19.4, 13.4], -0.86),
    ([-35.5, 0.8], -0.6),
    ([-32.2, 2.3], -0.86),
    ([-17.8, -11.5], 1.7),
];
/// Beside the bed at the street.
pub(crate) const CAN: [f32; 2] = [-39.0, -4.1];
/// Trees of bent aluminum rings, lit at night.
const LIT: [[f32; 2]; 5] = [
    [-21.6, -9.8],
    [-0.15, -5.4],
    [5.0, 20.5],
    [-6.0, -57.2],
    [-6.0, -88.5],
];

/// Unit vectors across the bands.
const ACROSS_STREET: Vec2 = Vec2::new(0.642_787_6, 0.766_044_4);
const ALONG_STREET: Vec2 = Vec2::new(-0.766_044_4, 0.642_787_6);

fn paved() -> [Vec<Vec2>; 6] {
    [
        ring(&MAIN),
        ring(&ALLEY),
        ring(&WALK),
        ring(&TERRACE),
        ring(&ACROSS),
        ring(&OVERLOOK),
    ]
}

/// Whether the plaza covers a place in the world, where the map's grass and
/// furniture give way.
pub(crate) fn covers(at: DVec2) -> bool {
    let p = (at - ORIGIN.as_dvec2()).as_vec2();
    let near = p.x > -53.0 && p.x < 42.0 && p.y > -91.0 && p.y < 46.0;
    near && (contains(&ring(&GARDEN), p) || paved().iter().any(|r| contains(r, p)))
}

/// Whether the plaza hides a triangle of the ground.  Curbs and walks of the
/// map stand higher than the plaza in places.
pub(crate) fn hides(corners: [DVec2; 3]) -> bool {
    let t = corners.map(|c| (c - ORIGIN.as_dvec2()).as_vec2());
    let near = |p: Vec2| p.x > -53.0 && p.x < 42.0 && p.y > -91.0 && p.y < 46.0;
    if !t.into_iter().all(near) {
        return false;
    }
    let middle = (t[0] + t[1] + t[2]) / 3.0;
    let points = [
        t[0],
        t[1],
        t[2],
        middle,
        t[0].midpoint(t[1]),
        t[1].midpoint(t[2]),
        t[2].midpoint(t[0]),
    ];
    let mut rings = paved().into_iter().chain([ring(&GARDEN)]);
    rings.any(|r| points.iter().all(|p| contains(&r, *p)))
}

/// Middles of the planters, where a tree grows in each.
pub(crate) fn beds() -> impl Iterator<Item = Vec2> {
    let quads = PLANTERS
        .iter()
        .map(|q| q.iter().map(|p| Vec2::from(*p)).sum::<Vec2>() / 4.0);
    ROWS.into_iter().map(Vec2::from).chain(quads)
}

pub fn draw(s: &mut Stage) {
    paving(s);
    garden(s);
    bed(s);
    let mut r = Rng::at(3.0, 11.0);
    for c in ROWS {
        // The long sides run a little west of north.
        let along = Vec2::new(-0.238, 0.971);
        let (u, v) = (along * 2.6, along.perp() * 1.65);
        let c = Vec2::from(c);
        planter(s, &[c - u - v, c + u - v, c + u + v, c - u + v], &mut r);
    }
    for q in PLANTERS {
        planter(s, &ring(&q), &mut r);
    }
    for (i, c) in LIT.into_iter().enumerate() {
        sculpture(s, c.into(), i as f32);
    }
    if s.far() {
        return;
    }
    for c in LAMPS {
        post_lamp(s, c.into());
    }
    for c in BOLLARDS {
        bollard(s, c.into());
    }
    for c in POTS {
        pot(s, c.into(), &mut r);
    }
    for (c, heading) in BENCHES {
        bench(s, c.into(), heading);
    }
    for c in WELLS {
        let c = Vec2::from(c);
        let dirt = s.tint(Surface::Mulch, 0x5a4636);
        let at = c.extend(s.ground(c) + 0.08);
        s.b.disc(dirt, at, Vec3::Z, 1.15, 16);
    }
    if s.near() {
        racks(s);
        details(s);
    }
}

/// Paves a ring.  The map's ramp runs on behind the doors, below the plaza.
fn lay(s: &mut Stage, skin: Skin, ring: &[Vec2], lift: f32) {
    let ground = s.surface();
    s.pave_at(skin, ring, 2.5, |p| {
        let z = ground(p);
        let behind = p.x > -9.3 && p.x < 4.0 && p.y > -38.0 && p.y < -12.0;
        let plaza = if behind {
            ground(Vec2::new(4.0, p.y))
        } else {
            z
        };
        lift + if z < plaza - 0.5 { plaza } else { z }
    });
}

fn paving(s: &mut Stage) {
    let concrete = s.tint(Surface::Sidewalk, 0xc6c0b4);
    let brick = s.tint(Surface::Pavers, 0x9a6a55);
    let [main, alley, walk, terrace, across, overlook] = paved();
    for ring in [&main, &alley, &walk, &across] {
        lay(s, concrete, ring, 0.04);
    }
    lay(s, concrete, &ring(&BEHIND), 0.04);
    for ring in [&terrace, &overlook] {
        lay(s, brick, ring, 0.04);
    }
    if s.far() {
        return;
    }
    let mut band = |ring: &[Vec2], n: Vec2, c: f32, lift: f32| {
        const HALF: f32 = 0.3;
        let strip = clip(&clip(ring, n, HALF - c), -n, c + HALF);
        if strip.len() > 2 {
            lay(s, brick, &strip, lift);
        }
    };
    for k in 0..13 {
        let c = -34.35 + 6.08 * k as f32;
        band(&main, ACROSS_STREET, c, 0.065);
        band(&across, ACROSS_STREET, c, 0.065);
        band(&ring(&ROAD), ACROSS_STREET, c, 0.025);
    }
    for k in -5..12 {
        let c = -2.7 + 6.08 * k as f32;
        band(&main, ALONG_STREET, c, 0.07);
        band(&across, ALONG_STREET, c, 0.07);
    }
    for k in 0..13 {
        band(&alley, Vec2::Y, -15.5 - 6.08 * k as f32, 0.065);
    }
    for x in [-0.6, 5.5] {
        band(&alley, Vec2::X, x, 0.07);
    }
}

/// Lowest and highest ground below a ring.
fn slope(s: &Stage, ring: &[Vec2]) -> [f32; 2] {
    ring.iter()
        .map(|p| s.ground(*p))
        .fold([f32::MAX, f32::MIN], |[lo, hi], z| [lo.min(z), hi.max(z)])
}

/// Walls of pale stone around a bed of grasses.
fn planter(s: &mut Stage, ring: &[Vec2], r: &mut Rng) {
    let stone = s.tint(Surface::ConcreteBlock, 0x918c83);
    let cap = s.tint(Surface::Sidewalk, 0xaaa498);
    let soil = s.tint(Surface::Mulch, 0x5a4636);
    let [low, high] = slope(s, ring);
    let top = high + 0.55;
    let inner = inset(ring, 0.3);
    s.b.band(stone, ring, low - 0.2, top - 0.08);
    let lip = inset(ring, -0.04);
    s.b.band(cap, &lip, top - 0.08, top);
    for i in 0..ring.len() {
        let j = (i + 1) % ring.len();
        let q = [lip[i], lip[j], inner[j], inner[i]];
        s.b.quad(cap, q.map(|p| p.extend(top)));
        let q = [inner[j], inner[i]];
        let [a, z] = q.map(|p| p.extend(top - 0.12));
        s.b.quad(cap, [a, z, z + Vec3::Z * 0.12, a + Vec3::Z * 0.12]);
    }
    s.b.floor(soil, &polygon(&inner), top - 0.12, true);
    grasses(s, &inset(&inner, 0.3), 0.95, r, |_| top - 0.12);
}

/// Clumps of grass about `gap` meters apart within a ring.
fn grasses(s: &mut Stage, ring: &[Vec2], gap: f32, r: &mut Rng, z: impl Fn(Vec2) -> f32) {
    if !s.near() {
        return;
    }
    let lo = ring.iter().copied().fold(Vec2::MAX, Vec2::min);
    let hi = ring.iter().copied().fold(Vec2::MIN, Vec2::max);
    let n = ((hi - lo) / gap).ceil().as_uvec2();
    for i in 0..n.x {
        for j in 0..n.y {
            let jitter = Vec2::new(r.range(-0.3, 0.3), r.range(-0.3, 0.3));
            let p = lo + (Vec2::new(i as f32, j as f32) + 0.5 + jitter) * gap;
            if !contains(ring, p) {
                continue;
            }
            let mut plant = if r.chance(0.8) {
                FOUNTAIN_GRASS
            } else {
                MILLET
            };
            plant.leaves = 60;
            plant.half = 0.004;
            plant.reach = 0.55;
            plant.height *= r.range(0.7, 1.05);
            plant.draw(s, r, p.extend(z(p)));
        }
    }
}

/// Height at the nearest corner of a ring, for beds on gentle slopes.
fn nearest(s: &Stage, ring: &[Vec2], lift: f32) -> impl Fn(Vec2) -> f32 + use<> {
    let heights: Vec<(Vec2, f32)> = ring.iter().map(|p| (*p, s.ground(*p) + lift)).collect();
    move |p| {
        let by = |a: &&(Vec2, f32), b: &&(Vec2, f32)| {
            a.0.distance_squared(p).total_cmp(&b.0.distance_squared(p))
        };
        heights.iter().min_by(by).map_or(0.0, |h| h.1)
    }
}

fn garden(s: &mut Stage) {
    let soil = s.tint(Surface::Mulch, 0x6a5442);
    let garden = ring(&GARDEN);
    lay(s, soil, &garden, 0.05);
    if s.far() {
        return;
    }
    // From the alley around to the street.
    let pale = s.tint(Surface::ConcretePanel, 0x98948b);
    for w in garden[1..10].windows(2) {
        let f = Frame::wall(w[1].extend(0.0), w[0].extend(0.0));
        let [low, high] = slope(s, w);
        let len = w[0].distance(w[1]);
        s.b.bar(
            pale,
            &f,
            -0.05,
            len + 0.05,
            low - 0.2,
            high + 0.5,
            -0.15,
            0.15,
            skip::BOTTOM,
        );
    }
    let mut r = Rng::at(5.0, 2.0);
    let near = nearest(s, &garden, 0.05);
    grasses(s, &inset(&garden, 0.6), 1.5, &mut r, near);

    let c = Vec2::new(-36.3, -13.3);
    let z = s.ground(c);
    let green = s.paint(0x3e5a45);
    let f = Frame::facing(c.extend(z), 0.0);
    s.b.bar(green, &f, -1.0, 1.0, 0.1, 1.6, -0.85, 0.85, skip::BOTTOM);
    let pad = s.tint(Surface::Sidewalk, 0xb8b2a6);
    s.b.bar(pad, &f, -1.2, 1.2, -0.2, 0.1, -1.05, 1.05, skip::BOTTOM);
}

fn bed(s: &mut Stage) {
    let soil = s.tint(Surface::Mulch, 0x6a5442);
    let concrete = s.tint(Surface::Sidewalk, 0xc6c0b4);
    let bed = ring(&BED);
    // Pale concrete edges the planting, so the brick stops short.
    s.pave(concrete, &inset(&bed, -0.3), 2.5, 0.085);
    s.pave(soil, &bed, 2.5, 0.1);
    let edge = [9, 10, 11, 0].map(|i: usize| Vec2::from(GARDEN[i]));
    for w in edge.windows(2) {
        let along = (w[1] - w[0]).normalize();
        let out = along.perp() * -0.5;
        let (a, z) = (w[0] - along * 0.15, w[1] + along * 0.15);
        s.pave(concrete, &[a, a + out, z + out, z], 2.5, 0.085);
    }
    if s.far() {
        return;
    }
    let mut r = Rng::at(7.0, 4.0);
    let near = nearest(s, &bed, 0.1);
    grasses(s, &inset(&bed, 0.35), 1.1, &mut r, near);
    let stone = s.tint(Surface::ConcretePanel, 0xcfc9bc);
    for c in STONES {
        let c = Vec2::from(c);
        let f = Frame::facing(c.extend(s.ground(c)), r.range(-0.5, 0.5));
        s.b.bar(stone, &f, -0.3, 0.3, 0.0, 0.45, -0.22, 0.22, skip::BOTTOM);
    }
}

/// Black post with a lens in a cage which flares toward the top.
fn post_lamp(s: &mut Stage, c: Vec2) {
    let foot = c.extend(s.ground(c));
    let black = s.paint(0x1c1d1f);
    let lens = s.p.lamp(Lamp::Street);
    let sides = if s.near() { 10 } else { 5 };
    let up = Vec3::Z;
    s.b.tube(black, foot, foot + up * 0.5, 0.11, 0.09, sides, false);
    s.b.tube(
        black,
        foot + up * 0.5,
        foot + up * 3.5,
        0.055,
        0.045,
        sides,
        false,
    );
    s.b.tube(
        lens,
        foot + up * 3.55,
        foot + up * 3.95,
        0.07,
        0.12,
        sides,
        true,
    );
    s.b.lathe(
        black,
        foot,
        &[(0.27, 4.05), (0.27, 4.09), (0.0, 4.16)],
        sides,
    );
    s.b.disc(black, foot + up * 4.05, Vec3::NEG_Z, 0.27, sides);
    if s.near() {
        for i in 0..6 {
            let out = Vec2::from_angle(i as f32 / 6.0 * TAU).extend(0.0);
            let bar = [
                foot + up * 3.48 + out * 0.05,
                foot + up * 3.6 + out * 0.13,
                foot + up * 4.06 + out * 0.25,
            ];
            s.b.pipe(black, &bar, 0.009, 4);
        }
    }
    s.lamp(foot + up * 3.7, kelvin(3500.0), 110.0, 13.0);
}

fn bollard(s: &mut Stage, c: Vec2) {
    let foot = c.extend(s.ground(c));
    let black = s.paint(0x232426);
    let lens = s.p.lamp(Lamp::Warm);
    let sides = if s.near() { 10 } else { 5 };
    let up = Vec3::Z;
    s.b.tube(black, foot, foot + up * 0.82, 0.085, 0.085, sides, false);
    s.b.tube(
        lens,
        foot + up * 0.82,
        foot + up * 0.93,
        0.07,
        0.07,
        sides,
        false,
    );
    s.b.tube(
        black,
        foot + up * 0.93,
        foot + up * 1.0,
        0.09,
        0.09,
        sides,
        true,
    );
}

fn pot(s: &mut Stage, c: Vec2, r: &mut Rng) {
    let foot = c.extend(s.ground(c));
    let concrete = s.tint(Surface::ConcreteWall, 0xc9c2b4);
    let soil = s.tint(Surface::Mulch, 0x5a4636);
    let shape = [
        (0.36, 0.0),
        (0.56, 0.62),
        (0.6, 0.62),
        (0.6, 0.72),
        (0.5, 0.72),
        (0.48, 0.64),
    ];
    let sides = if s.near() { 18 } else { 7 };
    s.b.lathe(concrete, foot, &shape, sides);
    s.b.disc(soil, foot + Vec3::Z * 0.65, Vec3::Z, 0.49, sides);
    if s.near() {
        let mut grass = FOUNTAIN_GRASS;
        grass.height = 0.7;
        grass.draw(s, r, foot + Vec3::Z * 0.65);
    }
}

/// Slats on a steel frame, with a back.
fn bench(s: &mut Stage, c: Vec2, heading: f32) {
    let f = Frame::facing(c.extend(s.ground(c)), heading);
    let steel = s.paint(0x3a3c3e);
    let wood = s.tint(Surface::WoodPlanks, 0xa87a55);
    for d in [-0.18, -0.02, 0.14] {
        s.b.bar(wood, &f, -0.9, 0.9, 0.42, 0.46, d, d + 0.13, 0);
    }
    for v in [0.6, 0.76] {
        s.b.bar(wood, &f, -0.9, 0.9, v, v + 0.12, -0.27, -0.23, 0);
    }
    for u in [-0.75, 0.7] {
        s.b.bar(steel, &f, u, u + 0.05, 0.0, 0.42, -0.2, 0.25, skip::BOTTOM);
        s.b.bar(steel, &f, u, u + 0.05, 0.42, 0.88, -0.31, -0.27, 0);
    }
}

/// Ball of bent rings.
pub(super) fn tangle(s: &mut Stage, center: Vec3, size: f32, r: &mut Rng) {
    let metal = s.tint(Surface::MetalBrushed, 0xd9dcde);
    let (rings, points, sides) = if s.near() { (9, 20, 5) } else { (5, 9, 3) };
    for _ in 0..rings {
        let turn = Quat::from_rotation_z(r.range(0.0, TAU))
            * Quat::from_rotation_x(r.range(0.2, 2.9))
            * Quat::from_rotation_z(r.range(0.0, TAU));
        let offset = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-0.7, 0.7));
        let wide = size * r.range(0.5, 0.85);
        let narrow = wide * r.range(0.55, 0.95);
        let bend = size * r.range(0.1, 0.3);
        let path: Vec<Vec3> = (0..=points)
            .map(|i| {
                let a = i as f32 / points as f32 * TAU;
                let p = Vec3::new(a.cos() * wide, a.sin() * narrow, (2.0 * a).sin() * bend);
                center + offset * size * 0.3 + turn * p
            })
            .collect();
        s.b.pipe(metal, &path, 0.03, sides);
    }
}

fn sculpture(s: &mut Stage, c: Vec2, seed: f32) {
    let foot = c.extend(s.ground(c));
    let up = Vec3::Z;
    let metal = s.tint(Surface::MetalBrushed, 0xc9cdd0);
    let sides = s.sides(0.1);
    s.b.tube(metal, foot, foot + up * 4.9, 0.11, 0.08, sides, false);
    let head = foot + up * 5.3;
    if s.far() {
        return;
    }
    let mut r = Rng::at(c.x + seed, c.y);
    tangle(s, head, 1.25, &mut r);
    // Lamps among the rings.
    let lamp = s.p.lamp(Lamp::Ceiling);
    for i in 0..3 {
        let out = Vec2::from_angle(i as f32 / 3.0 * TAU + seed) * 0.3;
        s.b.sphere(lamp, head + out.extend(-0.25), 0.07, 6);
    }
    s.lamp(head, kelvin(5000.0), 240.0, 12.0);
}

fn racks(s: &mut Stage) {
    let steel = s.p.steel;
    let rows: [([f32; 2], [f32; 2], u32); 3] = [
        ([-41.6, -15.2], [0.95, 0.0], 4),
        ([1.8, 16.4], [0.92, 0.22], 4),
        ([17.4, 28.4], [0.7, -0.6], 5),
    ];
    for (start, step, n) in rows {
        let step = Vec2::from(step);
        let side = step.normalize().perp() * 0.38;
        for i in 0..n {
            let c = Vec2::from(start) + step * i as f32;
            let foot = c.extend(s.ground(c));
            let hoop: Vec<Vec3> = [
                (-1.0, 0.0),
                (-1.0, 0.62),
                (-0.8, 0.82),
                (0.8, 0.82),
                (1.0, 0.62),
                (1.0, 0.0),
            ]
            .map(|(k, z)| foot + (side * k).extend(z))
            .into();
            s.b.pipe(steel, &hoop, 0.025, 7);
        }
    }
}

/// Handrails by the entrance, a trash can beside the red portal's leg, the
/// boulder by the big planter, and the garage's sign at the ramp.
fn details(s: &mut Stage) {
    let black = s.paint(0x1c1d1f);
    let [north, south] = [PLANTERS[2][0], PLANTERS[2][1]].map(Vec2::from);
    let along = (north - south).normalize();
    for off in [0.35, 2.1] {
        let a = south + along.perp() * off;
        let [a, z] = [a, a + along * 4.5].map(|p| p.extend(s.ground(p)));
        let up = Vec3::Z * 0.92;
        s.b.pipe(black, &[a, a + up, z + up, z], 0.022, 7);
    }
    let c = Vec2::new(9.7, -25.0);
    let gray = s.tint(Surface::ConcretePanel, 0xb9bab8);
    let foot = c.extend(s.ground(c));
    for i in 0..4 {
        let f = Frame::facing(foot, i as f32 * TAU / 4.0);
        let q = [
            (-0.2, 0.0, 0.2),
            (0.2, 0.0, 0.2),
            (0.29, 0.95, 0.29),
            (-0.29, 0.95, 0.29),
        ];
        s.b.quad(gray, q.map(|(u, v, d)| f.at(u, v, d)));
    }
    let lid = Frame::facing(foot, 0.0);
    s.b.bar(gray, &lid, -0.3, 0.3, 0.95, 1.0, -0.3, 0.3, 0);

    let c = Vec2::new(1.5, 14.6);
    let foot = c.extend(s.ground(c));
    let rock = s.tint(Surface::Rock, 0xa98f78);
    let shape = [
        (0.62, -0.1),
        (0.7, 0.25),
        (0.55, 0.6),
        (0.3, 0.8),
        (0.0, 0.86),
    ];
    s.b.lathe(rock, foot, &shape, 7);

    let c = Vec2::new(-41.8, -13.2);
    let foot = c.extend(s.ground(c));
    s.b.tube(black, foot, foot + Vec3::Z * 3.1, 0.05, 0.05, 8, true);
    let f = Frame::facing(foot + Vec3::Z * 2.6, std::f32::consts::PI);
    let green = s.p.lamp(Lamp::PanelGreen);
    for f in [f, f.flipped()] {
        let face = f.moved(0.0, 0.0, 0.07);
        s.b.bar(black, &face, -0.42, 0.42, -0.42, 0.42, -0.07, -0.01, 0);
        let skin = Skin::new(green, WHITE);
        s.b.rect(skin, &face, -0.38, 0.38, -0.38, 0.38, 0.0);
        let text = Text::new(Font::Sans, 0.5, WHITE).align(Align::Center);
        s.p.label(&mut s.b, &face.moved(0.0, -0.25, 0.004), "P", &text);
    }
}
