//! Grass and shrubs beside streets and tracks.

use glam::{Quat, Vec2, Vec3};
use rtd_core::world::{AreaKind, COVER_CELLS};
use rtd_render::{Instance, Transform};
use rtd_world::surface::{Ground, Hit};

use super::Site;
use crate::kit::Rng;
use crate::noise::value;
use crate::trees::undergrowth::{Growth, PATCH, SHAPES};

/// How far from streets and tracks plants grow at full density.
const REACH: f32 = 70.0;
/// Below this share, only lawns grow, since tall grass covers far more pixels.
const WILD: f32 = 0.2;

/// What a spot of open land grows.
#[derive(Clone, Copy)]
enum Plot {
    Lawn,
    /// Kept short.
    Verge,
    Wild,
}

fn plot(ground: Ground, cover: Option<f32>) -> Option<Plot> {
    use AreaKind::*;
    let Ground::Land(kind) = ground else {
        return None;
    };
    if matches!(
        kind,
        Some(Water | Parking | Plaza | Platform | Driveway | Construction)
    ) {
        return None;
    }
    Some(match cover {
        Some(0.0) => return None,
        Some(c) if c > 0.5 => Plot::Lawn,
        None if !matches!(kind, Some(Grass | Scrub | Farmland | Forest)) => return None,
        _ if matches!(
            kind,
            Some(Residential | Commercial | Park | Cemetery | Sport)
        ) =>
        {
            Plot::Verge
        }
        _ => Plot::Wild,
    })
}

/// Sets grass on a square with a side of `side` meters when the whole square is
/// open land.  `curb` is the distance to the nearest pavement.
fn grass(s: &mut Site, at: Vec2, near: f32, side: f32, curb: f32) -> Option<Plot> {
    let look = |q: Vec2| -> Option<(Hit, Plot)> {
        if crate::landmarks::planned(q.as_dvec2()) {
            return None;
        }
        let hit = s.input.surface.at(q.as_dvec2(), near.into(), 6.0)?;
        let inside = (q.as_dvec2() - s.input.tile.id.origin()).as_vec2();
        let plot = plot(hit.ground, s.input.tile.cover_at(inside.x, inside.y))?;
        (!crate::stations::table_mesa::bare(q)).then_some((hit, plot))
    };
    let (center, plot) = look(at)?;
    let n = center.normal;
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let d = Vec2::new(x, y) * side * 0.43;
        let (hit, _) = look(at + d)?;
        let plane = center.z as f32 - n.truncate().dot(d) / n.z.max(0.3);
        if (hit.z as f32 - plane).abs() > 0.12 {
            return None;
        }
    }
    let mut r = Rng::at(at.x, at.y);
    let (kind, tall) = match plot {
        Plot::Lawn => (Growth::Lawn, r.range(0.8, 1.1)),
        Plot::Verge => (Growth::Lawn, r.range(1.0, 1.4)),
        Plot::Wild if s.lib.undergrowth < WILD => return Some(plot),
        Plot::Wild => {
            // Sparse where the survey shows soil.
            let inside = (at.as_dvec2() - s.input.tile.id.origin()).as_vec2();
            let lush = s.input.tile.cover_at(inside.x, inside.y).unwrap_or(1.0);
            if !r.chance(lush * 3.0) {
                return Some(plot);
            }
            // Mowers keep to the roadside.
            let mown = 1.0 - ((curb - 3.0) / 9.0).clamp(0.0, 1.0);
            let tall = 0.45 + 0.75 * value(at.as_dvec2(), 21.0, 41);
            (Growth::Prairie, tall * (1.0 - 0.65 * mown))
        }
    };
    let quarter = Quat::from_rotation_z(r.below(4) as f32 * std::f32::consts::FRAC_PI_2);
    let turn = Quat::from_rotation_arc(Vec3::Z, n) * quarter;
    let k = side / PATCH;
    let scale = Vec3::new(k, k, tall);
    let v = r.range(0.92, 1.06);
    let tint = match plot {
        Plot::Verge => [v * 1.18, v * 1.02, v],
        _ => [v; 3],
    };
    place(s, kind, at.extend(center.z as f32), turn, scale, tint);
    Some(plot)
}

fn place(s: &mut Site, kind: Growth, at: Vec3, turn: Quat, scale: Vec3, tint: [f32; 3]) {
    let mut r = Rng::at(at.x, at.y);
    // One shape per kind saves draws where plants are few.
    let shapes = if s.lib.undergrowth < WILD { 1 } else { SHAPES };
    let mesh = s.lib.growth.mesh(kind, r.below(shapes));
    let mut t = Transform::new(at.as_dvec3(), turn);
    t.scale = scale;
    let mut i = Instance::new(mesh, t);
    // The seed changes the brightness, and neighbors in a field match.
    i.seed = match kind {
        Growth::Lawn | Growth::Prairie => 0.0,
        _ => r.unit(),
    };
    i.tint = tint;
    i.cast_shadows = !matches!(kind, Growth::Lawn | Growth::Prairie);
    s.out.instances.push(i);
}

fn shrub(s: &mut Site, kind: Growth, at: Vec2, near: f32, size: f32) {
    let mut r = Rng::at(at.x, at.y);
    let z = s.ground(at, near) - 0.04;
    let turn = Quat::from_rotation_z(r.range(0.0, std::f32::consts::TAU));
    let wide = size * r.range(0.8, 1.25);
    let scale = Vec3::new(wide, wide, size * r.range(0.8, 1.15));
    let v = r.range(0.85, 1.08);
    place(s, kind, at.extend(z), turn, scale, [v; 3]);
}

pub(super) fn build(s: &mut Site) {
    let share = s.lib.undergrowth;
    if share <= 0.0 || !s.fine {
        return;
    }
    let reach = REACH * share;
    let origin = s.input.tile.id.origin().as_vec2();
    for i in 0..COVER_CELLS * COVER_CELLS {
        let (x, y) = (i % COVER_CELLS, i / COVER_CELLS);
        let at = origin + (Vec2::new(x as f32, y as f32) + 0.5) * PATCH;
        // The widest streets are 20 m from the middle to the curb.
        let street = s.streets.nearest(at, reach + 20.0, |_| true);
        if street.is_none_or(|h| h.curb() > reach) && s.streets.tracks(at, reach).is_empty() {
            continue;
        }
        let near = crate::buildings::terrain(s.input.tile, at);
        let curb = street.map_or(reach, |h| h.curb());
        let mut r = Rng::new(i as u64 ^ (at.x.to_bits() as u64) << 20);
        let spot = at + Vec2::new(r.range(-1.6, 1.6), r.range(-1.6, 1.6));
        if let Some(plot) = grass(s, at, near, PATCH, curb) {
            let chance = match plot {
                _ if share < WILD => 0.0,
                // Weeds come in drifts.
                Plot::Wild if curb < 3.0 => 0.0,
                Plot::Wild if value(at.as_dvec2(), 34.0, 42) > 0.6 => 0.4,
                Plot::Wild => 0.05,
                _ => 0.0,
            };
            if r.chance(chance) {
                shrub(s, Growth::Brush, spot, near, r.range(0.5, 1.1));
            }
            continue;
        }
        for k in 0..4 {
            let d = Vec2::new((k % 2) as f32 - 0.5, (k / 2) as f32 - 0.5) * PATCH / 2.0;
            grass(s, at + d, near, PATCH / 2.0, curb);
        }
        let hit = s.input.surface.at(spot.as_dvec2(), near.into(), 6.0);
        if let Some(hit) = hit
            && share >= WILD
            && hit.ground == (Ground::Median { planted: true })
        {
            // One kind fills a bed.
            let bed = hit.edge.map_or(0, |e| e.0);
            let (kind, size) = match bed % 2 {
                0 => (Growth::Juniper, 0.65),
                _ => (Growth::Reed, 0.7),
            };
            shrub(s, kind, spot, hit.z as f32, size);
        }
    }
}
