//! Turns tiles and graph edges into meshes, on worker threads.

pub mod facades;
pub mod kit;
pub mod palette;
pub mod roofs;
pub mod terrain;

use glam::DVec3;
use rtd_core::world::{RailGraph, RoadGraph, Tile};
use rtd_render::Lod;
use rtd_world::surface::TileSurface;

/// What every module reads to build one tile.
#[derive(Clone, Copy)]
pub struct TileInput<'a> {
    pub tile: &'a Tile,
    pub roads: &'a RoadGraph,
    pub rails: &'a RailGraph,
    /// Finished ground.  Stand things on `surface.at`, which knows curbs and
    /// decks, instead of on `tile.terrain`.
    pub surface: &'a TileSurface,
}

/// Mesh ready to upload, with vertices relative to `origin`.
#[derive(Clone, Debug)]
pub struct Placed {
    /// Finest first; see [`rtd_render::Uploader::upload_lods`].
    pub lods: Vec<Lod>,
    pub origin: DVec3,
    pub cast_shadows: bool,
}
