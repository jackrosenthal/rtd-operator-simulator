//! What stands on parking lots: lamps, wheel stops, dumpsters, and fences, low
//! walls, or hedges along the walk.

use glam::{DVec2, Quat, Vec2, Vec3};
use rtd_core::garages::garages;
use rtd_core::geo::TileId;
use rtd_core::world::{AreaKind, LineKind, PropKind, RoadClass, RoadGraph, Tile};
use rtd_render::Surface;
use rtd_world::surface::{Ground, TileSurface};
use rtd_world::{Obstacle, ObstacleKind};

use super::items::Item;
use super::lines::{self, Fence};
use super::{Site, lamp_post};
use crate::buildings::district::{District, district, in_boulder};
use crate::buildings::terrain;
use crate::kit::{
    Builder, Frame, Rng, Skin, area, bounding_box, centroid, contains, edge_distance, rgb, ring,
    segment, skip,
};
use crate::parking::PITCH;
use crate::parking::plan::{Extent, Plan, Side, marked, sides};
use crate::streets::Streets;

pub(super) fn build(s: &mut Site) -> Plan {
    let input = s.input;
    let plan = Plan::new(input.tile, input.roads, s.streets, Extent::Tile);
    lamps(s, &plan);
    stops(s, &plan);
    bins(s, &plan);
    for r in rims(input.tile, input.roads, input.surface, s.streets, &plan) {
        rim(s, &r);
    }
    plan
}

/// The solid things which `build` draws, besides the lamps.
pub(crate) fn solids(
    tile: &Tile,
    roads: &RoadGraph,
    surface: &TileSurface,
    streets: &Streets,
) -> Vec<Obstacle> {
    let plan = Plan::new(tile, roads, streets, Extent::Lots);
    let mut out = Vec::new();
    for r in rims(tile, roads, surface, streets, &plan) {
        let piece = |w: &[Vec3]| Obstacle::line(r.kind, w[0].as_dvec3(), w[1].as_dvec3());
        out.extend(r.path.windows(2).filter_map(piece));
    }
    let origin = tile.id.origin().as_vec2();
    for b in &plan.bins {
        let at = origin + b.at;
        let along = b.out.perp() * 0.35;
        let z = f64::from(terrain(tile, at));
        out.push(Obstacle {
            a: (at - along).as_dvec2(),
            b: (at + along).as_dvec2(),
            radius: 0.6,
            z: (z, z + 1.4),
            kind: ObstacleKind::Furniture,
        });
    }
    out
}

/// Poles over large lots near buildings, at the heads of stalls where a row is
/// close.
fn lamps(s: &mut Site, plan: &Plan) {
    const SPACING: f32 = 34.0;
    /// From a place on an even grid to the row.
    const NEAR: f32 = 9.0;
    // Aerial photos of November 2025 show no poles on this driving range near
    // 39.7497, -104.8846, where the game's training happens.
    const RANGE: [Vec2; 2] = [Vec2::new(9750.0, -363.0), Vec2::new(10020.0, -266.0)];
    let input = s.input;
    let origin = input.tile.id.origin().as_vec2();
    let buildings: Vec<Vec<Vec2>> = input
        .tile
        .buildings
        .iter()
        .map(|b| ring(&b.footprint.outer))
        .collect();
    for g in garages() {
        let count = g.yard.len().max(1) as f64;
        let middle = g.yard.iter().sum::<DVec2>() / count;
        for &at in &g.lamps {
            if TileId::containing(at) == input.tile.id {
                let foot = at.as_vec2().extend(terrain(input.tile, at.as_vec2()));
                let heading = (middle - at).to_angle() as f32;
                lamp_post(s, Item::Shoebox, foot, heading);
            }
        }
    }
    let areas = input.tile.areas.iter();
    for (i, a) in areas.filter(|a| a.kind.lot()).enumerate() {
        if a.kind == AreaKind::GravelLot {
            continue;
        }
        let lot = ring(&a.shape.outer);
        if area(&lot).abs() < 900.0
            || !buildings
                .iter()
                .any(|b| edge_distance(b, centroid(&lot)) < 110.0)
        {
            continue;
        }
        let heads = plan.rows.iter().filter(|r| r.lot == i).flat_map(|r| {
            (0..=r.count).map(move |k| r.p + r.x * (k as f32 * PITCH as f32) + r.y * 0.35)
        });
        let heads: Vec<Vec2> = heads.map(|p| origin + p).collect();
        let (c, axis, half) = bounding_box(&lot);
        let n = (half * 2.0 / SPACING).round().max(Vec2::ONE).as_ivec2();
        for (i, k) in (0..n.x).flat_map(|i| (0..n.y).map(move |k| (i, k))) {
            let q = (Vec2::new(i as f32, k as f32) + 0.5) / n.as_vec2() * 2.0 - 1.0;
            let at = c + axis * (q.x * half.x) + axis.perp() * (q.y * half.y);
            let open = contains(&lot, at)
                && !garages().iter().any(|g| g.reserves(at.as_dvec2()))
                && !(at.cmpge(RANGE[0]) & at.cmple(RANGE[1])).all()
                && edge_distance(&lot, at) > 2.0
                && !buildings.iter().any(|b| contains(b, at));
            if !open {
                continue;
            }
            let head = heads
                .iter()
                .copied()
                .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)));
            let at = head.filter(|h| h.distance(at) < NEAR).unwrap_or(at);
            if let Some(foot) = s.beside(at.extend(terrain(input.tile, at)).into(), 0.0)
                && !crate::stations::mccaslin_lots::staged(foot.truncate())
            {
                lamp_post(s, Item::Shoebox, foot, axis.y.atan2(axis.x));
            }
        }
    }
}

/// Puts an item on the pavement of a lot, level with the ground, and facing
/// `out`.
fn on_lot(s: &mut Site, item: Item, at: Vec2, out: Vec2) -> Option<usize> {
    let near = terrain(s.input.tile, at);
    let hit = s.input.surface.at(at.as_dvec2(), near.into(), 1.0)?;
    if hit.ground != Ground::Land(Some(AreaKind::Parking)) {
        return None;
    }
    let turn = Quat::from_rotation_arc(Vec3::Z, hit.normal) * Quat::from_rotation_z(out.to_angle());
    Some(s.add_turned(item, at.extend(hit.z as f32), turn))
}

/// Wheel stops where cars face a wall or the walk.
fn stops(s: &mut Site, plan: &Plan) {
    /// From the head of a stall.
    const IN: f32 = 0.6;
    const YELLOW: [f32; 3] = [0.95, 0.62, 0.08];
    let origin = s.input.tile.id.origin().as_vec2();
    for r in plan.rows.iter().filter(|r| r.rim) {
        let key = (origin + plan.lots[r.lot].lo).round();
        let mut lot = Rng::at(key.x, key.y);
        let (some, yellow) = (lot.chance(0.55), lot.chance(0.25));
        if !some {
            continue;
        }
        for i in 0..r.count {
            let at = origin + r.p + r.x * ((i as f32 + 0.5) * PITCH as f32) + r.y * IN;
            let mut own = Rng::at(at.x, at.y);
            if own.chance(0.07) {
                continue;
            }
            // Cars push the stops around.
            let at = at + r.x * own.range(-0.12, 0.12) + r.y * own.range(-0.05, 0.08);
            let out = Vec2::from_angle(own.range(-0.035, 0.035)).rotate(r.y);
            if let Some(k) = on_lot(s, Item::WheelStop, at, out) {
                let v = own.range(0.8, 1.05);
                let paint = if yellow { YELLOW } else { [1.0; 3] };
                s.out.instances[k].tint = paint.map(|c| c * v);
            }
        }
    }
}

fn bins(s: &mut Site, plan: &Plan) {
    // Linear: two dark greens, blue, brown, and rust.
    const PAINTS: [[f32; 3]; 5] = [
        [0.012, 0.07, 0.035],
        [0.02, 0.1, 0.05],
        [0.02, 0.06, 0.19],
        [0.07, 0.045, 0.03],
        [0.17, 0.065, 0.03],
    ];
    let origin = s.input.tile.id.origin().as_vec2();
    for b in &plan.bins {
        let at = origin + b.at;
        let mut r = Rng::at(at.x, at.y);
        let out = Vec2::from_angle(r.range(-0.07, 0.07)).rotate(b.out);
        if let Some(k) = on_lot(s, Item::Dumpster, at, out) {
            s.out.instances[k].tint = r.pick(&PAINTS);
        }
    }
}

/// A fence, a low wall, or a hedge between a lot and the walk.
struct Rim {
    kind: LineKind,
    /// On the ground, in world meters, with a pier at each point.
    path: Vec<Vec3>,
}

/// Lines along the streets at about half of the lots of the city's main streets,
/// open where cars and riders pass.
fn rims(
    tile: &Tile,
    roads: &RoadGraph,
    surface: &TileSurface,
    streets: &Streets,
    plan: &Plan,
) -> Vec<Rim> {
    /// Square meters of the largest lot with a fence.
    const MOST: f32 = 5000.0;
    const STEP: f32 = 0.5;
    /// Meters between the piers, about, and of the shortest line.
    const PIERS: f32 = 4.0;
    const LEAST: f32 = 3.0;
    /// Meters of lot behind a line, room for a parked car.
    const DEEP: f32 = 5.5;
    let origin = tile.id.origin().as_vec2();
    let things = tile.props.iter().map(|p| {
        let room = match p.kind {
            PropKind::BusShelter => 4.5,
            PropKind::BusStopSign { .. } => 4.0,
            _ => 0.7,
        };
        (Vec2::new(p.pos[0], p.pos[1]), room)
    });
    let things: Vec<(Vec2, f32)> = things.collect();
    let solid = |k| !matches!(k, LineKind::PowerLine | LineKind::Stream { .. });
    let mapped: Vec<[Vec2; 2]> = tile
        .lines
        .iter()
        .filter(|l| solid(l.kind))
        .flat_map(|l| l.points.windows(2))
        .map(|w| [w[0], w[1]].map(|p| Vec2::new(p[0], p[1])))
        .collect();
    let mut out = Vec::new();
    for lot in &plan.lots {
        let key = (origin + lot.lo).round();
        let mut r = Rng::at(key.x + 0.5, key.y);
        let elsewhere = in_boulder(key)
            || matches!(
                district(key),
                District::Foothills | District::Downtown | District::UnionStation
            );
        if elsewhere || area(&lot.rings[0]).abs() > MOST || r.chance(0.5) {
            continue;
        }
        let along: Vec<_> = sides(&lot.rings[..1])
            .into_iter()
            .filter(|s| !s.cut)
            .filter_map(|Side { a, d, len, .. }| {
                let mid = origin + a + d * (len / 2.0);
                let h = streets.front(mid, 26.0)?;
                let ahead = (h.point - mid).dot(d.perp()) < 0.0 && h.dir.dot(d).abs() > 0.9;
                let near = (1.5..9.0).contains(&h.curb()) && len > LEAST;
                (ahead && near).then_some((a, d, len, h))
            })
            .collect();
        let main = |c| matches!(c, RoadClass::Primary | RoadClass::Secondary);
        let Some(street) = along.iter().map(|a| a.3).find(|h| main(h.class)) else {
            continue;
        };
        let name = roads.edges[street.edge.ix()].name;
        let colfax = name.is_some_and(|n| roads.names[n as usize].ends_with("Colfax Avenue"));
        let kind = match r.unit() {
            k if k < if colfax { 0.6 } else { 0.15 } => LineKind::Fence,
            k if k < 0.7 => LineKind::Wall,
            _ => LineKind::Hedge,
        };
        for (a, d, len, _) in along {
            let y = d.perp();
            let shut = |q: Vec2| {
                let gate = |k: f32| {
                    let q = q + d * k;
                    marked(&plan.room.lanes, q + y * 0.5) || marked(&plan.room.lanes, q - y)
                };
                let wall = |v: f32| marked(&plan.room.walls, q + y * v);
                // A driveway carries the lot's outline on to the street.
                marked(&plan.room.lots, q + y)
                    && !marked(&plan.room.lots, q - y * 1.2)
                    && ![-1.0, 0.0, 1.0, 2.5, 4.0, DEEP].map(wall).contains(&true)
                    && marked(&plan.room.lots, q + y * DEEP)
                    && ![-3.0, -1.5, 0.0, 1.5, 3.0].map(gate).contains(&true)
                    && things.iter().all(|(p, r)| p.distance(origin + q) > *r)
                    && mapped
                        .iter()
                        .all(|[a, z]| segment(origin + q, *a, *z).0 > 2.0)
            };
            let count = (len / STEP) as usize;
            let good: Vec<bool> = (0..=count)
                .map(|i| shut(a + d * (i as f32 * STEP)))
                .collect();
            let mut next = 0;
            for run in good.chunk_by(|a, b| a == b) {
                let from = next as f32 * STEP;
                next += run.len();
                let long = (run.len() - 1) as f32 * STEP;
                if !run[0] || long < LEAST {
                    continue;
                }
                // Plants die, and people walk through, until gaps form.
                let mut pieces = vec![(from, long)];
                while kind == LineKind::Hedge
                    && let Some((start, long)) = pieces.last_mut()
                    && *long > 9.0
                {
                    let piece = r.range(4.0, 11.0).min(*long - 3.0);
                    let next = piece + r.range(1.2, 2.6);
                    let rest = (*start + next, *long - next);
                    *long = piece;
                    if rest.1 < 1.5 {
                        break;
                    }
                    pieces.push(rest);
                }
                for (from, long) in pieces {
                    let n = (long / PIERS).round().max(1.0) as usize;
                    let stand = |i: usize| {
                        let q = origin + a + d * (from + long * i as f32 / n as f32);
                        let z = terrain(tile, q);
                        let hit = surface.at(q.as_dvec2(), z.into(), 2.5);
                        q.extend(hit.map_or(z, |h| h.z as f32))
                    };
                    out.push(Rim {
                        kind,
                        path: (0..=n).map(stand).collect(),
                    });
                }
            }
        }
    }
    out
}

fn rim(s: &mut Site, rim: &Rim) {
    /// Half the width of a pier.
    const PIER: f32 = 0.21;
    let foot = rim.path[0];
    let mut r = Rng::at(foot.x, foot.y);
    if rim.kind == LineKind::Hedge {
        lines::line(s, rim.kind, &rim.path);
        return;
    }
    let path: Vec<Vec3> = rim.path.iter().map(|p| s.local(*p)).collect();
    let tan = Skin::new(Surface::Plaster.into(), rgb(0xc4b196));
    let (skin, high) = if rim.kind == LineKind::Fence {
        lines::fence(s, &path, Fence::Iron, &mut r);
        (tan, 1.4)
    } else {
        let skin = r.pick(&[
            tan,
            Surface::BrickRed.into(),
            Surface::Stone.into(),
            Surface::ConcreteBlock.into(),
        ]);
        let high = r.range(0.5, 0.85);
        lines::wall(s, &path, skin, high, 0.26);
        (skin, high + 0.18)
    };
    let cap = Skin::new(Surface::ConcretePanel.into(), rgb(0x6d655c));
    let turn = path[1] - path[0];
    let pier = |b: &mut Builder, at: Vec3| {
        let f = Frame::facing(at, turn.y.atan2(turn.x));
        let edge = PIER + 0.04;
        b.bar(skin, &f, -PIER, PIER, -0.3, high, -PIER, PIER, skip::CAPS);
        b.bar(cap, &f, -edge, edge, high, high + 0.08, -edge, edge, 0);
    };
    for at in path {
        pier(&mut s.near, at);
        pier(&mut s.far, at);
    }
}
