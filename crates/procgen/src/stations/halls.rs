//! Bus halls below other buildings: Downtown Boulder, Boulder Junction, and
//! the airport's transit center.

use std::ops::Range;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, BuildingKind, RoadClass};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::surface::halls::{AIRPORT, DOWNTOWN_BOULDER};

use super::shell::{Shell, outline, shell};
use crate::clocks::{Shape, Style};
use crate::kit::{Color, Frame, Skin, WHITE, bounding_box, contains, rgb, skip};
use crate::palette::{Align, Font, Lamp, Logo, Text};
use crate::props::Site;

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
    /// Wall behind the curb where riders wait, with glass toward the lobby.
    lobby: Option<[[f32; 2]; 2]>,
    round: bool,
    /// Place of a clock with red digits, and the direction it faces.
    clock: Option<([f32; 2], f32)>,
    /// Strips paved between two corners each, where no street reaches.
    walks: &'static [[[f32; 2]; 2]],
    /// Below the street, with the lane in a tunnel.
    sunk: bool,
}

const ROOF: f32 = 0.9;

/// Elevation of the street above the hall at Boulder Junction.
const BOULDER_JUNCTION_STREET: f32 = 1605.5;

const AIRPORT_HALL: &Hall = &HALLS[2];
const HALLS: [Hall; 3] = [
    Hall {
        outline: DOWNTOWN_BOULDER,
        above: &[("Downtown Boulder Station", BuildingKind::Parking, 10.4)],
        title: "DOWNTOWN BOULDER STATION",
        lane: &[
            [-23614.9, 29438.6],
            [-23611.5, 29424.5],
            [-23606.8, 29410.4],
            [-23589.1, 29352.2],
            [-23586.0, 29332.0],
        ],
        axis: Vec2::new(0.2467, -0.9691),
        bays: [9.0, 9.4],
        height: 4.7,
        wall: Surface::BrickRed,
        tint: rgb(0xfff0e6),
        trim: rgb(0x3f8f8c),
        lobby: Some([[-23621.3, 29409.5], [-23607.6, 29355.6]]),
        round: false,
        clock: None,
        walks: &[],
        sunk: false,
    },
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
            [-21456.2, 30210.2],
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
            [-21465.6, 30214.1],
            [-21453.6, 30217.1],
            [-21438.4, 30224.3],
            [-21417.0, 30222.0],
            [-21411.0, 30205.3],
            [-21409.2, 30195.6],
            [-21411.9, 30177.0],
            [-21421.2, 30172.5],
            [-21439.7, 30171.1],
            [-21442.9, 30188.4],
            [-21446.0, 30204.5],
            [-21453.0, 30213.0],
            [-21465.6, 30214.1],
        ],
        axis: Vec2::Y,
        bays: [9.0, 9.0],
        height: 4.3,
        wall: Surface::ConcreteBlock,
        tint: rgb(0xd9c7a6),
        trim: rgb(0xb3302c),
        lobby: None,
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
        lobby: None,
        round: true,
        clock: None,
        walks: &[[[27846.0, 10610.0], [27991.0, 10622.6]]],
        sunk: false,
    },
];

fn floor(site: &Site, h: &Hall) -> f32 {
    if h.sunk {
        let sum: f32 = h.lane.iter().map(|p| lane(site, h, Vec2::from(*p))).sum();
        return sum / h.lane.len() as f32;
    }
    let high = h
        .outline
        .iter()
        .map(|p| crate::buildings::terrain(site.input.tile, Vec2::from(*p)))
        .fold(f32::MIN, f32::max);
    high + 0.15
}

/// Elevation of a sunken hall's lane.
fn lane(site: &Site, h: &Hall, p: Vec2) -> f32 {
    let street = crate::buildings::terrain(site.input.tile, Vec2::from(h.outline[0]));
    site.ground(p, street - 6.0)
}

/// Whether the hall takes the place of the tunnel's walls at `p`.
pub(super) fn opens(p: Vec2) -> bool {
    HALLS.iter().filter(|h| h.sunk).any(|h| {
        let near = (p - Vec2::from(h.outline[0])).length() < 200.0;
        near && contains(
            &h.outline.iter().map(|q| Vec2::from(*q)).collect::<Vec<_>>(),
            p,
        )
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
        out.height = *height;
        if h.sunk {
            out.height += deck;
        } else {
            out.base += deck;
        }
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
    on_airport(b)
        || over_ramp(b).is_some()
        || b.name.as_deref().is_some_and(|name| {
            let mut street = HALLS.iter().filter(|h| !h.sunk);
            street.any(|h| h.above.iter().any(|a| a.0 == name))
        })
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
    let base = floor(site, h) - site.origin.z as f32;
    let ring = outline(world, shift);
    let p = &site.lib.palette;
    let k = Skin::new(h.wall.into(), h.tint);
    let trim = p.painted(h.trim);
    let stone = Skin::new(Surface::Stone.into(), rgb(0xf0d4a8));
    let (streets, oz) = (site.streets, site.origin.z as f32);
    let bus = |q: Vec2, reach: f32| {
        let mut path = h.lane.windows(2);
        let drawn = path.any(|w| {
            let [a, e] = [w[0], w[1]].map(|p| Vec2::from(p) - shift);
            crate::kit::segment(q, a, e).0 < reach
        });
        let level = |z: f32| (z - oz - base).abs() < 3.0;
        drawn
            || streets
                .nearest(q + shift, 10.0, |c| c == RoadClass::Busway)
                .is_some_and(|s| s.curb() < 0.6 && level(s.z))
    };
    let body = Shell {
        ring: &ring,
        floor: base,
        roof: [base + h.height, base + h.height + ROOF],
        wall: k,
        axis: h.axis,
        bays: h.bays,
        round: h.round,
        post: ring[0],
        lane: &|q| bus(q, 4.6),
    };
    // Buses turn into the airport's hall.
    let portal = if h.round { 5.2 } else { 3.9 };
    let cuts = |a: Vec2, d: Vec2, len: f32| {
        let mut out: Vec<Range<f32>> = Vec::new();
        let mut u = 0.6;
        while u < len - 0.6 {
            let e = (u + 0.4).min(len - 0.6);
            if bus(a + d * (u + e) / 2.0, portal) {
                match out.last_mut().filter(|r| (r.end - u).abs() < 0.01) {
                    Some(r) => r.end = e,
                    None => out.push(u..e),
                }
            }
            u = e;
        }
        out.retain(|r| r.end - r.start > 3.0);
        out
    };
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
                p.logo(b, &f.moved(mid, 5.75, 0.02), Logo::Red, 0.8);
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
        if let Some([a, e]) = h.lobby {
            let [a, e] = [a, e].map(|q| Vec2::from(q) - shift);
            // Seen from the bus lane, on the left of the line.
            let f = Frame::wall(a.extend(base), e.extend(base));
            let len = a.distance(e);
            b.bar(k, &f, 0.0, len, -0.6, 0.5, -0.2, 0.0, 0);
            b.bar(k, &f, 0.0, len, 3.1, h.height, -0.2, 0.0, 0);
            b.rect(p.clear, &f, 0.0, len, 0.5, 3.1, -0.05);
            let m = (len / 1.8).round() as usize;
            for i in 0..=m {
                let u = len * i as f32 / m as f32;
                b.bar(trim, &f, u - 0.04, u + 0.04, 0.5, 3.1, -0.12, 0.02, 0);
            }
            // The lobby's back wall and floor.
            b.rect(p.painted(rgb(0xe6dcc8)), &f, 0.0, len, -0.1, h.height, -7.0);
            let tile = Skin::new(Surface::Pavers.into(), rgb(0x6a4a3c));
            b.rect(tile, &f.shelf(0.0, 0.0, -7.0), 0.0, len, -7.0, 0.0, 0.0);
            if fine {
                let s = crate::facades::shelf_down(&f, 0.0, h.height - 0.02);
                for i in 0..(len / 4.0) as usize {
                    let u = 2.0 + 4.0 * i as f32;
                    b.rect(p.lamp(Lamp::Ceiling), &s, u, u + 0.3, -3.2, -2.9, 0.0);
                }
            }
        }
        if fine {
            clock(site, h, &ring, base);
            if let Some((at, heading)) = h.clock {
                let at = (Vec2::from(at) - shift).extend(base + 3.0);
                super::red_clock(site, &Frame::facing(at, heading));
            }
        }
    }
    let (center, _, half) = bounding_box(world);
    let across = h.axis.perp();
    for i in -2..=2 {
        for j in -1..=1 {
            let q =
                center + h.axis * (i as f32 * half.x * 0.4) + across * (j as f32 * half.y * 0.6);
            if contains(world, q) {
                let at = q
                    .extend(base + h.height - 0.6)
                    .as_dvec3()
                    .with_z(site.origin.z + (base + h.height - 0.6) as f64);
                site.out
                    .always
                    .push(Light::point(at, kelvin(3800.0), 700.0, 16.0));
            }
        }
    }
}

/// Tiled walk on both sides of a sunken hall's lane, a curb above the lane.
fn walk(site: &mut Site, h: &Hall, ring: &[Vec2]) {
    const CURB: f32 = 3.6;
    const STEP: f32 = 1.5;
    let o = site.origin;
    let path: Vec<(Vec2, f32)> = h
        .lane
        .iter()
        .map(|p| {
            let p = Vec2::from(*p);
            (p - o.truncate().as_vec2(), lane(site, h, p) - o.z as f32)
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
    let tile = Skin::new(Surface::Pavers.into(), rgb(0x8a7466));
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
                (tile, 0.13)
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

/// Clock over the corner by the first bus lane.
fn clock(site: &mut Site, h: &Hall, ring: &[Vec2], base: f32) {
    if h.lobby.is_none() {
        return;
    }
    let p = &site.lib.palette;
    let n = ring.len();
    let Some((a, e)) = (0..n).map(|i| (ring[i], ring[(i + 1) % n])).max_by(|x, y| {
        let north = |s: &(Vec2, Vec2)| (s.0 + s.1).y;
        north(x).total_cmp(&north(y))
    }) else {
        return;
    };
    let len = a.distance(e);
    let f = Frame::wall(a.extend(base), e.extend(base)).moved(len - 4.0, 8.6, 0.0);
    let b = &mut site.near;
    let back = f.at(0.0, 0.0, 0.0);
    b.tube(
        p.painted(rgb(0x2c6f6c)),
        back,
        back + f.n * 0.25,
        1.05,
        1.05,
        32,
        true,
    );
    b.tube(
        p.painted(rgb(0xf4f1e6)),
        back,
        back + f.n * 0.27,
        0.92,
        0.92,
        32,
        true,
    );
    let ink = p.painted(rgb(0x1c1c1c));
    for i in 0..12 {
        let (s, c) = (i as f32 * std::f32::consts::TAU / 12.0).sin_cos();
        let q = f.moved(s * 0.8, c * 0.8, 0.28);
        b.rect(ink, &q, -0.03, 0.03, -0.03, 0.03, 0.0);
    }
    let hands = Style::Hands {
        reach: 0.72,
        shape: Shape::Bar,
        skin: ink,
    };
    site.clock(vec![f.moved(0.0, 0.0, 0.285)], hands);
}
