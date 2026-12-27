//! The real streets of a course, with the walls, the buses, and the camera.

use std::sync::Arc;
use std::time::Instant;

use glam::{DQuat, DVec2, DVec3, Vec2};
use image::{GrayImage, Luma};
use jiff::civil::Date;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_race::body::{Body, Model, Roster};
use rtd_race::bus::{Bus, Controls};
use rtd_race::client::Run;
use rtd_race::race::Track;
use rtd_race::wire::{Entry, Hour, Load, Sky};
use rtd_race::wrap;
use rtd_render::{Camera, Environment, Target, Ui};
use rtd_schedule::Day;
use rtd_vehicles::Livery;
use rtd_world::surface::Ground;
use rtd_world::{Focus, TileEvent, World};
use rustc_hash::FxHashSet;

use super::chase::{Chase, Eyes};
use super::pavement::Pavement;
use crate::data::{Catalog, Pending};
use crate::show::Streets;
use crate::view::View;
use crate::view::circuit::{Circuit, Trail};
use crate::view::outdoors::Outdoors;
use crate::view::racers::{Heard, Look, Motion, Racers};
use crate::view::set::Set;
use crate::weather::{self, Choice, unix_time};

/// Tiles to ask for at once.
const ORDERS: usize = 12;
/// Bytes which may still be on the way to the graphics card at the start.
const SCRAPS: u64 = 1 << 20;
/// Frames behind the cover in which light and exposure settle.
const HIDDEN: u32 = 12;
/// Seconds after which the race shows without whatever is still missing.
const LIMIT: f32 = 90.0;
/// Seconds to uncover the picture.
const FADE: f32 = 0.6;

enum Stage {
    Loading(Instant),
    /// Drawn behind the cover, for so many frames.
    Hidden(u32),
    /// What still covers the picture, from 1 to 0.
    Clear(f32),
}

/// The day and the hour of a race.
struct Light {
    date: Date,
    weather: weather::Day,
    /// Seconds of the service day.
    time: f64,
}

impl Light {
    fn new(hour: Hour, sky: Sky) -> Self {
        let date = match sky {
            Sky::Clear | Sky::Rain => Date::constant(2027, 6, 12),
            Sky::Snow => Date::constant(2027, 1, 16),
        };
        // Degrees of the sun, after noon.
        let height: f32 = match hour {
            Hour::Day => f32::INFINITY,
            Hour::Evening => 7.0,
            Hour::Night => -14.0,
        };
        let sun = |time: f64| {
            let sky = Environment {
                unix_time: unix_time(date, time),
                ..Environment::default()
            };
            sky.celestial().sun.z.asin().to_degrees()
        };
        let steps = (0..150).map(|i| 14.0 * 3600.0 + 300.0 * f64::from(i));
        let mut later = steps.skip_while(|&t| sun(t) > height);
        let time = later.next().unwrap_or(22.0 * 3600.0);
        let day = |seed| {
            let choice = match sky {
                Sky::Clear => Choice::Clear,
                Sky::Rain => Choice::Rain,
                Sky::Snow => Choice::Snow,
            };
            weather::Day::new(choice, date, seed)
        };
        // Rain and snow fall for a part of a day only.
        let falls = |d: &weather::Day| {
            let s = d.sky(time);
            s.rain.max(s.snow)
        };
        let days = (0..40).map(day);
        let weather = days
            .max_by(|a, b| falls(a).total_cmp(&falls(b)))
            .unwrap_or_else(|| day(0));
        Self {
            date,
            weather,
            time,
        }
    }
}

type Boot = (Option<World>, Day);

pub struct Arena {
    catalog: Arc<Catalog>,
    pub load: Load,
    pub track: Track,
    light: Light,
    boot: Option<Pending<Boot>>,
    world: Option<World>,
    day: Option<Arc<Day>>,
    set: Option<Set>,
    /// By distance to the course, and those already handed to the set.
    tiles: Vec<TileId>,
    given: FxHashSet<TileId>,
    pave: Option<Pavement>,
    circuit: Option<Circuit>,
    racers: Racers,
    looks: Vec<Look>,
    /// Radians by which each body leans to the side and forward.
    sways: Vec<Vec2>,
    chase: Chase,
    back: bool,
    pub camera: Option<Camera>,
    /// Meters up from which pictures look down at the bus.
    pub crane: Option<f64>,
    stage: Stage,
    /// Seconds since the scene began.
    clock: f64,
}

impl Arena {
    /// `me` is the player's place on the grid.
    pub fn new(
        catalog: Arc<Catalog>,
        streets: Streets,
        load: Load,
        track: Track,
        roster: &Roster,
        me: Option<usize>,
    ) -> Self {
        let light = Light::new(load.settings.hour, load.settings.sky);
        let (schedule, date) = (catalog.schedule.clone(), light.date);
        let looks = looks(&load, roster, me);
        Self {
            catalog,
            boot: Some(Pending::spawn(move || (streets.take(), schedule.day(date)))),
            light,
            world: None,
            day: None,
            set: None,
            tiles: Vec::new(),
            given: FxHashSet::default(),
            pave: None,
            circuit: None,
            racers: Racers::new(looks.clone()),
            sways: vec![Vec2::ZERO; looks.len()],
            looks,
            load,
            track,
            chase: Chase::default(),
            back: false,
            camera: None,
            crane: None,
            stage: Stage::Loading(Instant::now()),
            clock: 0.0,
        }
    }

    /// Whether another race can use the same streets in the same light.
    pub fn suits(&self, load: &Load) -> bool {
        let (a, b) = (&self.load.settings, &load.settings);
        (a.course, a.hour, a.sky) == (b.course, b.hour, b.sky)
    }

    /// Puts the buses of another race on the grid.
    pub fn renew(
        &mut self,
        view: &mut View,
        load: Load,
        track: Track,
        roster: &Roster,
        me: Option<usize>,
    ) {
        self.strike(view);
        self.looks = looks(&load, roster, me);
        self.racers = Racers::new(self.looks.clone());
        self.sways = vec![Vec2::ZERO; self.looks.len()];
        (self.load, self.track) = (load, track);
        self.chase.cut();
        self.camera = None;
        self.stage = Stage::Loading(Instant::now());
    }

    /// Takes down everything except for the streets.
    fn strike(&mut self, view: &mut View) {
        let (racers, circuit) = (&mut self.racers, self.circuit.take());
        let Some(set) = &mut self.set else { return };
        view.with_set(set, |v| {
            racers.strike(v);
            if let Some(c) = circuit {
                c.strike(v);
            }
        });
    }

    /// Takes everything down.  Streets stay loaded.
    pub fn close(mut self, view: &mut View) -> Streets {
        self.strike(view);
        if let Some(set) = self.set.take() {
            view.strike_set(set);
        }
        let (boot, world) = (self.boot.take(), self.world.take());
        Streets::new(move || match boot {
            Some(b) => b.wait()?.0,
            None => world,
        })
    }

    /// Whether there are no streets to race on.
    pub fn bare(&self) -> bool {
        self.boot.is_none() && self.world.is_none()
    }

    pub fn loading(&self) -> bool {
        matches!(self.stage, Stage::Loading(_))
    }

    /// Whether the player sees the course.
    pub fn clear(&self) -> bool {
        matches!(self.stage, Stage::Clear(_))
    }

    /// 0 shows the picture, and 1 hides the picture.
    pub fn cover(&self) -> f32 {
        match self.stage {
            Stage::Clear(cover) => cover,
            _ => 1.0,
        }
    }

    pub fn progress(&self) -> f32 {
        let count = self.tiles.len().max(1) as f32;
        let waiting = self.set.as_ref().map_or(0, |s| s.tiles.waiting());
        let paved = self.given.len().saturating_sub(waiting) as f32 / count;
        match self.stage {
            Stage::Loading(_) if self.racers.dressed() => paved,
            Stage::Loading(_) => paved * 0.95,
            _ => 1.0,
        }
    }

    /// Streams the streets within `reach` meters of the course.
    pub fn stream(&mut self, view: &mut View, reach: f64, dt: f32) {
        if self.loading() {
            view.feed();
        }
        if let Some(b) = &self.boot
            && let Some(ground) = b.poll()
        {
            self.boot = None;
            if let Some((world, day)) = ground {
                self.world = world;
                self.day = Some(Arc::new(day));
            }
        }
        let course = &self.track.course;
        let (Some(world), Some(day)) = (&mut self.world, &self.day) else {
            return;
        };
        let set = self.set.get_or_insert_with(|| {
            let mut set = view.new_set();
            let count = (course.length / 40.0).ceil() as usize;
            let place = |i: usize| {
                let s = course.station(course.length * i as f32 / count as f32);
                course.origin + s.middle.as_dvec2()
            };
            set.tiles.path = (0..count).map(place).collect();
            set.tiles.hurry();
            // No car sticks out into the course.
            for i in 0..(course.length / 6.0) as usize {
                let s = course.station(i as f32 * 6.0);
                let wide = (s.left + s.right) / 2.0;
                let middle = s.at((s.left - s.right) / 2.0);
                set.clear_lot(course.origin + middle.as_dvec2(), f64::from(wide) + 4.0);
            }
            self.tiles = around(&set.tiles.path, reach);
            set
        });
        self.tiles.retain(|&t| world.covers(t));
        if self.given.len() < self.tiles.len() {
            let mut orders = 0;
            let asked = self.tiles.iter().filter(|&&t| {
                let new = world.tile(t).is_none();
                orders += usize::from(new);
                !new || orders <= ORDERS
            });
            let focuses: Vec<Focus> = asked
                .map(|t| Focus {
                    pos: t.origin() + TILE_SIZE / 2.0,
                    radius: 1.0,
                })
                .collect();
            world.update(&focuses);
        }
        let out = Outdoors {
            schedule: &self.catalog.schedule,
            day,
            date: self.light.date,
            weather: &self.light.weather,
            time: self.light.time + self.clock,
            pace: 1.0,
            pulse: self.light.time + self.clock,
            world: Some(world),
            traffic: None,
            patrons: &[],
            tick: 0.0,
            own: None,
            home: None,
        };
        if !set.tiles.suits(&out) {
            if !view.stocked(&out) {
                return;
            }
            set.tiles.borrow(&view.tiles);
        }
        let given = &mut self.given;
        let fresh: Vec<TileEvent> = self
            .tiles
            .iter()
            .filter(|t| !given.contains(t))
            .filter_map(|&t| world.tile(t))
            .map(|t| TileEvent::Loaded(t.clone()))
            .collect();
        for e in &fresh {
            if let TileEvent::Loaded(t) = e {
                given.insert(t.id());
            }
        }
        let eye = self.camera.as_ref();
        let eye = eye.map_or(course.origin, |c| c.position.truncate());
        view.build_set(set, &out, eye, dt, fresh);
        self.furnish(view);
    }

    /// Builds the course once the streets are there, and opens the scene.
    fn furnish(&mut self, view: &mut View) {
        let (Some(world), Some(set)) = (&self.world, &mut self.set) else {
            return;
        };
        let Stage::Loading(since) = self.stage else {
            return;
        };
        let racers = &mut self.racers;
        let dressed = view.with_set(set, |v| racers.dress(v));
        if self.given.len() < self.tiles.len() {
            return;
        }
        if self.pave.is_none() {
            self.pave = Pavement::survey(world, self.track.course.clone());
        }
        let Some(pave) = &self.pave else { return };
        if self.circuit.is_none() {
            let track = &self.track;
            let circuit = view.with_set(set, |v| Circuit::new(v, pave, track));
            self.circuit = Some(circuit);
            return;
        }
        let whole = set.tiles.settled()
            && set.parked()
            && dressed
            && view.renderer.uploader().pending() <= SCRAPS
            && view.renderer.ready();
        if whole || dressed && since.elapsed().as_secs_f32() > LIMIT {
            tracing::debug!(seconds = since.elapsed().as_secs_f32(), "race course open");
            set.tiles.helpers = None;
            self.stage = Stage::Hidden(0);
        }
    }

    /// Moves the buses and the camera.
    pub fn update(&mut self, view: &mut View, run: &Run, eyes: Eyes, dt: f32) {
        self.clock += f64::from(dt);
        let (Some(pave), Some(circuit), Some(set)) = (&self.pave, &mut self.circuit, &mut self.set)
        else {
            return;
        };
        if self.looks.len() != run.now.racers.len() {
            return;
        }
        let buses: Vec<Bus> = (0..self.looks.len()).map(|i| run.shown(i)).collect();
        let mut motions = Vec::with_capacity(buses.len());
        let mut trails = Vec::with_capacity(buses.len());
        for (i, bus) in buses.iter().enumerate() {
            let body = &self.track.bodies[i];
            let racer = &run.now.racers[i];
            let look = &self.looks[i];
            let sway = &mut self.sways[i];
            let goal = Vec2::new(
                (bus.spin * bus.speed() * 0.0045).clamp(-0.075, 0.075),
                if bus.boost > 0.0 { -0.02 } else { 0.0 },
            );
            *sway += (goal - *sway) * (1.0 - (-6.0 * dt).exp());
            let motion = motion(
                pave,
                look,
                body,
                bus,
                racer.controls,
                *sway,
                racer.horn > 0.0,
            );
            let end = bus.spines(body).into_iter().flatten().last();
            let heading = if body.tail.is_some() {
                bus.tail
            } else {
                bus.heading
            };
            let end = end.map_or(bus.position, |e| e.1) - Vec2::from_angle(heading) * body.radius;
            trails.push(Trail {
                bus: *bus,
                rear: pave.world(end, pave.under(end, bus.along - body.length)),
                heading,
                width: 2.0 * body.radius,
            });
            motions.push(motion);
        }
        let ambient =
            crate::devices::ambient(self.light.date, self.light.time, &self.light.weather);
        let (racers, clock) = (&mut self.racers, self.clock);
        view.with_set(set, |v| {
            v.scene.spray.clear();
            racers.update(v, &motions, ambient, dt.max(1e-4));
            circuit.update(v, pave, &run.now, &trails, clock, dt);
        });
        let watched = run
            .me
            .or_else(|| run.now.order(&run.track).first().copied());
        let Some(i) = watched else { return };
        if eyes.back != self.back {
            self.back = eyes.back;
            set.cut();
        }
        let body = &self.track.bodies[i];
        self.camera = Some(match self.crane {
            Some(up) => {
                let p = motions[i].place.0;
                let ahead = buses[i].forward().as_dvec2().extend(0.0);
                Camera::look_at(p - ahead * up * 0.15 + DVec3::Z * up, p)
            }
            None => {
                let others = buses.iter().zip(&self.track.bodies).enumerate();
                let others = others
                    .filter(|o| o.0 != i)
                    .flat_map(|(_, (bus, body))| bus.spines(body))
                    .flatten();
                self.chase.step(pave, &buses[i], body, others, eyes, dt)
            }
        });
        self.stage = match self.stage {
            Stage::Hidden(n) if n < HIDDEN => Stage::Hidden(n + 1),
            Stage::Hidden(_) => Stage::Clear(1.0),
            Stage::Clear(cover) => Stage::Clear((cover - dt.min(0.1) / FADE).max(0.0)),
            Stage::Loading(since) => Stage::Loading(since),
        };
    }

    /// Whether [`Arena::render`] has something to draw.
    pub fn drawn(&self) -> bool {
        !self.loading() && self.camera.is_some()
    }

    pub fn render(
        &mut self,
        view: &mut View,
        dt: f32,
        target: Target<'_>,
        ui: impl FnOnce(&mut Ui<'_>),
    ) {
        if let (Some(set), Some(camera)) = (&mut self.set, &self.camera) {
            view.render_set(set, camera, dt, target, ui);
        }
    }

    pub fn heard(&self) -> impl Iterator<Item = Heard<'_>> {
        self.racers.heard()
    }

    /// The date, the weather, and the second of the day.
    pub fn sky(&self) -> (Date, &weather::Day, f64) {
        (self.light.date, &self.light.weather, self.light.time)
    }
}

/// How each bus on the grid looks.
fn looks(load: &Load, roster: &Roster, me: Option<usize>) -> Vec<Look> {
    let models = load.grid.iter().map(|e| roster.get(e.ride.bus));
    let models = models.map(|m| m.unwrap_or(&roster.models()[0]));
    let look = |(place, (model, entry)): (usize, (&Model, &Entry))| {
        let spec = &model.spec;
        let liveries = Livery::all(&spec.id);
        let pick = load.seed as usize % 97 + place;
        let livery = match liveries.iter().find(|l| l.id == entry.ride.livery) {
            Some(l) => Some(l),
            None if entry.seat.is_none() => liveries.get(pick % liveries.len().max(1)),
            None => liveries.first(),
        };
        let numbers = livery.map(|l| l.numbers(spec)).unwrap_or_default();
        Look {
            spec: spec.clone(),
            livery: livery.map_or_else(String::new, |l| l.id.to_owned()),
            number: numbers.get(pick * 7 % numbers.len().max(1)).copied(),
            sign: (format!("{}", place + 1), entry.name.clone()),
            fine: Some(place) == me,
        }
    };
    models.zip(&load.grid).enumerate().map(look).collect()
}

/// Puts a bus onto the street.
fn motion(
    pave: &Pavement,
    look: &Look,
    body: &Body,
    bus: &Bus,
    controls: Controls,
    sway: Vec2,
    horn: bool,
) -> Motion {
    let forward = bus.forward();
    let front = bus.position + forward * body.length / 2.0;
    let mut axles = look.spec.axles.iter().filter(|a| a.offset < body.length);
    let first = axles.next();
    let last = axles.next_back();
    let track = first.map_or(2.1, |a| a.track) / 2.0;
    let a = first.map_or(2.5, |a| a.offset);
    let b = last.map_or(body.length - 2.5, |a| a.offset).max(a + 1.0);
    let height = |back: f32, left: f32| {
        let p = front - forward * back + forward.perp() * left;
        f64::from(pave.under(p, bus.along + body.length / 2.0 - back))
    };
    let [fl, fr, rl, rr] = [
        height(a, track),
        height(a, -track),
        height(b, track),
        height(b, -track),
    ];
    let slope = ((fl + fr) - (rl + rr)) / 2.0 / f64::from(b - a);
    let lean = ((fl + rl) - (fr + rr)) / 2.0 / f64::from(2.0 * track);
    let turn = DQuat::from_rotation_z(f64::from(bus.heading))
        * DQuat::from_rotation_y(f64::from(sway.y) - slope.atan())
        * DQuat::from_rotation_x(f64::from(sway.x) + lean.atan());
    let ground = (fl + fr) / 2.0 + slope * f64::from(a);
    // Wheels point into the turn, and against a slide.
    let steer = bus.steer * 0.55 - f32::from(bus.slide) * 0.45;
    Motion {
        place: (pave.plan(front).extend(ground), turn),
        bend: wrap(bus.tail - bus.heading),
        speed: bus.speed(),
        velocity: bus.velocity.as_dvec2().extend(0.0),
        steer: steer.clamp(-0.6, 0.6),
        pedal: controls.pedal(),
        horn,
        hazard: bus.ghost > 0.0,
    }
}

/// The tiles within `reach` of a path, the nearest first.
fn around(path: &[DVec2], reach: f64) -> Vec<TileId> {
    let far = |t: TileId| {
        let lo = t.origin();
        let away = path
            .iter()
            .map(|p| p.distance_squared(p.clamp(lo, lo + TILE_SIZE)));
        away.fold(f64::INFINITY, f64::min).sqrt()
    };
    let low = path.iter().copied().reduce(DVec2::min).unwrap_or_default();
    let high = path.iter().copied().reduce(DVec2::max).unwrap_or_default();
    let (lo, hi) = (
        TileId::containing(low - reach),
        TileId::containing(high + reach),
    );
    let mut all: Vec<(f64, TileId)> = (lo.y..=hi.y)
        .flat_map(|y| (lo.x..=hi.x).map(move |x| TileId { x, y }))
        .map(|t| (far(t), t))
        .filter(|t| t.0 < reach)
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|t| t.1).collect()
}

/// Solid things of the map which reach into the course, for a check without a
/// picture.
pub fn conflicts(world: &World, pave: &Pavement) -> Vec<String> {
    let course = &pave.course;
    // With the first and the last meter.
    let mut out: Vec<(String, f32, f32)> = Vec::new();
    let mut note = |what: String, along: f32| {
        let known = out.iter_mut().find(|o| o.0 == what && along - o.2 < 6.0);
        match known {
            Some(o) => o.2 = along,
            None => out.push((what, along, along)),
        }
    };
    let mut along = 0.0;
    while along < course.length {
        let s = course.station(along);
        let ground = f64::from(pave.height(along, 0.0));
        let steps = ((s.left + s.right) / 0.5).ceil();
        for i in 0..=steps as usize {
            let offset = -s.right + (s.left + s.right) * i as f32 / steps;
            let p = pave.plan(s.at(offset));
            world.obstacles_near(p, 0.5, |o| {
                // Lower than a curb, or higher than a bus.
                let clear = o.z.1 < ground + 0.2 || o.z.0 > ground + 3.6;
                if clear || o.distance(p) > 0.3 {
                    return;
                }
                note(format!("{:?}", o.kind), along);
            });
            let below = world.ground_within(p, f64::from(pave.height(along, offset)), 0.5);
            if let Some(hit) = below
                && !drivable(hit.ground)
            {
                note(format!("{:?}", hit.ground), along);
            }
        }
        let edges = [pave.height(along, s.left), pave.height(along, -s.right)];
        let step = edges.map(|z| (f64::from(z) - ground).abs());
        if step[0].max(step[1]) > 0.7 {
            note("a step in the street".into(), along);
        }
        along += 1.0;
    }
    let line = |(what, from, to): (String, f32, f32)| {
        let p: DVec3 = pave.at(from, 0.0);
        format!("{from:.0} to {to:.0} m, at {:.1}, {:.1}: {what}", p.x, p.y)
    };
    out.into_iter().map(line).collect()
}

/// The ground around a course, four pixels to the meter with north up, and the
/// world position of the southwest corner.
pub fn plan(world: &World, pave: &Pavement) -> (GrayImage, DVec2) {
    const SCALE: f64 = 4.0;
    /// Meters from the middle of the course.
    const REACH: f64 = 40.0;
    let course = &pave.course;
    let count = (course.length / 4.0) as usize;
    let places: Vec<(DVec2, f64)> = (0..count)
        .map(|i| pave.at(i as f32 * 4.0, 0.0))
        .map(|p| (p.truncate(), p.z))
        .collect();
    let plan = places.iter().map(|p| p.0);
    let low = plan.clone().reduce(DVec2::min).unwrap_or_default() - REACH;
    let high = plan.reduce(DVec2::max).unwrap_or_default() + REACH;
    let low = low.floor();
    let size = ((high - low) * SCALE).ceil().as_uvec2();
    let image = GrayImage::from_fn(size.x, size.y, |x, y| {
        let p = low + (DVec2::new(f64::from(x), f64::from(size.y - 1 - y)) + 0.5) / SCALE;
        let far = |q: &DVec2| q.distance_squared(p);
        let near = places.iter().min_by(|a, b| far(&a.0).total_cmp(&far(&b.0)));
        let Some((_, z)) = near.filter(|q| far(&q.0) < REACH * REACH) else {
            return Luma([0]);
        };
        let Some(hit) = world.ground_within(p, *z, 1.5) else {
            return Luma([0]);
        };
        let mut solid = false;
        world.obstacles_near(p, 0.5, |o| {
            solid |= o.z.1 > hit.z + 0.2 && o.z.0 < hit.z + 3.6 && o.distance(p) <= 0.3;
        });
        Luma([match (solid, drivable(hit.ground)) {
            (true, _) => 80,
            (_, true) => 255,
            _ => 160,
        }])
    });
    (image, low)
}

/// Whether a race may lead over the ground.
fn drivable(ground: Ground) -> bool {
    use Ground::{BusPad, Gutter, Paving, Road, Shoulder, TrackSlab};
    matches!(
        ground,
        Road(_) | Gutter | BusPad | Paving | Shoulder | TrackSlab
    )
}
