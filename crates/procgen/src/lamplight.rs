//! What stands in the way of a tile's lamps, worked out once for the
//! renderer's map of lamp light.

use std::f32::consts::TAU;

use glam::Vec2;
use rtd_core::world::BuildingKind;
use rtd_render::{Fixed, Light};

use crate::TileInput;
use crate::kit::ring;

/// Shorter range than this leaves a lamp out of the map, which lights little
/// but the ground: signs and doors need direct light.
const SMALL: f32 = 4.0;

/// Marks lamps outdoors as fixed, except small ones, and finds the walls
/// around each.  Leave out lamps in tunnels and halls, whose light would reach
/// the street above.
pub fn fix(input: &TileInput, lights: &mut [Light]) {
    let walls: Vec<(Vec2, Vec2, Vec<Vec2>)> = input
        .tile
        .buildings
        .iter()
        .filter(|b| b.kind != BuildingKind::Shelter)
        .map(|b| {
            let r = ring(&b.footprint.outer);
            let lo = r.iter().copied().reduce(Vec2::min).unwrap_or_default();
            let hi = r.iter().copied().reduce(Vec2::max).unwrap_or_default();
            (lo, hi, r)
        })
        .collect();
    for l in lights.iter_mut().filter(|l| l.range >= SMALL) {
        let at = l.position.truncate().as_vec2();
        let mount = || {
            let z = l.position.z;
            let ground = input
                .surface
                .at(l.position.truncate(), z - 3.0, 9.0)
                .map_or(z - 4.0, |h| h.z);
            (z - ground).clamp(1.0, 20.0) as f32
        };
        let mut f = l.fixed.unwrap_or_else(|| Fixed::new(mount()));
        let mut near = [f32::MAX; 32];
        for (lo, hi, ring) in &walls {
            if at.distance(at.clamp(*lo, *hi)) > l.range {
                continue;
            }
            // Lamps under eaves and on walls stand inside the outline.
            let inside = crate::kit::contains(ring, at);
            for (i, &a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                for (k, n) in near.iter_mut().enumerate() {
                    let d = Vec2::from_angle(k as f32 / 32.0 * TAU);
                    if let Some(t) = hit(at, d, a, b)
                        && (t > 1.0 || !inside)
                    {
                        *n = n.min(t);
                    }
                }
            }
        }
        f.reach = near.map(|n| (n * 4.0).min(255.0) as u8);
        l.fixed = Some(f);
    }
}

/// Distance from `p` along `d` to a segment.
fn hit(p: Vec2, d: Vec2, a: Vec2, b: Vec2) -> Option<f32> {
    let e = b - a;
    let det = d.perp_dot(e);
    if det.abs() < 1e-6 {
        return None;
    }
    let t = (a - p).perp_dot(e) / det;
    let s = (a - p).perp_dot(d) / det;
    (t >= 0.0 && (0.0..=1.0).contains(&s)).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_stop_at_walls_in_front_only() {
        let (a, b) = (Vec2::new(4.0, -1.0), Vec2::new(4.0, 3.0));
        assert_eq!(hit(Vec2::ZERO, Vec2::X, a, b), Some(4.0));
        assert_eq!(hit(Vec2::ZERO, Vec2::NEG_X, a, b), None);
        assert_eq!(hit(Vec2::ZERO, Vec2::NEG_Y, a, b), None);
    }
}
