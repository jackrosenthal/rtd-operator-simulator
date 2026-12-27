//! Loads the geographic packs, streams tiles, and answers spatial queries.
//!
//! One thread calls [`World::update`]; between updates, any number of threads
//! may query a shared `&World` without locks.
//!
//! ```no_run
//! # fn main() -> anyhow::Result<()> {
//! use glam::DVec2;
//! use rtd_world::{Focus, StreamConfig, World};
//!
//! let mut world = World::load(&rtd_core::pack::data_dir(), StreamConfig::default())?;
//! let focus = Focus { pos: DVec2::ZERO, radius: 2000.0 };
//! world.finish(&[focus]);
//! let ground = world.ground(DVec2::ZERO, 1580.0);
//! # Ok(())
//! # }
//! ```

mod choice;
mod cover;
mod grid;
mod lanes;
mod obstacles;
mod overhead;
mod path;
mod rail;
mod route;
mod stops;
mod stream;
pub mod surface;

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use glam::{DVec2, DVec3};
use rtd_core::geo::TileId;
use rtd_core::world::*;
use rtd_core::{files, pack};

pub use choice::{Stretch, choose_lanes};
pub use cover::correct;
pub use lanes::LaneHit;
pub use obstacles::{Obstacle, ObstacleKind, Obstacles, prop_size};
pub use overhead::Overhead;
pub use path::{ControlPoint, RoadPath, Turn};
pub use rail::{RailPath, Switch, SwitchKind, TrackPoint};
pub use route::{Driver, Route};
pub use stops::StopIndex;
pub use stream::{Fixed, Focus, LoadedTile, Solids, StreamConfig, TileEvent};
pub use surface::Hit;
pub use surface::cover::{Conditions, Cover};

/// Highest step a wheel or a foot climbs, in meters.
const STEP: f64 = 0.6;

pub struct World {
    pub roads: Arc<RoadGraph>,
    pub rails: Arc<RailGraph>,
    pub overhead: Arc<Overhead>,
    pub horizon: Arc<Horizon>,
    /// Roads which vehicles use.
    pub(crate) lanes: Arc<lanes::LaneIndex>,
    walks: Arc<lanes::LaneIndex>,
    /// Meters, per road edge.
    pub(crate) lengths: Arc<Vec<f32>>,
    stream: stream::Streamer,
}

impl World {
    /// Reads the graphs, which takes a few seconds.  Tiles load after the first
    /// [`World::update`].
    pub fn load(data_dir: &Path, config: StreamConfig) -> Result<Self> {
        let file = |name: &str| data_dir.join("pack").join(name);
        let skyline = || match file("horizon.bin") {
            path if files::exists(&path) => pack::load(&path),
            path => {
                tracing::warn!("no {}: the skyline is missing", path.display());
                Ok(Horizon::default())
            }
        };
        let (roads, rails, horizon) = std::thread::scope(|s| {
            let rails = s.spawn(|| pack::load(&file("rails.bin")));
            let horizon = s.spawn(skyline);
            let roads = pack::load(&file("roads.bin"));
            let join = "a loader thread panicked";
            (
                roads,
                rails.join().expect(join),
                horizon.join().expect(join),
            )
        });
        Self::new(roads?, rails?, horizon?, data_dir, config)
    }

    /// Uses graphs from memory, and tiles from `data_dir`.
    pub fn new(
        roads: RoadGraph,
        rails: RailGraph,
        horizon: Horizon,
        data_dir: &Path,
        config: StreamConfig,
    ) -> Result<Self> {
        let (roads, rails) = (Arc::new(roads), Arc::new(rails));
        let horizon = Arc::new(horizon);
        let (builder, lanes, walks) = std::thread::scope(|s| {
            let lanes = s.spawn(|| lanes::LaneIndex::build(&roads, |e| !is_walk(e)));
            let walks = s.spawn(|| lanes::LaneIndex::build(&roads, is_walk));
            let builder = surface::SurfaceBuilder::new(roads.clone(), rails.clone());
            let join = "a loader thread panicked";
            (
                builder,
                lanes.join().expect(join),
                walks.join().expect(join),
            )
        });
        let builder = builder.with_horizon(horizon.clone()).with_stored(data_dir);
        Ok(Self {
            lanes: Arc::new(lanes),
            walks: Arc::new(walks),
            lengths: Arc::new(lanes::lengths(&roads)),
            stream: stream::Streamer::new(data_dir.to_owned(), builder, config)?,
            horizon,
            roads,
            overhead: Arc::new(Overhead::new(&rails)),
            rails,
        })
    }

    /// The same roads and tracks without tiles, so that other threads can
    /// simulate traffic while this world streams.
    pub fn bare(&self) -> Self {
        Self {
            lanes: self.lanes.clone(),
            walks: self.walks.clone(),
            lengths: self.lengths.clone(),
            stream: stream::Streamer::idle(self.stream.builder.clone()),
            horizon: self.horizon.clone(),
            roads: self.roads.clone(),
            rails: self.rails.clone(),
            overhead: self.overhead.clone(),
        }
    }

    /// The same roads and tracks with the tiles loaded now, so that other threads
    /// can simulate traffic on the ground while this world streams.
    pub fn snapshot(&self) -> Self {
        let mut out = self.bare();
        out.stream.tiles = self.stream.tiles.clone();
        out
    }

    /// Requests and drops tiles for the current focus points, and returns what
    /// changed since the last call.  Call every frame; never blocks.
    pub fn update(&mut self, focuses: &[Focus]) -> Vec<TileEvent> {
        let mut events = Vec::new();
        self.stream.update(focuses, &mut events);
        events
    }

    /// Like [`World::update`], but waits for every tile in reach.
    pub fn finish(&mut self, focuses: &[Focus]) -> Vec<TileEvent> {
        let mut events = Vec::new();
        self.stream.finish(focuses, &mut events);
        events
    }

    pub fn tile(&self, id: TileId) -> Option<&Arc<LoadedTile>> {
        self.stream.tiles.get(id)
    }

    /// Whether the map has a tile, loaded or not.
    pub fn covers(&self, id: TileId) -> bool {
        self.stream.covers(id)
    }

    pub fn tiles(&self) -> impl Iterator<Item = &Arc<LoadedTile>> {
        self.stream.tiles.iter()
    }

    /// Ground under a wheel or a foot which was last at the elevation `near`,
    /// so a bus below a bridge stays below.  `None` where no tile is loaded.
    #[inline]
    pub fn ground(&self, p: DVec2, near: f64) -> Option<Hit> {
        self.ground_within(p, near, STEP)
    }

    /// Like [`World::ground`], accepting ground up to `reach` above `near`,
    /// e.g., to place a vehicle whose elevation is unknown.
    #[inline]
    pub fn ground_within(&self, p: DVec2, near: f64, reach: f64) -> Option<Hit> {
        let tile = self.tile(TileId::containing(p))?;
        tile.surface.at(p, near, reach)
    }

    /// Snow, ice, and water at a point which [`World::ground`] found.
    pub fn cover(&self, p: DVec2, hit: &Hit, conditions: &Conditions) -> Cover {
        self.stream.builder.cover(p, hit, conditions)
    }

    /// Lays out surfaces, and knows junctions, for `rtd-procgen`.
    pub fn surfaces(&self) -> &Arc<surface::SurfaceBuilder> {
        &self.stream.builder
    }

    /// Coarse terrain elevation, available without tiles.
    pub fn horizon_height(&self, p: DVec2) -> Option<f64> {
        let h = &*self.horizon;
        let at = (p - DVec2::from(h.origin)) / h.cell as f64;
        let (i, f) = (at.floor(), at - at.floor());
        let inside = i.x >= 0.0 && i.y >= 0.0;
        let (x, y) = (i.x as usize, i.y as usize);
        if !inside || x + 1 >= h.width as usize || y + 1 >= h.height as usize {
            return None;
        }
        let z = |x: usize, y: usize| h.elevation[y * h.width as usize + x] as f64;
        let row = |y: usize| z(x, y) + (z(x + 1, y) - z(x, y)) * f.x;
        Some(row(y) + (row(y + 1) - row(y)) * f.y)
    }

    /// Lane nearest to a point within `reach` meters, on roads near the
    /// elevation `p.z`.  With a heading, prefers lanes in that direction.
    /// `keep` selects lanes, e.g., `|_, kind| kind == LaneKind::Drive`.
    /// Leaves out ways without motor traffic; see [`World::nearest_walk`].
    pub fn nearest_lane(
        &self,
        p: DVec3,
        heading: Option<f64>,
        reach: f64,
        keep: impl Fn(EdgeIx, LaneKind) -> bool,
    ) -> Option<LaneHit> {
        self.lanes.nearest(&self.roads, p, heading, reach, keep)
    }

    /// Nearest footway, cycleway, or pedestrian street within `reach` meters.
    pub fn nearest_walk(&self, p: DVec3, reach: f64) -> Option<LaneHit> {
        self.walks.nearest(&self.roads, p, None, reach, |_, _| true)
    }

    /// Meters along an edge's `points`.
    pub fn edge_length(&self, edge: EdgeIx) -> f64 {
        self.lengths[edge.ix()] as f64
    }

    /// Ways up ramps which end within `radius` of `p`.
    pub fn ramps_near(&self, p: DVec2, radius: f64) -> impl Iterator<Item = &[DVec3]> {
        let TileId { x, y } = TileId::containing(p);
        let ids = (-1..=1).flat_map(move |dy| {
            (-1..=1).map(move |dx| TileId {
                x: x + dx,
                y: y + dy,
            })
        });
        let ramps = ids
            .filter_map(move |id| self.tile(id))
            .flat_map(|t| &t.ramps);
        let ends =
            move |w: &&Vec<DVec3>| w.last().is_some_and(|q| q.truncate().distance(p) < radius);
        ramps.filter(ends).map(Vec::as_slice)
    }

    /// Visits each building wall, barrier, and post within `radius` of `p` in
    /// the loaded tiles once.
    pub fn obstacles_near(&self, p: DVec2, radius: f64, mut f: impl FnMut(&Obstacle)) {
        let TileId { x, y } = TileId::containing(p);
        // A building belongs to one tile, but may reach into the next.
        for dy in -1..=1 {
            for dx in -1..=1 {
                let Some(t) = self.tile(TileId {
                    x: x + dx,
                    y: y + dy,
                }) else {
                    continue;
                };
                let o = &t.obstacles;
                if (o.min - radius).cmple(p).all() && (o.max + radius).cmpge(p).all() {
                    o.near(p, radius, &mut f);
                }
            }
        }
    }
}

/// Closed to motor traffic, except the odd delivery.
fn is_walk(e: &RoadEdge) -> bool {
    matches!(
        e.class,
        RoadClass::Pedestrian | RoadClass::Cycleway | RoadClass::Footway
    )
}

/// `a - b`, wrapped to within half a turn.
pub(crate) fn angle_between(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(std::f64::consts::TAU);
    if d > std::f64::consts::PI {
        d - std::f64::consts::TAU
    } else {
        d
    }
}
