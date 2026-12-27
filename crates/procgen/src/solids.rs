//! The solid things beside the roads of a tile, for
//! [`rtd_world::StreamConfig::solids`].  The shapes come from the same code as
//! the meshes, so a bus hits what the player sees.

use glam::{DVec2, DVec3};
use rtd_core::geo::TileId;
use rtd_core::world::{RoadEdge, Tile};
use rtd_world::surface::ribbon::drivable;
use rtd_world::surface::{Level, SurfaceBuilder, TileSurface};
use rtd_world::{Fixed, Obstacle, ObstacleKind};

use crate::buildings::pole;
use crate::drape::Drape;
use crate::stations::Service;
use crate::streets::Streets;
use crate::{TileInput, landmarks, median, props, stations, structures};

/// Lists what stands on a tile besides the buildings and the props.
pub fn solids(
    tile: &Tile,
    surface: &TileSurface,
    builder: &SurfaceBuilder,
    service: &Service,
) -> Fixed {
    let origin = tile.id.origin();
    let sheets = &surface.sheets;
    let drapes: Vec<(u32, Drape)> = sheets.iter().map(|s| (s.part, Drape::new(s))).collect();
    let streets = Streets::around(builder, origin);
    let mut out = props::lines::solids(tile, surface, &streets);
    out.extend(props::lots::solids(tile, &builder.roads, surface, &streets));
    let input = TileInput {
        tile,
        roads: &builder.roads,
        rails: &builder.rails,
        surface,
    };
    out.extend(props::mountain::solids(&input, builder));
    let Fixed { solids, ramps } = stations::solids(tile, surface, &streets, service);
    out.extend(solids);
    out.extend(landmarks::solids(surface));
    let poles = pole::all(tile, &builder.roads, surface, &streets);
    out.extend(poles.into_iter().map(pole::solid));
    out.extend(props::billboards::solids(tile));
    out.extend(props::grounds::solids(tile.id));
    out.extend(median::solids(builder, &drapes, origin));
    out.extend(structures::solids(
        builder,
        sheets,
        &drapes,
        &tile.areas,
        origin,
    ));
    for e in builder.edges_within(origin - REACH, origin + 512.0 + REACH) {
        let e = &builder.roads.edges[e.ix()];
        if drivable(e.class) && !e.bridge && !e.tunnel {
            slopes(&mut out, surface, e);
        }
    }
    Fixed { solids: out, ramps }
}

/// Meters from the pavement within which rock and the sides of cuts count.
const REACH: f64 = 10.0;

/// Ground beside a road which rises too steeply for a bus.
fn slopes(out: &mut Vec<Obstacle>, surface: &TileSurface, e: &RoadEdge) {
    /// Meters along the road between the places to look at.
    const STEP: f64 = 3.0;
    /// Meters outward between two heights, and the least rise between those.
    const OUT: f64 = 1.0;
    const RISE: f64 = 1.2;
    /// Height above the road where a bus meets the slope.
    const BODY: f64 = 1.0;
    /// Farthest that the slope moves sideways from one place to the next.
    const SHIFT: f64 = 1.5;
    let half = f64::from(e.width()) / 2.0;
    let mut last: [Option<(DVec3, f64)>; 2] = [None; 2];
    for (k, w) in e.points.windows(2).enumerate() {
        let [a, b] = [w[0], w[1]].map(|p| DVec3::from(p.map(f64::from)));
        let left = (b - a).truncate().normalize_or_zero().perp();
        let count = (a.distance(b) / STEP).ceil().max(1.0);
        for i in usize::from(k > 0)..=count as usize {
            let p = a.lerp(b, i as f64 / count);
            let face = |side: DVec2| {
                let height = |x: f64| {
                    let h = surface.at(p.truncate() + side * x, p.z, 40.0)?;
                    (h.level == Level::Base).then_some(h.z - p.z)
                };
                let mut before = height(half)?;
                for n in 1..=(REACH / OUT) as usize {
                    let x = half + OUT * n as f64;
                    let z = height(x)?;
                    if z > BODY && z - before > RISE {
                        let back = ((z - BODY) / (z - before)).clamp(0.0, 1.0);
                        let x = x - OUT * back;
                        return Some(((p.truncate() + side * x).extend(p.z), x));
                    }
                    before = z;
                }
                None
            };
            for (last, side) in last.iter_mut().zip([left, -left]) {
                let now = face(side);
                if let (Some((a, from)), Some((b, to))) = (*last, now)
                    && a.distance(b) < 2.0 * STEP
                    && (from - to).abs() < SHIFT
                    && TileId::containing(a.midpoint(b).truncate()) == surface.id
                {
                    out.push(Obstacle {
                        a: a.truncate(),
                        b: b.truncate(),
                        radius: 0.0,
                        z: (a.z.min(b.z), a.z.max(b.z) + 3.0),
                        kind: ObstacleKind::Slope,
                    });
                }
                *last = now;
            }
        }
    }
}
