//! Where the drone can go.

use glam::{DVec2, DVec3};
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::Polygon;
use rtd_world::{ObstacleKind, World};

use super::drone::{Limit, YIELD};

/// Meters above the ground or a roof at which the drone stops, at the height of
/// someone's eyes.
pub const EYES: f64 = 1.6;
/// Meters which machines and stairs stand over the edge of a roof.
const MACHINES: f64 = 3.0;
/// Meters above the ground.
const HIGHEST: f64 = 400.0;
/// Meters from a wall.
const APART: f64 = 1.2;
/// Seconds of flight after which the land ahead must lie below the drone, the
/// speed from which on this counts, and meters to spare for each meter per
/// second above.
const SOON: [f64; 6] = [0.1, 0.2, 0.4, 0.8, 1.6, 3.2];
const HASTY: f64 = 30.0;
const SPARE: f64 = 0.02;
/// Meters from the end of the map, and tiles within which the end counts.
const MARGIN: f64 = 60.0;
const TILES: i32 = 1;

/// Elevation of the ground below `p`.
pub fn ground(world: &World, p: DVec3) -> f64 {
    let hit = world.ground_within(p.truncate(), p.z, 1.0);
    hit.map(|h| h.z)
        .or_else(|| world.horizon_height(p.truncate()))
        .unwrap_or(p.z - EYES)
}

/// Elevation of the highest roof over `p`.
pub fn roof(world: &World, p: DVec2) -> Option<f64> {
    let TileId { x, y } = TileId::containing(p);
    let around = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)));
    around
        .filter_map(|(dx, dy)| {
            world.tile(TileId {
                x: x + dx,
                y: y + dy,
            })
        })
        .flat_map(|t| &t.tile.buildings)
        .filter(|b| covers(&b.footprint, p.as_vec2().to_array()))
        .map(|b| f64::from(b.base + b.height))
        .max_by(f64::total_cmp)
}

fn covers(shape: &Polygon, p: [f32; 2]) -> bool {
    let inside = |ring: &[[f32; 2]]| {
        let mut odd = false;
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                odd ^= p[0] < x;
            }
        }
        odd
    };
    inside(&shape.outer) && !shape.holes.iter().any(|h| inside(h))
}

/// Meters within which walls count, enough to slow down from `velocity`.
pub fn walls(velocity: DVec3) -> f64 {
    velocity.length() / YIELD + 25.0
}

/// Limits from hills ahead, which a fast drone has to climb early.
pub fn rising(p: DVec3, v: DVec3, land: impl Fn(DVec2) -> f64) -> impl Iterator<Item = Limit> {
    let v = v.truncate();
    let spare = (v.length() - HASTY) * SPARE;
    let soon = SOON.into_iter().filter(move |_| spare > 0.0);
    soon.map(move |t| Limit {
        away: DVec3::Z,
        gap: p.z - land(p.truncate() + v * t) - EYES - spare,
        rate: 1.0 / t,
    })
}

/// Limits around a drone at `p` with the velocity `v` over `ground`.  A drone
/// which is `inside` of a building leaves through the roof.
pub fn around(world: &World, p: DVec3, v: DVec3, ground: f64, inside: bool) -> Vec<Limit> {
    /// Meters below a roof from which the drone is beside the building.
    const BELOW: f64 = 2.0;
    let middle = p.truncate();
    let roof = roof(world, middle).filter(|r| inside || p.z > r - BELOW);
    let floor = roof.map_or(ground, |r| (r + MACHINES).max(ground));
    // The coarse land is smooth, so the ceiling is, too.
    let land = world.horizon_height(middle).unwrap_or(ground);
    // A flight can start over a tower.  Beside the tower, the drone sinks slowly.
    let ceiling = (land + HIGHEST).max(floor + 10.0);
    let mut out = vec![
        Limit {
            away: DVec3::Z,
            gap: p.z - floor - EYES,
            rate: YIELD,
        },
        Limit {
            away: DVec3::NEG_Z,
            gap: (ceiling - p.z).max(-5.0),
            rate: YIELD,
        },
    ];
    out.extend(rising(p, v, |q| {
        world.horizon_height(q).unwrap_or(f64::MIN)
    }));
    out.extend(edges(world, middle));
    if inside {
        return out;
    }
    world.obstacles_near(middle, walls(v), |o| {
        if o.kind != ObstacleKind::Building || p.z < o.z.0 - APART || p.z > o.z.1 + MACHINES + APART
        {
            return;
        }
        let way = o.b - o.a;
        let along = (middle - o.a).dot(way) / way.length_squared().max(1e-9);
        let off = middle - (o.a + way * along.clamp(0.0, 1.0));
        out.push(Limit {
            away: off.normalize_or(DVec2::X).extend(0.0),
            gap: off.length() - o.radius - APART,
            rate: YIELD,
        });
    });
    out
}

/// The ends of the map to the east, the north, the west, and the south.
fn edges(world: &World, p: DVec2) -> impl Iterator<Item = Limit> {
    let here = TileId::containing(p);
    let low = p - here.origin();
    let sides = [
        (1, 0, TILE_SIZE - low.x),
        (0, 1, TILE_SIZE - low.y),
        (-1, 0, low.x),
        (0, -1, low.y),
    ];
    sides.into_iter().filter_map(move |(x, y, rest)| {
        let ends = |n: i32| {
            !world.covers(TileId {
                x: here.x + x * n,
                y: here.y + y * n,
            })
        };
        let n = (1..=TILES).find(|&n| ends(n))?;
        Some(Limit {
            away: DVec3::new(-f64::from(x), -f64::from(y), 0.0),
            gap: rest + f64::from(n - 1) * TILE_SIZE - MARGIN,
            rate: YIELD,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courtyards_lie_outside_of_a_building() {
        let square = |lo: f32, hi: f32| vec![[lo, lo], [hi, lo], [hi, hi], [lo, hi]];
        let shape = Polygon {
            outer: square(0.0, 10.0),
            holes: vec![square(4.0, 6.0)],
        };
        assert!(covers(&shape, [2.0, 3.0]));
        assert!(!covers(&shape, [5.0, 5.0]));
        assert!(!covers(&shape, [12.0, 5.0]));
    }
}
