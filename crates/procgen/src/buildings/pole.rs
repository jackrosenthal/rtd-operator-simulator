//! Signs on poles by the sidewalk, for stores behind a parking lot.

use glam::{Vec2, Vec3};
use rtd_core::world::{AreaKind, BuildingKind, PropKind, RoadClass, RoadGraph, Tile};
use rtd_world::surface::{Ground, TileSurface};
use rtd_world::{Obstacle, ObstacleKind};

use super::lot::{Lot, plan};
use super::{Ctx, Style, airport, commercial, fronts, industrial};
use crate::facades::Detail;
use crate::kit::{Builder, Color, Frame, Skin, contains, edge_distance, mix, rgb, ring, skip};
use crate::palette::{Align, Font, Ink, Lamp, Text};
use crate::streets::Streets;

/// Meters to the top.
const TOP: f32 = 6.4;
/// Half of the pole's thickness.
const POLE: f32 = 0.14;

/// Where a lot's sign stands, in the world, and the direction of the street.
pub fn place(
    l: &Lot,
    tile: &Tile,
    streets: &Streets,
    surface: &TileSurface,
) -> Option<(Vec3, Vec2)> {
    use RoadClass::{Primary, Secondary, Trunk};
    /// Meters from the street to the largest stores, at most.
    const FAR: f32 = 110.0;
    /// Meters from the street to a shop.  The sign on the front of a closer one
    /// is as easy to read as a sign on a pole.
    const SHOP: [f32; 2] = [12.0, 38.0];
    if !matches!(
        l.kind(),
        BuildingKind::Retail | BuildingKind::Office | BuildingKind::Other
    ) {
        return None;
    }
    let w = l.front();
    let mid = plan(&w.f, w.len / 2.0, 0.0) - l.center + l.world;
    let (h, [least, most]) = match super::style(l) {
        Style::Store => (streets.front(mid, FAR)?, [6.5, FAR]),
        Style::Shop => (w.street?, SHOP),
        Style::Strip => (w.street?, [6.5, SHOP[1]]),
        Style::Other(_) => return None,
    };
    let mut rng = l.rng(500);
    if !matches!(h.class, Primary | Secondary | Trunk)
        || !(least..most).contains(&h.curb())
        || l.src.min_height > 0.5
        || fronts::covers(l.src)
        || airport::covers(l.world)
        || !rng.chance(0.85)
    {
        return None;
    }
    let back = (mid - h.point).normalize_or_zero();
    let aside = rng.range(-0.45, 0.45) * w.len;
    let stand = |out: f32, along: f32| {
        let p = h.point + back * (h.half + out) + h.dir * along;
        let hit = surface.at(p.as_dvec2(), h.z.into(), 2.0)?;
        let open = matches!(hit.ground, Ground::Land(_))
            && streets.clearance(p) > 1.0
            && !tile.props.iter().any(|q| {
                let room = match q.kind {
                    PropKind::BusStopSign { .. } | PropKind::BusShelter => 14.0,
                    PropKind::TrafficSignal | PropKind::StopSign => 8.0,
                    _ => 2.5,
                };
                Vec2::new(q.pos[0], q.pos[1]).distance(p) < room
            })
            && !tile.buildings.iter().any(|b| {
                let r = ring(&b.footprint.outer);
                contains(&r, p) || edge_distance(&r, p) < 2.5
            })
            && !tile
                .areas
                .iter()
                .any(|a| a.kind == AreaKind::Driveway && contains(&ring(&a.shape.outer), p));
        open.then(|| p.extend(hit.z as f32))
    };
    let mut outs = [2.6, 3.4, 4.2, 5.0].into_iter();
    let at = outs.find_map(|out| [aside, -aside, 0.0].into_iter().find_map(|u| stand(out, u)))?;
    Some((at, h.dir))
}

/// Feet of a tile's signs, in the world.
pub fn all(tile: &Tile, roads: &RoadGraph, surface: &TileSurface, streets: &Streets) -> Vec<Vec3> {
    let shown = super::shown(tile, streets);
    let lots = super::prepare(&shown, tile, roads, surface, streets);
    lots.iter()
        .filter_map(|l| Some(place(l, tile, streets, surface)?.0))
        .collect()
}

pub fn solid(foot: Vec3) -> Obstacle {
    let at = foot.truncate().as_dvec2();
    let z = f64::from(foot.z);
    Obstacle {
        a: at,
        b: at,
        radius: POLE.into(),
        z: (z, z + f64::from(TOP)),
        kind: ObstacleKind::Pole,
    }
}

pub fn draw(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let Some((foot, along)) = place(l, c.tile, c.streets, c.surface) else {
        return;
    };
    let foot = (foot.as_dvec3() - c.origin).as_vec3();
    let mut rng = l.rng(501);
    let p = c.palette;
    let f = Frame::facing(foot, along.y.atan2(along.x));
    let steel = Skin::new(
        p.paint,
        rng.pick(&[rgb(0x3a3c3e), rgb(0x8b8d8a), rgb(0xd8d4c8), rgb(0x6a2420)]),
    );
    b.bar(steel, &f, -POLE, POLE, -0.2, TOP, -POLE, POLE, skip::CAPS);

    let style = super::style(l);
    let store = matches!(style, Style::Store);
    let mut names: Vec<(String, Color, Font, bool)> = if store {
        let (name, hue) = industrial::store(l);
        vec![(name, hue, Font::Sans, true)]
    } else {
        let all = match style {
            Style::Strip => industrial::strip_tenants(l),
            _ => commercial::shop_tenants(l),
        };
        let rented = all.into_iter().filter(|t| !t.vacant);
        rented.map(|t| (t.name, t.hue, t.font, t.open)).collect()
    };
    names.truncate(4);
    let strip = names.len() > 1;
    let (half, row) = if store {
        (2.1, 2.2)
    } else if strip {
        (1.45, 0.72)
    } else {
        (rng.range(1.1, 1.6), rng.range(1.2, 1.7))
    };
    let rows = names.len().max(1);
    let low = TOP - row * rows as f32;
    b.bar(
        steel,
        &f,
        -half - 0.06,
        half + 0.06,
        low - 0.06,
        TOP + 0.06,
        -0.2,
        0.2,
        0,
    );
    for g in [f, f.flipped()] {
        if names.is_empty() {
            let dead = rgb(0x1a1b1d);
            b.rect(Skin::new(p.paint, dead), &g, -half, half, low, TOP, 0.205);
        }
        for (i, (name, hue, font, open)) in names.iter().enumerate() {
            let top = TOP - row * i as f32;
            let r = [top - row + 0.03, top - 0.03];
            let panel: Skin = if *open {
                p.lamp(Lamp::PanelWhite).into()
            } else {
                Skin::new(p.paint, Lamp::PanelWhite.off())
            };
            b.rect(panel, &g, -half, half, r[0], r[1], 0.205);
            if d == Detail::Far {
                continue;
            }
            // Light colors do not show on a white panel.
            let sum: u32 = hue[..3].iter().map(|&c| u32::from(c)).sum();
            let ink = if sum > 380 {
                mix(*hue, rgb(0x16171a), 0.75)
            } else {
                *hue
            };
            let lines: Vec<&str> = match name.rsplit_once(' ') {
                Some((a, z)) if !strip => vec![a, z],
                _ => vec![name.as_str()],
            };
            let line = row / (lines.len() as f32 + 0.3);
            for (k, s) in lines.iter().enumerate() {
                let font = if strip { Font::Sans } else { *font };
                let text = Text::new(font, line * 0.62, ink)
                    .align(Align::Center)
                    .ink(if *open { Ink::Lit } else { Ink::Paint });
                let v = r[1] - line * (k as f32 + 0.9);
                p.write_within(b, &g, text, [0.0, v, 0.21], half * 2.0 - 0.3, s);
            }
        }
    }
}
