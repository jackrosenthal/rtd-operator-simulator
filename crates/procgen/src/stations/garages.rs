//! RTD's bus divisions: Platte, East Metro, and Boulder.

mod boulder;
mod east_metro;
mod floor;
mod hall;
mod platte;

use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rtd_core::garages::garages;
use rtd_core::geo::TileId;
use rtd_core::world::Building;
use rtd_world::Obstacle;

use crate::props::Site;

pub(crate) use floor::lay;

pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    let mut out = boulder::solids(tile);
    out.extend(east_metro::solids(tile));
    out.extend(platte::solids(tile));
    out
}

/// Ground of the world which buses need: their ways and lanes, the space before
/// the doors, and lots for a garage's vehicles alone.  The outlines run
/// counterclockwise.
pub(crate) fn yards() -> &'static [Vec<Vec2>] {
    /// Half the width of a way, as a coach's rear axle cuts the corners.
    const HALF: f32 = 3.6;
    /// Before a door.
    const DEEP: f32 = 12.0;
    static YARDS: LazyLock<Vec<Vec<Vec2>>> = LazyLock::new(|| {
        let strip = |a: Vec2, z: Vec2, half: f32| {
            let n = (z - a).normalize_or_zero().perp() * half;
            vec![a - n, z - n, z + n, a + n]
        };
        let ways = garages().iter().flat_map(|g| &g.ways);
        let ways = ways.flat_map(|w| w.windows(2));
        let ways = ways.map(|w| strip(w[0].as_vec2(), w[1].as_vec2(), HALF));
        let spots = garages().iter().flat_map(|g| &g.rows).flat_map(|r| {
            r.spots().map(move |s| {
                let back = s.front - s.along * r.length;
                strip(back.as_vec2(), s.front.as_vec2(), r.width() as f32 / 2.0)
            })
        });
        let doors = [&boulder::hall(), east_metro::hall(), platte::hall()].map(|h| {
            let doors = h.doors.iter().map(|d| strip(d.jambs[0], d.jambs[1], DEEP));
            doors.collect::<Vec<_>>()
        });
        let doors = doors.into_iter().flatten();
        let whole = garages().iter().filter(|g| !g.yard.is_empty());
        let whole = whole.map(|g| g.yard.iter().map(|p| p.as_vec2()).collect());
        ways.chain(spots).chain(doors).chain(whole).collect()
    });
    &YARDS
}

pub(super) fn sky(p: Vec3) -> Option<u8> {
    garages().iter().find_map(|g| hall::sky(g, p))
}

pub(super) fn replaces(b: &Building) -> bool {
    boulder::covers(b) || east_metro::covers(b) || platte::covers(b)
}

pub(super) fn build(site: &mut Site) {
    boulder::build(site);
    east_metro::build(site);
    platte::build(site);
}
