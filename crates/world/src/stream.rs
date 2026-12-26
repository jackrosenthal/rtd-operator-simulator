use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use anyhow::Result;
use crossbeam_channel::{Receiver, Sender, unbounded};
use glam::{DVec2, DVec3};
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::Tile;
use rtd_core::{files, pack};
use rustc_hash::FxHashSet;

use crate::cover::correct;
use crate::obstacles::{self, Obstacle, Obstacles};
use crate::surface::{SurfaceBuilder, TileSurface};

/// Keep tiles loaded within this distance of a focus, whatever the budget.
const ESSENTIAL: f64 = 400.0;

/// What stands on a tile besides the buildings and the props.
#[derive(Default)]
pub struct Fixed {
    pub solids: Vec<Obstacle>,
    /// Ways up to the first door of a train, from the platform to the landing.
    pub ramps: Vec<Vec<DVec3>>,
}

/// Lists what stands on a tile.
pub type Solids = Arc<dyn Fn(&Tile, &TileSurface, &SurfaceBuilder) -> Fixed + Send + Sync>;

#[derive(Clone)]
pub struct StreamConfig {
    /// Tiles stay loaded until they are this many meters beyond the radius
    /// which loaded them.
    pub hysteresis: f64,
    /// Approximate memory for loaded tiles, excluding meshes.  When exceeded,
    /// the farthest tiles go first.
    pub budget_bytes: usize,
    pub threads: usize,
    /// By default, the lines of the map.
    pub solids: Solids,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            hysteresis: TILE_SIZE,
            budget_bytes: 1 << 30,
            threads: 3,
            solids: Arc::new(|tile, _, _| Fixed {
                solids: obstacles::lines(tile),
                ramps: Vec::new(),
            }),
        }
    }
}

/// A place to keep loaded: the camera, the player's vehicle, or a destination.
#[derive(Clone, Copy, Debug)]
pub struct Focus {
    pub pos: DVec2,
    /// Load tiles within this many meters.
    pub radius: f64,
}

/// One tile, ready for queries and for building meshes.
pub struct LoadedTile {
    pub tile: Arc<Tile>,
    /// The ground that queries read; draw the same triangles.
    pub surface: Arc<TileSurface>,
    pub obstacles: Obstacles,
    /// Ways up to the first door of a train, from the platform to the landing.
    pub ramps: Vec<Vec<DVec3>>,
    pub(crate) bytes: usize,
}

#[derive(Clone)]
pub enum TileEvent {
    Loaded(Arc<LoadedTile>),
    Unloaded(TileId),
}

impl LoadedTile {
    pub fn new(mut tile: Tile, builder: &SurfaceBuilder, solids: &Solids) -> Self {
        correct(&mut tile);
        let surface = builder.build(&tile);
        let Fixed { solids, ramps } = solids(&tile, &surface, builder);
        let obstacles = Obstacles::new(&tile, solids);
        let bytes = tile_bytes(&tile) + surface_bytes(&surface) + obstacles.bytes();
        Self {
            tile: Arc::new(tile),
            surface: Arc::new(surface),
            obstacles,
            ramps,
            bytes,
        }
    }

    pub fn id(&self) -> TileId {
        self.tile.id
    }
}

fn tile_bytes(t: &Tile) -> usize {
    let points = |p: &rtd_core::world::Polygon| {
        8 * (p.outer.len() + p.holes.iter().map(Vec::len).sum::<usize>())
    };
    let buildings: usize = t.buildings.iter().map(|b| 120 + points(&b.footprint)).sum();
    let areas: usize = t.areas.iter().map(|a| 64 + points(&a.shape)).sum();
    let lines: usize = t.lines.iter().map(|l| 32 + 12 * l.points.len()).sum();
    4 * t.terrain.len() + buildings + areas + lines + size_of_val(&*t.props)
}

fn surface_bytes(s: &TileSurface) -> usize {
    let sheet = |s: &crate::surface::Sheet| size_of_val(&*s.positions) + size_of_val(&*s.triangles);
    // The lookup grid is about as large as the triangles.
    let coarse = s.coarse.iter().map(sheet).sum::<usize>();
    2 * s.sheets.iter().map(sheet).sum::<usize>() + coarse
}

/// Loaded tiles in a dense array over the district.
#[derive(Clone)]
pub(crate) struct TileMap {
    min: TileId,
    width: i32,
    height: i32,
    tiles: Vec<Option<Arc<LoadedTile>>>,
}

impl TileMap {
    fn new(ids: &FxHashSet<TileId>) -> Self {
        let xs = || ids.iter().map(|t| t.x);
        let ys = || ids.iter().map(|t| t.y);
        let min = TileId {
            x: xs().min().unwrap_or(0),
            y: ys().min().unwrap_or(0),
        };
        let width = xs().max().map_or(0, |x| x - min.x + 1);
        let height = ys().max().map_or(0, |y| y - min.y + 1);
        let mut tiles = Vec::new();
        tiles.resize_with(width as usize * height as usize, || None);
        Self {
            min,
            width,
            height,
            tiles,
        }
    }

    fn slot(&self, id: TileId) -> Option<usize> {
        let (x, y) = (id.x - self.min.x, id.y - self.min.y);
        ((0..self.width).contains(&x) && (0..self.height).contains(&y))
            .then_some((y * self.width + x) as usize)
    }

    #[inline]
    pub fn get(&self, id: TileId) -> Option<&Arc<LoadedTile>> {
        self.tiles[self.slot(id)?].as_ref()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<LoadedTile>> {
        self.tiles.iter().flatten()
    }

    fn set(&mut self, id: TileId, tile: Option<Arc<LoadedTile>>) {
        if let Some(i) = self.slot(id) {
            self.tiles[i] = tile;
        }
    }
}

/// Loads tiles around focus points on background threads.
pub(crate) struct Streamer {
    pub builder: Arc<SurfaceBuilder>,
    config: StreamConfig,
    pub tiles: TileMap,
    available: FxHashSet<TileId>,
    pending: FxHashSet<TileId>,
    requests: Sender<TileId>,
    results: Receiver<(TileId, Option<LoadedTile>)>,
    bytes: usize,
    /// Tiles farther than this from every focus do not fit in the budget.
    reach: f64,
}

/// Distance from a point to the nearest part of a tile.
fn distance(id: TileId, p: DVec2) -> f64 {
    let min = id.origin();
    (min - p).max(p - min - TILE_SIZE).max(DVec2::ZERO).length()
}

fn nearest(id: TileId, focuses: &[Focus]) -> f64 {
    let d = focuses.iter().map(|f| distance(id, f.pos));
    d.fold(f64::INFINITY, f64::min)
}

impl Streamer {
    pub fn new(data_dir: PathBuf, builder: SurfaceBuilder, config: StreamConfig) -> Result<Self> {
        let mut available = FxHashSet::default();
        let dir = data_dir.join("pack/tiles");
        for name in files::list(&dir).unwrap_or_default() {
            if let Some((x, y)) = name.strip_suffix(".bin").and_then(|n| n.split_once('_'))
                && let (Ok(x), Ok(y)) = (x.parse(), y.parse())
            {
                available.insert(TileId { x, y });
            }
        }
        let builder = Arc::new(builder);
        let (requests, jobs) = unbounded::<TileId>();
        let (done, results) = unbounded();
        for i in 0..config.threads.max(1) {
            let (jobs, done) = (jobs.clone(), done.clone());
            let (builder, data_dir) = (builder.clone(), data_dir.clone());
            let solids = config.solids.clone();
            // Dropping the streamer closes `requests`, which ends the threads.
            thread::Builder::new()
                .name(format!("tiles-{i}"))
                .spawn(move || {
                    for id in jobs {
                        let tile = pack::load(&pack::tile_path(&data_dir, id))
                            .inspect_err(|e| tracing::error!("tile {id:?}: {e:#}"))
                            .ok()
                            .map(|t| LoadedTile::new(t, &builder, &solids));
                        if done.send((id, tile)).is_err() {
                            return;
                        }
                    }
                })?;
        }
        Ok(Self {
            tiles: TileMap::new(&available),
            available,
            requests,
            results,
            config,
            ..Self::idle(builder)
        })
    }

    /// Without any tiles.
    pub fn idle(builder: Arc<SurfaceBuilder>) -> Self {
        Self {
            builder,
            tiles: TileMap::new(&FxHashSet::default()),
            available: FxHashSet::default(),
            pending: FxHashSet::default(),
            requests: unbounded().0,
            results: unbounded().1,
            bytes: 0,
            reach: f64::INFINITY,
            config: StreamConfig::default(),
        }
    }

    pub fn covers(&self, id: TileId) -> bool {
        self.available.contains(&id)
    }

    pub fn update(&mut self, focuses: &[Focus], events: &mut Vec<TileEvent>) {
        while let Ok((id, tile)) = self.results.try_recv() {
            self.receive(id, tile, events);
        }
        self.unload(focuses, events);
        self.request(focuses);
    }

    /// Blocks until every tile in reach is loaded.
    pub fn finish(&mut self, focuses: &[Focus], events: &mut Vec<TileEvent>) {
        self.update(focuses, events);
        while !self.pending.is_empty() {
            let Ok((id, tile)) = self.results.recv() else {
                return;
            };
            self.receive(id, tile, events);
            self.update(focuses, events);
        }
    }

    fn receive(&mut self, id: TileId, tile: Option<LoadedTile>, events: &mut Vec<TileEvent>) {
        self.pending.remove(&id);
        match tile {
            Some(tile) => {
                let tile = Arc::new(tile);
                self.bytes += tile.bytes;
                self.tiles.set(id, Some(tile.clone()));
                events.push(TileEvent::Loaded(tile));
            }
            // Do not ask for a broken tile again.
            None => {
                self.available.remove(&id);
            }
        }
    }

    fn unload(&mut self, focuses: &[Focus], events: &mut Vec<TileEvent>) {
        let keep = |id| {
            focuses
                .iter()
                .any(|f| distance(id, f.pos) <= f.radius + self.config.hysteresis)
        };
        let mut drop: Vec<TileId> = self
            .tiles
            .iter()
            .map(|t| t.id())
            .filter(|&t| !keep(t))
            .collect();
        let freed = |ids: &[TileId]| -> usize {
            ids.iter()
                .filter_map(|&t| Some(self.tiles.get(t)?.bytes))
                .sum()
        };
        let mut bytes = self.bytes - freed(&drop);
        if bytes > self.config.budget_bytes {
            let mut rest: Vec<_> = self
                .tiles
                .iter()
                .filter(|t| keep(t.id()))
                .map(|t| (nearest(t.id(), focuses), t.id(), t.bytes))
                .collect();
            rest.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (d, id, size) in rest {
                if bytes <= self.config.budget_bytes || d <= ESSENTIAL {
                    break;
                }
                drop.push(id);
                bytes -= size;
                self.reach = d;
            }
        } else if bytes < self.config.budget_bytes / 10 * 8 {
            self.reach = f64::INFINITY;
        }
        for id in drop {
            self.tiles.set(id, None);
            events.push(TileEvent::Unloaded(id));
        }
        self.bytes = bytes;
    }

    fn request(&mut self, focuses: &[Focus]) {
        // Short queues let the nearest tiles overtake after the focus moves.
        let room = (self.config.threads.max(1) * 2).saturating_sub(self.pending.len());
        if room == 0 {
            return;
        }
        let mut wanted: Vec<(f64, TileId)> = Vec::new();
        for f in focuses {
            let min = TileId::containing(f.pos - f.radius);
            let max = TileId::containing(f.pos + f.radius);
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    let id = TileId { x, y };
                    let d = distance(id, f.pos);
                    if d <= f.radius
                        && (d < self.reach || d <= ESSENTIAL)
                        && self.available.contains(&id)
                        && !self.pending.contains(&id)
                        && self.tiles.get(id).is_none()
                    {
                        wanted.push((d, id));
                    }
                }
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, id) in wanted {
            if self.pending.len() >= self.config.threads.max(1) * 2 {
                break;
            }
            if self.pending.insert(id) && self.requests.send(id).is_err() {
                break;
            }
        }
    }
}
