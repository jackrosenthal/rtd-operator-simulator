//! One flight: the city around the drone, and everything which moves there.

use std::sync::Arc;
use std::time::Instant;

use glam::{DVec2, DVec3};
use jiff::ToSpan;
use jiff::civil::Date;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_render::{Camera, Target, Ui};
use rtd_schedule::Day;
use rtd_world::{Focus, TileEvent, World};

use super::board::Board;
use super::drone::{Drone, Wish};
use super::life::{Life, Scene};
use super::limits;
use super::places::{Corner, Place, corners};
use crate::data::Catalog;
use crate::view::View;
use crate::view::outdoors::Outdoors;
use crate::view::set::Set;
use crate::view::tiles::RUSH;
use crate::weather::{self, Choice};

/// Meters within which vehicles, and people on the sidewalks, show from the air.
/// Vehicles leave before.
const FLEET: f64 = 9000.0;
const PEOPLE: f64 = 320.0;
/// Traffic lives around the middle of the picture, at most so many meters ahead,
/// which follows the camera at most so many meters per second.
const AHEAD: f64 = 350.0;
const CHASE: f64 = 120.0;
/// Seconds of flight for which streets load early.
const LEAD: f64 = 4.0;
/// Meters by which each meter per second above `RUSH` lowers the detail.
const BLUR: f64 = 2.0;
/// Frames behind the dark in which light and exposure settle.
const HIDDEN: u32 = 12;
/// Seconds to brighten the picture.
const FADE: f32 = 1.2;
/// Seconds without progress after which the flight starts with what is there.
const PATIENCE: f32 = 60.0;
/// Bytes on the way to the graphics card which do not matter.
const SCRAPS: u64 = 1 << 20;
/// Seconds of a service day at which the next one takes over: this one lacks
/// that morning's first trips.
const OVER: f64 = 27.0 * 3600.0;
/// How much faster than normal the clock can run.
pub const PACES: [f64; 5] = [1.0, 2.0, 5.0, 10.0, 30.0];
/// Seconds over which the pace is measured.
const MEASURE: f64 = 1.0;
/// Meters above the ground up to which riders come to the stops.
const CLOSE: f64 = 90.0;
/// Meters above the ground between which traffic reaches farther out.
const LOW: f64 = 20.0;
const HIGH: f64 = 80.0;
/// Meters above the ground up to which the departures below show, and seconds
/// between two looks at the schedule.
const LEGIBLE: f64 = 150.0;
const REFRESH: f64 = 0.5;
/// Repeats the weather of a date.
const SEED: u64 = 7;

/// Where and when to fly.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// `None` stays where the drone is.
    pub place: Option<Place>,
    pub date: Date,
    /// Seconds of the service day.
    pub time: f64,
    pub weather: Choice,
}

/// What another thread loads before a flight.
pub struct Ground {
    pub world: World,
    pub day: Arc<Day>,
    corners: Vec<Corner>,
}

impl Ground {
    pub fn load(catalog: &Catalog, world: World, date: Date) -> Self {
        Self {
            world,
            day: Arc::new(catalog.schedule.day(date)),
            corners: corners(&catalog.schedule.net),
        }
    }
}

/// The light in a still picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Seconds of the service day.
    pub time: f64,
    pub weather: Choice,
}

/// How the time passes.
#[derive(Clone, Copy)]
struct Clock {
    /// How much faster than normal, as asked for, and as measured.
    wanted: f64,
    pace: f64,
    /// Seconds for lamps which flash.
    pulse: f64,
}

struct Still {
    light: Light,
    weather: weather::Day,
}

impl Clock {
    /// Notes that `passed` seconds passed on the clock in `dt`.
    fn run(&mut self, passed: f64, dt: f64, wanted: f64) {
        self.pulse += dt;
        if self.wanted != wanted || wanted == 1.0 {
            (self.wanted, self.pace) = (wanted, wanted);
        } else if dt > 0.0 {
            let ease = 1.0 - (-dt / MEASURE).exp();
            self.pace += (passed / dt - self.pace) * ease;
        }
    }
}

enum Stage {
    /// Since when so much was missing.
    Loading(usize, Instant),
    /// Dark, for so many frames.
    Hidden(u32),
    /// What still covers the picture, from 1 to 0.
    Clear(f32),
}

pub struct Flight {
    pub plan: Plan,
    catalog: Arc<Catalog>,
    world: World,
    scene: Scene,
    set: Set,
    /// Whether the set has the tiles which were there before.
    begun: bool,
    life: Life,
    /// The moment which stands still for a picture.
    still: Option<Still>,
    pub drone: Drone,
    /// Whether the start knows the height of the ground.
    placed: bool,
    /// Meters above the ground.
    height: f64,
    /// Whether a building came around the drone.
    inside: bool,
    clock: Clock,
    corners: Vec<Corner>,
    board: Option<Board>,
    /// Seconds until the board is worth a look.
    stale: f64,
    stage: Stage,
    /// The most that was ever missing, for the progress bar.
    most: usize,
}

impl Flight {
    /// `drone` goes on where another flight ended.
    pub fn new(
        catalog: Arc<Catalog>,
        ground: Ground,
        plan: Plan,
        drone: Option<Drone>,
        view: &View,
    ) -> Self {
        let Ground {
            world,
            day,
            corners,
        } = ground;
        let placed = plan.place.is_none();
        let drone = match &plan.place {
            Some(p) => p.drone(&world),
            None => drone.unwrap_or_default(),
        };
        let height = drone.position.z - limits::ground(&world, drone.position);
        let scene = Scene {
            day,
            ridership: catalog.ridership.clone(),
            world: Arc::new(world.bare()),
            weather: weather::Day::new(plan.weather, plan.date, SEED),
            focus: goal(&world, &drone),
            span: span(height),
            close: height < CLOSE,
        };
        let mut set = view.new_set();
        set.reach = FLEET;
        set.see_people(PEOPLE);
        set.tiles.hurry();
        Self {
            life: Life::new(scene.clone(), plan.time, None),
            still: None,
            stage: Stage::Loading(usize::MAX, Instant::now()),
            plan,
            catalog,
            world,
            scene,
            set,
            begun: false,
            drone,
            placed,
            height,
            inside: false,
            clock: Clock {
                wanted: 1.0,
                pace: 1.0,
                pulse: 0.0,
            },
            corners,
            board: None,
            stale: 0.0,
            most: 1,
        }
    }

    /// Goes to another place, or to another hour of the day.
    pub fn jump(mut self, plan: Plan) -> Self {
        if let Some(p) = &plan.place {
            self.drone = p.drone(&self.world);
            self.placed = false;
        }
        self.drone.halt();
        self.inside = false;
        self.still = None;
        (self.board, self.stale) = (None, 0.0);
        self.scene.weather = weather::Day::new(plan.weather, plan.date, SEED);
        self.scene.focus = goal(&self.world, &self.drone);
        let p = self.drone.position;
        self.height = p.z - limits::ground(&self.world, p);
        self.scene.span = span(self.height);
        self.scene.close = self.height < CLOSE;
        let old = self.life.release();
        self.life = Life::new(self.scene.clone(), plan.time, old);
        self.plan = plan;
        self.stage = Stage::Loading(usize::MAX, Instant::now());
        self.most = 1;
        self.set.tiles.hurry();
        self
    }

    /// Takes everything down, and leaves the streets.
    pub fn end(self, view: &mut View) -> World {
        view.strike_set(self.set);
        self.world
    }

    /// The next date, once this one is over.
    pub fn overdue(&self) -> Option<Plan> {
        let time = self.life.now();
        (time >= OVER).then(|| Plan {
            place: None,
            date: self
                .plan
                .date
                .checked_add(1.day())
                .unwrap_or(self.plan.date),
            time: time - 86_400.0,
            weather: self.plan.weather,
        })
    }

    pub fn loading(&self) -> bool {
        !matches!(self.stage, Stage::Clear(_))
    }

    /// Whether frames show the city, if only to settle the light.
    pub fn drawn(&self) -> bool {
        !matches!(self.stage, Stage::Loading(..))
    }

    /// 0 shows the picture, and 1 hides the picture.
    pub fn cover(&self) -> f32 {
        match self.stage {
            Stage::Clear(cover) => cover,
            _ => 1.0,
        }
    }

    pub fn progress(&self) -> f32 {
        match self.stage {
            Stage::Loading(left, _) if left < usize::MAX => {
                1.0 - left as f32 / self.most.max(1) as f32
            }
            Stage::Loading(..) => 0.0,
            _ => 1.0,
        }
    }

    /// Seconds of the service day.
    pub fn now(&self) -> f64 {
        self.life.now()
    }

    /// Seconds of the service day by the light in the picture.
    pub fn shown(&self) -> f64 {
        self.still.as_ref().map_or(self.now(), |s| s.light.time)
    }

    /// The light, while time stands still.
    pub fn light(&self) -> Option<Light> {
        self.still.as_ref().map(|s| s.light)
    }

    /// Stops the time in this light, or lets the time go on.
    pub fn set_light(&mut self, light: Option<Light>) {
        if self.light() == light {
            return;
        }
        self.still = light.map(|light| Still {
            light,
            weather: weather::Day::new(light.weather, self.plan.date, SEED),
        });
        if let Some(s) = &self.still {
            self.life.relight(&s.weather, s.light.time);
        }
    }

    /// Stops the time as now, or lets the time go on.
    pub fn freeze(&mut self) {
        let now = Light {
            time: self.now(),
            weather: self.plan.weather,
        };
        self.set_light(self.still.is_none().then_some(now));
    }

    /// Meters above the ground.
    pub fn height(&self) -> f64 {
        self.height
    }

    pub fn weather(&self) -> &weather::Day {
        let still = self.still.as_ref();
        still.map_or(&self.scene.weather, |s| &s.weather)
    }

    /// How much faster than normal the clock runs, as measured.
    pub fn pace(&self) -> f64 {
        self.clock.pace
    }

    pub fn board(&self) -> Option<&Board> {
        self.board.as_ref()
    }

    pub fn outdoors(&self) -> Outdoors<'_> {
        outdoors(
            &self.catalog,
            &self.world,
            &self.scene,
            &self.life,
            &self.still,
            self.clock,
        )
    }

    /// Loads for a few milliseconds, with streets up to `reach` meters away.
    pub fn load(&mut self, view: &mut View, reach: f64, field_of_view: f32) {
        let (before, since) = match self.stage {
            Stage::Loading(before, since) => (before, since),
            Stage::Hidden(HIDDEN) => {
                self.stage = Stage::Clear(1.0);
                return;
            }
            Stage::Hidden(frames) => {
                self.stage = Stage::Hidden(frames + 1);
                return;
            }
            Stage::Clear(_) => return,
        };
        self.stream(view, reach, 0.0);
        self.place(reach);
        let alive = self.life.ready();
        if alive && self.begun {
            // Paint for buses, and clothes for people, take a while.
            self.enliven(view, field_of_view, 0.0);
        }
        // No frame takes the meshes to the graphics card meanwhile, and full
        // queues hold up the workers.
        let began = Instant::now();
        while view.renderer.uploader().pending() > 0 && began.elapsed().as_millis() < 10 {
            view.renderer.trickle_uploads();
        }
        let streets = self.missing(reach);
        let left = streets + self.set.tiles.waiting() + usize::from(!alive);
        self.most = self.most.max(left);
        if left != before {
            self.stage = Stage::Loading(left, Instant::now());
        }
        let late = since.elapsed().as_secs_f32() > PATIENCE;
        let ready = left == 0
            && self.set.tiles.settled()
            && view.renderer.uploader().pending() <= SCRAPS
            && view.renderer.ready()
            && self.set.settled();
        if alive && self.placed && (ready || late && self.set.tiles.paved() > 0) {
            if !ready {
                tracing::warn!(left, "the flight starts unfinished");
            }
            self.set.tiles.helpers = None;
            self.stage = Stage::Hidden(0);
        }
    }

    /// Puts the drone at the start once the ground there has loaded.
    fn place(&mut self, reach: f64) {
        let Some(p) = self.plan.place.as_ref().filter(|_| !self.placed) else {
            return;
        };
        let there = |p: DVec3| {
            let id = TileId::containing(p.truncate());
            !self.world.covers(id) || self.world.tile(id).is_some()
        };
        let far = p.from.truncate().distance(p.look.truncate()) > reach;
        if there(p.from) && (far || there(p.look)) {
            self.drone = p.drone(&self.world);
            self.placed = true;
        }
    }

    /// Tiles within `reach` which have yet to load.
    fn missing(&self, reach: f64) -> usize {
        let all = self.around(reach);
        all.filter(|t| self.world.tile(t.0).is_none()).count()
    }

    /// Flies on by `dt` seconds, while the clock runs [`PACES`] times as fast.
    pub fn fly(
        &mut self,
        view: &mut View,
        wish: &Wish,
        dt: f64,
        pace: f64,
        reach: f64,
        field_of_view: f32,
    ) {
        // Slow frames slow the clock down, too.
        let dt = dt.min(0.1);
        let Stage::Clear(cover) = &mut self.stage else {
            return;
        };
        *cover = (*cover - dt as f32 / FADE).max(0.0);
        let p = self.drone.position;
        let ground = limits::ground(&self.world, p);
        let roof = || limits::roof(&self.world, p.truncate());
        self.inside = self.inside && roof().is_some_and(|r| p.z < r);
        let around = limits::around(&self.world, p, self.drone.velocity(), ground, self.inside);
        self.drone.step(wish, p.z - ground, &around, dt);
        self.height = self.drone.position.z - ground;
        let way = goal(&self.world, &self.drone) - self.scene.focus;
        let ease = 1.0 - (-2.0 * dt).exp();
        let chase = CHASE.max(self.drone.velocity().length() * 1.3);
        self.scene.focus += (way * ease).clamp_length_max(chase * dt);
        self.scene.span = span(self.height);
        self.scene.close = self.height < CLOSE;
        if self.still.is_none() {
            let before = self.life.now();
            self.life.advance(&self.scene, dt, pace);
            self.clock.run(self.life.now() - before, dt, pace);
        }
        self.stale -= dt;
        if self.stale <= 0.0 {
            self.stale = REFRESH;
            let low = self.height < LEGIBLE;
            let at = self.scene.focus.truncate();
            self.board = low
                .then(|| Board::new(&self.corners, at, &self.outdoors()))
                .flatten();
        }
        self.stream(view, reach, dt);
        self.enliven(view, field_of_view, dt);
    }

    /// Moves the traffic on another thread while the frame is drawn.
    pub fn hurry(&mut self, dt: f64, pace: f64) {
        if !self.loading() && self.still.is_none() {
            self.life.hurry(&self.scene, dt.min(0.1), pace);
        }
    }

    pub fn camera(&self, field_of_view: f32) -> Camera {
        self.drone.camera(field_of_view)
    }

    fn enliven(&mut self, view: &mut View, field_of_view: f32, dt: f64) {
        let camera = self.camera(field_of_view);
        let dt = if self.still.is_some() { 0.0 } else { dt };
        let out = outdoors(
            &self.catalog,
            &self.world,
            &self.scene,
            &self.life,
            &self.still,
            self.clock,
        );
        view.enliven_set(&mut self.set, &out, &camera, dt as f32);
    }

    /// Loads and drops streets around the drone.
    fn stream(&mut self, view: &mut View, reach: f64, dt: f64) {
        let eye = self.drone.position;
        let lead = self.drone.velocity().truncate() * LEAD;
        let mut events = self.world.update(&[Focus {
            pos: eye.truncate() + lead.clamp_length_max(reach / 2.0),
            radius: reach,
        }]);
        if !events.is_empty() {
            self.scene.world = Arc::new(self.world.snapshot());
        }
        // At high speed, buildings may load around the drone.
        let here = TileId::containing(eye.truncate());
        let close = |t: TileId| t.x.abs_diff(here.x).max(t.y.abs_diff(here.y)) <= 1;
        let mut new = events.iter();
        let arose = new.any(|e| matches!(e, TileEvent::Loaded(t) if close(t.id())));
        if arose && !self.loading() {
            let roof = limits::roof(&self.world, eye.truncate());
            self.inside |= roof.is_some_and(|r| eye.z < r);
        }
        if self.begun {
            self.hasten();
        }
        let out = outdoors(
            &self.catalog,
            &self.world,
            &self.scene,
            &self.life,
            &self.still,
            self.clock,
        );
        if !self.begun {
            if !view.stocked(&out) {
                return;
            }
            self.set.tiles.borrow(&view.tiles);
            let there = self.world.tiles().cloned();
            events = there.map(TileEvent::Loaded).collect();
            self.begun = true;
        }
        self.set.tiles.height = eye.z;
        // The land and the lamps load for the height of the start.
        let ease = if self.loading() {
            f32::INFINITY
        } else {
            dt as f32
        };
        self.set.rise(self.height as f32, ease);
        view.build_set(&mut self.set, &out, eye.truncate(), dt as f32, events);
    }

    /// Trades detail for streets ahead at high speed.
    fn hasten(&mut self) {
        let speed = self.drone.velocity().length();
        let loading = self.loading();
        let tiles = &mut self.set.tiles;
        tiles.speed = speed;
        tiles.blur = (speed - RUSH).max(0.0) * BLUR;
        if speed > RUSH && tiles.helpers.is_none() {
            tiles.hurry();
        } else if !loading && speed < RUSH / 2.0 && tiles.waiting() == 0 {
            tiles.helpers = None;
        }
    }

    /// Meters to the closest tile which still lacks the ground or the buildings,
    /// up to `reach`.
    pub fn clear_to(&self, reach: f64) -> f64 {
        let lacking = self.around(reach).filter(|t| !self.set.tiles.stands(t.0));
        lacking.map(|(_, d)| d).fold(reach, f64::min)
    }

    /// The map's tiles within `reach`, and the meters to each.
    fn around(&self, reach: f64) -> impl Iterator<Item = (TileId, f64)> {
        let eye = self.drone.position.truncate();
        let (lo, hi) = (
            TileId::containing(eye - reach),
            TileId::containing(eye + reach),
        );
        let all = (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| TileId { x, y }));
        all.map(move |id| {
            let corner = id.origin();
            (id, eye.distance(eye.clamp(corner, corner + TILE_SIZE)))
        })
        .filter(move |&(id, d)| d <= reach && self.world.covers(id))
    }

    pub fn render(
        &mut self,
        view: &mut View,
        field_of_view: f32,
        dt: f32,
        target: Target<'_>,
        ui: impl FnOnce(&mut Ui<'_>),
    ) {
        let camera = self.camera(field_of_view);
        view.render_set(&mut self.set, &camera, dt, target, ui);
    }

    /// Runs `f` with the flight's scene in `view`.
    pub fn with_view<R>(&mut self, view: &mut View, f: impl FnOnce(&mut View) -> R) -> R {
        view.with_set(&mut self.set, f)
    }

    /// How many vehicles and people move below.
    pub fn count(&self) -> (usize, usize) {
        let traffic = self.life.traffic();
        traffic.map_or((0, 0), |t| (t.vehicles().len(), t.walkers().len()))
    }
}

fn outdoors<'a>(
    catalog: &'a Catalog,
    world: &'a World,
    scene: &'a Scene,
    life: &'a Life,
    still: &'a Option<Still>,
    clock: Clock,
) -> Outdoors<'a> {
    let still = still.as_ref();
    Outdoors {
        schedule: &catalog.schedule,
        day: &scene.day,
        date: scene.day.date,
        weather: still.map_or(&scene.weather, |s| &s.weather),
        time: still.map_or(life.now(), |s| s.light.time),
        pace: clock.pace,
        pulse: clock.pulse,
        world: Some(world),
        traffic: life.traffic(),
        patrons: life.patrons(),
        tick: life.tick(),
        own: None,
        home: None,
    }
}

/// How far traffic reaches, seen from `height`: from close to the ground,
/// buildings hide whatever is far.
fn span(height: f64) -> f64 {
    let rise = ((height - LOW) / (HIGH - LOW)).clamp(0.0, 1.0);
    1.0 + (rise * 4.0).round() / 4.0
}

/// The ground in the middle of the picture, or nearer to the drone.
fn goal(world: &World, drone: &Drone) -> DVec3 {
    let p = drone.position;
    let land = world.horizon_height(p.truncate()).unwrap_or(0.0);
    let up = (p.z - land).max(0.0);
    let hit = if drone.pitch < -0.01 {
        up / -drone.pitch.tan()
    } else {
        f64::INFINITY
    };
    // Near the ground, whatever stands close fills the picture.
    let ahead = hit.min(80.0 + 2.0 * up).min(AHEAD);
    let at = p.truncate() + DVec2::from_angle(drone.yaw) * ahead;
    at.extend(world.horizon_height(at).unwrap_or(land))
}
