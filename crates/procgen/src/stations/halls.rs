//! Bus halls below other buildings: Boulder Junction, and the airport's
//! transit center.

use std::ops::Range;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, BuildingKind, RoadClass, Tile};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;
use rtd_world::surface::TileSurface;
use rtd_world::surface::halls::AIRPORT;

use super::shell::{Shell, outline, shell};
use crate::kit::{Color, Frame, Skin, WHITE, bounding_box, contains, rgb, skip};
use crate::palette::{Align, Font, Logo, Text};
use crate::props::Site;
use crate::streets::Streets;

struct Hall {
    outline: &'static [[f32; 2]],
    /// Buildings in the tiles that stand on the hall, with the height that
    /// they rise above its roof, and their use.
    above: &'static [(&'static str, BuildingKind, f32)],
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
    /// Place of a clock with red digits, and the direction it faces.
    clock: Option<([f32; 2], f32)>,
    /// Strips paved between two corners each, where no street reaches.
    walks: &'static [[[f32; 2]; 2]],
    /// Below the street, with the lane in a tunnel.
    sunk: bool,
}

const ROOF: f32 = 0.9;
/// Least room between a lane's middle and a column.
const COLUMN: f32 = 4.6;

/// Elevation of the street above the hall at Boulder Junction.
const BOULDER_JUNCTION_STREET: f32 = 1605.5;

/// Room for a coach to turn between Boulder Junction's hall and the ramps.
const MOUTH: [[f32; 2]; 5] = [
    [-21464.6, 30207.6],
    [-21456.2, 30202.7],
    [-21449.0, 30210.2],
    [-21456.2, 30225.2],
    [-21464.6, 30220.7],
];

const AIRPORT_HALL: &Hall = &HALLS[1];
const HALLS: [Hall; 2] = [
    Hall {
        outline: &[
            [-21456.1, 30149.0],
            [-21417.0, 30149.0],
            [-21417.0, 30159.4],
            [-21397.7, 30159.3],
            [-21397.7, 30165.5],
            [-21401.2, 30165.5],
            [-21401.2, 30200.3],
            [-21402.1, 30207.3],
            [-21402.8, 30237.8],
            [-21414.6, 30237.8],
            [-21414.5, 30227.2],
            [-21440.2, 30227.1],
            [-21440.2, 30216.8],
            [-21437.6, 30216.8],
            [-21437.4, 30210.2],
            [-21449.0, 30210.2],
            [-21456.2, 30202.7],
        ],
        above: &[
            (
                "Boulder Junction at Depot Square Station",
                BuildingKind::Parking,
                9.0,
            ),
            ("Boulder Junction", BuildingKind::Hotel, 10.0),
            ("Depot Square Apartments", BuildingKind::Apartments, 10.0),
        ],
        title: "BOULDER JUNCTION AT DEPOT SQUARE",
        lane: &[
            [-21460.0, 30218.6],
            [-21454.1, 30220.9],
            [-21445.4, 30228.2],
            [-21441.2, 30230.3],
            [-21436.3, 30230.9],
            [-21425.7, 30230.4],
            [-21417.8, 30231.6],
            [-21411.9, 30230.0],
            [-21408.2, 30225.9],
            [-21407.2, 30218.9],
            [-21405.6, 30207.5],
            [-21404.8, 30200.0],
            [-21404.8, 30194.3],
            [-21407.8, 30173.5],
            [-21409.4, 30169.7],
            [-21414.7, 30165.3],
            [-21421.4, 30164.7],
            [-21430.1, 30164.4],
            [-21438.7, 30162.8],
            [-21446.0, 30163.6],
            [-21449.6, 30168.4],
            [-21450.5, 30176.2],
            [-21451.0, 30190.5],
            [-21449.8, 30199.2],
            [-21451.0, 30203.8],
            [-21453.9, 30207.4],
            [-21457.6, 30209.6],
            [-21466.3, 30212.0],
        ],
        axis: Vec2::Y,
        bays: [9.0, 9.0],
        height: 4.3,
        wall: Surface::ConcreteBlock,
        tint: rgb(0xd9c7a6),
        trim: rgb(0xb3302c),
        round: false,
        clock: Some(([-21437.35, 30213.5], 0.0)),
        walks: &[],
        sunk: true,
    },
    Hall {
        outline: AIRPORT,
        above: &[],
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
        clock: None,
        walks: &[[[27846.0, 10610.0], [27991.0, 10622.6]]],
        sunk: false,
    },
];

fn floor(tile: &Tile, surface: &TileSurface, h: &Hall) -> f32 {
    if h.sunk {
        let height = |p: &[f32; 2]| lane(tile, surface, h, Vec2::from(*p));
        let sum: f32 = h.lane.iter().map(height).sum();
        return sum / h.lane.len() as f32;
    }
    let high = h
        .outline
        .iter()
        .map(|p| crate::buildings::terrain(tile, Vec2::from(*p)))
        .fold(f32::MIN, f32::max);
    high + 0.15
}

/// Elevation of a sunken hall's lane.
fn lane(tile: &Tile, surface: &TileSurface, h: &Hall, p: Vec2) -> f32 {
    let street = crate::buildings::terrain(tile, Vec2::from(h.outline[0]));
    crate::props::ground(surface, p, street - 6.0)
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
        let portal = if self.h.round { 5.2 } else { 3.0 };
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
            sky: if self.sunk { 40 } else { 120 },
            lane,
        }
    }
}

/// Walls and columns of the halls in a tile.
pub(super) fn solids(tile: &Tile, surface: &TileSurface, streets: &Streets) -> Vec<Obstacle> {
    let mut out = Vec::new();
    for h in &HALLS {
        let world: Vec<Vec2> = h.outline.iter().map(|p| Vec2::from(*p)).collect();
        let (center, _, _) = bounding_box(&world);
        if TileId::containing(center.as_dvec2()) != tile.id {
            continue;
        }
        let floor = floor(tile, surface, h);
        let ring = outline(&world, Vec2::ZERO);
        let lanes = Lanes { h, streets, floor };
        let lane = |q| lanes.near(q, COLUMN);
        let body = h.shell(&ring, floor, &lane);
        // Sunken lanes slope below the floor's mean height.
        let z = [floor - 3.0, floor + h.height];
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
    }
    out
}

/// Whether the hall takes the place of the tunnel's walls at `p`.
pub(super) fn opens(p: Vec2) -> bool {
    HALLS.iter().filter(|h| h.sunk).any(|h| {
        let near = (p - Vec2::from(h.outline[0])).length() < 200.0;
        let holds = |ring: &[[f32; 2]]| {
            contains(&ring.iter().map(|q| Vec2::from(*q)).collect::<Vec<_>>(), p)
        };
        near && (holds(h.outline) || holds(&MOUTH))
    })
}

/// Whether a building is an unnamed box on the roof of the airport's hall.
fn on_airport(b: &Building) -> bool {
    let ring = crate::kit::ring(&b.footprint.outer);
    let c = crate::kit::centroid(&ring);
    let hall = AIRPORT_HALL.outline;
    b.name.is_none() && c.distance(hall[0].into()) < 400.0 && contains(&crate::kit::ring(hall), c)
}

/// The part of a building above a hall, when one is below.
pub(crate) fn above(b: &Building) -> Option<Building> {
    if on_airport(b) {
        let deck = AIRPORT_HALL.height + ROOF;
        let mut b = b.clone();
        b.base += deck;
        b.height = (b.height - deck).max(3.0);
        return Some(b);
    }
    let listed = b.name.as_deref().and_then(|name| {
        HALLS
            .iter()
            .find_map(|h| Some((h, h.above.iter().find(|a| a.0 == name)?)))
    });
    let up = over_ramp(b);
    let mut out = b.clone();
    if let Some((h, (_, kind, height))) = listed {
        let deck = h.height + ROOF + 1.0;
        out.height = *height + deck;
        out.kind = *kind;
        out.levels = (out.height / 3.1).round() as u8;
    } else if up.is_none() {
        return None;
    }
    let up = up.unwrap_or(0.0);
    out.base += up;
    out.height = (out.height - up).max(3.0);
    Some(out)
}

/// Meters from the base of a building to the street, when buses pass below on
/// the way into a sunken hall.
fn over_ramp(b: &Building) -> Option<f32> {
    let ring = crate::kit::ring(&b.footprint.outer);
    let h = HALLS.iter().find(|h| h.sunk)?;
    if b.kind == BuildingKind::Parking || ring[0].distance(h.outline[0].into()) > 300.0 {
        return None;
    }
    let mut path = h.lane.windows(2).flat_map(|w| {
        let [a, e] = [w[0], w[1]].map(Vec2::from);
        (0..20).map(move |i| a.lerp(e, i as f32 / 20.0))
    });
    path.any(|p| contains(&ring, p))
        .then(|| (BOULDER_JUNCTION_STREET - b.base).max(0.0))
}

/// Whether a building stands on a hall's roof instead of the ground.
pub(crate) fn raised(b: &Building) -> bool {
    on_airport(b) || over_ramp(b).is_some()
}

pub(super) fn build(site: &mut Site) {
    for h in &HALLS {
        let world: Vec<Vec2> = h.outline.iter().map(|p| Vec2::from(*p)).collect();
        let (center, _, _) = bounding_box(&world);
        if TileId::containing(center.as_dvec2()) == site.input.tile.id {
            hall(site, h, &world);
        }
    }
}

fn hall(site: &mut Site, h: &Hall, world: &[Vec2]) {
    let shift = site.origin.truncate().as_vec2();
    let world_floor = floor(site.input.tile, site.input.surface, h);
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
    if h.sunk {
        walk(site, h, &ring);
    }
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        shell(b, p, &body, 4.3, &cuts, fine);
        if h.sunk {
            continue;
        }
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
        if let Some((at, heading)) = h.clock.filter(|_| fine) {
            let at = (Vec2::from(at) - shift).extend(base + 3.0);
            super::red_clock(site, &Frame::facing(at, heading));
        }
    }
    let (center, _, half) = bounding_box(world);
    let across = h.axis.perp();
    let n = (half.x / 12.0) as i32;
    // Piers of the bridges above stand along the middle of the airport's hall.
    let (rows, power): (&[f32], f32) = if h.sunk {
        (&[-0.6, 0.0, 0.6], 1300.0)
    } else {
        (&[-0.45, 0.45], 1950.0)
    };
    for i in -n..=n {
        for row in rows {
            let q = center + h.axis * (i as f32 * 12.0) + across * (row * half.y);
            if contains(world, q) {
                let at = q
                    .extend(base + h.height - 0.6)
                    .as_dvec3()
                    .with_z(site.origin.z + (base + h.height - 0.6) as f64);
                site.out
                    .always
                    .push(Light::point(at, kelvin(3800.0), power, 16.0).in_hall(h.height - 0.6));
            }
        }
    }
}

/// Tiled walk on both sides of a sunken hall's lane, a curb above the lane.
fn walk(site: &mut Site, h: &Hall, ring: &[Vec2]) {
    const CURB: f32 = 3.6;
    const STEP: f32 = 1.5;
    let o = site.origin;
    let (tile, surface) = (site.input.tile, site.input.surface);
    let path: Vec<(Vec2, f32)> = h
        .lane
        .iter()
        .map(|p| {
            let p = Vec2::from(*p);
            (
                p - o.truncate().as_vec2(),
                lane(tile, surface, h, p) - o.z as f32,
            )
        })
        .collect();
    let height = |q: Vec2| {
        path.windows(2)
            .map(|w| {
                let (d, t) = crate::kit::segment(q, w[0].0, w[1].0);
                (d, w[0].1 + (w[1].1 - w[0].1) * t)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or_default()
    };
    let pavers = Skin::new(Surface::Pavers.into(), rgb(0x8a7466));
    let curb = Skin::from(Surface::Sidewalk);
    let lo = ring.iter().copied().fold(Vec2::INFINITY, Vec2::min);
    let hi = ring.iter().copied().fold(Vec2::NEG_INFINITY, Vec2::max);
    let size = ((hi - lo) / STEP).ceil();
    let b = &mut site.near;
    for j in 0..size.y as u32 {
        for i in 0..size.x as u32 {
            let at = |x: u32, y: u32| lo + Vec2::new((i + x) as f32, (j + y) as f32) * STEP;
            let q = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)];
            let z = q.map(height);
            if !contains(ring, at(0, 0) + STEP / 2.0) {
                continue;
            }
            // Concrete also fills in below the lane's edges.
            let (skin, up) = if z.iter().any(|z| z.0 < CURB) {
                (Skin::from(Surface::ConcreteWall), -0.4)
            } else {
                (pavers, 0.13)
            };
            b.quad(skin, [0, 1, 2, 3].map(|k| q[k].extend(z[k].1 + up)));
        }
    }
    // The curb follows the lane, and covers the grid's steps.
    for w in path.windows(2) {
        let ((a, za), (e, ze)) = (w[0], w[1]);
        let n = (a.distance(e) / 2.0).ceil() as u32;
        let left = (e - a).normalize_or_zero().perp();
        for side in [-1.0, 1.0] {
            for k in 0..n {
                let at = |k: u32, d: f32, up: f32| {
                    let t = k as f32 / n as f32;
                    (a.lerp(e, t) + left * d * side).extend(za + (ze - za) * t + up)
                };
                let mid = at(k, CURB + 0.2, 0.0).lerp(at(k + 1, CURB + 0.2, 0.0), 0.5);
                if !contains(ring, mid.truncate()) || height(mid.truncate()).0 < CURB {
                    continue;
                }
                let top = [
                    at(k, CURB, 0.15),
                    at(k + 1, CURB, 0.15),
                    at(k + 1, CURB + 2.2, 0.15),
                    at(k, CURB + 2.2, 0.15),
                ];
                let face = [
                    at(k, CURB, -0.05),
                    at(k + 1, CURB, -0.05),
                    at(k + 1, CURB, 0.15),
                    at(k, CURB, 0.15),
                ];
                for [p0, p1, p2, p3] in [top, face] {
                    if side > 0.0 {
                        b.quad(curb, [p0, p1, p2, p3]);
                    } else {
                        b.quad(curb, [p1, p0, p3, p2]);
                    }
                }
            }
        }
    }
}
