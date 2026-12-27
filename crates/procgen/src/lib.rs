//! Turns tiles and graph edges into meshes, on worker threads.

pub mod boards;
mod broadway;
pub mod buildings;
pub mod bystanders;
mod chunks;
mod clay;
mod cliffs;
pub mod clocks;
mod curbs;
pub mod drape;
pub mod facades;
mod finishes;
mod fracture;
mod front;
mod glyphs;
pub mod ground;
pub mod horizon;
pub mod kit;
pub mod lamplight;
pub mod landmarks;
mod letters;
mod mall;
pub mod markings;
pub mod median;
pub mod names;
pub mod noise;
pub mod paint;
pub mod palette;
pub mod parking;
mod passage;
mod paving;
pub mod props;
pub mod rail;
mod raster;
mod rocks;
pub mod roofs;
mod sandstone;
mod seams;
mod sight;
pub mod snow;
pub mod solids;
pub mod stations;
pub mod streets;
pub mod structures;
mod texels;
pub mod trees;
mod tunnels;
mod wear;
mod yards;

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
