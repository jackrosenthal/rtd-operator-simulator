//! Ground, buildings, furniture, and landmarks around the camera, built on
//! worker threads.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use glam::{Affine3A, DVec2, DVec3};
use jiff::ToSpan;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::Tile;
use rtd_passengers::{Fixture, FixtureKind};
use rtd_procgen::boards::Departure;
use rtd_procgen::bystanders::Bystander;
use rtd_procgen::facades::Detail;
use rtd_procgen::horizon::{Backdrop, Budget, Dress, SnowLine};
use rtd_procgen::landmarks::{self, Now, Show, Stand, Status};
use rtd_procgen::names::Line;
use rtd_procgen::paint::GroundMaterials;
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Furniture, Library, Rest, RestKind, Screen};
use rtd_procgen::stations::Service;
use rtd_procgen::streets::Streets;
use rtd_procgen::{Placed, TileInput, buildings, ground, kit, snow};
use rtd_render::{
    Bounds, Instance, InstanceId, Light, LightId, Lod, Mark, MeshData, MeshHandle, Scene, Settings,
    Transform, Uploader,
};
use rtd_schedule::Schedule;
use rtd_traffic::{Curbs, Door};
use rtd_world::surface::SurfaceBuilder;
use rtd_world::{Conditions, LoadedTile, TileEvent, World};
use rustc_hash::{FxHashMap, FxHashSet};

use super::bars::Bars;
use super::clocks::Clocks;
use super::departures;
use super::doors::Doors;
use super::outdoors::Outdoors;
use super::parked::Room;
use super::signals::Signals;

/// Landmarks smaller than this fraction of their distance are left out.
const TINY: f64 = 0.004;
/// Length of a shadow which matters, in heights of the landmark.
const SHADOW: f64 = 4.0;
/// Landmarks farther away share a mesh with others in their area, or draw
/// all of their pieces as one.
const JOINED: f64 = 3000.0;
/// Side of such an area.  One has its middle downtown.
const AREA: f64 = 5000.0;
/// Head start for joining, so that a landmark does not join and leave by turns.
const APART: f64 = 1.15;
/// Landmarks farther away glow, but cast no light.
const LIT: f64 = 2000.0;
/// Meters from which on tiles take turns to switch their lamps, and tiles per frame.
const TURNS: (f64, usize) = (1000.0, 2);
/// Radius of the blocks that small detail on the ground comes in.
const BLOCK: f64 = 90.0;
/// Head start for finer meshes.
const EARLY: f64 = 60.0;
/// 1/tan(fov/2), with which the renderer turns the radius over the distance
/// into the size that chooses a level.
pub const ZOOM: f64 = 1.8;
/// Rings of tiles to look at for the edge of the loaded land.
const FARTHEST: i32 = 24;
/// Signals and gates farther away keep still.
const WATCHED: f64 = 450.0;

/// What the tiles of one day have in common.
struct Stock {
    library: Library,
    streets: Streets,
    service: Service,
    schedule: Arc<Schedule>,
    curbs: Curbs,
    surfaces: Arc<SurfaceBuilder>,
    backdrop: Arc<Backdrop>,
    paint: Arc<GroundMaterials>,
    landmarks: Arc<landmarks::Materials>,
}

/// A mesh, the origin, whether shadows fall, and the label in the scene.
type Mesh = (MeshHandle, DVec3, bool, &'static str);

struct Scenery {
    /// Frees the trees and furniture when dropped.
    stock: Arc<Stock>,
    meshes: Vec<Mesh>,
    furniture: Furniture,
    doors: Vec<Door>,
    /// Only when asked for.
    room: Option<Arc<Room>>,
}

enum Product {
    Stock(Arc<Stock>),
    Ground(TileId, Detail, Vec<Mesh>),
    Scenery(TileId, Detail, Box<Scenery>),
    /// What lies on a tile's roads since a change of the weather.
    Snow(TileId, Winter, Vec<Mesh>),
    /// With the tiles left out.
    Horizon(Mesh, Season, Arc<Dress>, FxHashSet<TileId>),
    Landmark(usize, Monument),
    Skyline(Area, Skyline),
}

type Area = (i32, i32);

/// The new mesh of an area.
struct Skyline {
    /// The landmarks within, in order.
    members: Vec<usize>,
    mesh: Option<Mesh>,
    /// Models of those which leave the mesh.
    apart: Vec<(usize, Monument)>,
}

/// The distant landmarks of an area, in one mesh.
#[derive(Default)]
struct Joined {
    members: Vec<usize>,
    shown: Owned,
    /// Whether a new mesh is on the way.
    ordered: bool,
}

/// What the land in the distance depends on: the camera's tile, the rings of
/// loaded tiles around, the season, and how often the height of the camera's
/// view doubles, if the camera stays over the tile.
type Distance = (TileId, i32, Season, Option<u32>);

/// Streets, day of the year, tenths of fresh snow, and whether the camera flies,
/// for which the land in the distance is painted.
type Season = (Key, u32, bool);

/// The weather that snow was built for, and the finest level, or `None` where
/// the snow is too far away to show.
type Winter = (u32, Option<Detail>);

/// What a worker finished, with the epoch which ordered the work, and the
/// moment by which the graphics card holds the meshes.
type Parcel = (u32, Mark, Product);

/// Streets and day of the year of a stock.
type Key = (usize, u32);
type Owned = Vec<(InstanceId, MeshHandle)>;

struct Dressing {
    stock: Arc<Stock>,
    meshes: Owned,
    instances: Vec<InstanceId>,
    always: Vec<LightId>,
    /// Street lamps, and whether they are on.
    lamps: Vec<InstanceId>,
    glowing: bool,
    /// Panes with daylight behind, and how bright they are.
    daylight: (Vec<InstanceId>, f32),
    lights: Vec<Light>,
    shining: Vec<LightId>,
    signals: Signals,
    leaves: Doors,
    clocks: Clocks,
    rests: Vec<Rest>,
    screens: Vec<Screen>,
    bystanders: Vec<Bystander>,
    doors: Vec<Door>,
}

struct Entry {
    tile: Arc<LoadedTile>,
    /// Elevation of the highest roof.
    top: f64,
    ground: Option<Owned>,
    scenery: Option<Dressing>,
    /// Where cars park.  The same at every detail.
    room: Option<Arc<Room>>,
    /// Details of the ground and the scenery that were last asked for.
    paved: Option<Detail>,
    asked: Option<Detail>,
    snow: Option<Owned>,
    /// What snow was last asked for.
    winter: Winter,
}

impl Entry {
    fn ready(&self) -> bool {
        self.ground.is_some() && self.scenery.is_some() && self.snow.is_some()
    }
}

struct Monument {
    /// Whether the model stands on loaded ground.
    settled: bool,
    /// Meters from the camera at which the model has the right levels, for a
    /// `Tiles::fineness`.
    range: Range<f64>,
    fineness: f64,
    meshes: Vec<Mesh>,
    lights: Vec<Light>,
    always: Vec<Light>,
    clocks: Clocks,
    shows: Vec<(MeshHandle, DVec3, Show)>,
}

#[derive(Default)]
struct Landmark {
    settled: bool,
    range: Range<f64>,
    fineness: f64,
    /// Whether a model is on the way.
    ordered: bool,
    shown: Owned,
    lights: Vec<Light>,
    shining: Vec<LightId>,
    /// Lamps along ways through, lit all day.
    always: Vec<Light>,
    burning: Vec<LightId>,
    clocks: Clocks,
    /// Rides and lamps that follow the opening hours, and the moment that
    /// they show.
    stands: Vec<Stand>,
    showing: Option<Now>,
}

pub struct Tiles {
    palette: Arc<Palette>,
    paint: Arc<GroundMaterials>,
    monuments: Arc<landmarks::Materials>,
    pool: Arc<rayon::ThreadPool>,
    /// More workers, for land which is needed at once.
    pub helpers: Option<rayon::ThreadPool>,
    /// What no worker has begun.
    jobs: (Sender<Job>, Receiver<Job>),
    stock: Option<Arc<Stock>>,
    key: Option<Key>,
    /// Counts sessions, so that late products of the last one are dropped.
    epoch: Arc<AtomicU32>,
    done: (Sender<Parcel>, Receiver<Parcel>),
    /// The next product, while the meshes are on the way.
    held: Option<Parcel>,
    entries: FxHashMap<TileId, Entry>,
    landmarks: FxHashMap<usize, Landmark>,
    skylines: FxHashMap<Area, Joined>,
    building_landmarks: usize,
    now: Now,
    /// What the screens list, and the minute for which that holds.
    next: (i64, Vec<Departure>),
    /// Conditions on the roads, and a count of their changes.
    winter: (Conditions, u32),
    horizon: Option<(InstanceId, MeshHandle)>,
    distance: Option<Distance>,
    dress: Option<(Season, Arc<Dress>)>,
    /// Whether a worker shapes the horizon.
    shaping: bool,
    /// Whether workers go on however much waits for the graphics card.
    rushed: Arc<AtomicBool>,
    /// Scales the distances at which detail drops, as `Settings::lod_bias`
    /// does in the renderer.
    pub fineness: f64,
    /// Whether street furniture came or went since `fixtures`.
    refurnished: bool,
    /// The camera's elevation.
    pub height: f64,
    /// Whether lamps in the distance wait for their turn.
    dim: bool,
    /// Meters per second at which the camera flies.
    pub speed: f64,
    /// Meters which a fast camera adds to the distances that choose the detail.
    pub blur: f64,
    /// Tiles for which the land in the distance has a hole.
    hole: FxHashSet<TileId>,
    /// Tiles which the world dropped, but which still fill that hole.
    leaving: FxHashSet<TileId>,
    /// Where a camera on a known path goes.  Detail then follows the path
    /// instead of the camera, so that no mesh changes on the way.
    pub path: Vec<DVec2>,
    /// Scales the distance of landmarks for a lens longer than the usual one,
    /// e.g., 0.7 at 43 degrees.
    pub lens: f64,
    /// Whether such a camera sees anything of a circle on the ground, however
    /// far away.
    pub sight: Option<Sight>,
    bars: Bars,
}

/// Meters over the ground up to which a camera sees the land in the distance.
const HIGH: f64 = 30.0;

/// Meters per second from which on a camera leaves tiles faster than the land in
/// the distance can follow, and tiles between two such lands.
pub const RUSH: f64 = 100.0;
const LEAP: u32 = 3;

/// Heights of the sun, as a sine, between which the street lamps come on.
const LAMPS: [f32; 2] = [-0.035, 0.01];

/// Takes the center and the radius.
type Sight = Box<dyn Fn(DVec2, f64) -> bool + Send>;
type Job = Box<dyn FnOnce() + Send>;

/// Bytes of finished meshes which may wait for the graphics card.
const BACKLOG: u64 = 256 << 20;

/// The detail at `d` meters, given the limits of `Near` and `Middle`.  A tile
/// which had more detail keeps that for a while.
fn choose(had: Option<Detail>, d: f64, [near, middle]: [f64; 2]) -> Detail {
    let slack = |detail| {
        if had.is_some_and(|h| h <= detail) {
            1.3
        } else {
            1.0
        }
    };
    if d < near * slack(Detail::Near) {
        Detail::Near
    } else if d < middle * slack(Detail::Middle) {
        Detail::Middle
    } else {
        Detail::Far
    }
}

/// The finest level which can show `d` meters from the origin, and the
/// distances for which that stays the right one to start from.
fn levels(lods: &[Lod], d: f64, fineness: f64) -> (usize, Range<f64>) {
    let all = lods.iter().map(|l| l.mesh.bounds());
    let bounds = all.fold(Bounds::EMPTY, Bounds::union);
    let mut start = 0.0;
    for (i, lod) in lods.iter().enumerate().take(lods.len() - 1) {
        let size = f64::from(lod.screen_size) / (ZOOM * fineness);
        // Levels for more than the largest size never show.
        if size > 1.0 {
            continue;
        }
        let (radius, off) = (bounds.radius(), bounds.center().length());
        let reach = f64::from(radius) / size + f64::from(off) + EARLY;
        if d < reach {
            return (i, start..reach * 1.3);
        }
        start = reach;
    }
    (lods.len() - 1, start..f64::MAX)
}

fn key(world: &World, out: &Outdoors<'_>) -> Key {
    let streets = Arc::as_ptr(world.surfaces()) as usize;
    (streets, out.date.day_of_year() as u32)
}

impl Tiles {
    pub fn new(palette: Arc<Palette>) -> Self {
        let up = palette.uploader();
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        Self {
            paint: Arc::new(GroundMaterials::new(up)),
            monuments: Arc::new(landmarks::Materials::new(up, &palette)),
            pool: Arc::new(
                rayon::ThreadPoolBuilder::new()
                    .num_threads((threads / 4).clamp(1, 6))
                    .thread_name(|i| format!("scenery-{i}"))
                    .build()
                    .expect("worker threads"),
            ),
            palette,
            stock: None,
            key: None,
            epoch: Arc::default(),
            done: unbounded(),
            helpers: None,
            jobs: unbounded(),
            held: None,
            entries: FxHashMap::default(),
            landmarks: FxHashMap::default(),
            skylines: FxHashMap::default(),
            building_landmarks: 0,
            now: Now {
                program: None,
                seconds: 0.0,
                dark: false,
            },
            next: (i64::MIN, Vec::new()),
            winter: (Conditions::default(), 0),
            horizon: None,
            distance: None,
            dress: None,
            shaping: false,
            fineness: 1.0,
            refurnished: false,
            bars: Bars::default(),
            height: 0.0,
            dim: false,
            speed: 0.0,
            blur: 0.0,
            hole: FxHashSet::default(),
            leaving: FxHashSet::default(),
            rushed: Arc::default(),
            path: Vec::new(),
            lens: 1.0,
            sight: None,
        }
    }

    /// Empty land with the same materials and workers.
    pub fn beside(&self) -> Self {
        Self {
            palette: self.palette.clone(),
            paint: self.paint.clone(),
            monuments: self.monuments.clone(),
            pool: self.pool.clone(),
            stock: self.stock.clone(),
            key: self.key,
            epoch: Arc::default(),
            done: unbounded(),
            helpers: None,
            jobs: unbounded(),
            held: None,
            entries: FxHashMap::default(),
            landmarks: FxHashMap::default(),
            skylines: FxHashMap::default(),
            building_landmarks: 0,
            now: self.now,
            next: self.next.clone(),
            winter: (Conditions::default(), 0),
            horizon: None,
            distance: None,
            dress: self.dress.clone(),
            shaping: false,
            fineness: self.fineness,
            refurnished: false,
            bars: Bars::default(),
            height: self.height,
            dim: false,
            speed: 0.0,
            blur: 0.0,
            hole: FxHashSet::default(),
            leaving: FxHashSet::default(),
            rushed: Arc::default(),
            path: Vec::new(),
            lens: 1.0,
            sight: None,
        }
    }

    /// Prepares for the day, and returns whether that is done.
    pub fn stocked(&mut self, scene: &mut Scene, out: &Outdoors<'_>, quality: &Settings) -> bool {
        self.prepare(out, quality);
        while let Some(p) = self.arrived() {
            self.take(scene, p);
        }
        self.stock.is_some()
    }

    /// Takes over what `other` prepared for a day.
    pub fn borrow(&mut self, other: &Self) {
        (self.stock, self.key) = (other.stock.clone(), other.key);
        self.dress = other.dress.clone();
    }

    /// Frees what the workers still finish after [`Tiles::clear`].  Waits for
    /// them.
    pub fn dispose(self) {
        let up = self.palette.uploader().clone();
        let (orders, done) = self.done;
        drop(orders);
        for (_, _, product) in self.held.into_iter().chain(done) {
            discard(&up, product);
        }
    }

    /// Whether everything around the camera stands.
    pub fn settled(&self) -> bool {
        self.stock.is_some()
            && self.waiting() == 0
            && self.building_landmarks == 0
            && !self.shaping
            && !self.dim
            && self.distance.is_some()
    }

    /// Meters from a tile to the camera, or to the camera's path.
    fn range(&self, id: TileId, eye: DVec2) -> f64 {
        let path = self.path.iter().map(|p| away(id, *p));
        path.min_by(f64::total_cmp).unwrap_or_else(|| away(id, eye))
    }

    /// Tiles which still lack a mesh.
    pub fn waiting(&self) -> usize {
        self.entries.values().filter(|e| !e.ready()).count()
    }

    /// Whether a tile has the ground and the buildings, at any detail.
    pub fn stands(&self, id: TileId) -> bool {
        let entry = self.entries.get(&id);
        entry.is_some_and(|e| e.ground.is_some() && e.scenery.is_some())
    }

    /// Tiles with ground.
    pub fn paved(&self) -> usize {
        self.entries.values().filter(|e| e.ground.is_some()).count()
    }

    /// Takes loaded tiles, and brings everything up to date for the camera.
    pub fn update(
        &mut self,
        scene: &mut Scene,
        out: &Outdoors<'_>,
        quality: &Settings,
        eye: DVec2,
        dt: f32,
        events: Vec<TileEvent>,
    ) {
        self.prepare(out, quality);
        for e in events {
            match e {
                TileEvent::Loaded(tile) => {
                    let id = tile.id();
                    self.unload(scene, id);
                    let entry = Entry {
                        top: top(&tile.tile),
                        tile,
                        ground: None,
                        scenery: None,
                        room: None,
                        paved: None,
                        asked: None,
                        snow: None,
                        winter: (0, None),
                    };
                    self.entries.insert(id, entry);
                }
                // Until the next land, nothing else covers the ground there.
                TileEvent::Unloaded(id) if self.hole.contains(&id) => {
                    self.leaving.insert(id);
                }
                TileEvent::Unloaded(id) => self.unload(scene, id),
            }
        }
        // A few per frame, so that a burst of tiles does not stall a frame.
        for _ in 0..3 {
            let Some(product) = self.arrived() else {
                break;
            };
            self.take(scene, product);
        }
        self.change(out);
        self.now = now(out, scene);
        let minute = (scene.environment.unix_time / 60.0).floor() as i64;
        if self.next.0 != minute && self.lists() {
            self.next = (minute, departures::next(out));
        }
        self.refine(eye);
        self.survey(scene, eye);
        self.light(scene, eye);
        self.shape(eye, scene.aloft);
        if let (Some(stock), Some(traffic)) = (&self.stock, out.traffic) {
            if let Some(world) = out.world {
                self.bars.update(scene, &stock.library, world, traffic, eye);
            }
            for (id, e) in &mut self.entries {
                if let Some(s) = &mut e.scenery
                    && !s.signals.is_empty()
                    && away(*id, eye) < WATCHED
                {
                    s.signals
                        .update(scene, &stock.library, traffic, out.pulse, dt);
                }
            }
        }
    }

    /// Waits for everything in view, for screenshots and loading screens.
    pub fn finish(&mut self, scene: &mut Scene, eye: DVec2) {
        // No frame takes meshes to the graphics card meanwhile.
        self.rushed.store(true, Ordering::Relaxed);
        self.finish_all(scene, eye);
        self.rushed.store(false, Ordering::Relaxed);
    }

    fn finish_all(&mut self, scene: &mut Scene, eye: DVec2) {
        loop {
            self.refine(eye);
            self.survey(scene, eye);
            if self.waiting() == 0 {
                self.shape(eye, scene.aloft);
            }
            if self.waiting() == 0 && self.building_landmarks == 0 && !self.shaping {
                break;
            }
            let next = self.held.take();
            let Some(product) = next.or_else(|| self.done.1.recv().ok()) else {
                return;
            };
            self.take(scene, product);
        }
        self.light(scene, eye);
    }

    pub fn clear(&mut self, scene: &mut Scene) {
        self.bars.clear(scene);
        for id in self.entries.keys().copied().collect::<Vec<_>>() {
            self.unload(scene, id);
        }
        for (_, l) in self.landmarks.drain() {
            remove_landmark(scene, &self.palette, l);
        }
        for (_, j) in self.skylines.drain() {
            remove(scene, self.palette.uploader(), j.shown);
        }
        if let Some(h) = self.horizon.take() {
            remove(scene, self.palette.uploader(), vec![h]);
        }
        self.hole.clear();
        self.building_landmarks = 0;
        self.distance = None;
        self.shaping = false;
        self.epoch.fetch_add(1, Ordering::Relaxed);
    }

    /// Whether the stock is ready, and belongs to the day.
    pub fn suits(&self, out: &Outdoors<'_>) -> bool {
        self.stock.is_some() && out.world.is_some_and(|w| self.key == Some(key(w, out)))
    }

    fn prepare(&mut self, out: &Outdoors<'_>, quality: &Settings) {
        let Some(world) = out.world else { return };
        let key = key(world, out);
        if self.key == Some(key) {
            return;
        }
        let day = key.1;
        let same = self.key.is_some_and(|k| k.0 == key.0);
        self.key = Some(key);
        let old = self.stock.take().filter(|_| same);
        let backdrop = old.map(|s| s.backdrop.clone());
        let surfaces = world.surfaces().clone();
        let horizon = world.horizon.clone();
        let (palette, paint) = (self.palette.clone(), self.paint.clone());
        let landmarks = self.monuments.clone();
        let schedule = out.schedule.clone();
        let quality = quality.clone();
        self.order(true, "stock", move || {
            let up = palette.uploader().clone();
            let ((library, backdrop), (streets, (service, curbs))) = rayon::join(
                || {
                    rayon::join(
                        || Library::new(palette, day).thinned(&quality),
                        || {
                            let budget = Budget::new(quality.lod_bias);
                            let new = || Arc::new(Backdrop::new(horizon, &surfaces, budget, &up));
                            backdrop.unwrap_or_else(new)
                        },
                    )
                },
                || {
                    rayon::join(
                        || Streets::new(&surfaces.roads, &surfaces.rails),
                        || {
                            let net = &schedule.net;
                            let curbs = || Curbs::new(surfaces.roads.clone(), net);
                            let service = || {
                                let mut service = Service::new(net);
                                let posted = schedule.posted(&surfaces.rails);
                                service.limits.clone_from(&posted.signs);
                                service
                            };
                            rayon::join(service, curbs)
                        },
                    )
                },
            );
            Product::Stock(Arc::new(Stock {
                library,
                streets,
                service,
                schedule,
                curbs,
                surfaces,
                backdrop,
                paint,
                landmarks,
            }))
        });
    }

    /// Hands a job to the workers, who skip the job after [`Tiles::clear`],
    /// unless `always`.
    fn order(
        &self,
        always: bool,
        what: &'static str,
        job: impl FnOnce() -> Product + Send + 'static,
    ) {
        let (tx, now) = (self.done.0.clone(), self.epoch.clone());
        let epoch = now.load(Ordering::Relaxed);
        let stale = move || !always && now.load(Ordering::Relaxed) != epoch;
        let (up, rushed) = (self.palette.uploader().clone(), self.rushed.clone());
        let job: Job = Box::new(move || {
            // Finished meshes fill the memory when the graphics card falls
            // behind.
            while up.pending() > BACKLOG && !rushed.load(Ordering::Relaxed) && !stale() {
                std::thread::sleep(Duration::from_millis(4));
            }
            if stale() {
                return;
            }
            let began = Instant::now();
            let product = job();
            tracing::debug!(what, seconds = began.elapsed().as_secs_f32(), "built");
            let _ = tx.send((epoch, up.mark(), product));
        });
        let _ = self.jobs.0.send(job);
        // Whichever worker is free first takes the job.
        for pool in [Some(&*self.pool), self.helpers.as_ref()]
            .into_iter()
            .flatten()
        {
            let jobs = self.jobs.1.clone();
            pool.spawn_fifo(move || {
                if let Ok(job) = jobs.try_recv() {
                    job();
                }
            });
        }
    }

    /// Doubles the workers until `helpers` is cleared.
    pub fn hurry(&mut self) {
        let helpers = rayon::ThreadPoolBuilder::new()
            .num_threads(self.pool.current_num_threads())
            .thread_name(|i| format!("helper-{i}"))
            .build();
        self.helpers = helpers.ok();
    }

    /// Notices changes of the weather that show on the ground.
    fn change(&mut self, out: &Outdoors<'_>) {
        let c = out.weather.conditions(out.time);
        let step = |v: f32, size: f32| (v / size).round() * size;
        let c = Conditions {
            wet: step(c.wet, 0.25),
            snow: step(c.snow, 0.01),
            plowed: step(c.plowed, 0.1),
            sanded: step(c.sanded, 0.1),
            temperature: step(c.temperature, 3.0),
        };
        let bare = |c: &Conditions| c.snow == 0.0;
        if self.winter.1 == 0 || c != self.winter.0 && !(bare(&c) && bare(&self.winter.0)) {
            self.winter = (c, self.winter.1 + 1);
        }
    }

    /// Asks for the land beyond the loaded tiles.
    fn shape(&mut self, eye: DVec2, aloft: f32) {
        let (false, Some(stock), Some(key)) = (self.shaping, self.stock.clone(), self.key) else {
            return;
        };
        let center = TileId::containing(eye);
        let rushing = self.speed > RUSH;
        let far = |d: &Distance| {
            let (dx, dy) = (center.x.abs_diff(d.0.x), center.y.abs_diff(d.0.y));
            dx.max(dy) >= LEAP
        };
        if rushing && self.distance.as_ref().is_some_and(|d| !far(d)) {
            return;
        }
        let paved = |id: TileId| {
            self.entries.get(&id).is_some_and(|e| e.ground.is_some()) && !self.leaving.contains(&id)
        };
        let loaded = |dx: i32, dy: i32| {
            let id = TileId {
                x: center.x + dx,
                y: center.y + dy,
            };
            // Nobody notices land missing behind the camera.
            self.sight
                .as_ref()
                .is_some_and(|sees| !sees(id.origin() + TILE_SIZE / 2.0, TILE_SIZE * 0.71))
                || paved(id)
        };
        let ring = |n: i32| (-n..=n).all(|i| [-n, n].iter().all(|&m| loaded(i, m) && loaded(m, i)));
        let rings = (0..FARTHEST).take_while(|&n| ring(n)).count() as i32;
        let fresh = (self.winter.0.snow * 9.0).min(0.9);
        let up = self.up(&stock, eye);
        let doubled = (up / HIGH).log2().ceil().clamp(0.0, 12.0) as u32;
        // The way of a camera on a path may leave the tile.
        let stays = self.path.is_empty() && !rushing;
        let above = stays.then(|| HIGH * f64::from(1 << doubled));
        let season = (key, (fresh * 10.0) as u32, aloft > 1.0);
        let distance = (center, rings, season, above.map(|_| doubled));
        if self.distance == Some(distance) {
            return;
        }
        let near = (-rings..=rings).flat_map(|y| (-rings..=rings).map(move |x| (x, y)));
        let inner = near.filter(|(x, y)| x.abs().max(y.abs()) < rings);
        let hole: FxHashSet<TileId> = inner
            .map(|(x, y)| TileId {
                x: center.x + x,
                y: center.y + y,
            })
            .chain(self.entries.keys().copied().filter(|&id| paved(id)))
            .collect();
        // Until the new land shows, tiles of either hole stay.
        self.hole.extend(&hole);
        self.distance = Some(distance);
        self.shaping = true;
        let old = self.dress.clone().filter(|d| d.0 == season);
        let budget = Budget::new(1.0 / self.fineness as f32);
        self.order(false, "horizon", move || {
            let line = SnowLine {
                fresh,
                ..SnowLine::typical(key.1)
            };
            let dress =
                old.map_or_else(|| Arc::new(stock.backdrop.dress(&line, season.2)), |d| d.1);
            let far = (stock.backdrop).build(center, &hole, above, &dress, budget, &stock.paint);
            let mesh = stock
                .library
                .palette
                .uploader()
                .upload_close_lods(&far.lods, 1);
            let mesh = (mesh, far.origin, false, "horizon");
            Product::Horizon(mesh, season, dress, hole)
        });
    }

    /// Meters from the ground to the camera.
    fn up(&self, stock: &Stock, eye: DVec2) -> f64 {
        self.height - f64::from(stock.backdrop.ground(eye))
    }

    /// Meters within which the ground has the fine pavement, and the levels
    /// for near by.
    fn paving(&self) -> [f64; 2] {
        [ground::FINE, ground::LOCAL].map(|reach| self.block(reach))
    }

    /// Meters from a tile at which the renderer changes the level of a block
    /// which has that level up to `reach`.
    fn block(&self, reach: f32) -> f64 {
        (f64::from(reach) + BLOCK) * self.fineness + EARLY
    }

    /// Asks for finer ground and scenery where the camera comes close.
    fn refine(&mut self, eye: DVec2) {
        let Some(stock) = self.stock.clone() else {
            return;
        };
        let near = f64::from(buildings::NEAR) * self.fineness;
        let middle = f64::from(buildings::MIDDLE) * self.fineness;
        let paving = self.paving();
        let drifts = snow::REACH.map(|r| self.block(r));
        let mut grounds = Vec::new();
        let mut orders = Vec::new();
        let mut snow = Vec::new();
        let mut ranges = FxHashMap::default();
        for &id in self.entries.keys() {
            ranges.insert(id, self.range(id, eye));
        }
        // A camera on a path keeps the detail for the lowest part of the path.
        let up = if self.path.is_empty() {
            self.up(&stock, eye).max(0.0)
        } else {
            0.0
        };
        for (&id, e) in &mut self.entries {
            let d = ranges[&id].hypot(up);
            let cover = (d < drifts[2]).then(|| choose(e.winter.1, d, [drifts[0], drifts[1]]));
            if e.winter != (self.winter.1, cover) {
                e.winter = (self.winter.1, cover);
                snow.push((d, id, e.winter, e.tile.clone()));
            }
            let paved = choose(e.paved, d.hypot(self.blur), paving);
            if e.paved != Some(paved) {
                e.paved = Some(paved);
                grounds.push((d, id, paved, e.tile.clone()));
            }
            let d = ranges[&id].hypot(up.min((self.height - e.top).max(0.0)));
            let detail = choose(e.asked, d.hypot(self.blur), [near, middle]);
            if e.asked != Some(detail) {
                e.asked = Some(detail);
                orders.push((d, id, detail, e.tile.clone(), e.room.is_none()));
            }
        }
        grounds.sort_by(|a, b| a.0.total_cmp(&b.0));
        orders.sort_by(|a, b| a.0.total_cmp(&b.0));
        snow.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, id, detail, tile) in grounds {
            let stock = stock.clone();
            self.order(false, "ground", move || {
                let input = stock.input(&tile);
                let placed = if stock.backdrop.claims(id) {
                    Vec::new()
                } else {
                    ground::build(&input, &stock.surfaces, &stock.paint, detail)
                };
                let up = stock.library.palette.uploader();
                Product::Ground(id, detail, upload(up, &placed, "ground"))
            });
        }
        for (_, id, winter, tile) in snow {
            let (stock, conditions) = (stock.clone(), self.winter.0);
            self.order(false, "snow", move || {
                let build = |detail| {
                    let input = stock.input(&tile);
                    snow::build(&input, &stock.surfaces, &conditions, &stock.paint, detail)
                };
                let shown = winter.1.filter(|_| !stock.backdrop.claims(id));
                let placed = shown.map(build).unwrap_or_default();
                let up = stock.library.palette.uploader();
                Product::Snow(id, winter, upload(up, &placed, "ground"))
            });
        }
        for (_, id, detail, tile, room) in orders {
            let stock = stock.clone();
            self.order(false, "scenery", move || {
                let s = Box::new(stock.scenery(&tile, detail, room));
                Product::Scenery(id, detail, s)
            });
        }
    }

    /// The next product, unless that would replace something shown by meshes
    /// which the graphics card still lacks.
    fn arrived(&mut self) -> Option<Parcel> {
        let next = self.held.take().or_else(|| self.done.1.try_recv().ok())?;
        if self.replaces(&next.2) && !self.palette.uploader().reached(next.1) {
            self.held = Some(next);
            return None;
        }
        Some(next)
    }

    fn replaces(&self, product: &Product) -> bool {
        let entry = |id| self.entries.get(id);
        let stands = |i: &usize| {
            let shown = self.landmarks.get(i);
            shown.is_some_and(|l| !l.shown.is_empty() || !l.stands.is_empty())
        };
        match product {
            Product::Stock(_) => false,
            Product::Ground(id, ..) => entry(id).is_some_and(|e| e.ground.is_some()),
            Product::Snow(id, ..) => entry(id).is_some_and(|e| e.snow.is_some()),
            Product::Scenery(id, ..) => entry(id).is_some_and(|e| e.scenery.is_some()),
            Product::Horizon(..) => self.horizon.is_some(),
            Product::Landmark(i, _) => stands(i),
            Product::Skyline(area, new) => {
                self.skylines.get(area).is_some_and(|j| !j.shown.is_empty())
                    || new.members.iter().any(stands)
            }
        }
    }

    fn take(&mut self, scene: &mut Scene, (epoch, _, product): Parcel) {
        let up = self.palette.uploader().clone();
        if epoch != self.epoch.load(Ordering::Relaxed) {
            match product {
                // The next session may want the same day.
                Product::Stock(s) => self.adopt(s),
                other => discard(&up, other),
            }
            return;
        }
        match product {
            Product::Stock(s) => self.adopt(s),
            Product::Ground(id, detail, meshes) => match self.entries.get_mut(&id) {
                Some(e) if e.paved == Some(detail) || e.ground.is_none() => {
                    if let Some(old) = e.ground.replace(place(scene, &meshes)) {
                        remove(scene, &up, old);
                    }
                }
                _ => free(&up, &meshes),
            },
            Product::Snow(id, winter, meshes) => match self.entries.get_mut(&id) {
                Some(e) if e.winter == winter => {
                    if let Some(old) = e.snow.replace(place(scene, &meshes)) {
                        remove(scene, &up, old);
                    }
                }
                _ => free(&up, &meshes),
            },
            Product::Horizon(mesh, season, dress, hole) => {
                self.shaping = false;
                let new = place(scene, &[mesh]).pop();
                if let Some(old) = std::mem::replace(&mut self.horizon, new) {
                    remove(scene, &up, vec![old]);
                }
                self.dress = Some((season, dress));
                self.hole = hole;
                let gone = self.leaving.extract_if(|id| !self.hole.contains(id));
                for id in gone.collect::<Vec<_>>() {
                    self.unload(scene, id);
                }
            }
            Product::Scenery(id, detail, mut s) => match self.entries.get_mut(&id) {
                Some(e) if e.asked == Some(detail) || e.scenery.is_none() => {
                    e.room = e.room.take().or(s.room.take());
                    self.refurnished = true;
                    let old = e.scenery.replace(dress(scene, *s));
                    if let Some(old) = old {
                        undress(scene, &self.palette, old);
                    }
                }
                _ => free(&up, &s.meshes),
            },
            Product::Landmark(i, m) => {
                self.building_landmarks -= 1;
                match self.landmarks.get_mut(&i) {
                    Some(l) => raise(scene, &self.palette, l, m),
                    None => scrap(&up, m),
                }
            }
            Product::Skyline(area, new) => {
                self.building_landmarks -= 1;
                let old = self.skylines.remove(&area).unwrap_or_default();
                for i in &new.members {
                    if let Some(l) = self.landmarks.remove(i) {
                        remove_landmark(scene, &self.palette, l);
                    }
                }
                for (i, m) in new.apart {
                    raise(
                        scene,
                        &self.palette,
                        self.landmarks.entry(i).or_default(),
                        m,
                    );
                }
                if !new.members.is_empty() {
                    let joined = Joined {
                        members: new.members,
                        shown: place(scene, new.mesh.as_slice()),
                        ordered: false,
                    };
                    self.skylines.insert(area, joined);
                }
                remove(scene, &up, old.shown);
            }
        }
    }

    /// Whether screens which list departures may stand in the loaded tiles, or in
    /// those on the way.
    fn lists(&self) -> bool {
        let scenery = |e: &Entry| e.scenery.as_ref().is_none_or(|s| s.clocks.lists());
        self.entries.values().any(scenery)
    }

    /// People who belong to the loaded places.
    pub fn bystanders(&self) -> impl Iterator<Item = &Bystander> {
        let all = self.entries.values().filter_map(|e| e.scenery.as_ref());
        all.flat_map(|s| &s.bystanders)
    }

    /// Crowns and lamps whose foot is within `radius`, at most a tile, of `p`.
    pub fn screens(&self, p: DVec2, radius: f64) -> impl Iterator<Item = &Screen> {
        let TileId { x, y } = TileId::containing(p);
        let around = (-1..=1).flat_map(move |dy| {
            (-1..=1).map(move |dx| TileId {
                x: x + dx,
                y: y + dy,
            })
        });
        around
            .filter_map(|id| self.entries.get(&id)?.scenery.as_ref())
            .flat_map(|s| &s.screens)
            .filter(move |s| s.foot.truncate().as_dvec2().distance(p) < radius)
    }

    /// Doors of the shops which are close enough to show them.
    pub fn doors(&self) -> impl Iterator<Item = Door> {
        let all = self.entries.values().filter_map(|e| e.scenery.as_ref());
        all.flat_map(|s| s.doors.iter().copied())
    }

    /// Where cars can park on the loaded tiles.
    pub fn rooms(&self) -> impl Iterator<Item = (TileId, &Arc<Room>)> {
        let all = self.entries.iter();
        all.filter_map(|(id, e)| Some((*id, e.room.as_ref()?)))
    }

    /// Opens doors for `people` on foot.
    pub fn open_doors(&mut self, scene: &mut Scene, people: &[DVec3], dt: f32) {
        for e in self.entries.values_mut() {
            if let Some(s) = &mut e.scenery {
                s.leaves.update(scene, people, dt);
            }
        }
    }

    /// Everything on the street which waiting riders use, when that changed.
    pub fn fixtures(&mut self) -> Option<Vec<Fixture>> {
        std::mem::take(&mut self.refurnished).then(|| {
            let all = self.entries.values().filter_map(|e| e.scenery.as_ref());
            all.flat_map(|s| &s.rests)
                .map(|r| Fixture {
                    kind: match r.kind {
                        RestKind::Seat => FixtureKind::Seat,
                        RestKind::Wall => FixtureKind::Wall,
                        RestKind::Can => FixtureKind::Can,
                        RestKind::Door => FixtureKind::Door,
                    },
                    pos: r.pos,
                    facing: r.heading,
                })
                .collect()
        })
    }

    fn adopt(&mut self, stock: Arc<Stock>) {
        let streets = Arc::as_ptr(&stock.surfaces) as usize;
        if self.key.is_none_or(|k| k.0 != streets) {
            return;
        }
        self.stock = Some(stock);
    }

    fn unload(&mut self, scene: &mut Scene, id: TileId) {
        self.leaving.remove(&id);
        let Some(e) = self.entries.remove(&id) else {
            return;
        };
        let up = self.palette.uploader();
        if let Some(g) = e.ground {
            remove(scene, up, g);
        }
        if let Some(s) = e.snow {
            remove(scene, up, s);
        }
        if let Some(s) = e.scenery {
            undress(scene, &self.palette, s);
        }
    }

    /// Raises the landmarks in sight, settles each onto the ground once that is
    /// loaded, and changes their levels of detail with the distance.  Those far
    /// away join the mesh of their area.
    fn survey(&mut self, scene: &mut Scene, eye: DVec2) {
        let Some(stock) = self.stock.clone() else {
            return;
        };
        // What a camera on a path sees never changes.
        let joining = self.path.is_empty() && self.sight.is_none();
        // What each area's mesh may hold, the areas whose mesh still shows
        // something, and those which need another mesh.
        let mut fit: FxHashMap<Area, Vec<usize>> = FxHashMap::default();
        let mut kept: Vec<Area> = Vec::new();
        let mut stale: Vec<Area> = Vec::new();
        for (i, entry) in landmarks::entries().iter().enumerate() {
            if entry.status != Status::Modeled {
                continue;
            }
            let at = entry.plan();
            let path = self.path.iter().map(|p| at.distance(*p));
            let d = path.min_by(f64::total_cmp);
            let far = d.unwrap_or_else(|| at.distance(eye));
            let (height, size) = (f64::from(entry.height), entry.size);
            let size = f64::from(size[0].max(size[1]));
            if far > height * SHADOW
                && let Some(sees) = &self.sight
                && !sees(at, size)
            {
                continue;
            }
            let d = far * self.lens;
            let share = entry.stature() / d.max(1.0);
            let settled = self.entries.contains_key(&TileId::containing(at));
            if joining && landmarks::joins(entry) {
                let area = area(at);
                let member = self
                    .skylines
                    .get(&area)
                    .is_some_and(|j| j.members.binary_search(&i).is_ok());
                let limit = joins_beyond(entry, self.fineness);
                let fits = !settled && d > limit * APART;
                if fits && share > TINY * 0.8 {
                    fit.entry(area).or_default().push(i);
                }
                if member && (settled || d < limit) || !member && fits && share > TINY {
                    stale.push(area);
                }
                if member && share > TINY * 0.8 {
                    kept.push(area);
                }
                if member || fits && share > TINY {
                    continue;
                }
            }
            if share < TINY {
                if share < TINY * 0.8
                    && let Some(l) = self.landmarks.remove(&i)
                {
                    remove_landmark(scene, &self.palette, l);
                }
                continue;
            }
            if let Some(l) = self.landmarks.get_mut(&i) {
                let fits = l.fineness == self.fineness && l.range.contains(&d);
                if l.ordered || fits && (l.settled || !settled) {
                    continue;
                }
                l.ordered = true;
            } else {
                let l = Landmark {
                    ordered: true,
                    ..Landmark::default()
                };
                self.landmarks.insert(i, l);
            }
            let reach = f64::from(entry.size[0].max(entry.size[1])) * 0.5 + TILE_SIZE;
            let tiles: Vec<Arc<LoadedTile>> = self
                .entries
                .iter()
                .filter(|(id, _)| settled && away(**id, at) < reach)
                .map(|(_, e)| e.tile.clone())
                .collect();
            self.building_landmarks += 1;
            let (stock, fineness) = (stock.clone(), self.fineness);
            self.order(false, &entry.id, move || {
                Product::Landmark(
                    i,
                    stock.monument(i, settled.then_some(&tiles[..]), d, fineness),
                )
            });
        }
        self.skylines.retain(|area, j| {
            let gone = !j.ordered && !kept.contains(area);
            if gone {
                remove(scene, self.palette.uploader(), std::mem::take(&mut j.shown));
            }
            !gone
        });
        stale.sort_unstable();
        stale.dedup();
        for area in stale {
            let old = self.skylines.entry(area).or_default();
            if std::mem::replace(&mut old.ordered, true) {
                continue;
            }
            let members = fit.remove(&area).unwrap_or_default();
            let entries = landmarks::entries();
            let away = |i: usize| entries[i].plan().distance(eye) * self.lens;
            let apart: Vec<_> = old
                .members
                .iter()
                .filter(|i| members.binary_search(i).is_err())
                .map(|&i| (i, away(i)))
                .filter(|&(i, d)| entries[i].stature() > d * TINY * 0.8)
                .collect();
            self.building_landmarks += 1;
            let (stock, fineness) = (stock.clone(), self.fineness);
            self.order(false, "skyline", move || {
                let build = |(i, d)| (i, stock.monument(i, None, d, fineness));
                Product::Skyline(
                    area,
                    Skyline {
                        mesh: stock.skyline(area, &members),
                        members,
                        apart: apart.into_iter().map(build).collect(),
                    },
                )
            });
        }
    }

    /// Sets the clocks, and switches street lamps by the sun, each tile at a
    /// slightly different moment.
    fn light(&mut self, scene: &mut Scene, eye: DVec2) {
        let sun = scene.environment.celestial().sun.z;
        if let Some((land, _)) = self.horizon {
            // As many lamps burn in the distance as in the tiles.
            let share = ((LAMPS[1] - sun) / (LAMPS[1] - LAMPS[0])).clamp(0.0, 1.0);
            if scene.instance(land).emissive != share {
                scene.instance_mut(land).emissive = share;
            }
        }
        let day = props::daylight(sun);
        // Lamps farther away glow, but cast no light.
        let lit = f64::from(rtd_render::lamp_reach(scene.aloft)) + 240.0;
        let mut turns = TURNS.1;
        self.dim = false;
        for (id, e) in &mut self.entries {
            let Some(s) = &mut e.scenery else { continue };
            let (panes, shown) = &mut s.daylight;
            if (day - *shown).abs() > 0.02 {
                *shown = day;
                for &pane in panes.iter() {
                    scene.instance_mut(pane).emissive = day;
                }
            }
            let when = kit::Rng::at(id.x as f32, id.y as f32).range(LAMPS[0], LAMPS[1]);
            let dark = sun < when;
            if dark != s.glowing {
                s.glowing = dark;
                for &l in &s.lamps {
                    scene.instance_mut(l).emissive = if dark { 1.0 } else { 0.0 };
                }
            }
            let away = away(*id, eye);
            // Hills below a level flight move the edge back and forth.
            let shines = !s.shining.is_empty();
            let mut on = dark && away < lit + if shines { 300.0 } else { 0.0 };
            if on != shines && !s.lights.is_empty() && away > TURNS.0 {
                if turns == 0 {
                    on = shines;
                    self.dim = true;
                }
                turns = turns.saturating_sub(1);
            }
            shine(scene, &s.lights, &mut s.shining, on);
            s.clocks.update(scene, &self.palette, &self.next.1);
        }
        for (i, l) in &mut self.landmarks {
            let away = landmarks::entries()[*i].plan().distance(eye);
            shine(
                scene,
                &l.lights,
                &mut l.shining,
                sun < -0.02 && away < lit.max(LIT),
            );
            shine(scene, &l.always, &mut l.burning, away < lit.max(LIT));
            l.clocks.update(scene, &self.palette, &[]);
            // Rides in the distance stand still.
            let seconds = if away < WATCHED * 3.0 {
                self.now.seconds
            } else {
                0.0
            };
            let now = Now {
                seconds,
                ..self.now
            };
            let still = now.program.is_none() || seconds == 0.0;
            let same = |last: Now| (last.program, last.dark) == (now.program, now.dark);
            if l.showing == Some(now) || still && l.showing.is_some_and(same) {
                continue;
            }
            l.showing = Some(now);
            for s in &mut l.stands {
                s.update(scene, &now);
            }
        }
    }
}

impl Stock {
    /// Models a landmark for `d` meters away, on the ground of `tiles` around,
    /// if those are loaded.
    fn monument(
        &self,
        i: usize,
        tiles: Option<&[Arc<LoadedTile>]>,
        d: f64,
        fineness: f64,
    ) -> Monument {
        let entry = &landmarks::entries()[i];
        let height = |p: DVec2| {
            let id = TileId::containing(p);
            let Some(t) = tiles.and_then(|t| t.iter().find(|t| t.id() == id)) else {
                return entry.on_hillside().then(|| self.backdrop.land(p));
            };
            let z = terrain(&t.tile, p);
            let paved = entry.level.then(|| t.surface.below_decks(p, z.into(), 1.5));
            Some(paved.flatten().map_or(z, |h| h.z as f32))
        };
        let palette = &self.library.palette;
        let (materials, day) = (&self.landmarks, self.library.day);
        let b = landmarks::build(entry, palette, materials, day, &self.streets, height);
        let up = palette.uploader();
        let mut range = 0.0..f64::MAX;
        let mut meshes = Vec::new();
        // Letters on a slope lie flat, and a shadow would show each gap below.
        let casts = !entry.on_hillside();
        // The size of a station's piece says little about the details, so the
        // last level comes by distance, too.
        let joined = JOINED * fineness.max(1.0);
        if b.pieces.len() > 1 && d > joined {
            range.start = joined;
            let mut mesh = MeshData::new();
            for l in b.pieces.iter().filter_map(|lods| lods.last()) {
                mesh.append(&l.mesh, Affine3A::IDENTITY);
            }
            let screen_size = 0.0;
            let mesh = up.upload_lods(&[Lod { mesh, screen_size }]);
            meshes.push((mesh, b.origin, casts, "landmarks"));
        } else {
            if b.pieces.len() > 1 {
                range.end = joined * APART;
            }
            for lods in &b.pieces {
                let (first, fits) = levels(lods, d, fineness);
                range = range.start.max(fits.start)..range.end.min(fits.end);
                let mesh = up.upload_lods(&lods[first..]);
                meshes.push((mesh, b.origin, casts, "landmarks"));
            }
        }
        let mut shows = Vec::new();
        for mut show in b.shows {
            let lods = std::mem::take(&mut show.lods);
            let (first, fits) = levels(&lods, d, fineness);
            range = range.start.max(fits.start)..range.end.min(fits.end);
            shows.push((up.upload_lods(&lods[first..]), b.origin, show));
        }
        Monument {
            settled: tiles.is_some(),
            range,
            fineness,
            meshes,
            lights: b.lights,
            always: b.always,
            clocks: Clocks::new(b.clocks, Vec::new()),
            shows,
        }
    }

    fn skyline(&self, area: Area, members: &[usize]) -> Option<Mesh> {
        let entries = members.iter().map(|&i| &landmarks::entries()[i]);
        let ground = entries.clone().map(|e| f64::from(e.ground)).next()?;
        let origin = (DVec2::new(area.0.into(), area.1.into()) * AREA).extend(ground);
        let (palette, day) = (&self.library.palette, self.library.day);
        let mesh = landmarks::skyline(entries, origin, palette, &self.landmarks, day);
        let lod = Lod {
            mesh,
            screen_size: 0.0,
        };
        // Too far away for shadows to reach the camera.
        Some((
            palette.uploader().upload_lods(&[lod]),
            origin,
            false,
            "landmarks",
        ))
    }

    fn input<'a>(&'a self, tile: &'a LoadedTile) -> TileInput<'a> {
        TileInput {
            tile: &tile.tile,
            roads: &self.surfaces.roads,
            rails: &self.surfaces.rails,
            surface: &tile.surface,
        }
    }

    fn room(&self, input: &TileInput<'_>) -> Room {
        let net = &self.schedule.net;
        Room::new(input, &self.surfaces, &self.service, &self.curbs, net)
    }

    fn scenery(self: &Arc<Self>, tile: &LoadedTile, detail: Detail, room: bool) -> Scenery {
        if self.backdrop.claims(tile.id()) {
            return Scenery {
                stock: self.clone(),
                meshes: Vec::new(),
                furniture: Furniture::default(),
                doors: Vec::new(),
                room: None,
            };
        }
        let input = self.input(tile);
        let palette = &self.library.palette;
        let up = palette.uploader();
        let built = buildings::build(palette, &self.streets, &input, detail);
        let mut furniture =
            props::build(&self.library, &self.streets, &self.service, &input, detail);
        furniture.lights.extend(built.lights);
        furniture.always.extend(built.always);
        rtd_procgen::lamplight::fix(&input, &mut furniture.lights);
        let mut meshes = upload(up, &built.meshes, "buildings");
        let fixed = std::mem::take(&mut furniture.meshes);
        meshes.extend(upload(up, &fixed, "stations and wires"));
        Scenery {
            stock: self.clone(),
            meshes,
            furniture,
            doors: built.doors.iter().filter_map(shop_door).collect(),
            room: room.then(|| Arc::new(self.room(&input))),
        }
    }
}

fn shine(scene: &mut Scene, lights: &[Light], ids: &mut Vec<LightId>, on: bool) {
    if on && ids.is_empty() {
        ids.extend(lights.iter().map(|l| scene.add_light(*l)));
    } else if !on {
        for id in ids.drain(..) {
            scene.remove_light(id);
        }
    }
}

/// When people come and go at a shop, unless the shop is vacant.
fn shop_door(d: &buildings::Door) -> Option<Door> {
    let hours = match d.line {
        Line::Food => [7.0, 21.5],
        Line::Drink => [11.0, 26.0],
        Line::Corner => [9.0, 22.0],
        Line::Personal => [9.0, 18.5],
        Line::Goods => [10.0, 19.0],
    };
    (!d.vacant).then_some(Door {
        sill: d.sill,
        foot: d.foot,
        heading: d.heading,
        hours,
        smokers: d.line == Line::Drink,
    })
}

fn dress(scene: &mut Scene, s: Scenery) -> Dressing {
    let instances = s.furniture.populate(scene);
    Dressing {
        stock: s.stock,
        meshes: place(scene, &s.meshes),
        always: s
            .furniture
            .always
            .iter()
            .map(|l| scene.add_light(*l))
            .collect(),
        lamps: s.furniture.lamps.iter().map(|&l| instances[l]).collect(),
        glowing: false,
        daylight: (
            s.furniture.daylight.iter().map(|&l| instances[l]).collect(),
            1.0,
        ),
        signals: Signals::new(&s.furniture, &instances),
        leaves: Doors::new(&s.furniture.doors, &instances, scene),
        clocks: Clocks::new(s.furniture.clocks, s.furniture.boards),
        rests: s.furniture.rests,
        screens: s.furniture.screens,
        bystanders: s.furniture.bystanders,
        doors: s.doors,
        lights: s.furniture.lights,
        shining: Vec::new(),
        instances,
    }
}

fn discard(up: &Uploader, product: Product) {
    match product {
        Product::Stock(_) => {}
        Product::Ground(_, _, m) | Product::Snow(_, _, m) => free(up, &m),
        Product::Scenery(_, _, s) => free(up, &s.meshes),
        Product::Landmark(_, m) => scrap(up, m),
        Product::Skyline(_, s) => {
            free(up, s.mesh.as_slice());
            for (_, m) in s.apart {
                scrap(up, m);
            }
        }
        Product::Horizon(m, ..) => up.free_mesh(m.0),
    }
}

fn undress(scene: &mut Scene, palette: &Palette, mut s: Dressing) {
    s.clocks.remove(scene, palette);
    remove(scene, palette.uploader(), s.meshes);
    for i in s.instances {
        scene.remove(i);
    }
    for l in s.always.into_iter().chain(s.shining) {
        scene.remove_light(l);
    }
    drop(s.stock);
}

/// What landmarks need to know about the hour.
fn now(out: &Outdoors<'_>, scene: &Scene) -> Now {
    const DAY: f64 = 86400.0;
    // A service day runs past midnight.
    let days = (out.time / DAY).floor();
    let date = out.date.saturating_add((days as i64).days());
    let seconds = out.time.rem_euclid(DAY);
    let (month, day) = (date.month() as u32, date.day() as u32);
    let weekday = date.weekday().to_monday_one_offset() as u32;
    Now {
        program: landmarks::elitch_program(month, day, weekday, (seconds / 3600.0) as f32),
        seconds: out.time,
        dark: scene.environment.celestial().sun.z < 0.03,
    }
}

fn dismantle(scene: &mut Scene, up: &Uploader, stands: Vec<Stand>) {
    for s in stands {
        up.free_mesh(s.mesh);
        s.remove(scene);
    }
}

fn area(at: DVec2) -> Area {
    let a = (at / AREA).round().as_ivec2();
    (a.x, a.y)
}

/// Meters beyond which a landmark shows the last level, and may join others.
fn joins_beyond(entry: &landmarks::Entry, fineness: f64) -> f64 {
    let [w, d] = entry.size.map(f64::from);
    let radius = DVec3::new(w, d, entry.height.into()).length() * 0.6;
    // The middle level ends at a tenth of the picture's height.
    (radius * ZOOM * fineness / 0.1 + radius + EARLY).max(JOINED)
}

/// Puts a new model in the place of the last one.
fn raise(scene: &mut Scene, palette: &Palette, l: &mut Landmark, m: Monument) {
    let up = palette.uploader();
    let old = std::mem::replace(&mut l.shown, place(scene, &m.meshes));
    remove(scene, up, old);
    scene.label = "landmarks";
    let stand = |(mesh, origin, show)| Stand::new(scene, show, mesh, origin);
    let new = m.shows.into_iter().map(stand).collect();
    let old = std::mem::replace(&mut l.stands, new);
    dismantle(scene, up, old);
    l.showing = None;
    for id in l.shining.drain(..).chain(l.burning.drain(..)) {
        scene.remove_light(id);
    }
    l.lights = m.lights;
    l.always = m.always;
    std::mem::replace(&mut l.clocks, m.clocks).remove(scene, palette);
    (l.settled, l.range) = (m.settled, m.range);
    (l.fineness, l.ordered) = (m.fineness, false);
}

fn scrap(up: &Uploader, m: Monument) {
    free(up, &m.meshes);
    for (mesh, ..) in m.shows {
        up.free_mesh(mesh);
    }
}

fn remove_landmark(scene: &mut Scene, palette: &Palette, mut l: Landmark) {
    l.clocks.remove(scene, palette);
    remove(scene, palette.uploader(), l.shown);
    dismantle(scene, palette.uploader(), l.stands);
    for id in l.shining.into_iter().chain(l.burning) {
        scene.remove_light(id);
    }
}

fn upload(up: &Uploader, placed: &[Placed], label: &'static str) -> Vec<Mesh> {
    placed
        .iter()
        .map(|p| (up.upload_lods(&p.lods), p.origin, p.cast_shadows, label))
        .collect()
}

fn place(scene: &mut Scene, meshes: &[Mesh]) -> Owned {
    meshes
        .iter()
        .map(|&(mesh, origin, cast_shadows, label)| {
            scene.label = label;
            let instance = Instance {
                cast_shadows,
                ..Instance::new(mesh, Transform::at(origin))
            };
            (scene.add(instance), mesh)
        })
        .collect()
}

fn remove(scene: &mut Scene, up: &Uploader, owned: Owned) {
    for (instance, mesh) in owned {
        scene.remove(instance);
        up.free_mesh(mesh);
    }
}

fn free(up: &Uploader, meshes: &[Mesh]) {
    for m in meshes {
        up.free_mesh(m.0);
    }
}

/// Elevation of the highest roof on a tile.
fn top(tile: &Tile) -> f64 {
    let roofs = tile.buildings.iter().map(|b| b.base + b.height);
    roofs.fold(f32::MIN, f32::max).into()
}

/// Meters from a point to the closest part of a tile.
pub fn away(id: TileId, p: DVec2) -> f64 {
    let lo = id.origin();
    p.distance(p.clamp(lo, lo + TILE_SIZE))
}

fn terrain(tile: &Tile, p: DVec2) -> f32 {
    buildings::terrain(tile, p.as_vec2())
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use rtd_render::MeshData;

    use super::*;

    #[test]
    fn finer_levels_come_and_go_with_the_distance() {
        let mesh = || MeshData {
            positions: vec![Vec3::splat(-30.0), Vec3::splat(30.0)],
            ..MeshData::new()
        };
        let lods = [0.42, 0.1, 0.0025].map(|screen_size| Lod {
            mesh: mesh(),
            screen_size,
        });
        let first = |d| levels(&lods, d, 1.0).0;
        assert_eq!([0.0, 600.0, 3000.0].map(first), [0, 1, 2]);
        for d in [0.0, 250.0, 600.0, 3000.0] {
            let (first, range) = levels(&lods, d, 1.0);
            assert!(range.contains(&d));
            // Just past either end, other levels suit better.
            if first > 0 {
                assert_eq!(levels(&lods, range.start - 1.0, 1.0).0, first - 1);
            }
            if range.end < f64::MAX {
                assert!(levels(&lods, range.end, 1.0).0 > first);
            }
        }
    }
}
