//! Bus hall of the airport's transit center, below other buildings.

use std::ops::Range;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, RoadClass, Tile};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;
use rtd_world::surface::halls::AIRPORT;

use super::shell::{Shell, outline, shell};
use crate::kit::{Color, Frame, Skin, WHITE, bounding_box, contains, rgb, skip};
use crate::palette::{Align, Font, Logo, Text};
use crate::props::Site;
use crate::streets::Streets;

struct Hall {
    outline: &'static [[f32; 2]],
    title: &'static str,
    /// Way that buses take through the hall.
    lane: &'static [[f32; 2]],
    axis: Vec2,
    bays: [f32; 2],
    /// Highest floor to the underside of the roof.
    height: f32,
    wall: Surface,
    tint: Color,
    trim: Color,
    round: bool,
    /// Strips paved between two corners each, where no street reaches.
    walks: &'static [[[f32; 2]; 2]],
}

const ROOF: f32 = 0.9;
/// Least room between a lane's middle and a column.
const COLUMN: f32 = 4.6;

const HALL: Hall = Hall {
    outline: AIRPORT,
    title: "AIRPORT TRANSIT CENTER",
    lane: &[
        [27780.0, 10629.0],
        [27846.0, 10628.0],
        [27991.0, 10626.5],
        [28040.0, 10626.5],
    ],
    axis: Vec2::X,
    bays: [12.0, 9.0],
    height: 4.8,
    wall: Surface::ConcreteWall,
    tint: rgb(0xf2f1ec),
    trim: rgb(0x8d9194),
    round: true,
    walks: &[[[27846.0, 10610.0], [27991.0, 10622.6]]],
};

fn floor(tile: &Tile, h: &Hall) -> f32 {
    let high = h
        .outline
        .iter()
        .map(|p| crate::buildings::terrain(tile, Vec2::from(*p)))
        .fold(f32::MIN, f32::max);
    high + 0.15
}

/// Where buses drive in a hall.
struct Lanes<'a> {
    h: &'a Hall,
    streets: &'a Streets,
    /// Elevation of the hall's floor.
    floor: f32,
}

impl Lanes<'_> {
    /// Whether a lane passes within `reach` of `q`.
    fn near(&self, q: Vec2, reach: f32) -> bool {
        let mut path = self.h.lane.windows(2);
        let drawn = path.any(|w| {
            let [a, e] = [w[0], w[1]].map(Vec2::from);
            crate::kit::segment(q, a, e).0 < reach
        });
        drawn
            || self
                .streets
                .nearest(q, 10.0, |c| c == RoadClass::Busway)
                .is_some_and(|s| s.curb() < 0.6 && (s.z - self.floor).abs() < 3.0)
    }

    /// Openings in the wall which starts at `a`, and runs along `d` for `len`
    /// meters.
    fn cuts(&self, a: Vec2, d: Vec2, len: f32) -> Vec<Range<f32>> {
        // Buses turn into the airport's hall.
        let portal = if self.h.round { 5.2 } else { 3.9 };
        let mut out: Vec<Range<f32>> = Vec::new();
        let mut u = 0.6;
        while u < len - 0.6 {
            let e = (u + 0.4).min(len - 0.6);
            if self.near(a + d * (u + e) / 2.0, portal) {
                match out.last_mut().filter(|r| (r.end - u).abs() < 0.01) {
                    Some(r) => r.end = e,
                    None => out.push(u..e),
                }
            }
            u = e;
        }
        out.retain(|r| r.end - r.start > 3.0);
        out
    }
}

impl Hall {
    fn shell<'a>(&self, ring: &'a [Vec2], floor: f32, lane: &'a dyn Fn(Vec2) -> bool) -> Shell<'a> {
        Shell {
            ring,
            floor,
            roof: [floor + self.height, floor + self.height + ROOF],
            wall: Skin::new(self.wall.into(), self.tint),
            axis: self.axis,
            bays: self.bays,
            round: self.round,
            post: ring[0],
            sky: 120,
            lane,
        }
    }
}

/// Walls and columns of the hall, in the tile of its middle.
pub(super) fn solids(tile: &Tile, streets: &Streets) -> Vec<Obstacle> {
    let h = &HALL;
    let world: Vec<Vec2> = h.outline.iter().map(|p| Vec2::from(*p)).collect();
    let (center, _, _) = bounding_box(&world);
    if TileId::containing(center.as_dvec2()) != tile.id {
        return Vec::new();
    }
    let mut out = Vec::new();
    let floor = floor(tile, h);
    let ring = outline(&world, Vec2::ZERO);
    let lanes = Lanes { h, streets, floor };
    let lane = |q| lanes.near(q, COLUMN);
    let body = h.shell(&ring, floor, &lane);
    let z = [floor, floor + h.height];
    for (i, &a) in ring.iter().enumerate() {
        let e = ring[(i + 1) % ring.len()];
        let len = a.distance(e);
        if len < 0.2 {
            continue;
        }
        let d = (e - a) / len;
        let mut u = 0.0;
        for hole in lanes.cuts(a, d, len).into_iter().chain([len..len]) {
            if hole.start > u {
                out.push(super::solid(a + d * u, a + d * hole.start, 0.0, z));
            }
            u = hole.end;
        }
    }
    for q in body.columns().into_iter().flat_map(|c| c.1) {
        out.push(super::solid(q, q, body.half(), z));
    }
    out
}

/// Whether a building is an unnamed box on the roof of the airport's hall.
fn on_airport(b: &Building) -> bool {
    let ring = crate::kit::ring(&b.footprint.outer);
    let c = crate::kit::centroid(&ring);
    let hall = HALL.outline;
    b.name.is_none() && c.distance(hall[0].into()) < 400.0 && contains(&crate::kit::ring(hall), c)
}

/// The part of a building above a hall, when one is below.
pub(crate) fn above(b: &Building) -> Option<Building> {
    if !on_airport(b) {
        return None;
    }
    let deck = HALL.height + ROOF;
    let mut b = b.clone();
    b.base += deck;
    b.height = (b.height - deck).max(3.0);
    Some(b)
}

/// Whether a building stands on a hall's roof instead of the ground.
pub(crate) fn raised(b: &Building) -> bool {
    on_airport(b)
}

pub(super) fn build(site: &mut Site) {
    let world: Vec<Vec2> = HALL.outline.iter().map(|p| Vec2::from(*p)).collect();
    let (center, _, _) = bounding_box(&world);
    if TileId::containing(center.as_dvec2()) == site.input.tile.id {
        hall(site, &HALL, &world);
    }
}

fn hall(site: &mut Site, h: &Hall, world: &[Vec2]) {
    let shift = site.origin.truncate().as_vec2();
    let world_floor = floor(site.input.tile, h);
    let base = world_floor - site.origin.z as f32;
    let ring = outline(world, shift);
    let p = &site.lib.palette;
    let k = Skin::new(h.wall.into(), h.tint);
    let trim = p.painted(h.trim);
    let stone = Skin::new(Surface::Stone.into(), rgb(0xf0d4a8));
    let oz = site.origin.z as f32;
    let lanes = Lanes {
        h,
        streets: site.streets,
        floor: world_floor,
    };
    let lane = |q: Vec2| lanes.near(q + shift, COLUMN);
    let body = h.shell(&ring, base, &lane);
    let cuts = |a: Vec2, d: Vec2, len: f32| lanes.cuts(a + shift, d, len);
    // The walks follow the slope of the lane beside them.
    let mut walks: Vec<[Vec3; 2]> = Vec::new();
    for [lo, hi] in h.walks {
        let count = ((hi[0] - lo[0]) / 6.0).ceil();
        for i in 0..=count as i32 {
            let x = lo[0] + (hi[0] - lo[0]) * i as f32 / count;
            let curb = Vec2::new(x, hi[1]);
            let z = site.ground(curb + Vec2::Y * 1.5, base + oz) - oz + 0.15;
            walks.push([lo[1], hi[1]].map(|y| (Vec2::new(x, y) - shift).extend(z)));
        }
    }
    let n = ring.len();
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        shell(b, p, &body, 4.3, &cuts, fine);
        for w in walks.windows(2).filter(|w| w[0][0].x < w[1][0].x) {
            let [[a, d], [e, g]] = [w[0], w[1]];
            b.quad(Surface::Sidewalk, [a, e, g, d]);
            let down = Vec3::Z * 0.4;
            b.quad(Surface::ConcreteWall, [g - down, d - down, d, g]);
        }
        for i in 0..n {
            let (a, e) = (ring[i], ring[(i + 1) % n]);
            let len = a.distance(e);
            let f = Frame::wall(a.extend(base), e.extend(base));
            // Curb of the first deck, with a stone band and a railing.
            let top = h.height + ROOF;
            b.bar(k, &f, 0.0, len, top, top + 1.0, -0.3, 0.0, 0);
            b.bar(stone, &f, 0.0, len, top - 0.35, top, 0.0, 0.08, skip::CAPS);
            let holes = cuts(a, (e - a) / len, len);
            for r in &holes {
                // Portal.
                for u in [r.start - 0.2, r.end] {
                    b.bar(trim, &f, u, u + 0.2, 0.0, 4.5, -0.35, 0.12, 0);
                }
                b.bar(trim, &f, r.start, r.end, 4.3, 4.5, -0.35, 0.12, 0);
                let mid = (r.start + r.end) / 2.0;
                let t = Text::new(Font::Sans, 0.34, WHITE).align(Align::Center);
                let s = f.moved(mid, 4.72, 0.05);
                b.bar(
                    p.painted(rgb(0x23272a)),
                    &s,
                    -3.4,
                    3.4,
                    -0.12,
                    0.42,
                    -0.05,
                    0.0,
                    0,
                );
                p.label_within(b, &s.moved(0.0, 0.02, 0.01), h.title, &t, 6.4);
                p.logo(b, &f.moved(mid, 5.75, 0.02), Logo::OlderRed, 0.8);
                if !fine {
                    continue;
                }
                for u in [r.start - 0.5, r.end + 0.5] {
                    let yellow = p.painted(rgb(0xe2b22c));
                    b.tube(
                        yellow,
                        f.at(u, -0.4, 0.6),
                        f.at(u, 1.05, 0.6),
                        0.09,
                        0.09,
                        10,
                        true,
                    );
                }
            }
            // Shopfront glass between brick piers, where no bus passes.
            let bays = (len / 5.4).floor() as usize;
            for i in 0..bays {
                let w = len / bays as f32;
                let (u0, u1) = (w * i as f32 + 0.7, w * (i as f32 + 1.0) - 0.7);
                if holes.iter().any(|r| r.start < u1 + 0.5 && r.end > u0 - 0.5) {
                    continue;
                }
                b.rect(p.void, &f, u0, u1, 0.5, 3.4, 0.012);
                b.rect(p.clear, &f, u0, u1, 0.5, 3.4, 0.03);
                b.bar(stone, &f, u0, u1, 0.3, 0.5, 0.0, 0.1, 0);
                b.bar(stone, &f, u0, u1, 3.4, 3.65, 0.0, 0.08, 0);
                if fine {
                    for j in 0..=3 {
                        let u = u0 + (u1 - u0) * j as f32 / 3.0;
                        b.bar(
                            trim,
                            &f,
                            u - 0.035,
                            u + 0.035,
                            0.5,
                            3.4,
                            0.0,
                            0.07,
                            skip::CAPS,
                        );
                    }
                    b.bar(trim, &f, u0, u1, 2.5, 2.57, 0.0, 0.07, 0);
                }
            }
        }
    }
    let (center, _, half) = bounding_box(world);
    let across = h.axis.perp();
    let n = (half.x / 12.0) as i32;
    // Piers of the bridges above stand along the middle of the airport's hall.
    for i in -n..=n {
        for row in [-0.45, 0.45] {
            let q = center + h.axis * (i as f32 * 12.0) + across * (row * half.y);
            if contains(world, q) {
                let at = q
                    .extend(base + h.height - 0.6)
                    .as_dvec3()
                    .with_z(site.origin.z + (base + h.height - 0.6) as f64);
                site.out
                    .always
                    .push(Light::point(at, kelvin(3800.0), 1950.0, 16.0).in_hall(h.height - 0.6));
            }
        }
    }
}
