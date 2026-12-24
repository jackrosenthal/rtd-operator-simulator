//! Concourses, garages, and curbside canopies at Denver International Airport.

use glam::{Vec2, Vec3};
use rtd_core::world::{Building, BuildingKind, Polygon, Roof};
use rtd_render::Surface;

use super::lot::Lot;
use super::{Ctx, commercial};
use crate::facades::Detail;
use crate::kit::{Builder, Frame, Skin, centroid, contains, polygon, rgb, ring, skip};
use crate::palette::{Glass, Palette};

/// Origin of the plans below, in meters east and north of Union Station.
const ORIGIN: Vec2 = Vec2::new(27914.94, 11242.83);

/// Garage floors from lidar, which also gives the heights.  The map joins the
/// garages to the terminal's roadways, and takes the height of the tallest.
const WEST: [&[[f32; 2]]; 2] = [
    &[
        [-310.0, -328.0],
        [-310.0, -404.0],
        [-172.0, -404.0],
        [-172.0, -420.0],
        [-310.0, -420.0],
        [-310.0, -496.0],
        [-172.0, -496.0],
        [-172.0, -512.0],
        [-310.0, -512.0],
        [-310.0, -588.0],
        [-149.0, -588.0],
        [-149.0, -328.0],
    ],
    &[
        [-310.0, -622.0],
        [-310.0, -699.0],
        [-151.0, -699.0],
        [-151.0, -622.0],
    ],
];
const EAST: [&[[f32; 2]]; 2] = [
    &[
        [151.0, -329.0],
        [151.0, -590.0],
        [308.0, -590.0],
        [308.0, -513.0],
        [168.0, -513.0],
        [168.0, -500.0],
        [308.0, -500.0],
        [308.0, -422.0],
        [168.0, -422.0],
        [168.0, -406.0],
        [308.0, -406.0],
        [308.0, -329.0],
    ],
    &[
        [146.0, -625.0],
        [146.0, -703.0],
        [306.0, -703.0],
        [306.0, -625.0],
    ],
];
const GARAGE_BASE: f32 = 1627.3;
/// To the top of the parapet, 1.1 m over the top floor.
const GARAGE_HEIGHT: f32 = 16.9;
/// Roadway beside the terminal, and the tops of the canopies over the curbs.
const CURB: f32 = 1644.6;
const CANOPY: f32 = 1652.3;

/// Whether a world position lies among the terminal, garages, and concourses.
pub fn covers(p: Vec2) -> bool {
    let p = p - ORIGIN;
    p.x.abs() < 760.0 && (-710.0..1150.0).contains(&p.y)
}

/// What stands in place of a building of the map, or `None` where the map is
/// right.
pub fn corrected(b: &Building) -> Option<Vec<Building>> {
    let c = centroid(&ring(&b.footprint.outer));
    if !covers(c) {
        return None;
    }
    let Vec2 { x: side, y: north } = c - ORIGIN;
    match b.kind {
        // The map also has the southeast garage twice.
        BuildingKind::Parking if b.name.is_none() => Some(Vec::new()),
        BuildingKind::Parking => {
            let plans = if side < 0.0 { WEST } else { EAST };
            let garage = |plan: &[[f32; 2]]| Building {
                footprint: placed(plan),
                base: GARAGE_BASE,
                height: GARAGE_HEIGHT,
                levels: 5,
                ..b.clone()
            };
            Some(plans.map(garage).into())
        }
        BuildingKind::Shelter if side.abs() < 160.0 && b.height > 25.0 => Some(vec![Building {
            base: CURB,
            height: CANOPY - CURB,
            roof: Roof::Flat,
            ..b.clone()
        }]),
        // Around Concourse A, the map's heights exceed the lidar's by the same
        // amount.
        BuildingKind::Civic if (-330.0..130.0).contains(&north) && b.height > 21.0 => {
            Some(vec![Building {
                height: b.height - 14.3,
                ..b.clone()
            }])
        }
        // The east end opened after the survey.
        BuildingKind::Civic if (0.0..130.0).contains(&north) && side > 265.0 => {
            Some(vec![Building {
                height: b.height - 5.0,
                ..b.clone()
            }])
        }
        _ => None,
    }
}

fn placed(plan: &[[f32; 2]]) -> Polygon {
    let world: Vec<Vec2> = plan.iter().map(|p| Vec2::from(*p) + ORIGIN).collect();
    polygon(&world)
}

/// Draws a building of the airport; false for those which look like others.
pub fn draw(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) -> bool {
    if !covers(l.world) {
        return false;
    }
    match l.kind() {
        BuildingKind::Parking => {
            commercial::parking(c, b, l, d);
            if d != Detail::Far {
                parked(c, b, l);
            }
            true
        }
        BuildingKind::Shelter if l.area > 5000.0 => {
            fabric(c, b, l, d);
            true
        }
        BuildingKind::Civic | BuildingKind::Other if l.src.min_height < 0.5 => {
            let raised = crate::stations::raised(l.src);
            for w in &l.walls {
                let low = if raised { 0.0 } else { w.low - 0.3 };
                bands(b, c.palette, &w.f, w.len, low, l.height);
            }
            let wall = panels(c.palette);
            commercial::top(c, b, l, wall, wall, 0.8, d);
            true
        }
        _ => false,
    }
}

fn panels(p: &Palette) -> Skin {
    Skin::new(p.matte, rgb(0xe4e3dd))
}

/// Wall of a concourse: a dark ground floor for baggage carts, and strips of
/// green glass between white panels.
pub(crate) fn bands(b: &mut Builder, p: &Palette, f: &Frame, len: f32, low: f32, h: f32) {
    let (white, glass) = (panels(p), Skin::new(p.paint, rgb(0x23423e)));
    if len < 9.0 || h < 7.0 {
        b.rect(white, f, 0.0, len, low, h, 0.0);
        return;
    }
    b.rect(white.shaded(0.3), f, 0.0, len, low, 3.2, 0.0);
    let (mut z, mut sill) = (3.2, 4.9);
    while sill + 3.6 < h {
        b.rect(white, f, 0.0, len, z, sill, 0.0);
        z = sill + if sill < 5.0 { 3.4 } else { 2.6 };
        b.rect(white, f, 0.0, 1.2, sill, z, 0.0);
        b.rect(glass, f, 1.2, len - 1.2, sill, z, -0.15);
        b.rect(white, f, len - 1.2, len, sill, z, 0.0);
        sill = z + 1.6;
    }
    b.rect(white, f, 0.0, len, z, h, 0.0);
    // Blank bays hold stairs and machines.
    let count = (len / 62.0).round() as u32;
    let stone = Skin::new(Surface::ConcretePanel.into(), rgb(0xcfc8bb));
    for i in 0..count {
        let u = len * (i as f32 + 0.5) / count as f32;
        b.bar(stone, f, u - 4.5, u + 4.5, 0.0, h + 0.3, 0.0, 0.9, 0);
    }
}

/// Cars on the top floor, in rows from west to east.
fn parked(c: &Ctx, b: &mut Builder, l: &Lot) {
    let paint = [
        0xe6e7e6, 0xe6e7e6, 0x1d1f22, 0x1d1f22, 0x8d9296, 0x55595d, 0xb9bdc0, 0xe6e7e6, 0x3a3d40,
        0x6b1f20, 0x23406b,
    ];
    let mut rng = l.rng(41);
    let z = l.base + l.height - 1.1;
    let lo = l.outer.iter().copied().fold(Vec2::MAX, Vec2::min);
    let hi = l.outer.iter().copied().fold(Vec2::MIN, Vec2::max);
    let glass = c.palette.glass(Glass::Dark);
    let mut y = lo.y + 4.0;
    let mut row = 0;
    while y < hi.y - 3.0 {
        let mut x = lo.x + 5.0;
        while x < hi.x - 4.0 {
            x += 2.75;
            let at = Vec2::new(x, y);
            let fits = [-1.0, 1.0].map(|k| contains(&l.outer, at + Vec2::new(k * 2.5, k * 4.0)));
            if rng.chance(0.38) || fits != [true; 2] {
                continue;
            }
            let f = Frame::facing(at.extend(z), std::f32::consts::FRAC_PI_2);
            let long = rng.range(2.1, 2.6);
            let body = Skin::new(c.palette.paint, rgb(rng.pick(&paint)));
            let tall = rng.range(0.0, 0.3);
            let open = skip::BOTTOM;
            b.bar(body, &f, -0.92, 0.92, 0.3, 0.98 + tall, -long, long, open);
            let (a, e) = (-long * 0.72, long * 0.4);
            b.bar(
                glass,
                &f,
                -0.8,
                0.8,
                0.98 + tall,
                1.44 + tall,
                a,
                e,
                open | skip::TOP,
            );
            b.quad(
                body,
                [(-0.8, a), (-0.8, e), (0.8, e), (0.8, a)].map(|(u, d)| f.at(u, 1.44 + tall, d)),
            );
        }
        // Two rows meet nose to nose, and then an aisle follows.
        y += if row % 2 == 0 { 5.4 } else { 12.6 };
        row += 1;
    }
}

/// White fabric over the outer curbs, arched between steel posts.
fn fabric(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let (o, axis, half) = crate::kit::bounding_box(&l.outer);
    let cloth = Skin::new(c.palette.matte, rgb(0xf3f3ef));
    let steel = Skin::new(c.palette.paint, rgb(0xd9dcdc));
    let z = l.base + l.height;
    let n = if d == Detail::Far { 4 } else { 10 };
    let rise = 1.7;
    let at = |u: f32, t: f32, drop: f32| {
        let p = o + axis * u + axis.perp() * (t * half.y);
        p.extend(z - rise * t * t - drop)
    };
    for i in 0..n {
        let [s, e] = [i, i + 1].map(|k| k as f32 / n as f32 * 2.0 - 1.0);
        let q = |drop| {
            [
                at(-half.x, s, drop),
                at(half.x, s, drop),
                at(half.x, e, drop),
                at(-half.x, e, drop),
            ]
        };
        b.quad(cloth, q(0.0));
        let [p0, p1, p2, p3] = q(0.05);
        b.quad(cloth.shaded(0.85), [p3, p2, p1, p0]);
    }
    if d == Detail::Far {
        return;
    }
    let count = (half.x / 6.0).round() as i32;
    for i in 0..=count {
        let u = (i as f32 / count as f32 * 2.0 - 1.0) * (half.x - 1.0);
        for t in [-0.72f32, 0.72] {
            let top = at(u, t, 0.1);
            b.tube(steel, top.with_z(l.base), top, 0.18, 0.15, 6, false);
            b.tube(
                steel,
                top - Vec3::Z * 2.0,
                at(u, t * 1.35, 0.1),
                0.08,
                0.06,
                4,
                false,
            );
            b.tube(
                steel,
                top - Vec3::Z * 2.0,
                at(u, t * 0.6, 0.1),
                0.08,
                0.06,
                4,
                false,
            );
        }
        b.tube(
            steel,
            at(u, -0.72, 0.15),
            at(u, 0.72, 0.15),
            0.1,
            0.1,
            4,
            false,
        );
    }
}
