//! Cheesman Park's marble pavilion, with the terrace, basins, and flower beds
//! around it.
//!
//! Plan positions count from the middle of the pavilion, in meters east and
//! north, and heights from the terrace.  They come from Denver's 2022 aerial
//! photos and 2020 lidar; the pavilion's elevations come from photos.

pub(super) mod plants;
mod towers;

use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::RangeInclusive;
use std::sync::OnceLock;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo;
use rtd_core::world::Polygon;
use rtd_render::{Material, Shading, Surface, kelvin, srgb};

use super::Stage;
use super::forms::column;
use crate::facades::Detail;
use crate::kit::{self, Builder, Frame, Skin, skip};

use plants::Plant;
pub use towers::draw as tower;

const POSITION: [f64; 2] = [39.732239, -104.965124];

/// Days of the year when Denver runs the fountains.
const WET: RangeInclusive<u32> = 135..=288;
const BLOOM: RangeInclusive<u32> = 150..=288;
const LEAF: RangeInclusive<u32> = 115..=305;

const MARBLE: u32 = 0xe2dccf;
const BUFF: u32 = 0xe4d2bc;

/// Half sizes of the entablature: the end sections, and the middle, which
/// steps back.
const END: Vec2 = Vec2::new(7.35, 17.3);
const MIDDLE: Vec2 = Vec2::new(6.05, 10.4);
const FLOOR: f32 = 0.28;
const PEDESTAL: f32 = 0.98;
const ARCHITRAVE: f32 = 5.84;
const CORNICE: f32 = 6.75;
const ROOF: f32 = 7.46;
const RAIL: f32 = 8.3;

fn block(b: &mut Builder, s: Skin, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
    let corner = |i: usize| Vec3::new(x[i], y[i], z[i]);
    b.cuboid(s, corner(0), corner(1));
}

/// `center` and half `size` of a block, from `z[0]` to `z[1]`.
fn post(b: &mut Builder, s: Skin, center: Vec2, size: Vec2, z: [f32; 2]) {
    let (lo, hi) = (center - size, center + size);
    block(b, s, [lo.x, hi.x], [lo.y, hi.y], z);
}

/// The four mirror images of a point.
fn mirrored(p: Vec2) -> [Vec2; 4] {
    [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| p * Vec2::new(x, y))
}

/// Entablature `out` meters beyond the architrave.
fn outline(out: f32) -> Vec<Vec2> {
    let (a, m) = (END, MIDDLE);
    let ring = [
        (a.x, -a.y),
        (a.x, -m.y),
        (m.x, -m.y),
        (m.x, m.y),
        (a.x, m.y),
        (a.x, a.y),
        (-a.x, a.y),
        (-a.x, m.y),
        (-m.x, m.y),
        (-m.x, -m.y),
        (-a.x, -m.y),
        (-a.x, -a.y),
    ]
    .map(Vec2::from);
    kit::inset(&ring, -out)
}

pub fn pavilion(s: &mut Stage) {
    let marble = s.tint(Surface::Stucco, MARBLE);
    platform(s, marble);
    supports(s, marble);
    entablature(s, marble);
    parapets(s, marble);
    if s.near() {
        benches(s);
        let stone = s.tint(Surface::Stucco, 0xcfc6b6);
        let at = Vec2::new(-16.3, 1.0);
        post(&mut s.b, stone, at, Vec2::new(0.2, 0.32), [-0.3, 1.0]);
        post(&mut s.b, stone, at, Vec2::new(0.32, 0.6), [1.0, 1.28]);
        for y in [-13.6, -4.6, 4.6, 13.6] {
            for x in [-2.8, 2.8] {
                s.lamp(Vec3::new(x, y, 5.4), kelvin(2900.0), 420.0, 14.0);
            }
        }
    }
}

fn platform(s: &mut Stage, marble: Skin) {
    let b = &mut s.b;
    let base = -0.6;
    let (x, y) = (END.x + 0.4, END.y + 0.4);
    block(b, marble, [-x, x], [-y, y], [base, FLOOR]);
    // The floor runs out to the benches in front, and to a step behind.
    block(b, marble, [-9.5, -x], [-11.3, 11.3], [base, FLOOR]);
    if s.far() {
        return;
    }
    let b = &mut s.b;
    block(b, marble, [x, x + 0.35], [-11.3, 11.3], [base, FLOOR / 2.0]);
    for side in [-1.0, 1.0] {
        let (lo, hi) = (13.1f32 * side, 15.0 * side);
        let y = [lo.min(hi), lo.max(hi)];
        block(b, marble, [-x - 0.35, -x], y, [base, FLOOR / 2.0]);
        block(b, marble, [x, x + 0.35], y, [base, FLOOR / 2.0]);
        let (lo, hi) = ((END.y + 0.4) * side, (END.y + 0.75) * side);
        let y = [lo.min(hi), lo.max(hi)];
        block(b, marble, [-4.8, 4.8], y, [base, FLOOR / 2.0]);
    }
}

/// Columns stand alone beside the square piers, and in pairs between.
fn supports(s: &mut Stage, marble: Skin) {
    let (far, near) = (s.far(), s.near());
    let sides = match s.detail {
        Detail::Near => 16,
        Detail::Middle => 8,
        Detail::Far => 4,
    };
    let b = &mut s.b;
    let columns = |b: &mut Builder, at: Vec2| {
        let foot = at.extend(PEDESTAL);
        column(b, marble, foot, 0.31, ARCHITRAVE - PEDESTAL, sides, far);
    };
    let pedestal = |b: &mut Builder, lo: Vec2, hi: Vec2| {
        let (c, h) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
        for p in mirrored(c) {
            post(b, marble, p, h, [FLOOR, PEDESTAL]);
        }
    };
    let front = END.x - 0.55;
    let back = MIDDLE.x - 0.45;
    let end = END.y - 0.55;
    if !far {
        let v = Vec2::new;
        pedestal(b, v(front - 0.7, 15.1), v(front + 0.7, 17.5));
        pedestal(b, v(5.2, end - 0.65), v(front - 0.7, end + 0.7));
        pedestal(b, v(front - 0.7, 10.45), v(front + 0.7, 12.95));
        pedestal(b, v(back - 0.55, 9.6), v(back + 0.55, 10.45));
        for [y0, y1] in [[5.35, 7.05], [1.2, 3.05]] {
            pedestal(b, v(back - 0.55, y0), v(back + 0.55, y1));
        }
        pedestal(b, v(1.0, end - 0.55), v(2.85, end + 0.55));
    }
    for corner in [Vec2::new(front, end), Vec2::new(front, 11.2)] {
        for p in mirrored(corner) {
            let half = Vec2::splat(0.55);
            post(b, marble, p, half, [FLOOR, ARCHITRAVE]);
            if near {
                let wide = half + 0.07;
                post(b, marble, p, wide, [PEDESTAL, PEDESTAL + 0.2]);
                post(b, marble, p, wide, [ARCHITRAVE - 0.42, ARCHITRAVE - 0.34]);
                post(b, marble, p, wide, [ARCHITRAVE - 0.2, ARCHITRAVE]);
            }
        }
    }
    let along = [(front, 15.65), (front, 12.38), (back, 10.05)].map(Vec2::from);
    let pairs = [6.8, 5.83, 2.58, 1.6].map(|y| Vec2::new(back, y));
    let ends = [5.7, 2.4, 1.45].map(|x| Vec2::new(x, end));
    for p in along.into_iter().chain(pairs).chain(ends) {
        for q in mirrored(p) {
            columns(b, q);
        }
    }
}

fn entablature(s: &mut Stage, marble: Skin) {
    let ring = outline(0.0);
    let mut inner = outline(-0.95);
    inner.reverse();
    // Lamps wash the ceiling after dark.
    let ceiling = s.m.flood(Surface::Stucco, kit::rgb(0xf3e4c6), 40.0);
    let b = &mut s.b;
    let beam = Polygon {
        outer: ring.iter().map(|p| p.to_array()).collect(),
        holes: vec![inner.iter().map(|p| p.to_array()).collect()],
    };
    let lid = ARCHITRAVE + 0.5;
    b.shaded(150, |b| {
        b.floor(marble, &beam, ARCHITRAVE, false);
        b.band(marble, &inner, ARCHITRAVE, lid);
        b.floor(ceiling, &kit::polygon(&inner), lid, false);
    });
    b.band(marble, &ring, ARCHITRAVE, CORNICE);
    let mut course = |out: f32, z0: f32, z1: f32| {
        let ring = outline(out);
        let poly = kit::polygon(&ring);
        b.band(marble, &ring, z0, z1);
        b.shaded(170, |b| b.floor(marble, &poly, z0, false));
        b.floor(marble, &poly, z1, true);
    };
    if s.detail == Detail::Far {
        course(0.6, 6.9, 7.2);
    } else {
        course(0.05, 6.4, 6.48);
        course(0.14, CORNICE, 6.87);
        course(0.38, 6.87, 6.98);
        course(0.65, 6.98, 7.2);
    }
    course(-0.1, 7.2, ROOF);
}

/// A stretch of parapet: solid but for the balusters in the `open` spans.
fn parapet(s: &mut Stage, skin: Skin, f: &Frame, [u0, u1]: [f32; 2], open: &[[f32; 2]]) {
    const THICK: f32 = 0.3;
    let (foot, top) = (ROOF + 0.14, RAIL - 0.22);
    let detail = s.detail;
    let b = &mut s.b;
    if detail == Detail::Far {
        b.bar(skin, f, u0, u1, ROOF, RAIL, -THICK, 0.0, skip::BOTTOM);
        return;
    }
    b.bar(skin, f, u0, u1, ROOF, foot, -THICK, 0.0, skip::BOTTOM);
    b.bar(skin, f, u0, u1, top, RAIL, -THICK - 0.04, 0.04, 0);
    let mut from = u0;
    for &[a, z] in open.iter().chain([&[u1, u1]]) {
        b.bar(skin, f, from, a, foot, top, -THICK, 0.0, skip::CAPS);
        from = z;
        let n = ((z - a) / 0.27).round() as u32;
        for i in 0..n {
            let u = a + (z - a) * (i as f32 + 0.5) / n as f32;
            let at = f.at(u, foot, -THICK / 2.0);
            let h = top - foot;
            if detail == Detail::Near {
                let shape = [(0.06, 0.0), (0.09, h * 0.3), (0.045, h * 0.75), (0.07, h)];
                b.lathe(skin, at, &shape, 6);
            } else {
                b.tube(skin, at, at + Vec3::Z * h, 0.08, 0.06, 3, false);
            }
        }
    }
}

fn parapets(s: &mut Stage, marble: Skin) {
    const IN: f32 = 0.15;
    for side in [0.0, PI] {
        let out = Vec2::from_angle(side);
        let f = Frame::facing((out * (MIDDLE.x - IN)).extend(0.0), side);
        let spans = [
            [-9.75, -6.95],
            [-5.5, -2.7],
            [-1.4, 1.4],
            [2.7, 5.5],
            [6.95, 9.75],
        ];
        parapet(s, marble, &f, [-10.6, 10.6], &spans);
        let f = Frame::facing((out * (END.x - IN)).extend(0.0), side);
        parapet(s, marble, &f, [11.9, 16.0], &[[12.65, 15.45]]);
        parapet(s, marble, &f, [-16.0, -11.9], &[[-15.45, -12.65]]);
        let turned = side + FRAC_PI_2;
        let out = Vec2::from_angle(turned);
        let f = Frame::facing((out * (END.y - IN)).extend(0.0), turned);
        let spans = [[-5.1, -2.9], [-1.1, 1.1], [2.9, 5.1]];
        parapet(s, marble, &f, [-6.0, 6.0], &spans);
    }
    for (x, y) in [(END.x - 0.7, END.y - 0.75), (END.x - 0.95, 11.15)] {
        let half = Vec2::new(END.x - x - 0.1, 0.8);
        for p in mirrored(Vec2::new(x, y)) {
            post(&mut s.b, marble, p, half, [ROOF, RAIL + 0.02]);
            let cap = half + 0.05;
            post(&mut s.b, marble, p, cap, [RAIL + 0.02, RAIL + 0.14]);
        }
    }
}

/// Steel slat benches that face the mountains.
fn benches(s: &mut Stage) {
    let steel = s.paint(0x26302c);
    for y in [5.0, 2.95, -3.45, -5.5] {
        let f = Frame::facing(Vec3::new(-8.7, y, FLOOR), PI);
        let b = &mut s.b;
        for i in 0..5 {
            let d = i as f32 * 0.09;
            b.bar(steel, &f, -0.95, 0.95, 0.42, 0.45, d, d + 0.06, 0);
            let v = 0.52 + i as f32 * 0.075;
            b.bar(steel, &f, -0.95, 0.95, v, v + 0.045, -0.06, -0.03, 0);
        }
        for u in [-0.9, 0.86] {
            b.bar(steel, &f, u, u + 0.04, 0.0, 0.42, 0.0, 0.42, 0);
            b.bar(steel, &f, u, u + 0.04, 0.0, 0.88, -0.1, -0.06, 0);
        }
    }
}

/// Round concrete canopy on the north lawn.  The aerial photos and lidar show
/// the roof; the single column is a guess.
pub fn shelter(s: &mut Stage) {
    let concrete = s.tint(Surface::Sidewalk, 0xb8b0a2);
    let sides = match s.detail {
        Detail::Near => 32,
        Detail::Middle => 16,
        Detail::Far => 8,
    };
    let far = s.far();
    let b = &mut s.b;
    b.lathe(
        concrete,
        Vec3::ZERO,
        &[(4.1, 2.75), (4.1, 3.0), (0.0, 3.7)],
        sides,
    );
    b.shaded(150, |b| {
        b.lathe(concrete, Vec3::ZERO, &[(0.5, 2.6), (4.1, 2.75)], sides);
    });
    let sides = if far { 4 } else { 12 };
    b.tube(
        concrete,
        Vec3::NEG_Z * 0.3,
        Vec3::Z * 2.7,
        0.35,
        0.5,
        sides,
        false,
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Concrete,
    /// Pink pavers on the axis of the pavilion.
    Brick,
    /// The deck around the basins, with holes for them.
    Deck,
    /// Zinnias, dusty miller, and petunias in summer.
    Annuals,
    /// Dark millet among pale pink geraniums.
    Millet,
    Roses,
    /// Within paving, with a low curb.
    Curbed,
}

type Area = (Kind, Vec<Vec2>);

fn rect([x0, x1]: [f32; 2], [y0, y1]: [f32; 2]) -> Vec<Vec2> {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        .map(Vec2::from)
        .to_vec()
}

/// Counterclockwise arc from angle `a`, in degrees, with both ends.
fn arc(c: Vec2, r: f32, [a, z]: [f32; 2], n: u32) -> impl Iterator<Item = Vec2> {
    (0..=n).map(move |i| {
        let t = a + (z - a) * i as f32 / n as f32;
        c + Vec2::from_angle(t.to_radians()) * r
    })
}

/// Every surface that the park's plan adds to the lawn.
fn areas() -> &'static [Area] {
    static AREAS: OnceLock<Vec<Area>> = OnceLock::new();
    AREAS.get_or_init(|| {
        use Kind::*;
        let mut out: Vec<Area> = Vec::new();
        for (x, y) in [
            // Terrace, and the ways around the pavilion.
            ([-18.8, -7.7], [-20.6, 20.3]),
            ([-7.7, 14.6], [-20.6, -17.6]),
            ([7.7, 11.4], [2.2, 5.8]),
            ([7.7, 11.4], [-17.6, -1.5]),
            ([11.4, 14.6], [2.2, 5.8]),
            ([11.4, 14.6], [-5.2, -1.5]),
            ([11.4, 14.6], [-14.7, -12.1]),
            ([-18.8, -15.8], [20.3, 37.3]),
            ([-18.8, -15.8], [-36.3, -20.6]),
            ([-18.8, 33.4], [37.3, 40.3]),
            ([-18.8, 30.4], [-39.6, -36.3]),
            // Rose garden.
            ([14.6, 17.7], [2.2, 37.3]),
            ([14.6, 17.7], [-36.3, -1.5]),
            ([17.7, 23.7], [2.2, 3.3]),
            ([17.7, 23.7], [-2.7, -1.5]),
            ([22.6, 23.7], [-1.5, 2.2]),
            ([23.7, 39.0], [-5.7, 6.4]),
            ([29.9, 32.9], [6.4, 37.3]),
            ([29.9, 32.9], [-36.3, -5.7]),
            // From the drive to the basins.
            ([-66.2, -53.0], [11.7, 16.9]),
            ([-66.2, -53.0], [-15.8, -10.5]),
        ] {
            out.push((Concrete, rect(x, y)));
        }
        out.push((Brick, rect([7.7, 22.6], [-1.5, 2.2])));
        out.push((Brick, rect([39.0, 47.1], [-1.5, 3.3])));
        out.push((Curbed, rect([26.7, 36.0], [-2.6, 3.4])));
        let overlook = [
            (-1.2, 40.3),
            (1.6, 40.3),
            (3.9, 43.8),
            (7.2, 44.2),
            (12.0, 44.2),
            (12.0, 46.6),
            (9.8, 49.8),
            (6.3, 51.6),
            (0.2, 52.5),
            (-5.8, 51.6),
            (-9.5, 49.8),
            (-11.6, 46.6),
            (-11.6, 44.2),
            (-8.1, 44.2),
            (-3.5, 43.8),
        ]
        .map(Vec2::from);
        let lobe = [
            (-15.1, 40.3),
            (-5.3, 40.3),
            (-5.6, 42.3),
            (-6.8, 43.6),
            (-8.1, 44.2),
            (-11.6, 44.2),
            (-13.8, 43.4),
            (-14.9, 41.9),
        ]
        .map(Vec2::from);
        let twin = lobe.map(|p| Vec2::new(0.5 - p.x, p.y));
        let round: Vec<Vec2> = arc(Vec2::new(0.1, 47.5), 2.3, [0.0, 330.0], 11).collect();
        for (kind, ring) in [
            (Concrete, &overlook[..]),
            (Concrete, &lobe[..]),
            (Concrete, &twin[..]),
            (Curbed, &round[..]),
        ] {
            let south = ring.iter().map(|p| Vec2::new(p.x, 0.7 - p.y)).collect();
            out.push((kind, ring.to_vec()));
            out.push((kind, south));
        }
        let c = Vec2::new(-42.25, 0.0);
        let swing = 61.8;
        let deck = arc(c + Vec2::Y * 29.5, 12.2, [90.0 - swing, 90.0 + swing], 14).chain(arc(
            c - Vec2::Y * 28.3,
            12.2,
            [270.0 - swing, 270.0 + swing],
            14,
        ));
        out.push((Deck, deck.collect()));
        for [y0, y1] in [[9.9, 18.6], [-17.8, -8.8]] {
            let foot = [
                (-31.5, y0),
                (-30.2, y0),
                (-29.3, y0 + 0.9),
                (-29.3, y1 - 0.9),
                (-30.2, y1),
                (-31.5, y1),
            ];
            out.push((Concrete, foot.map(Vec2::from).to_vec()));
        }
        // Four beds shaped like an L face a diamond.
        let bed = [
            (-65.1, 2.1),
            (-62.4, 2.1),
            (-62.4, 7.4),
            (-60.5, 7.4),
            (-60.5, 9.8),
            (-65.1, 9.8),
        ]
        .map(Vec2::from);
        for (x, y) in [(false, false), (true, false), (false, true), (true, true)] {
            let turn = |p: Vec2| {
                Vec2::new(
                    if x { -119.0 - p.x } else { p.x },
                    if y { 1.3 - p.y } else { p.y },
                )
            };
            out.push((Annuals, bed.map(turn).to_vec()));
        }
        let diamond = [(-61.1, 0.8), (-59.5, -0.5), (-57.9, 0.8), (-59.5, 2.1)];
        out.push((Millet, diamond.map(Vec2::from).to_vec()));
        for (x, y) in [
            ([18.8, 21.8], [21.7, 34.5]),
            ([25.6, 28.4], [21.9, 34.5]),
            ([18.8, 21.8], [5.9, 17.8]),
            ([25.6, 28.4], [8.0, 17.8]),
            ([18.8, 21.8], [-16.8, -4.3]),
            ([25.6, 28.8], [-17.1, -7.4]),
            ([18.8, 21.8], [-33.4, -21.2]),
            ([25.6, 28.8], [-31.7, -21.2]),
            ([34.9, 37.4], [8.4, 17.5]),
            ([34.9, 37.4], [-16.8, -7.8]),
        ] {
            out.push((Roses, rect(x, y)));
        }
        for (_, ring) in &mut out {
            if kit::area(ring) < 0.0 {
                ring.reverse();
            }
        }
        out
    })
}

const STAIRS: [[f32; 2]; 2] = [[11.5, 16.8], [-16.1, -10.7]];

/// Position in the plan, when a place in the world lies on or near the plan.
fn local(at: DVec2) -> Option<Vec2> {
    static CENTER: OnceLock<DVec2> = OnceLock::new();
    let center = CENTER.get_or_init(|| geo::project(POSITION[0], POSITION[1]));
    let p = (at - center).as_vec2();
    (p.x.abs() < 75.0 && p.y.abs() < 62.0).then_some(p)
}

/// Whether the grass here is watered lawn.  The park is too far from houses
/// to count as one, and the survey takes grass for dry soil where paving fills
/// part of a cell.
pub(crate) fn lawn(at: DVec2) -> bool {
    local(at).is_some()
}

/// Whether the plan covers a place in the world, so that no grass grows there.
pub(crate) fn covers(at: DVec2) -> bool {
    let Some(p) = local(at) else {
        return false;
    };
    let stairs = |[y0, y1]: &[f32; 2]| (-29.5..-18.7).contains(&p.x) && p.y > *y0 && p.y < *y1;
    (p.x.abs() < 9.5 && p.y.abs() < 18.0)
        || STAIRS.iter().any(stairs)
        || areas().iter().any(|a| kit::contains(&a.1, p))
}

/// Lays a surface `lift` meters over the ground, but no lower than `level`,
/// with an edge that reaches into the ground.
fn lay(s: &mut Stage, skin: Skin, poly: &Polygon, lift: f32, level: impl Fn(Vec2) -> f32) {
    let step = match s.detail {
        Detail::Near => 4.0,
        Detail::Middle => 8.0,
        Detail::Far => 30.0,
    };
    let (pts, idx) = kit::triangulate(poly);
    let mut todo: Vec<[Vec2; 3]> = idx
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| t.map(|i| pts[i as usize]))
        .collect();
    let height = |s: &Stage, p: Vec2| level(p).max(s.ground(p) + lift);
    while let Some([a, b, c]) = todo.pop() {
        let sides = [(a, b, c), (b, c, a), (c, a, b)];
        let long = sides
            .into_iter()
            .max_by(|p, q| p.0.distance(p.1).total_cmp(&q.0.distance(q.1)))
            .unwrap();
        if long.0.distance(long.1) > step {
            let mid = long.0.midpoint(long.1);
            todo.push([long.0, mid, long.2]);
            todo.push([mid, long.1, long.2]);
            continue;
        }
        let p = [a, b, c].map(|q| q.extend(height(s, q)));
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
        let i = p.map(|q| {
            let uv = q.truncate();
            s.b.vertex(q, n, Vec3::X.extend(1.0), uv, skin.color)
        });
        s.b.indices(skin.mat, &i);
    }
    if s.far() {
        return;
    }
    let ring = kit::ring(&poly.outer);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let n = (a.distance(z) / step).ceil().max(1.0);
        for k in 0..n as u32 {
            let [p, q] = [k as f32 / n, (k + 1) as f32 / n].map(|t| a.lerp(z, t));
            let (hp, hq) = (height(s, p), height(s, q));
            let foot = [p.extend(hp - 0.35), q.extend(hq - 0.35)];
            s.b.quad(skin, [foot[0], foot[1], q.extend(hq), p.extend(hp)]);
        }
    }
}

/// The terrace rises toward the pavilion.
fn terrace(p: Vec2) -> f32 {
    if p.x < -7.6 && p.x > -19.0 && p.y > -20.7 && p.y < 20.4 {
        -0.15 + (p.x + 18.8) * 0.013
    } else {
        f32::MIN
    }
}

pub fn gardens(s: &mut Stage) {
    let concrete = s.tint(Surface::Sidewalk, 0xc3bcae);
    let brick = s.tint(Surface::Pavers, 0xb99a8c);
    let basins = basins(s);
    for (kind, ring) in areas() {
        match kind {
            Kind::Concrete => lay(s, concrete, &kit::polygon(ring), 0.06, terrace),
            Kind::Brick => lay(s, brick, &kit::polygon(ring), 0.07, |_| f32::MIN),
            Kind::Deck => {
                let mut poly = kit::polygon(ring);
                poly.holes = basins
                    .iter()
                    .map(|r| kit::inset(r, 0.12).iter().map(|p| p.to_array()).collect())
                    .collect();
                lay(s, concrete, &poly, 0.06, |_| f32::MIN);
            }
            _ if s.far() => {}
            _ => bed(s, *kind, ring),
        }
    }
    for y in STAIRS {
        steps(s, y);
    }
    for (i, ring) in basins.iter().enumerate() {
        basin(s, ring, i != 1);
    }
}

/// Six landings, each up two risers from the last.
fn steps(s: &mut Stage, [y0, y1]: [f32; 2]) {
    const TOP: f32 = -18.8;
    const RUN: f32 = 10.5;
    const RISE: f32 = 2.15;
    let stone = s.tint(Surface::Sidewalk, 0xd8c5b0);
    let ground = |s: &Stage, x: f32| s.ground(Vec2::new(x, y0)).max(s.ground(Vec2::new(x, y1)));
    let design = |x: f32| -0.17 - (TOP - x) / RUN * RISE;
    if s.far() {
        let (a, z) = (TOP - RUN, TOP);
        let (ha, hz) = (ground(s, a) + 0.1, ground(s, z) + 0.1);
        let at = |x: f32, y: f32, h: f32| Vec3::new(x, y, h);
        s.b.quad(
            stone,
            [at(a, y0, ha), at(z, y0, hz), at(z, y1, hz), at(a, y1, ha)],
        );
        return;
    }
    let pitch = RUN / 6.0;
    for i in 0..6 {
        for (from, to, drop) in [(0.0, pitch - 0.38, 1.0), (pitch - 0.38, pitch, 2.0)] {
            let (x1, x0) = (TOP - i as f32 * pitch - from, TOP - i as f32 * pitch - to);
            let z = design(TOP - i as f32 * pitch) + 0.17 - RISE / 12.0 * drop;
            let z = z.max(ground(s, x1) + 0.02).max(ground(s, x0) + 0.02);
            block(&mut s.b, stone, [x0, x1], [y0, y1], [z - 0.7, z]);
            // Risers catch less of the sky.
            let f = Frame::wall(Vec3::new(x0, y1, 0.0), Vec3::new(x0, y0, 0.0));
            let shade = stone.shaded(0.86);
            s.b.rect(shade, &f, 0.0, y1 - y0, z - 0.7, z - 0.03, 0.01);
        }
    }
}

/// Outlines of the basins from north to south.  Corners that face another
/// basin are notched, and the far ends are round.
fn basins(s: &Stage) -> [Vec<Vec2>; 3] {
    const X: [f32; 2] = [-49.9, -34.9];
    const NOTCH: f32 = 1.85;
    const BULGE: f32 = 4.6;
    let half = (X[1] - X[0]) / 2.0;
    let mid = (X[0] + X[1]) / 2.0;
    let r = (half * half + BULGE * BULGE) / (2.0 * BULGE);
    let swing = (half / r).asin().to_degrees();
    let (n, m) = match s.detail {
        Detail::Near => (6, 16),
        Detail::Middle => (3, 8),
        Detail::Far => (1, 4),
    };
    let notch = |x: f32, y: f32, a: f32| arc(Vec2::new(x, y), NOTCH, [a, a - 90.0], n);
    [
        ([17.2, 38.8], false, true),
        ([-10.3, 11.8], false, false),
        ([-37.1, -15.5], true, false),
    ]
    .map(|([y0, y1], south, north)| {
        let mut ring = Vec::new();
        if south {
            let c = Vec2::new(mid, y0 + r);
            ring.extend(arc(c, r, [270.0 - swing, 270.0 + swing], m));
        } else {
            ring.extend(notch(X[0], y0, 90.0));
            ring.extend(notch(X[1], y0, 180.0));
        }
        if north {
            let c = Vec2::new(mid, y1 - r);
            ring.extend(arc(c, r, [90.0 - swing, 90.0 + swing], m));
        } else {
            ring.extend(notch(X[1], y1, 270.0));
            ring.extend(notch(X[0], y1, 0.0));
        }
        ring
    })
}

fn basin(s: &mut Stage, ring: &[Vec2], jets: bool) {
    let buff = s.tint(Surface::Stucco, BUFF);
    let lining = s.tint(Surface::Stucco, 0xeceae4);
    let inner = kit::inset(ring, 0.35);
    let poly = kit::polygon(&inner);
    let c = kit::centroid(ring);
    // The terrain's cells are too coarse for the floor, which sits lower.
    let land = |s: &Stage, r: &[Vec2]| r.iter().map(|p| s.ground(*p)).fold(f32::MIN, f32::max);
    let high = land(s, ring).max(s.ground(c));
    let floor = (high + 0.04).max(-2.76);
    let top = (high + 0.46).max(-2.05);
    s.b.band(buff, ring, top - 1.2, top);
    let mut back = inner.clone();
    back.reverse();
    s.b.band(lining, &back, floor, top - 0.1);
    s.b.band(buff, &back, top - 0.1, top);
    let mut cap = kit::polygon(ring);
    cap.holes = vec![back.iter().map(|p| p.to_array()).collect()];
    s.b.floor(buff, &cap, top, true);
    s.b.floor(lining, &poly, floor, true);
    let wet = WET.contains(&s.day);
    if wet {
        // The white floor shows through, while `Shading::Water` is dark.
        let water = s.m.custom("cheesman-water", |_| Material {
            weathered: false,
            ..Material::plain(srgb(0x8fada9), 0.05)
        });
        s.b.floor(water, &poly, floor + 0.22, true);
    }
    if s.far() {
        return;
    }
    posts(s, buff, ring, top);
    if wet && jets {
        fountain(s, c.extend(floor + 0.2));
    }
}

/// Square posts at the corners, and evenly between them.
fn posts(s: &mut Stage, skin: Skin, ring: &[Vec2], top: f32) {
    let n = ring.len();
    let mut since = f32::MAX;
    let mut at = Vec::new();
    for i in 0..n {
        let (a, z) = (ring[i], ring[(i + 1) % n]);
        let len = a.distance(z);
        let t = (z - a) / len;
        if len > 4.0 {
            let k = (len / 3.7).round().max(1.0) as u32;
            at.extend((0..=k).map(|j| (a.lerp(z, j as f32 / k as f32), t)));
            since = 0.0;
        } else {
            since += len;
            // Curves come as short edges.
            if since > 2.9 && len > 0.6 {
                at.push((a.midpoint(z), t));
                since = 0.0;
            }
        }
    }
    for (p, t) in at {
        let f = Frame::wall(p.extend(0.0), (p + t).extend(0.0));
        let v = [top - 1.2, top + 0.1];
        s.b.bar(skin, &f, -0.3, 0.3, v[0], v[1], -0.42, 0.07, skip::BOTTOM);
    }
}

/// A plume within a ring of low jets.
fn fountain(s: &mut Stage, c: Vec3) {
    let jet = s.m.custom("cheesman-jet", |_| Material {
        emissive: srgb(0xffe8d0).map(|c| c * 4.0),
        weathered: false,
        shading: Shading::Foliage {
            translucency: 0.9,
            wind: 0.0,
        },
        ..Material::plain(srgb(0xf4f8fa), 0.12)
    });
    let near = s.near();
    let b = &mut s.b;
    for i in 0..9 {
        let a = i as f32 * 2.4;
        let r = 0.07 * (i as f32).sqrt();
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let h = 2.7 - i as f32 * 0.17;
        let foot = c + out * r;
        b.tube(
            jet,
            foot,
            foot + out * r + Vec3::Z * h,
            0.15,
            0.03,
            5,
            false,
        );
    }
    let (n, m) = if near { (18, 6) } else { (9, 3) };
    for i in 0..n {
        let out = Vec2::from_angle(i as f32 / n as f32 * 2.0 * PI);
        let path: Vec<Vec3> = (0..=m)
            .map(|k| {
                let t = k as f32 / m as f32;
                c + (out * (0.5 + 1.7 * t)).extend(4.4 * t * (1.0 - t))
            })
            .collect();
        b.pipe(jet, &path, 0.035, 3);
    }
    if near {
        s.lamp(c + Vec3::Z * 1.2, kelvin(2400.0), 160.0, 9.0);
    }
}

/// Soil with plants in season, which merge into one mass far away.
fn bed(s: &mut Stage, kind: Kind, ring: &[Vec2]) {
    let soil = Skin::from(Surface::Mulch);
    let poly = kit::polygon(ring);
    let curbed = kind == Kind::Curbed;
    lay(s, soil, &poly, if curbed { 0.2 } else { 0.05 }, |_| {
        f32::MIN
    });
    if curbed && s.near() {
        let curb = s.tint(Surface::Sidewalk, 0xc3bcae);
        let mut rim = poly.clone();
        let mut inner = kit::inset(ring, 0.15);
        inner.reverse();
        rim.holes = vec![inner.iter().map(|p| p.to_array()).collect()];
        lay(s, curb, &rim, 0.23, |_| f32::MIN);
    }
    let day = s.day;
    let season = match kind {
        Kind::Annuals | Kind::Millet => BLOOM,
        _ => LEAF,
    };
    if !season.contains(&day) {
        return;
    }
    if !s.near() {
        let mass = s.matte(match kind {
            Kind::Annuals | Kind::Millet => 0x8a5a68,
            _ => 0x5c6a3c,
        });
        let inner = kit::inset(ring, 0.25);
        let z = s.ground(kit::centroid(ring));
        s.b.band(mass, &inner, z, z + 0.45);
        s.b.floor(mass, &kit::polygon(&inner), z + 0.45, true);
        return;
    }
    let step = match kind {
        Kind::Annuals => 0.46,
        Kind::Millet => 0.36,
        _ => 1.0,
    };
    let lift = if curbed { 0.2 } else { 0.05 };
    let lo = ring.iter().copied().fold(Vec2::MAX, Vec2::min);
    let size = ring.iter().copied().fold(Vec2::MIN, Vec2::max) - lo;
    let count = (size / step).floor();
    for i in 0..(count.x * count.y) as u32 {
        let cell = Vec2::new((i % count.x as u32) as f32, (i / count.x as u32) as f32);
        let mut r = kit::Rng::at(lo.x + cell.x * step, lo.y + cell.y * step);
        let jitter = Vec2::new(r.range(-0.12, 0.12), r.range(-0.12, 0.12));
        let p = lo + (cell + 0.5) / count * size + jitter;
        let edge = kit::edge_distance(ring, p);
        if !kit::contains(ring, p) || edge < 0.15 {
            continue;
        }
        let plant = match kind {
            Kind::Annuals if edge < 0.5 => plants::PETUNIA,
            Kind::Annuals if edge < 0.95 => plants::DUSTY_MILLER,
            Kind::Annuals => plants::ZINNIA,
            Kind::Millet if edge < 0.55 => plants::GERANIUM,
            Kind::Millet => plants::MILLET,
            Kind::Curbed => plants::FOUNTAIN_GRASS,
            _ => Plant {
                bloom: r.pick(&[0xc8354a, 0xe58aa0, 0xe9c8b0, 0xd8472e]),
                blooms: if BLOOM.contains(&day) { 4 } else { 0 },
                ..plants::ROSE
            },
        };
        let foot = p.extend(s.ground(p) + lift);
        plant.draw(s, &mut r, foot);
    }
}
