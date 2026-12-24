//! US 36 & Table Mesa Station outside the garage: the plaza at gates B and C,
//! the island at gate D, the wall along the bus ramp, and the platform for
//! buses toward Denver.
//!
//! Positions come from the aerial photos of 2022.  In the plan, x runs along US
//! 36 toward Denver, and y toward Table Mesa Drive.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, Prop, PropKind};
use rtd_render::{Surface, kelvin};

use crate::kit::{Builder, Frame, Rng, Skin, WHITE, contains, rgb, skip};
use crate::palette::{Font, Lamp, Logo, Palette, Text};
use crate::props::regulatory::{self, Regulatory};
use crate::props::{Item, Site, face, galvanized, plant};
use crate::trees::Species;

const ORIGIN: Vec2 = Vec2::new(-19_951.908, 25_976.725);
const X: Vec2 = Vec2::new(0.859_424, -0.511_264);
const Y: Vec2 = Vec2::new(0.511_264, 0.859_424);
const GROUND: f32 = 1630.5;

/// Middle of the aerial photo of the platform toward Denver, whose sides point
/// east and north.
const PLATFORM: Vec2 = Vec2::new(-20_065.0, 25_905.0);

type Quad = [[f32; 2]; 4];

const PAVING: [Quad; 3] = [
    [[33.0, 50.7], [44.6, 50.7], [49.3, 65.6], [26.0, 60.0]],
    [[25.4, 54.2], [33.0, 54.2], [26.0, 60.0], [20.0, 58.4]],
    [[51.8, 50.7], [67.2, 50.7], [66.4, 60.7], [56.6, 60.6]],
];

/// Beds of river rock.
const ROCKS: [Quad; 4] = [
    [[8.2, 50.8], [17.2, 50.8], [17.2, 56.0], [10.0, 53.4]],
    [[-4.6, 14.0], [-0.2, 14.0], [0.3, 44.8], [-3.4, 44.4]],
    [[20.5, 69.8], [45.0, 74.6], [44.6, 79.0], [27.5, 76.2]],
    [[56.6, 60.8], [66.0, 60.8], [64.2, 66.6], [60.2, 65.0]],
];

const PINES: [[f32; 3]; 6] = [
    [25.0, 73.6, 7.2],
    [31.0, 74.4, 6.2],
    [36.4, 75.4, 6.6],
    [42.6, 76.2, 7.6],
    [-3.2, 27.5, 5.0],
    [61.8, 62.8, 4.2],
];

/// Lamps with four globes.
const GLOBES: [[f32; 2]; 2] = [[31.2, 60.0], [47.5, 64.6]];

fn plan(p: Vec2) -> Vec2 {
    let d = p - ORIGIN;
    Vec2::new(d.dot(X), d.dot(Y))
}

fn world(p: [f32; 2]) -> Vec2 {
    ORIGIN + X * p[0] + Y * p[1]
}

fn on_platform(p: Vec2) -> bool {
    let d = p - PLATFORM;
    (-30.0..40.0).contains(&d.x) && (-5.0..4.0).contains(&d.y)
}

/// Shelters among the map's buildings.
pub(super) fn covers(b: &Building) -> bool {
    let ring = crate::kit::ring(&b.footprint.outer);
    b.height < 6.0 && on_platform(crate::kit::centroid(&ring))
}

/// Whether the model has what the map put in the station.
pub(crate) fn replaces(p: &Prop) -> bool {
    let at = Vec2::new(p.pos[0], p.pos[1]);
    if on_platform(at) {
        return !matches!(p.kind, PropKind::BusStopSign { .. });
    }
    let q = plan(at);
    match p.kind {
        PropKind::Tree { .. } => {
            let island = (20.0..47.0).contains(&q.x) && (70.0..81.0).contains(&q.y);
            let plaza = (50.0..67.0).contains(&q.x) && (50.0..68.0).contains(&q.y);
            // Shrubs stand under the panels which reach out over the lawn.
            let wall = (0.0..89.0).contains(&q.x) && (-1.4..1.0).contains(&q.y);
            // Photos of 2024 show a stump here.
            let felled = q.distance(Vec2::new(-34.6, -11.8)) < 2.0;
            island || plaza || wall || felled
        }
        PropKind::BikeRack => (50.0..67.0).contains(&q.x) && (50.0..68.0).contains(&q.y),
        PropKind::BusShelter => {
            let d = (25.0..45.0).contains(&q.x) && (76.0..86.0).contains(&q.y);
            d || (70.0..80.0).contains(&q.x) && (120.0..129.0).contains(&q.y)
        }
        _ => false,
    }
}

/// Whether paving, rock, or the garage lies where the map has open land.
pub(crate) fn bare(p: Vec2) -> bool {
    let q = plan(p);
    if !(-6.0..100.0).contains(&q.x) || !(-1.0..82.0).contains(&q.y) {
        return on_platform(p);
    }
    let inside = |quad: &Quad| contains(&quad.map(Vec2::from), q);
    let garage = q.x > 0.0 && q.x < 97.0 - (q.y - 10.0).max(0.0) * 0.36 && q.y < 50.6;
    garage || PAVING.iter().chain(&ROCKS).any(inside)
}

pub(super) fn build(site: &mut Site) {
    let id = site.input.tile.id;
    if TileId::containing(world([40.0, 55.0]).as_dvec2()) == id {
        beds(site);
        furnish(site);
        let models = Models::new(&site.lib.palette);
        for fine in [true, false] {
            globes(site, &models, fine);
            cage(site, &models, fine);
            clearance(site, &models, fine);
            pylon(site, &models, fine);
            planter(site, &models, fine);
            equipment(site, &models, fine);
            ramp(site, &models, fine);
            walk(site, &models, fine);
        }
        signs(site);
    }
    if TileId::containing(PLATFORM.as_dvec2()) == id {
        platform(site);
    }
}

struct Models {
    black: Skin,
    orange: Skin,
    white: Skin,
    steel: Skin,
    concrete: Skin,
    brick: Skin,
}

impl Models {
    fn new(p: &Palette) -> Self {
        Self {
            black: p.painted(rgb(0x1d1f20)),
            orange: p.painted(rgb(0xd9541f)),
            white: p.painted(rgb(0xe6e6e0)),
            steel: galvanized(),
            concrete: Skin::new(Surface::ConcretePanel.into(), rgb(0xf6f0e2)),
            brick: Skin::new(Surface::ConcretePanel.into(), rgb(0xc08d7c)),
        }
    }
}

/// Where furniture stands, relative to the tile.
fn foot(site: &Site, p: [f32; 2]) -> Vec3 {
    let q = world(p);
    site.local(q.extend(site.ground(q, GROUND)))
}

fn builder<'a>(site: &'a mut Site, fine: bool) -> &'a mut Builder {
    if fine { &mut site.near } else { &mut site.far }
}

/// Vertical frame at a point, which faces along the plan's direction `toward`.
fn facing(at: Vec3, toward: Vec2) -> Frame {
    let n = X * toward.x + Y * toward.y;
    Frame::facing(at, n.to_angle())
}

/// Lays a quadrilateral on the ground.
/// `size` scales the texture.
fn lay(site: &mut Site, (skin, size): (Skin, f32), corners: [Vec2; 4], lift: f32, near: f32) {
    let [a, b, c, d] = corners;
    let n = (a.distance(b).max(d.distance(c)) / 2.5).ceil() as usize;
    let m = (a.distance(d).max(b.distance(c)) / 2.5).ceil() as usize;
    let at = |i: usize, j: usize| {
        let (u, v) = (i as f32 / n as f32, j as f32 / m as f32);
        let q = a.lerp(b, u).lerp(d.lerp(c, u), v);
        site.local(q.extend(site.ground(q, near) + lift))
    };
    let cells: Vec<_> = (0..n)
        .flat_map(|i| (0..m).map(move |j| (i, j)))
        .map(|(i, j)| [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)])
        .collect();
    for q in cells {
        let uv = q.map(|p| p.truncate() / size);
        site.near.quad_uv(skin, q, uv);
        site.far.quad_uv(skin, q, uv);
    }
}

fn beds(site: &mut Site) {
    let pavers = (Skin::new(Surface::Sidewalk.into(), rgb(0xf8f3ec)), 0.65);
    for q in PAVING {
        lay(site, pavers, q.map(world), 0.035, GROUND);
    }
    let rock = (Skin::new(Surface::Ballast.into(), rgb(0xf2dcc4)), 1.0);
    for q in ROCKS {
        lay(site, rock, q.map(world), 0.05, GROUND);
        // Cobbles which rise from the bed.
        let mut r = Rng::at(q[0][0], q[0][1]);
        let [a, b, c, d] = q.map(Vec2::from);
        for _ in 0..70 {
            let (u, v) = (r.range(0.03, 0.97), r.range(0.04, 0.96));
            let p = a.lerp(b, u).lerp(d.lerp(c, u), v);
            let at = foot(site, p.into());
            let size = r.range(0.07, 0.2);
            let v = r.range(0.7, 1.05);
            let skin = Skin::new(Surface::Rock.into(), rgb(0xe8cdb2)).shaded(v);
            let profile = [(size, 0.0), (size * 0.85, size * 0.5), (0.0, size * 0.75)];
            site.near.lathe(skin, at, &profile, 6);
        }
    }
}

fn furnish(site: &mut Site) {
    let stand = |site: &Site, p: [f32; 2]| {
        let q = world(p);
        q.extend(site.ground(q, GROUND))
    };
    let along = X.to_angle();
    for [x, y, height] in PINES {
        let at = stand(site, [x, y]);
        let mut r = Rng::at(at.x, at.y);
        plant(site, at, height, 1.0, Species::AustrianPine, &mut r);
    }
    // Two rows of seven.
    for i in 0..14 {
        let x = 56.2 + 0.55 * (i % 7) as f32 + 5.0 * (i / 7) as f32;
        let at = stand(site, [x, 59.0]);
        site.add(Item::BikeRack, at, along);
    }
    // Benches around the pavilion face the buses.
    for i in 0..5 {
        let a = 0.5 + 0.53 * i as f32;
        let p = Vec2::new(39.4, 56.0) + Vec2::from_angle(a) * 4.4;
        let at = stand(site, p.into());
        site.add(Item::Bench, at, along + a);
    }
    for p in [[28.6, 59.4], [45.8, 60.6], [33.0, 80.0]] {
        let at = stand(site, p);
        site.add(Item::TrashCan, at, along);
    }
    let at = stand(site, [35.6, 81.0]);
    site.add(Item::ShelterVault(None), at, Y.to_angle());
    let at = stand(site, [74.9, 124.5]);
    site.add(Item::ShelterVault(None), at, -1.88);
}

fn globes(site: &mut Site, m: &Models, fine: bool) {
    for p in GLOBES {
        let o = foot(site, p);
        let lamp = site.lib.palette.lamp(Lamp::Street);
        let sides = if fine { 10 } else { 4 };
        let b = builder(site, fine);
        b.tube(m.black, o, o + Vec3::Z * 0.35, 0.13, 0.1, sides, true);
        b.tube(m.black, o, o + Vec3::Z * 3.6, 0.065, 0.05, sides, false);
        for i in 0..4 {
            let d = Vec2::from_angle(X.to_angle() + TAU * (i as f32 + 0.5) / 4.0).extend(0.0);
            let arm = [(0.0, 3.1), (0.28, 3.0), (0.46, 3.12), (0.48, 3.45)];
            let path = arm.map(|(r, z)| o + d * r + Vec3::Z * z);
            b.pipe(m.black, &path, 0.035, sides / 2);
            b.sphere(lamp, o + d * 0.48 + Vec3::Z * 3.66, 0.21, sides);
        }
        if fine {
            let at = o.as_dvec3() + site.origin + glam::DVec3::Z * 3.7;
            site.light(rtd_render::Light::point(at, kelvin(4000.0), 520.0, 22.0));
        }
    }
}

/// Shelter for bikes, with walls of mesh and blue panels.
fn cage(site: &mut Site, m: &Models, fine: bool) {
    let [w, d] = [7.8, 5.8];
    let o = foot(site, [25.2, 56.6]);
    let low = foot(site, [17.4, 51.0]).z.min(o.z) - 0.1;
    let z = foot(site, [17.4, 56.6]).z.max(o.z) + 0.05;
    let p = &site.lib.palette;
    let corner = |x: f32, y: f32| (o + (X * x + Y * y).extend(0.0)).with_z(z);
    let q = [
        corner(0.0, 0.0),
        corner(-w, 0.0),
        corner(-w, -d),
        corner(0.0, -d),
    ];
    let steel = m.steel;
    let mesh = Skin::new(p.chain_link, rgb(0xb8bec2));
    let dark = p.painted(rgb(0x1c3f7e));
    let light = p.painted(rgb(0x3f8fc4));
    let b = if fine { &mut site.near } else { &mut site.far };
    // The roof falls toward the pavilion.
    let top = |u: f32| 2.75 + 0.45 * u / w;
    for (i, at) in q.iter().enumerate() {
        let f = Frame::wall(*at, q[(i + 1) % 4]);
        let len = at.distance(q[(i + 1) % 4]);
        let n = if i % 2 == 0 { 4 } else { 3 };
        for k in 0..=n {
            let u = len * k as f32 / n as f32;
            let across = match i {
                0 => u,
                1 => w,
                2 => w - u,
                _ => 0.0,
            };
            let r = [low - z, top(across)];
            b.bar(
                steel,
                &f,
                u - 0.05,
                u + 0.05,
                r[0],
                r[1],
                -0.1,
                0.0,
                skip::CAPS,
            );
        }
        for v in [0.05, 2.3] {
            b.bar(
                steel,
                &f,
                0.0,
                len,
                v - 0.05,
                v + 0.05,
                -0.1,
                0.0,
                skip::ENDS,
            );
        }
        if fine {
            for k in 0..n * 2 {
                let u = len * (k as f32 + 0.5) / (n * 2) as f32;
                b.bar(
                    steel,
                    &f,
                    u - 0.02,
                    u + 0.02,
                    0.1,
                    2.25,
                    -0.06,
                    -0.02,
                    skip::CAPS,
                );
            }
        }
        b.rect(mesh, &f, 0.05, len - 0.05, 0.1, 2.25, -0.04);
    }
    let roof = Skin::new(Surface::MetalCorrugated.into(), rgb(0xe6e9ea));
    let over = |x: f32, y: f32, u: f32| corner(x, y) + Vec3::Z * (top(u) + 0.08);
    let cover = [
        over(-w - 0.35, -d - 0.2, w + 0.35),
        over(0.35, -d - 0.2, -0.35),
        over(0.35, 0.45, -0.35),
        over(-w - 0.35, 0.45, w + 0.35),
    ];
    b.quad(roof, cover);
    let [a, c, e, g] = cover.map(|p| p - Vec3::Z * 0.06);
    b.quad(roof.shaded(0.7), [g, e, c, a]);
    for (p, q) in [(a, c), (c, e), (e, g), (g, a)] {
        let up = Vec3::Z * 0.1;
        b.quad(steel, [p - up, q - up, q + up, p + up]);
    }

    // Panels along the front, and a bike on the end toward the drive.
    let f = Frame::wall(q[0], q[1]);
    b.rect(light, &f, 1.72, w - 0.05, 1.75, 2.28, 0.012);
    b.rect(light, &f, 0.95, 1.72, 0.98, 2.28, 0.012);
    b.rect(dark, &f, 0.95, 1.72, 0.1, 0.98, 0.012);
    b.rect(light, &f, 1.75, w - 0.05, 0.85, 1.25, 0.012);
    let end = Frame::wall(q[1], q[2]);
    b.rect(dark, &end, 0.05, 1.95, 0.85, 2.35, 0.012);
    if !fine {
        return;
    }
    // The lettering starts on the panel beside the door.
    let sign = |u: f32, v: f32| f.moved(u, v, 0.016);
    let white = Text::new(Font::Sans, 0.2, WHITE);
    let title = "US 36 & Table Mesa | Garage";
    p.label_within(b, &sign(2.4, 1.96), title, &white, 2.8);
    let small = Text::new(Font::Sans, 0.075, WHITE);
    p.label_within(b, &sign(1.34, 1.78), "Bike-n-Ride Shelter", &small, 0.68);
    // Maps for bikes and for transit, and the badge.
    for (u, c) in [(1.17, 0xe9e4d6), (1.5, 0xe6cdb4)] {
        b.disc(p.painted(rgb(c)), sign(u, 1.4).o, f.n, 0.14, 16);
    }
    b.rect(
        p.painted(WHITE),
        &sign(4.06, 2.03),
        -0.11,
        0.11,
        -0.15,
        0.15,
        0.0,
    );
    let red = p.painted(rgb(0xb3202c));
    for u in [-0.09, 0.01] {
        b.rect(red, &sign(4.06, 2.03), u, u + 0.08, -0.13, 0.13, 0.003);
    }
    // Mountains along the lower band.
    let mut r = Rng::new(36);
    let mut u = 1.75;
    let mut v = 0.98;
    while u < w - 0.1 {
        let (n, h) = ((u + r.range(0.25, 0.5)).min(w - 0.05), r.range(0.92, 1.18));
        let shape = [[u, 0.86], [n, 0.86], [n, h], [u, v]].map(Vec2::from);
        face(b, dark, &f.moved(0.0, 0.0, 0.016), &shape);
        (u, v) = (n, h);
    }
    let c = end.moved(1.0, 1.6, 0.0);
    ring(b, light, &c, [0.0, 0.0], [0.6, 0.47], 0.016);
    let paint = p.painted(WHITE);
    for x in [-0.2, 0.2] {
        ring(b, paint, &c, [x, -0.1], [0.155, 0.13], 0.018);
    }
    let lines = [
        [[-0.2, -0.1], [-0.08, 0.1]],
        [[-0.08, 0.1], [0.12, 0.1]],
        [[0.12, 0.1], [-0.02, -0.1]],
        [[-0.02, -0.1], [-0.1, 0.14]],
        [[-0.2, -0.1], [-0.02, -0.1]],
        [[0.2, -0.1], [0.1, 0.18]],
        [[-0.15, 0.14], [-0.05, 0.14]],
    ];
    for [a, z] in lines {
        let (a, z) = (Vec2::from(a), Vec2::from(z));
        let side = (z - a).normalize().perp() * 0.012;
        face(
            b,
            paint,
            &c.moved(0.0, 0.0, 0.02),
            &[a - side, z - side, z + side, a + side],
        );
    }
}

/// Flat ring on a frame.
fn ring(b: &mut Builder, s: Skin, f: &Frame, c: [f32; 2], [outer, inner]: [f32; 2], d: f32) {
    const N: usize = 24;
    let at = |i: usize, r: f32| Vec2::from(c) + Vec2::from_angle(TAU * i as f32 / N as f32) * r;
    for i in 0..N {
        let q = [
            at(i, outer),
            at(i + 1, outer),
            at(i + 1, inner),
            at(i, inner),
        ];
        b.quad(s, q.map(|p| f.at(p.x, p.y, d)));
    }
}

/// Orange frame with a bar which warns tall trucks, over the way in for cars.
fn clearance(site: &mut Site, m: &Models, fine: bool) {
    let ends = [foot(site, [58.2, 62.8]), foot(site, [53.0, 67.3])];
    let z = ends[0].z.max(ends[1].z);
    let f = Frame::wall(ends[0].with_z(z), ends[1].with_z(z));
    let len = ends[0].distance(ends[1].with_z(ends[0].z));
    let b = builder(site, fine);
    for v in [2.72, 3.1] {
        b.bar(m.orange, &f, 0.0, len, v, v + 0.09, -0.05, 0.05, 0);
    }
    for u in [0.0, len] {
        for side in [-1.0, 1.0] {
            let (top, low) = (f.at(u, 3.15, 0.0), f.at(u, -0.1, 0.55 * side));
            b.tube(m.orange, low, top, 0.06, 0.05, 6, false);
        }
        for v in [0.5, 1.3] {
            let half = 0.55 * (1.0 - v / 3.15);
            b.bar(
                m.orange,
                &f,
                u - 0.03,
                u + 0.03,
                v,
                v + 0.07,
                -half,
                half,
                0,
            );
        }
        b.bar(m.white, &f, u - 0.18, u + 0.18, 2.35, 3.0, -0.02, 0.09, 0);
    }
    b.bar(m.white, &f, 0.5, len - 0.5, 2.18, 2.34, -0.08, 0.08, 0);
    if fine {
        for u in [1.0, len / 2.0, len - 1.0] {
            b.tube(
                m.black,
                f.at(u, 2.3, 0.0),
                f.at(u, 2.75, 0.0),
                0.012,
                0.012,
                4,
                false,
            );
        }
    }
}

/// Sign with the name of the station, toward Table Mesa Drive.
fn pylon(site: &mut Site, m: &Models, fine: bool) {
    let o = foot(site, [43.6, 81.0]);
    let p = &site.lib.palette;
    let b = if fine { &mut site.near } else { &mut site.far };
    let f = facing(o, Vec2::new(0.86, 0.51));
    b.bar(m.concrete, &f, -0.62, 0.62, -0.3, 4.0, -0.2, 0.0, 0);
    let front = f.moved(0.35, 1.85, 0.0);
    let back = f.moved(0.35, 1.85, -0.2).flipped();
    for g in [front, back] {
        b.bar(m.white, &g, -0.72, 0.72, 0.0, 2.05, 0.0, 0.05, 0);
        let red = p.painted(rgb(0xa32030));
        let oval = (0..24)
            .map(|i| Vec2::from_angle(TAU * i as f32 / 24.0) * Vec2::new(0.52, 0.4))
            .collect::<Vec<_>>();
        face(b, red, &g.moved(0.0, 1.55, 0.054), &oval);
        if !fine {
            continue;
        }
        // The front of a bus, and half of a car behind.
        let on = g.moved(0.0, 1.55, 0.058);
        b.rect(m.white, &on, -0.17, 0.34, -0.33, 0.33, 0.0);
        b.rect(red, &on, -0.13, 0.3, -0.06, 0.28, 0.002);
        b.rect(m.white, &on, -0.42, -0.21, -0.26, 0.1, 0.0);
        b.rect(red, &on, -0.38, -0.25, -0.05, 0.06, 0.002);
        for u in [-0.08, 0.25, -0.31] {
            let c = on.at(u, -0.17, 0.003);
            b.disc(red, c, on.n, 0.045, 10);
        }
        let ink = rgb(0x17181a);
        for (v, size, row) in [
            (0.98, 0.13, "Park-n-Ride"),
            (0.77, 0.11, "US 36 \u{b7}"),
            (0.55, 0.11, "Table Mesa"),
            (0.33, 0.11, "Station"),
        ] {
            let t = Text::new(Font::Sans, size, ink);
            p.label(b, &g.moved(0.0, v, 0.054), row, &t);
        }
        p.logo(b, &g.moved(-0.46, 0.13, 0.054), Logo::OlderRed, 0.1);
        let t = Text::new(Font::Sans, 0.062, ink);
        p.label(b, &g.moved(0.16, 0.14, 0.054), "5170 Table Mesa Dr.", &t);
    }
}

/// Low wall around the bed beside the stair tower.
fn planter(site: &mut Site, m: &Models, fine: bool) {
    let corners = [[26.2, 51.2], [32.6, 51.2], [32.6, 53.8], [26.2, 53.8]];
    let z = corners
        .map(|p| foot(site, p).z)
        .into_iter()
        .fold(f32::MIN, f32::max);
    let at = corners.map(|p| foot(site, p).with_z(z));
    let b = builder(site, fine);
    b.quad(Surface::Mulch, at.map(|p| p + Vec3::Z * 0.3));
    for i in 0..4 {
        let (p, q) = (at[i], at[(i + 1) % 4]);
        let f = Frame::wall(p, q);
        b.bar(
            m.brick,
            &f,
            -0.15,
            p.distance(q) + 0.15,
            -0.5,
            0.42,
            -0.15,
            0.15,
            0,
        );
        let cap = m.brick.shaded(0.88);
        b.bar(cap, &f, -0.2, p.distance(q) + 0.2, 0.42, 0.5, -0.2, 0.2, 0);
    }
    if fine {
        let mut r = Rng::new(2016);
        for _ in 0..7 {
            let (u, v) = (r.range(0.12, 0.88), r.range(0.25, 0.75));
            let c = at[0].lerp(at[1], u).lerp(at[3].lerp(at[2], u), v) + Vec3::Z * 0.3;
            let green = Skin::new(Surface::Grass.into(), rgb(0xc8d8a0)).shaded(r.range(0.6, 0.9));
            let s = r.range(0.25, 0.45);
            let profile = [(s * 0.7, 0.0), (s, s * 0.5), (s * 0.7, s), (0.0, s * 1.15)];
            b.lathe(green, c, &profile, 9);
        }
    }
}

/// Telephone, fare machine, and the display for the next buses.
fn equipment(site: &mut Site, m: &Models, fine: bool) {
    let p = &site.lib.palette;
    let boxes = [
        ([34.6, 53.6], 0xb9bcbc, [0.35, 1.75, 0.3]),
        ([34.6, 53.6], 0x2350a8, [0.36, 1.95, 0.31]),
        ([33.2, 53.5], 0xe0ab1a, [0.16, 1.5, 0.16]),
        ([47.4, 63.0], 0xe9e9e6, [0.18, 2.6, 0.1]),
        ([47.4, 63.0], 0x202325, [0.12, 2.2, 0.105]),
    ];
    for (at, color, [half, height, deep]) in boxes {
        let f = facing(foot(site, at), Vec2::Y);
        let low = match color {
            0x2350a8 => 1.75,
            0x202325 => 0.5,
            _ => 0.0,
        };
        let b = if fine { &mut site.near } else { &mut site.far };
        b.bar(
            p.painted(rgb(color)),
            &f,
            -half,
            half,
            low,
            height,
            -deep,
            deep,
            0,
        );
    }
    let f = facing(foot(site, [29.4, 57.4]), Vec2::X);
    let b = if fine { &mut site.near } else { &mut site.far };
    b.bar(m.black, &f, -0.08, 0.08, 0.0, 3.5, -0.08, 0.08, 0);
    b.bar(m.black, &f, 0.08, 0.7, 2.95, 3.05, -0.04, 0.04, 0);
    b.bar(m.black, &f, 0.35, 1.5, 2.3, 2.95, -0.2, 0.2, 0);
}

/// White wall between the bus ramp and US 36, with barrels at the end.
fn ramp(site: &mut Site, m: &Models, fine: bool) {
    const Y0: f32 = -14.75;
    // Surveyed tops, above 1630 m.
    const TOPS: [[f32; 2]; 6] = [
        [-13.5, 0.35],
        [-9.0, 1.5],
        [8.0, 1.88],
        [20.0, 1.81],
        [32.0, 1.47],
        [60.0, 1.4],
    ];
    let shift = 1630.0 - site.origin.z as f32;
    let at = |x: f32| site.local(world([x, Y0]).extend(0.0)).with_z(shift);
    let low = |x: f32| {
        let q = world([x, Y0 - 1.0]);
        site.ground(q, GROUND - 0.6) - 1630.3
    };
    let runs: Vec<_> = TOPS
        .windows(2)
        .flat_map(|w| {
            let n = ((w[1][0] - w[0][0]) / 6.0).ceil() as usize;
            (0..n).map(move |i| {
                [i, i + 1].map(|i| {
                    let t = i as f32 / n as f32;
                    [
                        w[0][0] + (w[1][0] - w[0][0]) * t,
                        w[0][1] + (w[1][1] - w[0][1]) * t,
                    ]
                })
            })
        })
        .map(|[a, b]| (at(a[0]), at(b[0]), a[1], b[1], low(a[0]).min(low(b[0]))))
        .collect();
    let (end, top) = (at(60.0), 1.4);
    let b = if fine { &mut site.near } else { &mut site.far };
    let out = Y.extend(0.0) * -1.0;
    let white = Skin::new(Surface::Plaster.into(), rgb(0xf6f4ee));
    for (p, q, zp, zq, low) in runs {
        // The upper wall, and the thicker foot toward the highway.
        for (d0, d1, drop) in [(-0.15, 0.1, 0.0), (0.1, 0.4, 0.75)] {
            let corner = |p: Vec3, d: f32, z: f32| p + out * d + Vec3::Z * z;
            let (tp, tq) = ((zp - drop).max(low + 0.05), (zq - drop).max(low + 0.05));
            let front = [
                corner(p, d1, low),
                corner(q, d1, low),
                corner(q, d1, tq),
                corner(p, d1, tp),
            ];
            b.quad(white, front);
            let top = [
                corner(p, d1, tp),
                corner(q, d1, tq),
                corner(q, d0, tq),
                corner(p, d0, tp),
            ];
            b.quad(white, top);
            if drop == 0.0 {
                let back = [
                    corner(q, d0, low),
                    corner(p, d0, low),
                    corner(p, d0, tp),
                    corner(q, d0, tq),
                ];
                b.quad(white, back);
            }
        }
    }
    let f = Frame::wall(end + out * 0.4, end - out * 0.15);
    b.rect(m.concrete, &f, 0.0, 0.55, 0.0, top, 0.0);

    let yellow = Skin::new(m.white.mat, rgb(0xe8b010));
    let sides = if fine { 14 } else { 6 };
    for i in 0..12 {
        let p = [
            61.2 + 1.02 * (i / 2) as f32,
            Y0 - 0.5 + 1.0 * (i % 2) as f32,
        ];
        let o = foot(site, p);
        let b = builder(site, fine);
        let profile = [(0.4, 0.0), (0.46, 0.1), (0.46, 0.85), (0.42, 0.92)];
        b.lathe(yellow, o, &profile, sides);
        b.lathe(
            m.black,
            o + Vec3::Z * 0.92,
            &[(0.47, 0.0), (0.47, 0.06), (0.0, 0.1)],
            sides,
        );
    }
}

/// Retaining wall with a rail between the bus ramp and the walk to the tower.
fn walk(site: &mut Site, m: &Models, fine: bool) {
    // Tops, above 1630 m, from the tower toward Table Mesa Drive.
    let line = [
        [4.5, 2.5],
        [11.0, 2.35],
        [17.0, 2.12],
        [23.0, 1.88],
        [28.0, 1.68],
    ];
    let shift = 1630.0 - site.origin.z as f32;
    let at = line.map(|[y, z]| (site.local(world([-6.9, y]).extend(0.0)).with_z(shift), z));
    let teal = site.lib.palette.painted(rgb(0x79a7a2));
    let b = builder(site, fine);
    for w in at.windows(2) {
        let [(p, zp), (q, zq)] = [w[0], w[1]];
        let out = Frame::wall(q, p).n * 0.12;
        let corner = |o: Vec3, side: f32, z: f32| o + out * side + Vec3::Z * z;
        for (a, z, side) in [((q, zq), (p, zp), 1.0), ((p, zp), (q, zq), -1.0)] {
            let quad = [(a.0, 0.6), (z.0, 0.6), (z.0, z.1), (a.0, a.1)];
            b.quad(m.concrete, quad.map(|(o, h)| corner(o, side, h)));
        }
        let cap = [(q, 1.0, zq), (p, 1.0, zp), (p, -1.0, zp), (q, -1.0, zq)];
        b.quad(m.concrete, cap.map(|(o, side, z)| corner(o, side, z)));
        for h in if fine {
            &[0.3f32, 0.65, 1.05][..]
        } else {
            &[1.05][..]
        } {
            let ends = [corner(p, 0.0, zp + h), corner(q, 0.0, zq + h)];
            b.tube(teal, ends[0], ends[1], 0.028, 0.028, 5, false);
        }
        for i in 0..if fine { 5 } else { 2 } {
            let t = i as f32 / if fine { 5.0 } else { 2.0 };
            let post = p.lerp(q, t) + Vec3::Z * (zp + (zq - zp) * t);
            b.tube(teal, post, post + Vec3::Z * 1.05, 0.025, 0.025, 4, false);
        }
    }
}

fn signs(site: &mut Site) {
    // Beside the ramp, toward traffic from Denver, and at the way out for cars.
    let posts = [
        ([97.0, -7.4], Vec2::X, 2.0),
        ([22.0, -6.6], Vec2::X, 2.0),
        ([66.6, 61.6], Vec2::new(0.35, 0.94), 2.2),
        ([74.0, 59.0], Vec2::new(0.35, 0.94), 2.2),
    ];
    for (at, toward, height) in posts {
        let o = foot(site, at);
        let f = facing(o + Vec3::Z * height, toward);
        let post = f.moved(0.0, 0.0, -0.045);
        let p = &site.lib.palette;
        for b in [&mut site.near, &mut site.far] {
            b.bar(
                galvanized(),
                &post,
                -0.025,
                0.025,
                -height,
                0.42,
                -0.03,
                0.03,
                0,
            );
            regulatory::draw(b, p, &f, Regulatory::DoNotEnter);
        }
    }
    // Letters of the gates hang on the lamps with globes.
    for (k, id) in ["17891", "33855"].into_iter().enumerate() {
        let o = foot(site, GLOBES[k]);
        super::stops::blade(
            &mut site.near,
            &mut site.far,
            &site.lib.palette,
            o + Vec3::Z * 1.9,
            X.to_angle(),
            ["C", "B"][k],
            site.service.stop(id),
        );
    }
}

/// The platform toward Denver: pavers, a long canopy, two glass shelters,
/// benches, and lamps along a rail.
fn platform(site: &mut Site) {
    const NEAR: f32 = 1631.6;
    let at = |x: f32, y: f32| PLATFORM + Vec2::new(x, y);
    let stand = |site: &Site, x: f32, y: f32| {
        let q = PLATFORM + Vec2::new(x, y);
        q.extend(site.ground(q, NEAR))
    };
    let pavers = (Skin::new(Surface::Sidewalk.into(), rgb(0xffd2c2)), 0.4);
    for q in [
        [[-22.8, -0.4], [-15.9, -4.0], [-12.4, -4.0], [-7.6, -1.2]],
        [[-22.8, -0.4], [-7.6, -1.2], [1.3, -1.2], [-22.8, 3.08]],
        [[1.3, -1.2], [5.6, -3.7], [29.8, -3.7], [35.2, 0.7]],
        [[-22.8, 3.08], [1.3, -1.2], [35.2, 0.7], [37.6, 3.08]],
    ] {
        lay(site, pavers, q.map(|[x, y]| at(x, y)), 0.03, NEAR);
    }

    // The front edge of the roof lies 0.6 m ahead of the model's origin.
    let p = stand(site, 16.85, 0.2);
    site.add(Item::ShelterMaroon, p, FRAC_PI_2);
    for (x, y, turn) in [(-18.0, -0.7, 0.62), (-11.4, -0.5, -0.62)] {
        let p = stand(site, x, y);
        site.add(Item::ShelterVault(None), p, FRAC_PI_2 - turn);
    }
    for (x, y) in [
        (-25.8, -0.3),
        (-23.8, -0.3),
        (-7.0, -0.5),
        (-5.0, -0.5),
        (-1.8, -0.5),
        (0.1, -0.5),
        (37.2, 0.4),
        (39.3, 1.0),
    ] {
        let p = stand(site, x, y);
        site.add(Item::Bench, p, FRAC_PI_2);
    }
    for (x, y) in [(-22.1, 0.0), (-3.6, -0.3), (29.2, -2.6), (35.6, 0.0)] {
        let p = stand(site, x, y);
        site.add(Item::TrashCan, p, FRAC_PI_2);
    }

    // Lamps, the rail along the back, and the display.
    let skin = |p: &Palette, c: u32| p.painted(rgb(c));
    for (x, y) in [(-30.3, 3.4), (-7.0, -1.8), (34.6, -0.6), (68.0, 2.2)] {
        let world = PLATFORM + Vec2::new(x, y);
        if TileId::containing(world.as_dvec2()) != site.input.tile.id {
            continue;
        }
        let p = stand(site, x, y);
        crate::props::lamp_post(site, Item::Shoebox, p, FRAC_PI_2);
    }
    let rail = [
        [-28.8, -1.0],
        [-22.8, -1.0],
        [-15.9, -4.1],
        [-12.4, -4.1],
        [-7.6, -1.5],
        [1.5, -1.5],
        [5.6, -4.0],
        [29.8, -4.0],
        [35.4, -0.4],
        [40.5, 1.0],
    ];
    let line: Vec<Vec3> = rail
        .iter()
        .map(|[x, y]| {
            let p = stand(site, *x, *y);
            site.local(p)
        })
        .collect();
    let pal = &site.lib.palette;
    let (rust, stone) = (
        skin(pal, 0x6b3a30),
        Skin::new(Surface::ConcretePanel.into(), rgb(0xf0dcc8)),
    );
    let black = skin(pal, 0x1d1f20);
    let display = {
        let p = stand(site, 29.6, 0.4);
        Frame::facing(site.local(p), PI)
    };
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        for w in line.windows(2) {
            let (len, f) = (w[0].distance(w[1]), Frame::wall(w[0], w[1]));
            b.bar(stone, &f, 0.0, len, -0.6, 0.18, -0.15, 0.15, 0);
            for h in if fine {
                &[0.45f32, 0.75, 1.05][..]
            } else {
                &[1.05][..]
            } {
                let up = Vec3::Z * *h;
                b.tube(rust, w[0] + up, w[1] + up, 0.025, 0.025, 5, false);
            }
            let n = (len / 1.8).ceil() as u32;
            for i in 0..=n {
                let p = w[0].lerp(w[1], i as f32 / n as f32);
                b.tube(
                    rust,
                    p,
                    p + Vec3::Z * 1.05,
                    0.03,
                    0.03,
                    if fine { 5 } else { 3 },
                    false,
                );
            }
        }
        let f = &display;
        b.bar(black, f, -0.08, 0.08, 0.0, 3.4, -0.08, 0.08, 0);
        b.bar(black, f, 0.08, 1.4, 2.4, 3.05, -0.18, 0.18, 0);
    }
}
