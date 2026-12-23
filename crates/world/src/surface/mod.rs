//! The finished ground: pavement, curbs, sidewalks, track beds, decks, and
//! terrain, as one triangle mesh per tile.  `rtd-procgen` draws the triangles,
//! and ground queries read the same ones, so wheels meet what the player sees.

mod query;

use std::sync::Arc;

use glam::{DVec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{AreaKind, EdgeIx, RailGraph, RoadGraph, Surface, Tile};

pub use query::Hit;

/// What the ground is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Road(Surface),
    /// Concrete pan between the pavement and the curb.
    Gutter,
    CurbFace,
    CurbTop,
    Sidewalk,
    /// Sloped walk from a crosswalk up to the sidewalk.
    CurbRamp,
    Tactile,
    /// Raised median, or a traffic island.
    Median {
        planted: bool,
    },
    /// Concrete slab at a bus stop.
    BusPad,
    /// Slab or panels around rails, level with the rail heads.
    TrackSlab,
    Ballast,
    /// Unpaved strip beside a road without a curb.
    Shoulder,
    Platform,
    /// Open land, by land use; `None` where the map does not say.
    Land(Option<AreaKind>),
}

/// One sheet of connected ground.  A tile has a base sheet, plus sheets for
/// bridge decks, tunnels, and walkways over or under the base.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// Meters from the tile's southwest corner; `z` is absolute.
    pub positions: Vec<Vec3>,
    pub triangles: Vec<Triangle>,
    pub level: Level,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Base,
    Bridge,
    Tunnel,
}

#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    /// Counterclockwise from above.
    pub v: [u32; 3],
    pub ground: Ground,
    /// Road the triangle belongs to.
    pub edge: Option<EdgeIx>,
}

#[derive(Clone, Debug)]
pub struct TileSurface {
    pub id: TileId,
    pub sheets: Vec<Sheet>,
    grid: query::Grid,
}

/// Lookups shared by every tile's build.
pub struct SurfaceBuilder {
    pub roads: Arc<RoadGraph>,
    pub rails: Arc<RailGraph>,
}

impl SurfaceBuilder {
    pub fn new(roads: Arc<RoadGraph>, rails: Arc<RailGraph>) -> Self {
        Self { roads, rails }
    }

    /// Runs on any thread.  Deterministic, and seamless with the neighbors.
    pub fn build(&self, tile: &Tile) -> TileSurface {
        TileSurface::new(tile.id, vec![terrain_only(tile)])
    }
}

impl TileSurface {
    pub fn new(id: TileId, sheets: Vec<Sheet>) -> Self {
        let grid = query::Grid::new(&sheets);
        Self { id, sheets, grid }
    }

    /// Ground under the world point `p` closest to the height `near`, at most
    /// `reach` above it.  Pass the height of the feet or the wheel to pick the
    /// right level at a bridge.
    pub fn at(&self, p: DVec2, near: f64, reach: f64) -> Option<Hit> {
        self.grid.at(
            &self.sheets,
            (p - self.id.origin()).as_vec2(),
            near as f32,
            reach as f32,
        )
    }
}

fn terrain_only(tile: &Tile) -> Sheet {
    use rtd_core::geo::TILE_SIZE;
    use rtd_core::world::TERRAIN_CELLS;
    let n = TERRAIN_CELLS + 1;
    let cell = (TILE_SIZE / TERRAIN_CELLS as f64) as f32;
    let positions = (0..n * n)
        .map(|i| {
            Vec3::new(
                (i % n) as f32 * cell,
                (i / n) as f32 * cell,
                tile.terrain[i],
            )
        })
        .collect();
    let mut triangles = Vec::new();
    for j in 0..TERRAIN_CELLS {
        for i in 0..TERRAIN_CELLS {
            let a = (j * n + i) as u32;
            let (b, c, d) = (a + 1, a + n as u32 + 1, a + n as u32);
            for v in [[a, b, c], [a, c, d]] {
                triangles.push(Triangle {
                    v,
                    ground: Ground::Land(None),
                    edge: None,
                });
            }
        }
    }
    Sheet {
        positions,
        triangles,
        level: Level::Base,
    }
}
