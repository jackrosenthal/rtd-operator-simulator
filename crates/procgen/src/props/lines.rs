//! Fences, walls, guard rails, hedges, and power lines.

use glam::{Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{LaneKind, Line, LineKind, PropKind, RoadClass, Tile};
use rtd_render::Surface;
use rtd_world::Obstacle;
use rtd_world::surface::{Ground, Hit, Level, TileSurface};

use super::crossings::hang;
use super::items::{BLACK, Banner, Item, POLE_HEIGHT, WIRES, galvanized};
use super::{Site, growth};
use crate::buildings::district::{District, district, in_boulder};
use crate::kit::{Builder, Color, Frame, Rng, Skin, contains, rgb, ring, shade, skip};
use crate::stations::plaza;
use crate::streets::Streets;
use crate::trees::undergrowth::Growth;

/// Tint which makes plaster look like cast concrete.
const CAST: Color = rgb(0xdcd5c8);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Fence {
    ChainLink,
    Wood,
    Iron,
}

pub(super) fn build(s: &mut Site) {
    let tile = s.input.tile;
    for l in &tile.lines {
        let Some(path) = path(l) else { continue };
        if l.kind == LineKind::Wall && crate::stations::freeride::beds(&path) {
            continue;
        }
        if l.kind == LineKind::PowerLine {
            power_line(s, &l.points);
            continue;
        }
        for path in off_streets(s.streets, s.input.surface, l.kind, &path) {
            line(s, l.kind, &path);
        }
    }
}

/// The solid lines which `build` draws.
pub(crate) fn solids(tile: &Tile, surface: &TileSurface, streets: &Streets) -> Vec<Obstacle> {
    let mut out = Vec::new();
    for l in &tile.lines {
        let Some(path) = path(l) else { continue };
        for run in off_streets(streets, surface, l.kind, &path) {
            let piece = |w: &[Vec3]| Obstacle::line(l.kind, w[0].as_dvec3(), w[1].as_dvec3());
            out.extend(run.windows(2).filter_map(piece));
        }
    }
    out
}

/// Points of a line which follow the ground, or `None` where a station's model
/// has the line.
fn path(l: &Line) -> Option<Vec<Vec3>> {
    let mut path: Vec<Vec3> = Vec::new();
    for w in l.points.windows(2) {
        let (a, b) = (Vec3::from(w[0]), Vec3::from(w[1]));
        let n = ((a.truncate().distance(b.truncate()) / 8.0).ceil() as usize).max(1);
        for i in 0..n {
            path.push(a.lerp(b, i as f32 / n as f32));
        }
    }
    path.extend(l.points.last().map(|&p| Vec3::from(p)));
    path.retain(|p| !plaza::mouth(*p));
    (path.len() > 1 && !plaza::inside(path[path.len() / 2])).then_some(path)
}

/// The parts of a line which do not block a street or a track.  The map draws
/// the fences of a viaduct over the ways below, and keeps walls which a wider
/// highway replaced.  Barriers along a city street, e.g., beside a bike lane, stay.
/// Guardrail, walls, and fences move to the edge of the pavement.
fn off_streets(
    streets: &Streets,
    surface: &TileSurface,
    kind: LineKind,
    path: &[Vec3],
) -> Vec<Vec<Vec3>> {
    let barrier = matches!(kind, LineKind::Wall | LineKind::GuardRail);
    let in_street = |p: Vec3, dir: Vec2| {
        let street = |c| c <= RoadClass::Residential || c == RoadClass::Busway;
        streets
            .nearest(p.truncate(), 20.0, street)
            .is_some_and(|h| {
                let parallel = h.dir.dot(dir).abs() > 0.8;
                let along = barrier && parallel && h.class > RoadClass::Trunk;
                let room = if parallel { -0.6 } else { 0.4 };
                h.curb() < room && (h.z - p.z).abs() < 3.0 && !along
            })
    };
    let rail = kind == LineKind::GuardRail;
    // `mountain` puts these beside the pavement.
    let moved = surface.surveyed && rail;
    let ground = |q: Vec2, z: f32| surface.at(q.as_dvec2(), z.into(), 2.5);
    // `Streets` leaves tunnels out.
    let in_tunnel = |p: Vec3| {
        ground(p.truncate(), p.z)
            .is_some_and(|h| h.level == Level::Tunnel && matches!(h.ground, Ground::Road(_)))
    };
    let blocks = |p: Vec3, dir: Vec2| {
        if moved {
            // Lines run on past the end of the tile.
            let low = surface.id.origin() + 0.1;
            let high = low + TILE_SIZE - 0.2;
            return (-4..=4).any(|k| {
                let q = p.truncate() + dir.perp() * k as f32;
                let q = q.as_dvec2().clamp(low, high).as_vec2();
                // The land below a deck may lie closer to the rail.
                [0.0_f32, 2.0]
                    .iter()
                    .any(|up| ground(q, p.z + up).is_some_and(on_pavement))
            });
        }
        // An abutment's wall reaches no higher than the deck.
        let below = |up: f32| ground(p.truncate(), p.z + up);
        if kind == LineKind::RetainingWall
            && [0.0, 1.5]
                .iter()
                .any(|up| below(*up).is_some_and(|h| h.level == Level::Bridge))
        {
            return true;
        }
        if in_tunnel(p) || !streets.tracks(p.truncate(), 1.6).is_empty() {
            return true;
        }
        // The median's barrier stands there.
        if barrier && streets.in_median(p.truncate(), crate::median::NARROW as f32) {
            return true;
        }
        !rail && in_street(p, dir)
    };
    let aside = matches!(
        kind,
        LineKind::GuardRail | LineKind::Wall | LineKind::RetainingWall | LineKind::Fence
    );
    let paths = if aside && !moved {
        roadside(surface, kind, path, in_street)
    } else {
        vec![path.to_vec()]
    };
    let mut runs = Vec::new();
    for path in &paths {
        runs.push(Vec::new());
        clear(path, blocks, &mut runs);
    }
    runs.retain(|r: &Vec<Vec3>| r.len() > 1);
    runs
}

fn on_pavement(h: Hit) -> bool {
    matches!(
        h.ground,
        Ground::Road(_) | Ground::Gutter | Ground::CurbFace
    )
}

/// Moves a line off the pavement.  Leaves out what lies too far in, except for
/// walls, e.g., beside a bike lane, and guardrail where `blocked` holds beside the
/// pavement.
fn roadside(
    surface: &TileSurface,
    kind: LineKind,
    path: &[Vec3],
    blocked: impl Fn(Vec3, Vec2) -> bool,
) -> Vec<Vec<Vec3>> {
    /// Meters along the rail between points, and from one probe to the next.
    const STEP: f32 = 4.0;
    const PROBE: f32 = 0.1;
    /// The room left beside the pavement.
    const ROOM: f32 = 0.3;
    let rail = kind == LineKind::GuardRail;
    let wall = kind == LineKind::Wall;
    // Farthest that a line moves.
    let reach = if wall { 1.2 } else { 3.0 };
    // `None` past the end of a tile or a deck.
    let paved = |q: Vec2, z: f32| {
        let h = surface.at(q.as_dvec2(), z.into(), 2.5)?;
        (h.level == Level::Base).then(|| on_pavement(h))
    };
    let mut points = Vec::new();
    for w in path.windows(2) {
        let dir = (w[1] - w[0]).truncate();
        let n = (dir.length() / STEP).ceil().max(1.0) as usize;
        points.extend((0..n).map(|i| (w[0].lerp(w[1], i as f32 / n as f32), dir)));
    }
    if let (Some(&p), Some(&(_, dir))) = (path.last(), points.last()) {
        points.push((p, dir));
    }
    let on = |p: Vec3| paved(p.truncate(), p.z) == Some(true);
    if !rail && !points.iter().any(|(p, _)| on(*p)) {
        return vec![path.to_vec()];
    }
    let mut runs = vec![Vec::new()];
    let mut side = 1.0;
    for (p, dir) in points {
        let dir = dir.normalize_or_zero();
        // A deck has parapets.  The map may give the height of the land below.
        let deck = |up: f32| {
            surface
                .at(p.truncate().as_dvec2(), (p.z + up).into(), 2.5)
                .is_some_and(|h| h.level == Level::Bridge)
        };
        let moved = if rail && (deck(0.0) || deck(2.0)) {
            None
        } else if on(p) {
            let edge = |side: f32| {
                let at = |k: i32| p.truncate() + dir.perp() * side * (k as f32 * PROBE);
                (1..=(reach / PROBE) as i32)
                    .map(|k| (k, paved(at(k), p.z)))
                    .find(|(_, paved)| *paved != Some(true))
                    .filter(|(_, paved)| paved.is_some())
                    .map(|(k, _)| k as f32 * PROBE + ROOM)
            };
            let same = runs.last().is_some_and(|r| !r.is_empty());
            let (here, there) = (edge(side), edge(-side));
            if here.is_none() || !same && there.is_some_and(|t| here.is_some_and(|h| t < h)) {
                side = -side;
            }
            edge(side)
                .map(|d| {
                    let q = p.truncate() + dir.perp() * side * d;
                    let ground = surface.at(q.as_dvec2(), p.z.into(), 2.5);
                    q.extend(ground.map_or(p.z, |h| h.z as f32))
                })
                .or(wall.then_some(p))
        } else {
            (!rail || !blocked(p, dir)).then_some(p)
        };
        match moved {
            Some(p) => runs.last_mut().unwrap().push(p),
            None => runs.push(Vec::new()),
        }
    }
    runs.retain(|r| r.len() > 1);
    runs
}

/// Adds the parts of `path` where `blocks` does not hold to `runs`.
fn clear(path: &[Vec3], blocks: impl Fn(Vec3, Vec2) -> bool, runs: &mut Vec<Vec<Vec3>>) {
    for w in path.windows(2) {
        let dir = (w[1] - w[0]).truncate();
        let n = dir.length().ceil().max(1.0) as usize;
        let at = |i: usize| w[0].lerp(w[1], i as f32 / n as f32);
        let blocked: Vec<bool> = (0..n)
            .map(|i| blocks(at(i).midpoint(at(i + 1)), dir.normalize_or_zero()))
            .collect();
        for i in 0..n {
            if blocked[i] {
                runs.push(Vec::new());
                continue;
            }
            let run = runs.last_mut().unwrap();
            if run.is_empty() {
                run.push(at(i));
            }
            if i + 1 == n || blocked[i + 1] {
                run.push(at(i + 1));
            }
        }
    }
}

pub(super) fn line(s: &mut Site, kind: LineKind, path: &[Vec3]) {
    let path: Vec<Vec3> = path
        .iter()
        .map(|p| s.local(s.stand(p.to_array())))
        .collect();
    let mid = path[path.len() / 2].truncate() + s.origin.truncate().as_vec2();
    let mut r = Rng::at(mid.x, mid.y);
    match kind {
        LineKind::Fence => {
            let kind = fence_kind(s, mid, &mut r);
            fence(s, &path, kind, &mut r);
        }
        LineKind::Wall => {
            let skin = r.pick(&[
                Skin::from(Surface::Stone),
                Skin::from(Surface::BrickRed),
                Skin::from(Surface::ConcreteWall),
            ]);
            let freeway = |c| c == RoadClass::Motorway;
            let (skin, high, thick) = if crate::stations::union::beds(mid) {
                (Surface::ConcreteWall.into(), 0.45, 0.45)
            } else if s
                .streets
                .nearest(mid, 30.0, freeway)
                .is_some_and(|h| h.curb() < 3.0)
            {
                (Skin::new(Surface::Plaster.into(), CAST), 0.92, 0.3)
            } else {
                (skin, r.range(0.8, 1.6), 0.28)
            };
            wall(s, &path, skin, high, thick);
        }
        LineKind::RetainingWall => {
            if !terrace(s, &path) {
                wall(s, &path, Surface::ConcreteWall.into(), 0.9, 0.35);
            }
        }
        LineKind::SoundWall { feet, wood } => {
            sound_wall(s, &path, f32::from(feet) * 0.3048, wood, &mut r);
        }
        LineKind::GuardRail => guard_rail(s, &path),
        LineKind::Hedge => {
            let kind = if r.chance(0.45) {
                Growth::Hedge
            } else {
                Growth::Privet
            };
            let high = r.range(0.85, 1.35);
            let skin = Skin::new(Surface::Bark.into(), kind.colors(s.lib.day)[1]);
            let whole = (skin.shaded(0.8), high * 0.9, 0.6);
            if s.fine {
                let near = std::mem::take(&mut s.near);
                wall(s, &path, whole.0, whole.1, whole.2);
                s.near = near;
                // Up close, dark twigs show between the leaves.
                let far = std::mem::take(&mut s.far);
                wall(s, &inset(&path, 0.22), skin.shaded(0.45), high * 0.8, 0.36);
                s.far = far;
                growth::hedge(s, kind, &path, high);
            } else {
                wall(s, &path, whole.0, whole.1, whole.2);
            }
        }
        _ => {}
    }
}

/// The path, `by` meters shorter at both ends.
fn inset(path: &[Vec3], by: f32) -> Vec<Vec3> {
    let mut out = path.to_vec();
    let last = path.len() - 1;
    for (end, next) in [(0, 1), (last, last - 1)] {
        let d = path[next] - path[end];
        out[end] += d * (by / d.length()).min(0.4);
    }
    out
}

fn fence_kind(s: &Site, p: Vec2, r: &mut Rng) -> Fence {
    let fast = s
        .streets
        .nearest(p, 30.0, |c| c <= RoadClass::Trunk)
        .is_some();
    if fast || !s.streets.tracks(p, 25.0).is_empty() {
        return Fence::ChainLink;
    }
    match district(p) {
        District::Prewar | District::Midcentury | District::Suburb | District::Foothills => {
            if r.chance(0.55) {
                Fence::Wood
            } else {
                Fence::ChainLink
            }
        }
        District::RiNo => Fence::ChainLink,
        _ => Fence::Iron,
    }
}

pub(super) fn fence(s: &mut Site, path: &[Vec3], kind: Fence, r: &mut Rng) {
    let pal = &s.lib.palette;
    let h = match kind {
        Fence::ChainLink => 1.8,
        Fence::Wood => 1.75,
        Fence::Iron => 1.2,
    };
    let wood = shade(rgb(0xe0d0ba), r.range(0.7, 1.0));
    for w in path.windows(2) {
        let (a, z) = (w[0], w[1]);
        let len = a.distance(z);
        if len < 0.2 {
            continue;
        }
        let f = Frame::wall(a, z);
        let sheet = |b: &mut Builder, skin: Skin, v0: f32, v1: f32| {
            let q = [
                a + Vec3::Z * v0,
                z + Vec3::Z * v0,
                z + Vec3::Z * v1,
                a + Vec3::Z * v1,
            ];
            b.quad(skin, q);
            b.quad(skin, [q[1], q[0], q[3], q[2]]);
        };
        let n = (len / 2.6).ceil() as usize;
        match kind {
            Fence::ChainLink => {
                // The wires are too thin to see from afar.
                sheet(&mut s.near, Skin::from(pal.chain_link), 0.03, h);
                for (b, sides) in [(&mut s.near, 5), (&mut s.far, 3)] {
                    for i in 0..n {
                        let p = a.lerp(z, i as f32 / n as f32);
                        b.tube(galvanized(), p, p + Vec3::Z * h, 0.028, 0.028, sides, false);
                    }
                    let (p, q) = (a + Vec3::Z * h, z + Vec3::Z * h);
                    b.tube(galvanized(), p, q, 0.02, 0.02, sides.min(4), false);
                }
            }
            Fence::Wood => {
                let skin = Skin::new(Surface::WoodPlanks.into(), wood);
                sheet(&mut s.far, skin, 0.04, h);
                // Pickets of slightly different heights.
                let count = (len / 0.45).ceil() as usize;
                for i in 0..count {
                    let (t0, t1) = (i as f32 / count as f32, (i + 1) as f32 / count as f32);
                    let top = h + r.range(-0.015, 0.015);
                    let (p, q) = (a.lerp(z, t0), a.lerp(z, t1));
                    let tone = skin.shaded(r.range(0.88, 1.05));
                    let v = [
                        p + Vec3::Z * 0.04,
                        q + Vec3::Z * 0.04,
                        q + Vec3::Z * top,
                        p + Vec3::Z * top,
                    ];
                    s.near.quad(tone, v);
                    s.near.quad(tone, [v[1], v[0], v[3], v[2]]);
                }
                for v in [0.4, 1.4] {
                    s.near
                        .bar(skin, &f, 0.0, len, v, v + 0.09, -0.05, -0.005, skip::ENDS);
                }
            }
            Fence::Iron => {
                let skin = pal.painted(BLACK);
                for v in [0.15, h - 0.12] {
                    let (p, q) = (a + Vec3::Z * v, z + Vec3::Z * v);
                    s.near.tube(skin, p, q, 0.016, 0.016, 4, false);
                    s.far.tube(skin, p, q, 0.02, 0.02, 3, false);
                }
                let low = Vec3::Z * 0.06;
                pal.pickets(&mut s.near, BLACK, [a + low, z + low], h - 0.06, 0.13);
                for i in 0..n {
                    let p = a.lerp(z, i as f32 / n as f32);
                    for b in [&mut s.near, &mut s.far] {
                        b.tube(skin, p, p + Vec3::Z * (h + 0.06), 0.03, 0.03, 4, true);
                    }
                }
            }
        }
    }
}

pub(super) fn wall(s: &mut Site, path: &[Vec3], skin: Skin, h: f32, thick: f32) {
    let cap = skin.shaded(1.12);
    let across = |w: &[Vec3]| {
        let d = (w[1] - w[0]).with_z(0.0);
        d.normalize_or(Vec3::X).cross(Vec3::Z) * thick / 2.0
    };
    let last = path.len() - 1;
    let closed = path[0].distance(path[last]) < 0.05;
    let sides: Vec<Vec3> = path.windows(2).map(across).collect();
    // Segments meet along the line that halves their corner.
    let miter = |i: usize| {
        let before = if i == 0 && closed { last } else { i.max(1) } - 1;
        let after = if i == last && closed {
            0
        } else {
            i.min(last - 1)
        };
        let (a, z) = (sides[before], sides[after]);
        let middle = (a + z) / 2.0;
        middle * (thick * thick / 4.0 / middle.length_squared().max(1e-6)).min(2.0)
    };
    // Bands from the foot up: skin, and the share of the thickness and the
    // height at both edges.
    type Band = (Skin, [f32; 2], [f32; 2]);
    let wide = |out: f32| 1.0 + out * 2.0 / thick;
    let masonry = [Surface::BrickRed, Surface::Stone].map(Skin::from);
    let bands: Vec<Band> = if masonry.contains(&skin) {
        let coping = Skin::from(Surface::ConcretePanel);
        vec![
            (skin, [1.0, -0.4], [1.0, h - 0.08]),
            (coping.shaded(0.6), [1.0, h - 0.08], [wide(0.03), h - 0.08]),
            (coping, [wide(0.03), h - 0.08], [wide(0.03), h - 0.015]),
            (coping, [wide(0.03), h - 0.015], [wide(0.015), h]),
        ]
    } else {
        let round = 0.022;
        vec![
            (skin, [1.0, -0.4], [1.0, h - round]),
            (cap, [1.0, h - round], [wide(-round), h]),
        ]
    };
    let whole: [Band; 1] = [(skin, [1.0, -0.4], [1.0, h])];
    for (i, w) in path.windows(2).enumerate() {
        let (side, next) = (miter(i), miter(i + 1));
        let at = |p: Vec3, side: Vec3, [k, v]: [f32; 2]| p + side * k + Vec3::Z * v;
        for (b, bands) in [(&mut s.near, &bands[..]), (&mut s.far, &whole[..])] {
            for &(skin, low, high) in bands {
                for (a, z, side, next) in [(w[0], w[1], side, next), (w[1], w[0], -next, -side)] {
                    let q = [
                        at(a, side, low),
                        at(z, next, low),
                        at(z, next, high),
                        at(a, side, high),
                    ];
                    b.quad(skin, q);
                }
            }
            let &(top, _, edge) = bands.last().unwrap_or(&whole[0]);
            let top = if top == skin { cap } else { top };
            b.quad(
                top,
                [
                    at(w[0], side, edge),
                    at(w[1], next, edge),
                    at(w[1], -next, edge),
                    at(w[0], -side, edge),
                ],
            );
        }
    }
    if closed {
        return;
    }
    for (p, q) in [
        (path[0], path[1]),
        (path[path.len() - 1], path[path.len() - 2]),
    ] {
        let d = (q - p).with_z(0.0).normalize_or(Vec3::X);
        let side = d.cross(Vec3::Z) * thick / 2.0;
        for &(skin, [k0, v0], [k1, v1]) in &bands {
            let at = |k: f32, v: f32| p + side * k + Vec3::Z * v.max(0.0);
            if v1 > v0 {
                s.near
                    .quad(skin, [at(-k0, v0), at(k0, v0), at(k1, v1), at(-k1, v1)]);
            }
        }
    }
}

/// A wall across a slope, with level soil behind.  Returns false where the
/// ground is too flat to need one, or where the soil would cover a road.
fn terrace(s: &mut Site, path: &[Vec3]) -> bool {
    const HIGH: f32 = 1.1;
    const THICK: f32 = 0.3;
    /// Farthest that the soil reaches back to meet the slope.
    const REACH: f32 = 5.0;
    const STEP: f32 = 0.4;
    let mut p = vec![path[0]];
    for w in path.windows(2) {
        let n = (w[0].distance(w[1]) / 2.0).ceil().max(1.0);
        p.extend((1..=n as usize).map(|i| w[0].lerp(w[1], i as f32 / n)));
    }
    let last = p.len() - 1;
    let left = |i: usize| {
        let d = p[(i + 1).min(last)] - p[i.saturating_sub(1)];
        d.truncate().normalize_or(Vec2::X).perp()
    };
    let origin = s.origin.as_vec3();
    let ground = |q: Vec2, z: f32| s.ground(q + origin.truncate(), z + origin.z) - origin.z;
    let rise = |i: usize| {
        let at = |o: f32| ground(p[i].truncate() + left(i) * o, p[i].z);
        (at(2.0) - at(-2.0)) / 4.0
    };
    let slope = (0..=last).map(rise).sum::<f32>() / p.len() as f32;
    if slope.abs() < 0.12 {
        return false;
    }
    let side = slope.signum();
    let count = (REACH / STEP) as usize;
    let covers_road = |i: usize| {
        let up = left(i) * side;
        (1..=count)
            .map(|k| {
                let q = p[i].truncate() + up * STEP * k as f32 + origin.truncate();
                // A ramp may lie deep below the wall.
                let near = |down: f32| s.street(q, p[i].z + origin.z - down);
                near(0.0).or_else(|| near(2.5))
            })
            .take_while(|h| h.is_none_or(|(z, _)| z - origin.z < p[i].z + HIGH))
            .any(|h| h.is_some_and(|(_, road)| road))
    };
    if (0..=last).any(covers_road) {
        return false;
    }
    let mut along = vec![0.0];
    for w in p.windows(2) {
        along.push(along[along.len() - 1] + w[0].distance(w[1]));
    }
    // Foot, front, and back of the wall's top, and the end of the soil.
    let rows: Vec<[Vec3; 4]> = (0..=last)
        .map(|i| {
            let up = left(i) * side;
            let end = along[i].min(along[last] - along[i]);
            let mut top = p[i].z + 0.12 + (HIGH - 0.12) * (end / 4.0).min(1.0);
            let soil = |k: usize| ground(p[i].truncate() + up * STEP * k as f32, p[i].z);
            let meets = (1..=count).find(|&k| soil(k) >= top);
            if meets.is_none() {
                top = top.min(soil(count).max(p[i].z + 0.12));
            }
            let back = (STEP * meets.unwrap_or(count) as f32).max(THICK + 0.1);
            let at = |o: f32, z: f32| (p[i].truncate() + up * o).extend(z);
            [
                at(0.0, p[i].z - 0.5),
                at(0.0, top),
                at(THICK, top),
                at(back, top - 0.03),
            ]
        })
        .collect();
    let concrete = Skin::from(Surface::ConcreteWall);
    let grass = Skin::from(Surface::GrassDry).shaded(0.93);
    for w in rows.windows(2) {
        // Faces look down the slope and up.
        let [a, z] = if side > 0.0 {
            [w[0], w[1]]
        } else {
            [w[1], w[0]]
        };
        for b in [&mut s.near, &mut s.far] {
            for (skin, k) in [(concrete, 0), (concrete.shaded(1.12), 1), (grass, 2)] {
                b.quad(skin, [a[k], z[k], z[k + 1], a[k + 1]]);
            }
        }
    }
    true
}

/// Panels between posts, level along each panel.
fn sound_wall(s: &mut Site, path: &[Vec3], h: f32, wood: bool, r: &mut Rng) {
    const PANEL: f32 = 4.9;
    let mid = path[path.len() / 2].truncate() + s.origin.truncate().as_vec2();
    let names = &s.input.roads.names;
    let turnpike = !wood
        && s.streets
            .named(mid, 60.0, |n| {
                names[n as usize].ends_with("Boulder Turnpike")
            })
            .is_some();
    let (panel, post, half, thick) = if wood {
        let boards = shade(rgb(0xc8b090), r.range(0.75, 1.0));
        let skin = Skin::new(Surface::SidingWood.into(), boards);
        (skin, skin.shaded(0.92), 0.08, 0.08)
    } else if turnpike {
        let blocks = Skin::new(Surface::ConcreteBlock.into(), rgb(0xe6eada));
        let cast = Skin::new(Surface::Plaster.into(), rgb(0xbab9a6));
        (blocks, cast, 0.25, 0.2)
    } else {
        let tan = r.pick(&[rgb(0xe8d8c0), rgb(0xd8c8b4), rgb(0xf0e4d4), rgb(0xd4ccc4)]);
        let skin = Skin::new(Surface::ConcreteWall.into(), tan);
        (skin, skin, 0.2, 0.2)
    };
    wall(s, path, panel, h, thick);
    if turnpike {
        // A brown course runs below the cap.
        let brown = Skin::new(Surface::ConcreteBlock.into(), rgb(0xa69f9a));
        for w in path.windows(2) {
            let side = (w[1] - w[0]).with_z(0.0).normalize_or(Vec3::X);
            let side = side.cross(Vec3::Z) * (thick / 2.0 + 0.02);
            for (a, z, side) in [(w[0], w[1], side), (w[1], w[0], -side)] {
                let (low, high) = (side + Vec3::Z * (h - 0.85), side + Vec3::Z * (h - 0.25));
                for b in [&mut s.near, &mut s.far] {
                    b.quad(brown, [a + low, z + low, z + high, a + high]);
                }
            }
        }
    }
    let mut next = 0.0;
    for w in path.windows(2) {
        let len = w[0].distance(w[1]);
        while next < len {
            let foot = w[0].lerp(w[1], next / len);
            let f = Frame {
                o: foot,
                ..Frame::wall(w[0], w[1])
            };
            s.near.bar(
                post,
                &f,
                -half,
                half,
                -0.4,
                h + 0.08,
                -half,
                half,
                skip::BOTTOM,
            );
            next += PANEL;
        }
        next -= len;
    }
}

fn guard_rail(s: &mut Site, path: &[Vec3]) {
    let steel = galvanized();
    // Older rails near Boulder stand on timber.
    let (post, half) = if in_boulder(path[0].truncate() + s.origin.truncate().as_vec2()) {
        (Skin::new(Surface::WoodPlanks.into(), rgb(0xb3aa9c)), 0.09)
    } else {
        (steel, 0.05)
    };
    let road = |p: Vec3| {
        let q = p.truncate() + s.origin.truncate().as_vec2();
        s.streets.nearest(q, 25.0, |_| true).map(|h| h.point - q)
    };
    let toward = road(path[path.len() / 2]).unwrap_or(Vec2::Y);
    for w in path.windows(2) {
        let (mut a, mut z) = (w[0], w[1]);
        let out = (z - a).cross(Vec3::Z).truncate();
        if out.dot(toward) < 0.0 {
            std::mem::swap(&mut a, &mut z);
        }
        let f = Frame::wall(a, z);
        let len = (z - a).truncate().length();
        // W-beam.
        let profile = [
            (0.45, 0.0),
            (0.53, 0.08),
            (0.61, 0.02),
            (0.69, 0.08),
            (0.77, 0.0),
        ];
        for p in profile.windows(2) {
            let q = [
                a + Vec3::Z * p[0].0 + f.n * p[0].1,
                z + Vec3::Z * p[0].0 + f.n * p[0].1,
                z + Vec3::Z * p[1].0 + f.n * p[1].1,
                a + Vec3::Z * p[1].0 + f.n * p[1].1,
            ];
            for b in [&mut s.near, &mut s.far] {
                b.quad(steel, q);
                b.quad(steel, [q[1], q[0], q[3], q[2]]);
            }
        }
        let n = (len / 1.9).ceil() as usize;
        for i in 0..n {
            let p = a.lerp(z, (i as f32 + 0.5) / n as f32) - f.n * (0.02 + half);
            s.near.cuboid(
                post,
                p - Vec3::new(half, half, 0.2),
                p + Vec3::new(half, half, 0.75),
            );
        }
    }
}

/// Whether a bridge passes over a point on the ground, lower than the top of a
/// power pole there.
fn bridged(s: &Site, p: Vec3) -> bool {
    let level = |up: f32| {
        let near = f64::from(p.z + up);
        let hit = s.input.surface.at(p.truncate().as_dvec2(), near, 1.0);
        hit.map(|h| h.z)
    };
    let levels = level(POLE_HEIGHT).zip(level(0.0));
    levels.is_some_and(|(top, ground)| top > ground + 3.0)
}

fn span(s: &mut Site, a: Vec3, z: Vec3, wires: &[(f32, f32)]) {
    let len = a.distance(z);
    if !(6.0..140.0).contains(&len) {
        return;
    }
    let n = (len / 2.0).ceil() as usize;
    if (0..=n).any(|i| bridged(s, a.lerp(z, i as f32 / n as f32))) {
        return;
    }
    let side = (z - a).with_z(0.0).normalize_or(Vec3::X);
    let side = Vec3::new(-side.y, side.x, 0.0);
    let (a, z) = (s.local(a), s.local(z));
    let pal = &s.lib.palette;
    for (i, &(d, h)) in wires.iter().enumerate() {
        // The lowest is a thick bundle of phone and cable lines.
        let phone = i == wires.len() - 1;
        let skin = pal.painted(rgb(if phone { 0x18191a } else { 0x4d5052 }));
        let up = side * d + Vec3::Z * h;
        let r = if phone { 0.028 } else { 0.009 };
        let sag = len * if phone { 0.02 } else { 0.014 };
        hang(&mut s.near, skin, a + up, z + up, sag, r, 8);
        hang(&mut s.far, skin, a + up, z + up, sag, r, 4);
    }
}

fn power_line(s: &mut Site, points: &[[f32; 3]]) {
    let poles: Vec<Vec3> = points
        .iter()
        .filter(|p| {
            // Lines often end on a building.
            let q = Vec2::new(p[0], p[1]);
            !s.input
                .tile
                .buildings
                .iter()
                .any(|b| contains(&ring(&b.footprint.outer), q))
        })
        .map(|&p| s.stand(p))
        .collect();
    for (i, &p) in poles.iter().enumerate() {
        let q = p.truncate();
        let mapped = s.input.tile.props.iter().any(|m| {
            matches!(m.kind, PropKind::PowerPole) && Vec2::new(m.pos[0], m.pos[1]).distance(q) < 5.0
        });
        if !mapped && s.streets.tracks(q, 6.0).is_empty() {
            let to = poles[(i + 1).min(poles.len() - 1)] - poles[i.saturating_sub(1)];
            s.add(Item::PowerPole { transformer: false }, p, to.y.atan2(to.x));
        }
    }
    for w in poles.windows(2) {
        span(s, w[0], w[1], &WIRES);
    }
}

/// Parking meters beside marked spaces, and planters and news boxes near
/// downtown corners.
pub(super) fn curbs(s: &mut Site) {
    const SPACE: f32 = 6.7;
    let roads = s.input.roads;
    for &e in &s.input.tile.roads {
        let edge = &roads.edges[e.ix()];
        let Some(first) = edge.points.first() else {
            continue;
        };
        let place = district(Vec2::new(first[0], first[1]));
        let core = matches!(
            place,
            District::Downtown | District::LoDo | District::UnionStation | District::BoulderCore
        );
        if !core || edge.class > RoadClass::Residential || edge.bridge || edge.tunnel {
            continue;
        }
        let half = edge.width() / 2.0;
        let points: Vec<Vec3> = edge.points.iter().map(|&p| Vec3::from(p)).collect();
        let total: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        for side in [-1.0f32, 1.0] {
            let parked = (0..edge.lanes.len()).any(|i| {
                edge.lanes[i].kind == LaneKind::Parking && edge.lane_offset(i) * side > 0.0
            });
            let mut along = 11.0;
            let mut r = Rng::at(first[0] + side, first[1]);
            for (a, z) in points.windows(2).map(|w| (w[0], w[1])) {
                let len = a.distance(z);
                let dir = (z - a).truncate().normalize_or(Vec2::X);
                while along < len {
                    let right = -dir.perp() * side;
                    let q = a.lerp(z, along / len).truncate() + right * (half + 0.5);
                    along += SPACE;
                    if s.streets.signalized(q, 15.0).is_some()
                        || s.streets.clearance(q) < 0.3
                        || s.street(q, a.z).is_some_and(|h| h.1)
                    {
                        continue;
                    }
                    let heading = (-right.y).atan2(-right.x);
                    let item = match r.unit() {
                        _ if parked => Item::ParkingMeter,
                        x if x < 0.03 && total > 60.0 => Item::NewsBox(r.below(3) as u8),
                        x if x < 0.1
                            && place != District::BoulderCore
                            && !crate::stations::union::paved(q.as_dvec2()) =>
                        {
                            Item::Planter
                        }
                        _ => continue,
                    };
                    let q = if item == Item::Planter {
                        q + right * 0.6
                    } else {
                        q
                    };
                    if item == Item::Planter && s.streets.clearance(q) < 0.8 {
                        continue;
                    }
                    s.add(item, q.extend(s.ground(q, a.z)), heading);
                }
                along -= len;
            }
        }
    }
}

/// Small lamps along both walks of East Colfax.  Aerial photos of 2022 show
/// them from Logan Street to Cook Street, about 16 m apart with gaps at
/// driveways, and photos of October 2026 show that they still stand.
pub(super) fn lanterns(s: &mut Site) {
    const PITCH: f32 = 16.0;
    // West to east, in world meters.  The blue ones begin at Josephine Street.
    const SPAN: [f32; 2] = [1415.0, 4535.0];
    const BLUE: [f32; 2] = [3690.0, 4385.0];
    let input = s.input;
    let left = input.tile.id.origin().x as f32;
    if left > SPAN[1] || left + TILE_SIZE as f32 <= SPAN[0] {
        return;
    }
    // Furniture and how far a lamp stays away.
    let furniture = input.tile.props.iter().map(|p| {
        let room = match p.kind {
            PropKind::BusShelter => 4.0,
            PropKind::BusStopSign { .. } => 3.0,
            PropKind::StreetLight | PropKind::Tree { .. } => 2.0,
            _ => 1.2,
        };
        (Vec2::new(p.pos[0], p.pos[1]), room)
    });
    let furniture: Vec<(Vec2, f32)> = furniture.collect();
    for &e in &input.tile.roads {
        let edge = &input.roads.edges[e.ix()];
        let name = edge.name.map(|n| input.roads.names[n as usize].as_str());
        if name != Some("East Colfax Avenue") || edge.class > RoadClass::Tertiary {
            continue;
        }
        // Each direction is a road of its own.
        let half = edge.width() / 2.0;
        for w in edge.points.windows(2) {
            let (a, z) = (Vec3::from(w[0]), Vec3::from(w[1]));
            let (lo, hi) = (a.x.min(z.x), a.x.max(z.x));
            let right = -(z - a).truncate().normalize_or(Vec2::X).perp();
            let side = right.y.signum();
            // Count from a fixed line, so that pieces of a street agree.
            for k in (lo / PITCH) as i32 - 1..=(hi / PITCH) as i32 + 1 {
                let mut r = Rng::at(k as f32, side);
                let x = (k as f32 + r.range(-0.2, 0.2)) * PITCH;
                if !(lo..hi).contains(&x) || !(SPAN[0]..SPAN[1]).contains(&x) {
                    continue;
                }
                let at = a.lerp(z, (x - a.x) / (z.x - a.x));
                let q = at.truncate() + right * (half + 0.65);
                if s.streets.signalized(q, 14.0).is_some()
                    || s.streets.clearance(q) < 0.3
                    || s.street(q, at.z).is_none_or(|h| h.1)
                    || furniture.iter().any(|(p, room)| p.distance(q) < *room)
                {
                    continue;
                }
                let blue = (BLUE[0]..BLUE[1]).contains(&x);
                // Photos show banners on the green ones only.
                let banner = (!blue && r.chance(0.6))
                    .then(|| r.pick(&[Banner::Coral, Banner::Orange, Banner::Teal]));
                let foot = q.extend(s.ground(q, at.z));
                super::lamp_post(
                    s,
                    Item::Lantern { blue, banner },
                    foot,
                    (-right.y).atan2(-right.x),
                );
            }
        }
    }
}

/// Lamps, tubs, and planters of 16th Street, as rebuilt in 2025.
pub(super) fn mall(s: &mut Site) {
    let roads = s.input.roads;
    for &e in &s.input.tile.roads {
        let edge = &roads.edges[e.ix()];
        let name = edge.name.map(|n| roads.names[n as usize].as_str());
        if edge.class != RoadClass::Busway || name != Some("16th Street") {
            continue;
        }
        let points: Vec<Vec3> = edge.points.iter().map(|&p| Vec3::from(p)).collect();
        let half = edge.width() / 2.0;
        for w in points.windows(2) {
            let (a, z) = (w[0].truncate(), w[1].truncate());
            let len = a.distance(z);
            let dir = (z - a).normalize_or(Vec2::X);
            // Count from a fixed line, so that pieces of a street agree.
            let from = a.dot(dir);
            let mut k = (from / 7.0).ceil();
            while k * 7.0 < from + len {
                let along = a + dir * (k * 7.0 - from);
                let item = match k.rem_euclid(6.0) as u32 {
                    0 | 3 => Item::Mall,
                    1 => Item::Tub,
                    4 => Item::BoxPlanter,
                    _ => {
                        k += 1.0;
                        continue;
                    }
                };
                k += 1.0;
                for side in [-1.0, 1.0] {
                    let q = along + dir.perp() * side * (half + 1.7);
                    let clear = s.streets.clearance(q) > 1.2
                        && s.street(q, w[0].z).is_none_or(|h| !h.1)
                        && s.streets.signalized(q, 14.0).is_none()
                        && !s.input.tile.buildings.iter().any(|b| {
                            let r = ring(&b.footprint.outer);
                            contains(&r, q) || crate::kit::edge_distance(&r, q) < 1.0
                        });
                    if !clear {
                        continue;
                    }
                    let at = q.extend(s.ground(q, w[0].z));
                    let heading = dir.y.atan2(dir.x) + std::f32::consts::FRAC_PI_2;
                    if item == Item::Mall {
                        super::lamp_post(s, item, at, heading);
                    } else {
                        s.add(item, at, heading);
                    }
                }
            }
        }
    }
}

/// Alleys whose pieces between drives and lots are joined, each toward the east
/// or the north, with half of the width.
fn joined(mut pieces: Vec<(Vec<Vec3>, f32)>) -> Vec<(Vec<Vec3>, f32)> {
    for (points, _) in &mut pieces {
        let run = points[points.len() - 1] - points[0];
        if run.x + run.y < 0.0 {
            points.reverse();
        }
    }
    let way = |a: Vec3, b: Vec3| (b - a).truncate().normalize_or_zero();
    let mut i = 0;
    while i < pieces.len() {
        let next = pieces.iter().position(|(next, _)| {
            let last = &pieces[i].0[pieces[i].0.len() - 2..];
            last[1].distance(next[0]) < 1.0
                && way(last[0], last[1]).dot(way(next[0], next[1])) > 0.9
        });
        match next {
            Some(k) if k != i => {
                let (points, _) = pieces.remove(k);
                i -= usize::from(k < i);
                pieces[i].0.extend(&points[1..]);
            }
            _ => i += 1,
        }
    }
    pieces
}

/// Denver strings power and phone lines along the alleys of older
/// neighborhoods.
pub(super) fn alleys(s: &mut Site) {
    let blocks: Vec<(Vec2, Vec2, Vec<Vec2>)> = s
        .input
        .tile
        .buildings
        .iter()
        .map(|b| {
            let r = ring(&b.footprint.outer);
            let lo = r.iter().copied().fold(Vec2::INFINITY, Vec2::min);
            let hi = r.iter().copied().fold(Vec2::NEG_INFINITY, Vec2::max);
            (lo - 0.4, hi + 0.4, r)
        })
        .collect();
    let blocked = |p: Vec2| {
        blocks
            .iter()
            .any(|(lo, hi, r)| p.cmpge(*lo).all() && p.cmple(*hi).all() && contains(r, p))
    };
    let roads = s.input.roads;
    let pieces = s.input.tile.roads.iter().filter_map(|e| {
        let edge = &roads.edges[e.ix()];
        let points: Vec<Vec3> = edge.points.iter().map(|&p| Vec3::from(p)).collect();
        let wired = matches!(
            district(points.get(points.len() / 2)?.truncate()),
            District::Prewar | District::CapitolHill | District::Midcentury | District::RiNo
        );
        (edge.class == RoadClass::Alley && points.len() > 1 && wired)
            .then(|| (points, edge.width() / 2.0))
    });
    let mut lines: Vec<Vec<Vec3>> = Vec::new();
    for (points, half) in joined(pieces.collect()) {
        let total: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        if total < 45.0 {
            continue;
        }
        let run = points[points.len() - 1] - points[0];
        let mid = points[points.len() / 2];
        // The same side on both sides of a street, where both have room.
        let across = if run.x > run.y.abs() { mid.y } else { mid.x };
        let side = if (across / 120.0).floor() as i32 & 1 == 0 {
            1.0
        } else {
            -1.0
        };
        let spot = |side: f32, mut d: f32| {
            for w in points.windows(2) {
                let len = w[0].distance(w[1]);
                if d <= len {
                    let dir = (w[1] - w[0]).truncate().normalize_or(Vec2::X);
                    let p = w[0].lerp(w[1], d / len.max(0.01));
                    let q = p.truncate() + dir.perp() * side * (half + 0.45);
                    return Some(q.extend(s.ground(q, p.z)));
                }
                d -= len;
            }
            None
        };
        let open = |p: &Vec3| {
            let q = p.truncate();
            let ground = s.input.surface.at(q.as_dvec2(), p.z.into(), 1.0);
            !blocked(q)
                && ground.is_none_or(|h| !matches!(h.ground, Ground::Sidewalk))
                && s.streets.clearance(q) > 0.3
                && s.streets.front(q, 25.0).is_none_or(|h| h.curb() > 3.0)
                && !bridged(s, *p)
        };
        let n = (total / 38.0).round().max(2.0) as usize;
        let along = |side: f32| {
            let mut poles: Vec<Vec3> = Vec::new();
            for k in 0..=n {
                let d = (total - 8.0) * k as f32 / n as f32 + 4.0;
                let near = [
                    0.0, 3.0, -3.0, 6.0, -6.0, 9.0, -9.0, 12.0, -12.0, 15.0, -15.0,
                ];
                let found = near
                    .iter()
                    .filter_map(|by| spot(side, d + by).filter(|_| d + by > 0.0))
                    .find(open);
                poles.extend(found.filter(|p| poles.last().is_none_or(|q| q.distance(*p) > 15.0)));
            }
            poles
        };
        let (poles, other) = (along(side), along(-side));
        lines.push(if other.len() > poles.len() {
            other
        } else {
            poles
        });
    }
    let mut spans: Vec<[Vec3; 2]> = Vec::new();
    for poles in &lines {
        let Some(first) = poles.first() else { continue };
        let mut r = Rng::at(first.x, first.y);
        for (i, &p) in poles.iter().enumerate() {
            let to = poles[(i + 1).min(poles.len() - 1)] - poles[i.saturating_sub(1)];
            let transformer = r.chance(0.5);
            s.add(Item::PowerPole { transformer }, p, to.y.atan2(to.x));
        }
        spans.extend(poles.windows(2).map(|w| [w[0], w[1]]));
    }
    // Across the street, to the line in the next block.
    let ends = |poles: &Vec<Vec3>| match poles[..] {
        [a, b, ..] => {
            let [.., y, z] = poles[..] else {
                unreachable!()
            };
            vec![(a, a - b), (z, z - y)]
        }
        _ => vec![],
    };
    for (i, line) in lines.iter().enumerate() {
        for (a, out) in ends(line) {
            for (z, back) in lines[i + 1..].iter().flat_map(ends) {
                let gap = (z - a).truncate();
                let ahead = |v: Vec3, g: Vec2| v.truncate().normalize_or_zero().dot(g) > 0.95;
                let way = gap.normalize_or_zero();
                if (12.0..80.0).contains(&gap.length()) && ahead(out, way) && ahead(back, -way) {
                    spans.push([a, z]);
                }
            }
        }
    }
    for [a, z] in spans {
        span(s, a, z, &WIRES);
    }
    debug_assert!(WIRES.iter().all(|w| w.1 < POLE_HEIGHT));
}
