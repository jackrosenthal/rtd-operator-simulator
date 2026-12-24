//! RTD's bus divisions: Platte, East Metro, and Boulder.

use glam::Vec2;
use rtd_core::world::Building;
use rtd_render::{Light, Surface, kelvin};

use super::shell::{Shell, high, outline, pave, shell};
use crate::facades::Detail;
use crate::kit::{
    Color, Frame, Rng, Skin, WHITE, bounding_box, contains, edge_distance, rgb, ring, skip,
};
use crate::palette::{Align, Font, Lamp, Logo, Text};
use crate::props::Site;
use crate::roofs;

/// Place for a parked bus.
#[derive(Clone, Copy, Debug)]
pub struct Stall {
    /// Id in `assets/service/divisions.toml`.
    pub division: &'static str,
    /// Counts from the lane that RTD calls 1.
    pub lane: u8,
    /// Middle of a 12 m bus, in world meters.
    pub at: Vec2,
    /// Radians counterclockwise from east, toward the exit.
    pub heading: f32,
}

struct Garage {
    id: &'static str,
    title: &'static str,
    /// Name of the building in the tiles that the hall replaces.
    building: Option<&'static str>,
    outline: &'static [[f32; 2]],
    /// Direction that buses drive through the lanes.
    drive: Vec2,
    /// Middle of lane 1, on the line across the lanes through the outline's
    /// center, and the step to the next lane.
    first: Vec2,
    step: Vec2,
    lanes: u8,
    /// Lanes past the last where buses are washed and fueled.
    service: u8,
    height: f32,
    wall: Surface,
    tint: Color,
    arched: bool,
}

const PLATTE: Vec2 = Vec2::new(-0.7252, 0.6885);
const EAST: Vec2 = Vec2::new(-0.9977, 0.0675);

const GARAGES: [Garage; 3] = [
    Garage {
        id: "platte",
        title: "PLATTE DIVISION",
        building: Some("RTD Maintenance"),
        outline: &[
            [1164.5, 1841.7],
            [1178.9, 1828.1],
            [1181.7, 1831.0],
            [1241.0, 1775.0],
            [1279.6, 1802.8],
            [1249.5, 1831.2],
            [1262.0, 1844.3],
            [1283.6, 1866.3],
            [1314.2, 1837.4],
            [1323.8, 1837.7],
            [1425.3, 1944.3],
            [1380.2, 1986.8],
            [1398.5, 2006.1],
            [1376.9, 2026.5],
            [1358.3, 2006.9],
            [1352.4, 2012.5],
            [1225.6, 1879.2],
            [1234.3, 1871.0],
            [1221.6, 1857.7],
            [1199.5, 1878.5],
        ],
        drive: PLATTE,
        first: Vec2::new(1384.0, 1968.0),
        step: Vec2::new(-2.86, -3.02),
        lanes: 32,
        service: 3,
        height: 7.6,
        wall: Surface::ConcreteBlock,
        tint: rgb(0xd4b592),
        arched: true,
    },
    Garage {
        id: "east-metro",
        title: "EAST METRO DIVISION",
        building: None,
        outline: &[
            [15067.9, -1480.8],
            [15081.7, -1472.0],
            [15182.9, -1478.3],
            [15200.9, -1487.1],
            [15183.3, -1746.3],
            [15166.6, -1756.0],
            [15059.9, -1748.0],
            [15050.3, -1738.8],
        ],
        drive: EAST,
        first: Vec2::new(15132.5, -1551.0),
        step: Vec2::new(-0.3, -4.49),
        lanes: 40,
        service: 2,
        height: 8.4,
        wall: Surface::ConcreteWall,
        tint: rgb(0xe3d9c4),
        arched: false,
    },
    Garage {
        id: "boulder",
        title: "BOULDER DIVISION",
        building: Some("RTD Boulder Bus Facility"),
        outline: &[
            [-21318.5, 29372.0],
            [-21318.9, 29333.5],
            [-21289.5, 29333.1],
            [-21289.3, 29319.3],
            [-21291.8, 29313.3],
            [-21270.0, 29304.2],
            [-21270.1, 29295.2],
            [-21154.2, 29295.4],
            [-21147.3, 29301.7],
            [-21147.5, 29387.0],
            [-21156.9, 29395.9],
            [-21269.8, 29395.1],
            [-21272.8, 29387.9],
            [-21281.2, 29372.3],
        ],
        drive: Vec2::new(0.0, 1.0),
        first: Vec2::new(-21252.0, 29345.0),
        step: Vec2::new(4.5, 0.0),
        lanes: 22,
        service: 0,
        height: 7.8,
        wall: Surface::BrickTan,
        tint: WHITE,
        arched: false,
    },
];

impl Garage {
    fn ring(&self) -> Vec<Vec2> {
        self.outline.iter().map(|p| Vec2::from(*p)).collect()
    }

    /// Middle of lane `i`, counted from 0, `along` meters toward the exit.
    fn lane(&self, i: u8, along: f32) -> Vec2 {
        self.first + self.step * i as f32 + self.drive * along
    }
}

/// Every place for a parked bus in RTD's three garages.
pub fn stalls() -> Vec<Stall> {
    let mut out = Vec::new();
    for g in &GARAGES {
        let ring = g.ring();
        for i in 0..g.lanes {
            for k in -8..=8 {
                let at = g.lane(i, k as f32 * 13.0);
                let ends = [6.5, -6.5].map(|d| at + g.drive * d);
                if ends
                    .iter()
                    .all(|q| contains(&ring, *q) && edge_distance(&ring, *q) > 0.8)
                {
                    out.push(Stall {
                        division: g.id,
                        lane: i + 1,
                        at,
                        heading: g.drive.y.atan2(g.drive.x),
                    });
                }
            }
        }
    }
    out
}

pub(super) fn replaces(b: &Building) -> bool {
    if let Some(name) = &b.name {
        return GARAGES.iter().any(|g| g.building == Some(name));
    }
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    GARAGES.iter().any(|g| {
        g.building.is_none() && (contains(&g.ring(), c) || edge_distance(&g.ring(), c) < 9.0)
    })
}

pub(super) fn build(site: &mut Site) {
    let id = site.input.tile.id;
    for g in &GARAGES {
        let world = g.ring();
        let (center, _, _) = bounding_box(&world);
        if rtd_core::geo::TileId::containing(center.as_dvec2()) == id {
            garage(site, g, &world, center);
        }
    }
}

fn garage(site: &mut Site, g: &Garage, world: &[Vec2], center: Vec2) {
    let middle = site
        .input
        .surface
        .at(center.as_dvec2(), 1600.0, 200.0)
        .map_or(1600.0, |h| h.z as f32);
    pave(site, world, middle);
    let ground = high(site, world, middle);
    let shift = site.origin.truncate().as_vec2();
    let floor = ground + 0.05 - site.origin.z as f32;
    let ring = outline(world, shift);
    let input = site.input;
    let p = &site.lib.palette;
    let hall = Shell {
        ring: &ring,
        floor,
        roof: [floor + g.height - 0.9, floor + g.height],
        wall: Skin::new(g.wall.into(), g.tint),
        axis: g.drive,
        bays: [13.0, g.step.length() * 3.0],
        round: false,
        post: g.first - g.step / 2.0 - shift,
        sky: 40,
        lane: &|_| false,
    };
    let across = g.step.normalize();
    let width = 3.7;
    let total = g.lanes + g.service;
    // A door at both ends of every lane.
    let cuts = |a: Vec2, d: Vec2, len: f32| {
        let slope = d.dot(across);
        if slope.abs() < 0.6 {
            return Vec::new();
        }
        let start = (a + shift - g.first).dot(across);
        let mut out: Vec<_> = (0..total)
            .map(|i| (g.step.length() * i as f32 - start) / slope)
            .filter(|u| (width / 2.0 + 0.2..len - width / 2.0 - 0.2).contains(u))
            .map(|u| u - width / 2.0..u + width / 2.0)
            .collect();
        out.sort_by(|a, b| a.start.total_cmp(&b.start));
        out
    };
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        shell(b, p, &hall, 4.5, &cuts, fine);
        let detail = if fine { Detail::Near } else { Detail::Middle };
        let rng = &mut Rng::at(center.x, center.y);
        roofs::equipment(b, p, &ring, floor + g.height, rng, detail);
        let n = ring.len();
        for i in 0..n {
            let (a, e) = (ring[i], ring[(i + 1) % n]);
            let len = a.distance(e);
            if len < 0.5 {
                continue;
            }
            let f = Frame::wall(a.extend(floor), e.extend(floor));
            // Parapet cap, and the doors' frames and half-open curtains.
            b.bar(
                p.painted(rgb(0x7b2f2a)),
                &f,
                0.0,
                len,
                g.height - 0.5,
                g.height + 0.35,
                -0.3,
                0.05,
                0,
            );
            for (k, h) in cuts(a, (e - a) / len, len).into_iter().enumerate() {
                b.bar(
                    p.painted(rgb(0xc7c4b8)),
                    &f,
                    h.start,
                    h.end,
                    4.0,
                    4.5,
                    -0.2,
                    -0.1,
                    0,
                );
                if g.arched {
                    // Fill the corners under the lintel down to an arch.
                    let half = (h.end - h.start) / 2.0;
                    let edge = |i: i32| {
                        let t = i as f32 / 8.0 * 2.0 - 1.0;
                        let v = 3.6 + 0.9 * (1.0 - t * t).max(0.0).sqrt();
                        (h.start + half * (1.0 + t), v)
                    };
                    for i in 0..8 {
                        let ((u0, v0), (u1, v1)) = (edge(i), edge(i + 1));
                        let q = [
                            f.at(u0, v0, 0.0),
                            f.at(u1, v1, 0.0),
                            f.at(u1, 4.5, 0.0),
                            f.at(u0, 4.5, 0.0),
                        ];
                        b.quad(hall.wall, q);
                    }
                }
                if !fine {
                    continue;
                }
                for u in [h.start - 0.25, h.end + 0.25] {
                    b.tube(
                        p.painted(rgb(0xe2b22c)),
                        f.at(u, 0.0, 0.5),
                        f.at(u, 1.1, 0.5),
                        0.09,
                        0.09,
                        10,
                        true,
                    );
                }
                let t = Text::new(Font::Sans, 0.4, rgb(0x2b2b2b)).align(Align::Center);
                p.label(
                    b,
                    &f.moved((h.start + h.end) / 2.0, 4.75, 0.01),
                    &(k + 1).to_string(),
                    &t,
                );
                b.rect(
                    p.lamp(Lamp::Street),
                    &f.shelf(h.start - 0.2, 5.4, 0.3),
                    -0.15,
                    0.15,
                    -0.1,
                    0.1,
                    0.0,
                );
            }
        }
        // Lane lines and numbers inside.
        let line = p.painted(rgb(0xe9c33a));
        for i in 0..=total {
            let mut k = -9.0;
            while k < 9.0 {
                let c = g.first + g.step * (i as f32 - 0.5) + g.drive * (k * 6.5);
                let e = c + g.drive * 6.5;
                k += 1.0;
                if !contains(world, c) || !contains(world, e) {
                    continue;
                }
                let w = across * 0.05;
                let level = |q: Vec2| {
                    let hit = input.surface.at(q.as_dvec2(), middle as f64, 4.0);
                    hit.map_or(middle, |h| h.z as f32) + 0.095 - site.origin.z as f32
                };
                let q = [c - w, c + w, e + w, e - w].map(|q| (q - shift).extend(level(q)));
                let up = (q[1] - q[0]).cross(q[3] - q[0]).z > 0.0;
                b.quad(line, if up { q } else { [q[1], q[0], q[3], q[2]] });
            }
        }
        // Wash arches with brushes, and fuel pumps, in the service lanes.
        for i in g.lanes..total {
            for (along, wash) in [(-20.0, false), (0.0, true), (20.0, false)] {
                let c = g.lane(i, along);
                let h = g.drive.y.atan2(g.drive.x);
                let f = Frame::facing((c - shift).extend(floor), h);
                if wash {
                    for u in [-1.75, 1.75] {
                        b.bar(p.steel, &f, u - 0.1, u + 0.1, 0.0, 4.2, -0.4, 0.4, 0);
                        b.tube(
                            p.painted(rgb(0x2a62a8)),
                            f.at(u * 0.93, 0.3, 0.9),
                            f.at(u * 0.93, 3.8, 0.9),
                            0.32,
                            0.32,
                            14,
                            true,
                        );
                    }
                    b.bar(p.steel, &f, -1.85, 1.85, 4.2, 4.5, -0.4, 0.4, 0);
                } else {
                    let u = 1.95;
                    b.bar(
                        p.painted(rgb(0xe8e6df)),
                        &f,
                        u,
                        u + 0.45,
                        0.1,
                        1.9,
                        -0.35,
                        0.35,
                        0,
                    );
                    b.bar(
                        p.painted(rgb(0xc4283a)),
                        &f,
                        u,
                        u + 0.45,
                        1.9,
                        2.1,
                        -0.36,
                        0.36,
                        0,
                    );
                    b.bar(
                        Surface::Sidewalk,
                        &f,
                        u - 0.1,
                        u + 0.55,
                        0.0,
                        0.12,
                        -0.9,
                        0.9,
                        skip::BOTTOM,
                    );
                }
            }
        }
    }
    sign(site, g, world, shift, floor);
    // One light stands for two of the fixtures which `shell` hangs.
    let along = |q: Vec2| (q - g.first).dot(g.drive);
    let start = world.iter().map(|q| along(*q)).fold(f32::MAX, f32::min);
    for row in -20..40i32 {
        for bay in 1..20i32 {
            let q = g.first + g.step * (row * 3 + 1) as f32 + g.drive * (start + 13.0 * bay as f32);
            if (row + bay) % 2 == 0 && contains(world, q) {
                let at = q.extend(ground + g.height - 1.4);
                site.out.always.push(
                    Light::point(at.as_dvec3(), kelvin(4000.0), 5000.0, 28.0)
                        .in_hall(g.height - 1.4),
                );
            }
        }
    }
}

/// Name on the longest wall without doors.
fn sign(site: &mut Site, g: &Garage, world: &[Vec2], shift: Vec2, floor: f32) {
    let ring = outline(world, shift);
    let across = g.step.normalize();
    let n = ring.len();
    let Some((a, e)) = (0..n)
        .map(|i| (ring[i], ring[(i + 1) % n]))
        .filter(|(a, e)| (*e - *a).normalize_or_zero().dot(across).abs() < 0.6)
        .max_by(|x, y| x.0.distance(x.1).total_cmp(&y.0.distance(y.1)))
    else {
        return;
    };
    let len = a.distance(e);
    let p = &site.lib.palette;
    let f = Frame::wall(a.extend(floor), e.extend(floor)).moved(len / 2.0, g.height - 2.6, 0.02);
    let t = Text::new(Font::Sans, 0.7, rgb(0x7b2f2a)).align(Align::Center);
    let max = (len * 0.6).min(12.0);
    for b in [&mut site.near, &mut site.far] {
        p.logo(b, &f.moved(0.0, 1.2, 0.0), Logo::OlderRed, 0.9);
        p.label_within(b, &f, g.title, &t, max);
    }
}
