//! RTD's bus divisions: Platte, East Metro, and Boulder.

mod boulder;
mod east_metro;
mod hall;
mod platte;

use glam::Vec3;
use rtd_core::garages::garages;
use rtd_core::geo::TileId;
use rtd_core::world::Building;
use rtd_world::Obstacle;

use crate::props::Site;

pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    let mut out = boulder::solids(tile);
    out.extend(east_metro::solids(tile));
    out.extend(platte::solids(tile));
    out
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
