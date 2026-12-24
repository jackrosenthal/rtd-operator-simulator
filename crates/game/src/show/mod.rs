//! The city behind the menu: short aerial shots with the scheduled buses and
//! trains on the way.  One shot plays while the next one loads.

mod power;
mod shots;
pub mod still;
pub mod strip;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use glam::{DVec2, DVec3};
use jiff::civil::Date;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_render::{Camera, Target, Ui};
use rtd_schedule::Day;
use rtd_traffic::{Config, DT, Player, Traffic, VehicleId};
use rtd_world::{Focus, TileEvent, World};
use rustc_hash::FxHashSet;

use crate::data::{Catalog, Pending, load_world};
use crate::sim::street;
use crate::view::View;
use crate::view::outdoors::Outdoors;
use crate::view::set::Set;
use crate::view::tiles::ZOOM;
use power::Battery;
use shots::Plan;

/// Seconds to simulate before a shot, in which cars and people spread out.
const WARM_UP: f64 = 12.0;
/// Seconds to darken the picture, and to brighten the next.
const OUT: f32 = 0.7;
const IN: f32 = 1.4;
/// Frames behind the dark in which light and exposure settle.
const HIDDEN: u32 = 12;
/// Seconds for which a shot may wait until its vehicle comes by.
const DELAY: f64 = 150.0;
/// Seconds of a shot before the next one starts to load.
const HEAD_START: f64 = 2.5;
/// Bytes in the queue which do not matter: signs change all the time.
const SCRAPS: u64 = 1 << 20;
/// Seconds after which a shot with something unfinished shows anyway.
const PATIENCE: f32 = 24.0;
/// Seconds between looks at vehicles which wait for their paint.
const GLANCE: f32 = 0.25;
/// Tiles this close to the subject load even out of sight: they hold up
/// traffic, and throw shadows.
const AROUND: f64 = 300.0;
/// Tiles to order at once, so that the nearest come first.
const ORDERS: usize = 12;

/// What every shot needs, made on another thread.
struct Ground {
    world: Option<Arc<World>>,
    day: Arc<Day>,
    /// One for the shot which plays, and one for the next.
    traffic: Vec<Traffic>,
    plans: Vec<Plan>,
}

struct Chase {
    id: VehicleId,
    /// The camera's place along the route in the last step, and now.
    dist: [f64; 2],
    speed: f64,
}

struct Stage {
    plan: usize,
    set: Set,
    /// `None` while another thread warms up.
    traffic: Option<Traffic>,
    warming: Option<Pending<(Traffic, f64)>>,
    /// Seconds of the service day at the last step of traffic.
    time: f64,
    owed: f64,
    /// Seconds since the shot began.
    life: f64,
    /// By distance, and those already handed to the set.
    tiles: Vec<TileId>,
    given: FxHashSet<TileId>,
    middle: DVec2,
    focus: DVec3,
    chase: Option<Chase>,
    glance: f32,
    since: Instant,
}

#[derive(Clone, Copy, PartialEq)]
enum Fade {
    /// Dark, with so many frames drawn.
    Hidden(u32),
    In,
    Clear,
    Out,
}

pub struct Show {
    catalog: Arc<Catalog>,
    boot: Option<Pending<Ground>>,
    /// Tells other threads that the player started a shift.
    stop: Arc<AtomicBool>,
    ground: Option<Ground>,
    /// The game just started.
    opens: bool,
    queue: VecDeque<usize>,
    rng: Pcg64,
    on: Option<Stage>,
    next: Option<Stage>,
    fade: Fade,
    /// 0 shows the scene, and 1 only the plain backdrop.
    pub cover: f32,
    battery: Battery,
    /// Nobody uses the window.
    pub idle: bool,
    /// Plays only this shot, and stops the clock, to take pictures.
    pub only: Option<String>,
}

/// The streets which a closed show leaves for a shift.
pub struct Streets {
    boot: Option<Pending<Ground>>,
    world: Option<Arc<World>>,
}

impl Streets {
    /// Waits until no other thread uses the streets.
    pub fn take(mut self) -> Option<World> {
        let world = match self.boot.take() {
            Some(b) => b.wait()?.world,
            None => self.world.take(),
        };
        let mut world = world?;
        loop {
            match Arc::try_unwrap(world) {
                Ok(mut w) => {
                    // The shift asks for tiles anew.
                    w.update(&[]);
                    return Some(w);
                }
                Err(shared) => world = shared,
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

impl Drop for Streets {
    /// Freeing the streets takes longer than a frame.
    fn drop(&mut self) {
        let rest = (self.boot.take(), self.world.take());
        std::thread::spawn(move || drop(rest));
    }
}

/// How the picture turns out.
#[derive(Clone, Copy)]
pub struct Look {
    pub aspect: f64,
    /// Meters of streets to load.
    pub distance: f64,
}

impl Show {
    /// `world` saves loading the streets again.
    pub fn new(catalog: Arc<Catalog>, world: Option<World>, today: Date) -> Self {
        let mut rng = Pcg64::from_rng(&mut rand::rng());
        let seed = rng.random();
        let stop = Arc::new(AtomicBool::new(false));
        let opens = world.is_none();
        let boot = {
            let (catalog, stop) = (catalog.clone(), stop.clone());
            Pending::spawn(move || boot(&catalog, world, today, seed, &stop))
        };
        Self {
            catalog,
            boot: Some(boot),
            stop,
            ground: None,
            opens,
            queue: VecDeque::new(),
            rng,
            on: None,
            next: None,
            fade: Fade::Hidden(0),
            cover: 1.0,
            battery: Battery::default(),
            idle: false,
            only: None,
        }
    }

    /// Whether a shot is ready to draw.
    pub fn ready(&self) -> bool {
        self.on.is_some()
    }

    pub fn caption(&self) -> Option<&str> {
        let plans = &self.ground.as_ref()?.plans;
        Some(&plans[self.on.as_ref()?.plan].caption)
    }

    /// Names of the shots which work today.
    pub fn names(&self) -> Option<Vec<String>> {
        let g = self.ground.as_ref()?;
        Some(g.plans.iter().map(|p| p.shot.id.clone()).collect())
    }

    /// Whether the picture stands still to save power.
    pub fn resting(&self) -> bool {
        (self.idle || self.battery.in_use()) && self.fade == Fade::Clear
    }

    /// Whether the first shot is still on the way.
    pub fn pending(&self) -> bool {
        self.boot.is_some()
            || self.on.is_none() && self.ground.as_ref().is_some_and(|g| !g.plans.is_empty())
    }

    /// Takes everything down.  Streets stay loaded for the shift.
    pub fn close(mut self, view: &mut View) -> Streets {
        self.stop.store(true, Ordering::Relaxed);
        let mut busy = Vec::new();
        for s in self.on.take().into_iter().chain(self.next.take()) {
            view.strike_set(s.set);
            busy.extend(s.traffic);
        }
        let world = self.ground.take().and_then(|mut g| {
            busy.append(&mut g.traffic);
            g.world.take()
        });
        std::thread::spawn(move || drop(busy));
        Streets {
            boot: self.boot.take(),
            world,
        }
    }

    /// Loads, and advances the clock by `dt` seconds.
    pub fn update(&mut self, view: &mut View, dt: f64, look: Look) {
        if let Some(b) = &self.boot
            && let Some(ground) = b.poll()
        {
            self.boot = None;
            self.ground = ground;
            self.line_up();
        }
        if self.ground.is_none() {
            return;
        }
        self.battery.check();
        self.load(view, look);
        let still = self.only.is_some();
        let dt = if self.resting() { 0.0 } else { dt };
        if !still {
            self.dissolve(view, dt as f32);
            self.play(view, dt.min(0.1));
        }
    }

    /// Chooses the first shot: at the start of the game the first in the list,
    /// and after a shift the one which suits the hour.
    fn line_up(&mut self) {
        let Some(g) = &self.ground else { return };
        if self.opens {
            self.queue.extend((!g.plans.is_empty()).then_some(0));
            return;
        }
        let now = jiff::Timestamp::now().as_second() as f64;
        let now = now - crate::weather::unix_time(g.day.date, 0.0);
        let clock = now.rem_euclid(86_400.0);
        let sun = shots::sun(g.day.date, clock);
        let first = (0..g.plans.len()).min_by(|&a, &b| {
            let unlike = |i: usize| {
                let p = &g.plans[i];
                let evening = clock > 13.0 * 3600.0;
                // Below the horizon, one hour is as dark as another.
                let light = (p.light.0.max(-0.2) - sun.max(-0.2)).abs();
                light + if p.light.1 == evening { 0.0 } else { 0.05 }
            };
            unlike(a).total_cmp(&unlike(b))
        });
        self.queue.extend(first);
    }

    fn next_plan(&mut self) -> Option<usize> {
        let plans = &self.ground.as_ref()?.plans;
        if let Some(only) = &self.only {
            return plans.iter().position(|p| p.shot.id == *only);
        }
        if self.queue.is_empty() {
            let playing = self.on.as_ref().map(|s| s.plan);
            let mut all: Vec<usize> = (0..plans.len()).collect();
            all.shuffle(&mut self.rng);
            if all.first().copied() == playing && all.len() > 1 {
                all.rotate_left(1);
            }
            // The shot which opened the menu waits for the next round.
            all.retain(|i| Some(*i) != playing || plans.len() == 1);
            self.queue.extend(all);
        }
        self.queue.pop_front()
    }

    /// Streams tiles for both stages, and builds what the next one shows.
    fn load(&mut self, view: &mut View, look: Look) {
        let begins = self.on.as_ref().is_none_or(|s| s.life > HEAD_START);
        if self.next.is_none()
            && begins
            && self.ground.as_ref().is_some_and(|g| !g.traffic.is_empty())
        {
            self.next = self.next_plan().and_then(|p| self.raise(view, p, look));
        }
        let Some(g) = &mut self.ground else { return };
        let stages = || self.on.iter().chain(&self.next);
        let missing = stages().any(|s| s.given.len() < s.tiles.len());
        if missing && let Some(world) = g.world.as_mut().and_then(Arc::get_mut) {
            let mut orders = 0;
            let focuses: Vec<Focus> = stages()
                .flat_map(|s| &s.tiles)
                .filter(|&&t| {
                    let new = world.tile(t).is_none();
                    orders += usize::from(new);
                    !new || orders <= ORDERS
                })
                .map(|t| Focus {
                    pos: t.origin() + TILE_SIZE / 2.0,
                    radius: 1.0,
                })
                .collect();
            world.update(&focuses);
        }
        let Some(world) = &g.world else { return };
        let stages = self.on.iter_mut().chain(&mut self.next);
        for s in stages {
            if let Some(w) = &s.warming
                && let Some(warm) = w.poll()
            {
                s.warming = None;
                (s.traffic, s.time) = warm.map_or((None, s.time), |(t, at)| (Some(t), at));
                s.pick(&g.plans[s.plan]);
            }
            // The map ends, or a file is damaged.
            s.tiles.retain(|&t| world.covers(t));
            let out = around(&self.catalog, &g.day, world, &g.plans[s.plan]);
            if !s.set.tiles.suits(&out) {
                if !view.stocked(&out) {
                    continue;
                }
                s.set.tiles.borrow(&view.tiles);
            }
            let fresh: Vec<TileEvent> = s
                .tiles
                .iter()
                .filter(|t| !s.given.contains(t))
                .filter_map(|&t| world.tile(t))
                .map(|t| TileEvent::Loaded(t.clone()))
                .collect();
            for e in &fresh {
                if let TileEvent::Loaded(t) = e {
                    s.given.insert(t.id());
                }
            }
            let out = out.at(s.time + s.owed, s.owed / DT, s.traffic.as_ref());
            view.build_set(&mut s.set, &out, s.middle, 0.0, fresh);
        }
        let Some(s) = &mut self.next else { return };
        // Paint for buses, and clothes for people, take a while.
        let plan = &g.plans[s.plan];
        s.glance -= 1.0 / 30.0;
        if s.traffic.is_some() && s.glance <= 0.0 {
            s.glance = GLANCE;
            let camera = s.camera(&g.day, plan, look.aspect);
            let out = around(&self.catalog, &g.day, world, plan);
            let out = out.at(s.time, 0.0, s.traffic.as_ref());
            view.enliven_set(&mut s.set, &out, &camera, 0.0);
        }
    }

    /// Starts to load a shot.
    fn raise(&mut self, view: &mut View, plan: usize, look: Look) -> Option<Stage> {
        let g = self.ground.as_mut()?;
        let world = g.world.clone()?;
        let p = &g.plans[plan];
        let mut traffic = g.traffic.pop()?;
        let cameras = p.preview(&g.day, look.aspect);
        let focus = p.focus(&g.day);
        let crowd = p.opening(&g.day);
        let mut set = view.new_set();
        let distance = look.distance.min(p.shot.reach);
        let tiles = visible(&cameras, focus.truncate(), look.aspect, distance);
        set.tiles.path = cameras.iter().map(|c| c.position.truncate()).collect();
        set.tiles.lens = (f64::from(cameras[0].fov_y) / 2.0).tan() * ZOOM;
        let middle = cameras[cameras.len() / 2].position.truncate();
        let aspect = look.aspect;
        set.tiles.sight = Some(Box::new(move |t| {
            shots::sees(
                &cameras,
                aspect,
                t.origin() + TILE_SIZE / 2.0,
                TILE_SIZE * 0.71,
            )
        }));
        let (start, weather, stop) = (p.start, p.weather, self.stop.clone());
        let (star, begins) = (p.star, p.begins());
        let warming = Pending::spawn(move || {
            let mut t = start - WARM_UP;
            // Lights and other traffic hold vehicles up.
            let on_the_way = |traffic: &Traffic| {
                let mut all = traffic.vehicles().iter().filter_map(|v| v.service.as_ref());
                let star = all.find(|s| Some(s.vehicle) == star);
                star.is_some_and(|s| s.on_trip && s.dist < begins)
            };
            while !stop.load(Ordering::Relaxed)
                && (t < start || t < start + DELAY && on_the_way(&traffic))
            {
                t += DT;
                let sky = street::sky(&weather, t);
                traffic.step(&world, t, &sky, &Player::observer(crowd));
            }
            (traffic, t)
        });
        tracing::debug!(shot = p.shot.id, tiles = tiles.len(), "loading");
        Some(Stage {
            plan,
            set,
            traffic: None,
            warming: Some(warming),
            time: start,
            owed: 0.0,
            life: 0.0,
            tiles,
            given: FxHashSet::default(),
            middle,
            focus: crowd,
            chase: None,
            glance: 0.0,
            since: Instant::now(),
        })
    }

    /// What the next shot still waits for.
    pub fn lacks(&self, view: &View) -> Option<&'static str> {
        let Some(s) = &self.next else {
            return Some("a shot");
        };
        let late = s.since.elapsed().as_secs_f32() > PATIENCE;
        if s.given.len() < s.tiles.len() {
            Some("streets")
        } else if !s.set.tiles.settled() {
            Some("meshes")
        } else if s.traffic.is_none() {
            Some("traffic")
        } else if view.renderer.uploader().pending() > SCRAPS {
            Some("uploads")
        } else if !late && !s.set.settled() {
            Some("paint")
        } else {
            None
        }
    }

    /// Whether the next shot is complete.
    pub fn prepared(&self, view: &View) -> bool {
        self.lacks(view).is_none()
    }

    /// Goes to the next shot at once.
    pub fn cut(&mut self, view: &mut View) {
        let Some(next) = self.next.take() else { return };
        if let Some(old) = self.on.replace(next) {
            view.strike_set(old.set);
            if let (Some(g), Some(t)) = (&mut self.ground, old.traffic) {
                g.traffic.push(t);
            }
        }
        self.fade = Fade::Hidden(0);
        self.cover = 1.0;
    }

    /// Darkens the picture between two shots.
    fn dissolve(&mut self, view: &mut View, dt: f32) {
        match self.fade {
            Fade::Hidden(frames) => {
                if self.on.is_none() && self.prepared(view) {
                    self.cut(view);
                } else if self.on.is_some() && frames >= HIDDEN {
                    self.fade = Fade::In;
                }
            }
            Fade::In => {
                self.cover = (self.cover - dt.min(0.1) / IN).max(0.0);
                if self.cover == 0.0 {
                    self.fade = Fade::Clear;
                }
            }
            Fade::Clear => {
                let plans = self.ground.as_ref().map(|g| &g.plans);
                let done = self
                    .on
                    .as_ref()
                    .zip(plans)
                    .is_some_and(|(s, p)| s.life > p[s.plan].shot.seconds);
                if done && self.prepared(view) {
                    self.fade = Fade::Out;
                }
            }
            Fade::Out => {
                self.cover = (self.cover + dt.min(0.1) / OUT).min(1.0);
                if self.cover == 1.0 {
                    self.cut(view);
                }
            }
        }
    }

    /// Advances the shot on the screen.
    fn play(&mut self, view: &mut View, dt: f64) {
        let (Some(s), Some(g)) = (&mut self.on, &self.ground) else {
            return;
        };
        let Some(world) = &g.world else { return };
        let plan = &g.plans[s.plan];
        // The first frames stand still behind the dark.
        let dt = if matches!(self.fade, Fade::Hidden(_)) {
            0.0
        } else {
            dt
        };
        s.life += dt;
        s.owed += dt;
        while s.owed >= DT {
            s.owed -= DT;
            s.step(world, plan);
        }
        let camera = s.camera(&g.day, plan, 16.0 / 9.0);
        let out = around(&self.catalog, &g.day, world, plan);
        let out = out.at(s.time + s.owed, s.owed / DT, s.traffic.as_ref());
        view.enliven_set(&mut s.set, &out, &camera, dt as f32);
    }

    pub fn camera(&self, aspect: f64) -> Option<Camera> {
        let (s, g) = (self.on.as_ref()?, self.ground.as_ref()?);
        Some(s.camera(&g.day, &g.plans[s.plan], aspect))
    }

    pub fn render(
        &mut self,
        view: &mut View,
        dt: f32,
        target: Target<'_>,
        ui: impl FnOnce(&mut Ui<'_>),
    ) {
        let aspect = f64::from(target.width) / f64::from(target.height.max(1));
        let Some(camera) = self.camera(aspect) else {
            return;
        };
        let Some(s) = &mut self.on else { return };
        view.render_set(&mut s.set, &camera, dt, target, ui);
        if let Fade::Hidden(frames) = &mut self.fade {
            *frames += 1;
        }
    }
}

/// For pictures of a chosen shot.
impl Show {
    /// Starts to load a shot instead of whatever would come next.
    pub fn direct(&mut self, view: &mut View, name: &str) {
        self.only = Some(name.to_owned());
        for s in self.next.take().into_iter().chain(self.on.take()) {
            view.strike_set(s.set);
            if let Some(g) = &mut self.ground {
                let warm = || Some(s.warming?.wait()?.0);
                let traffic = s.traffic.or_else(warm);
                g.traffic.extend(traffic);
            }
        }
    }

    pub fn length(&self) -> f64 {
        let plan = self.on.as_ref().zip(self.ground.as_ref());
        plan.map_or(0.0, |(s, g)| g.plans[s.plan].shot.seconds)
    }

    /// Runs the shot, without drawing, until `at` seconds.
    pub fn advance(&mut self, view: &mut View, at: f64) {
        self.fade = Fade::Clear;
        self.cover = 0.0;
        while self.on.as_ref().is_some_and(|s| s.life < at - DT / 2.0) {
            self.play(view, DT);
        }
        if let Some(s) = &mut self.on {
            s.set.dress();
        }
    }

    pub fn describe(&self) -> String {
        let Some((s, g)) = self.on.as_ref().zip(self.ground.as_ref()) else {
            return String::new();
        };
        let p = &g.plans[s.plan];
        let clock = rtd_core::time::ServiceTime(p.start as i32);
        let count = |t: &Traffic| (t.vehicles().len(), t.walkers().len());
        let (vehicles, people) = s.traffic.as_ref().map_or((0, 0), count);
        let missing = p.follows() && s.chase.is_none();
        format!(
            "{} at {clock}, {} tiles, {vehicles} vehicles, {people} on foot{}",
            p.caption,
            s.tiles.len(),
            if missing { ", without the subject" } else { "" }
        )
    }

    pub fn costs(&mut self, view: &mut View) -> Vec<rtd_render::Cost> {
        self.with_view(view, |v| v.renderer.costs(&v.scene))
            .unwrap_or_default()
    }

    /// Runs `f` with the shot's scene in `view`.
    pub fn with_view<R>(&mut self, view: &mut View, f: impl FnOnce(&mut View) -> R) -> Option<R> {
        self.on.as_mut().map(|s| view.with_set(&mut s.set, f))
    }
}

impl Stage {
    fn camera(&self, day: &Day, plan: &Plan, aspect: f64) -> Camera {
        let chase = self.chase.as_ref().zip(self.traffic.as_ref());
        let chase = chase.and_then(|(c, traffic)| {
            let f = self.owed / DT;
            let p = traffic.vehicle(c.id)?.sections[0].pose_at(f).position;
            Some((c.dist[0] + (c.dist[1] - c.dist[0]) * f, p))
        });
        plan.camera(day, self.life, aspect, chase)
    }

    /// Finds the scheduled vehicle on the street.
    fn pick(&mut self, plan: &Plan) {
        let (Some(star), Some(traffic)) = (plan.star, &self.traffic) else {
            return;
        };
        let mut all = traffic.vehicles().iter();
        let found = all.find(|v| v.service.as_ref().is_some_and(|s| s.vehicle == star));
        let Some(v) = found else {
            tracing::debug!(shot = plan.shot.id, "the vehicle is missing");
            return;
        };
        if plan.follows() {
            let dist = v.service.as_ref().map_or(plan.begins(), |s| s.dist);
            self.chase = Some(Chase {
                id: v.id,
                dist: [dist; 2],
                speed: v.speed,
            });
        }
    }

    fn step(&mut self, world: &World, plan: &Plan) {
        let Some(traffic) = &mut self.traffic else {
            return;
        };
        self.time += DT;
        let sky = street::sky(&plan.weather, self.time);
        let watcher = Player::observer(self.focus);
        traffic.step(world, self.time, &sky, &watcher);
        let Some(c) = &mut self.chase else { return };
        let Some(v) = traffic.vehicle(c.id) else {
            self.chase = None;
            return;
        };
        self.focus = v.front();
        let goal = v.service.as_ref().map_or(c.dist[1], |s| s.dist);
        // A spring with critical damping hides the vehicle's jolts.
        const STIFF: f64 = 1.2;
        c.dist[0] = c.dist[1];
        let pull = STIFF * STIFF * (goal - c.dist[1]) + 2.0 * STIFF * (v.speed - c.speed);
        c.speed += pull * DT;
        c.dist[1] += c.speed * DT;
    }
}

fn around<'a>(
    catalog: &'a Catalog,
    day: &'a Day,
    world: &'a World,
    plan: &'a Plan,
) -> Outdoors<'a> {
    Outdoors {
        schedule: &catalog.schedule,
        day,
        date: plan.date,
        weather: &plan.weather,
        time: plan.start,
        world: Some(world),
        traffic: None,
        tick: 0.0,
        own: None,
    }
}

fn boot(
    catalog: &Catalog,
    world: Option<World>,
    today: Date,
    seed: u64,
    stop: &AtomicBool,
) -> Ground {
    let world = world.or_else(|| load_world(&catalog.dir)).map(Arc::new);
    let date = catalog
        .schedule
        .dates()
        .map_or(today, |(a, b)| today.clamp(a, b));
    let mut ground = Ground {
        day: Arc::new(catalog.schedule.day(date)),
        world,
        traffic: Vec::new(),
        plans: Vec::new(),
    };
    let Some(world) = &ground.world else {
        return ground;
    };
    for _ in 0..2 {
        if stop.load(Ordering::Relaxed) {
            return ground;
        }
        let config = Config {
            seed,
            incidents: 0.0,
            walkers: 400,
            ..Config::default()
        };
        let traffic = Traffic::new(world, ground.day.clone(), config);
        ground.traffic.push(traffic);
    }
    let list = shots::load().unwrap_or_else(|e| {
        tracing::error!("no shots for the menu: {e:#}");
        Vec::new()
    });
    for shot in list {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if !shot.months.is_empty() && !shot.months.contains(&date.month()) {
            continue;
        }
        match Plan::new(&shot, &ground.day, world, &mut ground.traffic[0], seed) {
            Ok(p) => ground.plans.push(p),
            Err(e) => tracing::debug!("the menu goes without {}: {e:#}", shot.id),
        }
    }
    ground
}

/// The tiles in sight of the cameras within `distance`, and those around the
/// subject, the nearest first.
fn visible(cameras: &[Camera], focus: DVec2, aspect: f64, distance: f64) -> Vec<TileId> {
    let near = |id: TileId, p: DVec2| {
        let lo = id.origin();
        p.distance(p.clamp(lo, lo + TILE_SIZE))
    };
    let eyes: Vec<DVec2> = cameras.iter().map(|c| c.position.truncate()).collect();
    let mut found: Vec<(f64, TileId)> = Vec::new();
    let (lo, hi) = eyes
        .iter()
        .chain([&focus])
        .fold((DVec2::MAX, DVec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    let (lo, hi) = (
        TileId::containing(lo - distance),
        TileId::containing(hi + distance),
    );
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            let id = TileId { x, y };
            let away = eyes.iter().map(|&p| near(id, p)).fold(f64::MAX, f64::min);
            let center = id.origin() + TILE_SIZE / 2.0;
            let seen = away < distance && shots::sees(cameras, aspect, center, TILE_SIZE * 0.71);
            if seen || near(id, focus) < AROUND || away < AROUND / 2.0 {
                found.push((away, id));
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|f| f.1).collect()
}
