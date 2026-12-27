//! Draws the simulation.

mod bars;
pub mod bodies;
pub mod camera;
pub mod circuit;
pub mod clocks;
mod consist;
mod crowd;
pub mod departures;
mod displays;
mod doors;
pub mod exhibit;
mod fleet;
mod garaged;
pub mod lot;
pub mod outdoors;
pub mod own;
mod parked;
mod props;
pub mod racers;
pub mod set;
mod shop;
mod signals;
pub mod switches;
pub mod tiles;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::{DVec2, DVec3, Quat, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::Place;
use rtd_physics::collision::Segment;
use rtd_procgen::buildings::district;
use rtd_procgen::palette::{Lamp, Palette};
use rtd_procgen::props::Screen;
use rtd_render::{
    Camera, Gpu, Instance, InstanceId, MeshHandle, Renderer, Scene, Settings, Spray, Target,
    Transform, Ui,
};
use rtd_traffic::VehicleId;
use rtd_vehicles::Identity;
use rtd_world::{ObstacleKind, TileEvent};
use rustc_hash::FxHashMap;

use crate::devices::Devices;
use crate::sim::Sim;
use crate::training::lot::Piece;
use bodies::Body;
use camera::{Look, Mode, Rig, Subject};
use crowd::People;
use fleet::Drawn;
use garaged::Garaged;
use outdoors::Outdoors;
use parked::Parked;
use props::Props;
use shop::Shop;
use tiles::Tiles;

/// Vehicles farther away are not drawn, except from the air.
const FLEET_REACH: f64 = 1200.0;
/// Threads that build the models of cars and trucks at the start.
const MODELERS: usize = 3;

enum Own {
    Modeled(Box<own::Modeled>),
    Plain(own::Plain),
}

pub struct View {
    pub renderer: Renderer,
    pub scene: Scene,
    palette: Arc<Palette>,
    pub tiles: Tiles,
    pub rig: Rig,
    bodies: FxHashMap<String, Body>,
    road: Arc<rtd_vehicles::road::Fleet>,
    shop: Shop,
    lamp: [MeshHandle; 2],
    own: Option<Own>,
    /// Fleet numbers on `own`.
    painted: Vec<u32>,
    fleet: FxHashMap<VehicleId, Drawn>,
    /// Some vehicle near the camera is not in the scene yet.
    absent: bool,
    pub people: People,
    props: Props,
    parked: Parked,
    garaged: Garaged,
    lot: lot::Lot,
    pub mirrors: bool,
    marker: InstanceId,
    /// Where the last frame was seen from.
    last: Option<(Mode, DVec3)>,
}

impl View {
    /// `data` is the data directory.
    pub fn new(gpu: Gpu, settings: Settings, data: &Path) -> Self {
        let renderer = Renderer::new(gpu, settings.clone(), data);
        let palette = Arc::new(Palette::new(renderer.uploader()));
        let mut scene = Scene::new();
        let lamp = [Lamp::SignalRed, Lamp::SignalYellow].map(|l| {
            let mut b = rtd_procgen::kit::Builder::new();
            let size = Vec3::new(0.02, 0.09, 0.09);
            b.cuboid(palette.lamp(l), -size, size);
            palette.uploader().upload_mesh(&b.finish())
        });
        let mut sign = rtd_procgen::kit::Builder::new();
        sign.disc(
            palette.lamp(Lamp::PanelGreen),
            Vec3::Z * 0.03,
            Vec3::Z,
            0.45,
            24,
        );
        let marker = scene.add(Instance::new(
            palette.uploader().upload_mesh(&sign.finish()),
            Transform::default(),
        ));
        scene.instance_mut(marker).visible = false;
        let up = palette.uploader().clone();
        let road = rtd_vehicles::road::Fleet::new(&up);
        road.prepare(MODELERS);
        // Both paint pictures, which takes seconds.
        let (tiles, people) = std::thread::scope(|s| {
            let people = s.spawn(|| People::new(&up, data));
            (Tiles::new(palette.clone()), people.join().unwrap())
        });
        Self {
            tiles,
            renderer,
            scene,
            palette,
            rig: Rig::default(),
            bodies: FxHashMap::default(),
            road,
            shop: Shop::new(&up),
            people,
            props: Props::default(),
            parked: Parked::default(),
            garaged: Garaged::default(),
            lot: lot::Lot::default(),
            mirrors: settings.mirror_resolution > 0,
            lamp,
            own: None,
            painted: Vec::new(),
            fleet: FxHashMap::default(),
            absent: false,
            marker,
            last: None,
        }
    }

    /// Removes the vehicles and people of the last shift.
    pub fn clear(&mut self) {
        for (_, d) in self.fleet.drain() {
            d.remove(&mut self.scene, self.palette.uploader());
        }
        self.people.clear(&mut self.scene);
        self.props.clear(&mut self.scene);
        self.lot.clear(&mut self.scene);
        self.garaged.clear(&mut self.scene, self.palette.uploader());
        self.drop_own();
        self.shop.tidy([1, 6]);
    }

    fn body(&mut self, spec: &VehicleSpec) -> &Body {
        self.bodies
            .entry(spec.id.clone())
            .or_insert_with(|| bodies::body(&self.palette, spec))
    }

    /// Puts the player's vehicle into the scene.  A plain body stands in until
    /// the model is ready.
    fn own(&mut self, sim: &Sim) {
        self.rig.rider = sim.cabins.first().and_then(|c| c.outlook());
        let current = matches!(self.own, Some(Own::Modeled(_))) && self.painted == sim.numbers;
        if shop::modeled(&sim.spec) && !current {
            let livery = sim.job.livery.as_deref();
            let snow = self.scene.environment.weather.snow_cover;
            // The operator sees only the first car up close.
            let cars: Vec<_> = identities(sim)
                .into_iter()
                .enumerate()
                .map(|(i, who)| Some((self.shop.get(&sim.spec, i == 0, &who, livery, snow)?, who)))
                .collect();
            if let Some(cars) = cars.into_iter().collect() {
                self.drop_own();
                self.scene.label = "own vehicle";
                let up = self.palette.uploader();
                if let Some(own) = own::Modeled::new(cars, up, &mut self.scene) {
                    self.rig.eye = Some(own.eye());
                    self.own = Some(Own::Modeled(Box::new(own)));
                    self.painted.clone_from(&sim.numbers);
                }
            }
        }
        if self.own.is_none() {
            self.body(&sim.spec);
            self.scene.label = "own vehicle";
            let body = &self.bodies[&sim.spec.id];
            let own = own::Plain::new(sim, body, &self.palette, self.lamp, &mut self.scene);
            self.own = Some(Own::Plain(own));
        }
    }

    fn drop_own(&mut self) {
        self.rig.eye = None;
        match self.own.take() {
            Some(Own::Modeled(own)) => own.remove(&mut self.scene, self.palette.uploader()),
            Some(Own::Plain(own)) => own.remove(&mut self.scene),
            None => {}
        }
    }

    /// The player's vehicle, when the vehicle has a model.
    pub fn cab(&mut self) -> Option<&mut own::Modeled> {
        match &mut self.own {
            Some(Own::Modeled(own)) => Some(own),
            _ => None,
        }
    }

    /// Benches, shelter walls, and trash cans, when they changed.
    pub fn fixtures(&mut self) -> Option<Vec<rtd_passengers::Fixture>> {
        self.tiles.fixtures()
    }

    /// Doors of the shops nearby.
    pub fn doors(&self) -> impl Iterator<Item = rtd_traffic::Door> {
        self.tiles.doors()
    }

    /// Cars and buses around the player's vehicle which only the scenery holds.
    pub fn parked(&self, sim: &Sim) -> Vec<Segment> {
        let front = sim.poses(1.0)[0].0.truncate();
        let radius = f64::from(sim.spec.length) + 25.0;
        let mut out = self.parked.solids(front, radius);
        out.extend(self.garaged.solids(front, radius));
        out
    }

    /// Waits for models and people, for a picture.
    pub fn finish(&mut self, sim: &Sim) {
        let eye = self.camera(sim, 1.0).position;
        self.tiles.height = eye.z;
        let eye = eye.truncate();
        self.set_sky(&Outdoors::of(sim, 1.0), eye);
        self.tiles.fineness = 1.0 / f64::from(self.renderer.settings().lod_bias);
        self.tiles.finish(&mut self.scene, eye);
        self.road.finish();
        // The first pass orders the buses of a garage.
        loop {
            self.park(&Outdoors::of(sim, 1.0), eye);
            self.shop.finish();
            if !self.garaged.absent {
                break;
            }
            self.renderer.flush_uploads();
        }
        self.scene.label = "people";
        self.people.finish(&mut self.scene);
    }

    /// Takes meshes to the graphics card while no scene draws, since full
    /// queues hold up the workers.
    pub fn feed(&mut self) {
        let began = Instant::now();
        loop {
            self.renderer.trickle_uploads();
            if self.renderer.uploader().pending() == 0 || began.elapsed().as_millis() > 10 {
                break;
            }
        }
    }

    /// How many streets are on the way.
    pub fn waiting(&self) -> usize {
        self.tiles.waiting()
    }

    /// Orders the people and the vehicles around while the streets load.
    fn gather(&mut self, sim: &Sim) {
        let eye = self.camera(sim, 1.0).position;
        let (out, dt) = (Outdoors::of(sim, 1.0), 0.02);
        self.scene.spray.clear();
        let drivers = self.place_fleet(&out, eye, dt, Some(Duration::from_millis(5)), FLEET_REACH);
        self.scene.label = "people";
        self.people.thrift = self.renderer.settings().lod_bias;
        self.people.elbow = self.elbow(sim);
        self.people.invite(self.tiles.bystanders(), &out, eye);
        self.people
            .update(&mut self.scene, sim, 1.0, eye, &drivers, dt);
    }

    /// How close people come to the eyes before they disappear.
    fn elbow(&self, sim: &Sim) -> f64 {
        match self.rig.mode {
            _ if sim.foot.is_some() => 0.85,
            // Neighbors on a bench are 45 cm apart.
            Mode::Passenger if self.rig.perch.is_some() => 0.25,
            _ => 0.55,
        }
    }

    /// Whether the people and the vehicles around have their final look.
    pub fn gathered(&mut self) -> bool {
        self.people.dressed() && !self.shop.busy() && self.renderer.uploader().pending() == 0
    }

    /// Whether streets, meshes, or textures are on the way to the graphics
    /// card.
    pub fn loading(&self) -> bool {
        self.tiles.waiting() > 0 || self.renderer.uploader().pending() > 0 || !self.renderer.ready()
    }

    /// Works on the first frame behind a loading screen, and returns whether
    /// everything is there.
    pub fn prepare(&mut self, sim: &Sim, tiles: Vec<TileEvent>) -> bool {
        /// Streets which leave threads idle for people and vehicles.
        const LAST: usize = 6;
        self.load(sim, 0.02, tiles);
        let began = Instant::now();
        while self.tiles.waiting() > 0 && began.elapsed().as_millis() < 10 {
            self.load(sim, 0.0, Vec::new());
        }
        self.own(sim);
        if sim.settled() && self.tiles.waiting() <= LAST {
            self.gather(sim);
        }
        // No drawing takes the meshes to the graphics card meanwhile.
        self.renderer.flush_uploads();
        let modeled = matches!(self.own, Some(Own::Modeled(_)));
        // People and vehicles may still be on the way, so uploads do not count.
        self.tiles.waiting() == 0
            && self.renderer.ready()
            && !self.parked.absent
            && !self.garaged.absent
            && (modeled || !shop::modeled(&sim.spec))
    }

    /// Takes streamed tiles, and adds what the worker threads finished.
    pub fn load(&mut self, sim: &Sim, dt: f32, tiles: Vec<TileEvent>) {
        let eye = self.camera(sim, 1.0).position;
        self.tiles.height = eye.z;
        let eye = eye.truncate();
        self.load_around(&Outdoors::of(sim, 1.0), eye, dt, tiles);
    }

    fn load_around(&mut self, out: &Outdoors<'_>, eye: DVec2, dt: f32, tiles: Vec<TileEvent>) {
        self.set_sky(out, eye);
        let quality = self.renderer.settings();
        self.tiles.fineness = 1.0 / f64::from(quality.lod_bias);
        self.tiles
            .update(&mut self.scene, out, quality, eye, dt, tiles);
        self.park(out, eye);
    }

    fn park(&mut self, out: &Outdoors<'_>, eye: DVec2) {
        /// Time in a frame for buses in garages.
        const LIMIT: Duration = Duration::from_millis(2);
        let (rooms, fleet) = (self.tiles.rooms(), &self.fleet);
        let drawn = |v| fleet.contains_key(&v);
        self.parked
            .update(&mut self.scene, &self.road, rooms, out, eye, drawn);
        let up = self.palette.uploader();
        self.garaged
            .update(&mut self.scene, &mut self.shop, up, out, eye, Some(LIMIT));
    }

    fn set_sky(&mut self, out: &Outdoors<'_>, eye: DVec2) {
        let env = &mut self.scene.environment;
        env.city_glow = district::city_glow(eye.as_vec2());
        let before = env.unix_time;
        env.unix_time = crate::weather::unix_time(out.date, out.time);
        let skipped = (env.unix_time - before).abs() > 60.0;
        env.weather = out.weather.sky(out.time);
        env.weather.snow_cover = (out.weather.conditions(out.time).snow * 9.0).min(1.0);
        if skipped {
            self.cut();
        }
    }

    /// Moves everything to the state between the last two physics steps.
    pub fn update(&mut self, sim: &Sim, devices: &Devices, f: f64, dt: f32, tiles: Vec<TileEvent>) {
        self.load(sim, dt, tiles);
        self.own(sim);
        let s = subject(sim, f);
        self.rig.mirror = self.rig.look.zip(self.cab()).and_then(|(look, cab)| {
            cab.place(match look {
                Look::LeftMirror => "left.flat",
                Look::RightMirror => "right.flat",
                Look::Interior => "cabin",
            })
        });
        let open = |from: DVec3, to: DVec3| {
            let Some(world) = &sim.world else { return 1.0 };
            let mut share = 1.0f64;
            let middle = from.midpoint(to).truncate();
            world.obstacles_near(middle, from.distance(to) / 2.0 + 1.0, |o| {
                if camera::hides(o) {
                    share = share.min(camera::open(o, from, to));
                }
            });
            share
        };
        let screens = |p: DVec2, radius: f64| {
            let mut all: Vec<Screen> = self.tiles.screens(p, radius).copied().collect();
            if let Some(world) = &sim.world {
                world.obstacles_near(p, radius, |o| {
                    let foot = o.a.extend(o.z.0).as_vec3();
                    let same = |s: &Screen| s.foot.truncate().distance(foot.truncate()) < 1.0;
                    if o.kind == ObstacleKind::Pole && !all.iter().any(same) {
                        let height = (o.z.1 - o.z.0) as f32;
                        all.push(Screen::pole(foot, height, o.radius as f32));
                    }
                });
            }
            all
        };
        self.rig.update(&s, open, screens, dt);
        let camera = self.camera(sim, f);
        let eye = camera.position;
        let up = self.palette.uploader().clone();
        let inside = matches!(self.rig.mode, Mode::Seat | Mode::Passenger);
        match &mut self.own {
            Some(Own::Modeled(own)) => {
                own.update(&mut self.scene, sim, devices, &up, f, dt);
                if self.rig.mode == Mode::Seat && self.mirrors {
                    own.mirrors(&mut self.scene, eye);
                } else {
                    self.scene.views.clear();
                }
            }
            Some(Own::Plain(own)) => own.update(&mut self.scene, sim, f, inside),
            None => {}
        }
        self.mark_stop(sim);
        self.scene.spray.clear();
        if let Some(&(position, r)) = sim.poses(f).last().filter(|_| !sim.rail()) {
            let r = r.as_quat();
            let length = sim.spec.length / sim.poses(f).len() as f32;
            let rear = position - (r * Vec3::X * length).as_dvec3();
            let width = f64::from(sim.spec.width);
            let wet = sim.weather.sky(sim.time).wetness;
            let own = spray(wet, rear, r, sim.speed(), width);
            self.scene.spray.extend(own);
        }
        let mut drivers = self.place_fleet(&Outdoors::of(sim, f), eye, dt, None, FLEET_REACH);
        let works = sim.street.as_ref().map_or(&[][..], |s| s.traffic.props());
        let props = [works, &sim.warnings].concat();
        self.scene.label = "road work";
        self.props
            .update(&mut self.scene, &self.palette, &props, sim.time);
        if self.rig.mode != Mode::Seat {
            drivers.extend(fleet::Driver::player(sim, f));
        }
        self.scene.label = "people";
        self.people.thrift = self.renderer.settings().lod_bias;
        self.people.elbow = self.elbow(sim);
        self.people
            .invite(self.tiles.bystanders(), &Outdoors::of(sim, f), eye);
        self.people
            .update(&mut self.scene, sim, f, eye, &drivers, dt);
        let riders = sim.riders.riders().iter();
        let people: Vec<_> = riders
            .filter_map(|r| match r.place {
                Place::Ground { pos, .. } => Some(pos),
                Place::Aboard { .. } => None,
            })
            .collect();
        self.tiles.open_doors(&mut self.scene, &people, dt);
    }

    /// Shows what a lesson needs in the training lot.
    pub fn stage(&mut self, sim: &Sim, pieces: Option<&[Piece]>) {
        let world = sim.world.as_ref();
        self.lot
            .update(&mut self.scene, &self.palette, world, pieces);
    }

    /// Shows where the front belongs at the next stop.
    fn mark_stop(&mut self, sim: &Sim) {
        let mark = sim.ops.tracker().filter(|_| !sim.free()).and_then(|t| {
            let stop = &t.trip.stops[t.next_stop()?];
            let left = stop.dist - sim.dist;
            (left < 180.0 && matches!(sim.leg.kind, crate::sim::leg::LegKind::Trip(_)))
                .then_some(stop.dist)
        });
        let marker = self.scene.instance_mut(self.marker);
        marker.visible = mark.is_some() && sim.autopilot.is_none();
        if let Some(dist) = mark {
            let (p, _) = sim.leg.line.at(dist);
            self.scene.set_transform(self.marker, Transform::at(p));
        }
    }

    /// Moves the other vehicles, and tells who drives those close by.  With a
    /// `limit`, new vehicles wait for their models, and for the next call once
    /// the time is over.
    fn place_fleet(
        &mut self,
        out: &Outdoors<'_>,
        eye: DVec3,
        dt: f32,
        limit: Option<Duration>,
        reach: f64,
    ) -> Vec<fleet::Driver> {
        let began = Instant::now();
        self.absent = false;
        let mut drivers = Vec::new();
        let Some(traffic) = out.traffic else {
            return drivers;
        };
        let t = out.tick;
        let grime = road_film(out.weather, out.time);
        let wet = out.weather.sky(out.time).wetness;
        let snow = self.scene.environment.weather.snow_cover;
        let ambient = crate::devices::ambient(out.date, out.time, out.weather);
        let mut gone: Vec<VehicleId> = self.fleet.keys().copied().collect();
        for v in traffic.vehicles() {
            let away = v.front().distance(eye);
            if away > reach || v.presence < 0.1 {
                continue;
            }
            gone.retain(|g| *g != v.id);
            if let Some(s) = v.sections.last() {
                let pose = s.pose_at(t);
                let r = crate::sim::street::rotation(&pose).as_quat();
                let rear = pose.position - (r * Vec3::X * s.length as f32).as_dvec3();
                self.scene
                    .spray
                    .extend(spray(wet, rear, r, v.speed, s.width));
            }
            let spec = v
                .service
                .as_ref()
                .and_then(|s| s.spec)
                .map(|s| &out.schedule.curated.specs[s.0 as usize]);
            let drawn = self.fleet.remove(&v.id);
            self.scene.label = if spec.is_some() {
                "buses and trains"
            } else {
                "traffic"
            };
            let drawn = match (drawn, spec) {
                (Some(d @ Drawn::Modeled(_)), _) => d,
                (None, _) if limit.is_some_and(|l| began.elapsed() > l) => {
                    self.absent = true;
                    continue;
                }
                (drawn, Some(spec)) if shop::modeled(spec) => {
                    let count = if crate::sim::is_rail(spec.class) {
                        v.sections.len()
                    } else {
                        1
                    };
                    let numbers = v.service.as_ref().map(|s| &s.fleet_numbers);
                    let cars: Vec<_> = (0..count)
                        .map(|i| {
                            let number = numbers.and_then(|n| n.get(i).copied());
                            let who = numbered(spec, number);
                            Some((self.shop.get(spec, false, &who, None, snow)?, who))
                        })
                        .collect();
                    match (cars.into_iter().collect::<Option<Vec<_>>>(), drawn) {
                        (Some(cars), old) => {
                            if let Some(old) = old {
                                old.remove(&mut self.scene, self.palette.uploader());
                            }
                            let up = self.palette.uploader();
                            let scene = &mut self.scene;
                            let units = cars.into_iter().enumerate().map(|(index, (p, who))| {
                                let car = consist::Car { index, count };
                                fleet::Unit::new(p, &who, spec, car, up, scene)
                            });
                            Drawn::Modeled(units.collect())
                        }
                        (None, Some(old)) => old,
                        (None, None) if limit.is_some() => {
                            self.absent = true;
                            continue;
                        }
                        (None, None) => self.plain(v, spec),
                    }
                }
                (Some(d), _) => d,
                (None, Some(spec)) => self.plain(v, spec),
                (None, None) => {
                    let Some(model) = bodies::model(v, grime > 0.2) else {
                        continue;
                    };
                    if !self.road.ready(model) {
                        self.absent = true;
                        continue;
                    }
                    let occupied = v.activity != rtd_traffic::Activity::Parked;
                    let (road, scene) = (&self.road, &mut self.scene);
                    let placed = rtd_vehicles::road::Placed::new(
                        road, model, v.look, occupied, grime, scene,
                    );
                    Drawn::Road(Box::new(placed))
                }
            };
            let mut drawn = drawn;
            let sign = v.service.as_ref().filter(|s| s.on_trip).map(|s| {
                let net = &out.schedule.net;
                let trip = &net.trips[out.day.vehicle(s.vehicle).trips[s.trip].ix()];
                let pattern = &net.patterns[trip.pattern.ix()];
                let route = &net.routes[pattern.route.ix()];
                (route.short_name.as_str(), pattern.headsign.as_str())
            });
            let up = self.palette.uploader();
            let at = fleet::Moment {
                t,
                away,
                time: out.time,
                pulse: out.pulse,
                due: v.service.as_ref().filter(|s| !s.on_trip).map(|s| {
                    let trip = out.day.vehicle(s.vehicle).trips[s.trip];
                    f64::from(out.schedule.net.trips[trip.ix()].start.0)
                }),
                dt,
                ambient,
                overhead: out.world.map(|w| &*w.overhead),
            };
            drivers.extend(drawn.driver(v, at));
            drawn.update(&mut self.scene, v, sign, up, at);
            self.fleet.insert(v.id, drawn);
        }
        for g in gone {
            if let Some(d) = self.fleet.remove(&g) {
                d.remove(&mut self.scene, self.palette.uploader());
            }
        }
        drivers
    }

    /// A stand-in for a vehicle without a model.
    fn plain(&mut self, v: &rtd_traffic::Vehicle, spec: &VehicleSpec) -> Drawn {
        let body = self.body(spec).sections.clone();
        let n = body.len();
        let meshes: Vec<_> = (0..v.sections.len()).map(|i| body[i % n]).collect();
        Drawn::plain(&meshes, &mut self.scene)
    }

    pub fn camera(&self, sim: &Sim, f: f64) -> Camera {
        self.rig.camera(&subject(sim, f))
    }

    /// Lets the next picture's exposure start afresh.
    pub fn cut(&mut self) {
        self.last = None;
    }

    pub fn render(
        &mut self,
        camera: &Camera,
        dt: f32,
        target: Target<'_>,
        ui: impl FnOnce(&mut Ui<'_>),
    ) {
        let here = (self.rig.mode, camera.position);
        let jumped = self
            .last
            .is_none_or(|l| l.0 != here.0 || l.1.distance(here.1) > 25.0);
        if jumped {
            self.scene.cut();
        }
        self.last = Some(here);
        self.renderer
            .render(&mut self.scene, camera, dt, target, ui);
    }
}

/// How dirty the roads leave cars, from 0 to 1.
fn road_film(weather: &crate::weather::Day, time: f64) -> f32 {
    let sky = weather.sky(time);
    // Salt and slush linger through freezing nights.
    let frost = ((4.0 - weather.low) / 11.0).clamp(0.0, 1.0);
    (frost * 0.35 + sky.snow_cover.max(sky.snow.min(1.0)) * 0.6).min(1.0)
}

/// Number and livery of each car of the player's vehicle.
fn identities(sim: &Sim) -> Vec<Identity> {
    (0..sim.player.states().len())
        .map(|i| numbered(&sim.spec, sim.numbers.get(i).copied()))
        .collect()
}

fn numbered(spec: &VehicleSpec, number: Option<u32>) -> Identity {
    Identity {
        number: number.unwrap_or(Identity::first(spec).number),
        garage: String::new(),
    }
}

/// Mist that a vehicle's tires throw up from a wet road.
fn spray(wet: f32, rear: DVec3, heading: Quat, speed: f64, width: f64) -> Option<Spray> {
    let amount =
        ((wet - 0.35) / 0.4).clamp(0.0, 1.0) * ((speed as f32 - 7.0) / 18.0).clamp(0.0, 1.0);
    (amount > 0.02).then(|| Spray {
        position: rear + DVec3::Z * 0.5,
        trail: heading * Vec3::new(-0.7 * speed as f32, 0.0, 0.6),
        radius: width as f32 * 0.55,
        density: amount * 0.16 * width as f32 / 2.5,
    })
}

pub fn subject(sim: &Sim, f: f64) -> Subject<'_> {
    let (position, orientation) = sim.poses(f)[0];
    let c = sim.comfort();
    Subject {
        spec: &sim.spec,
        position,
        orientation,
        acceleration: Vec3::new(c.longitudinal as f32, c.lateral as f32, 0.0),
        speed: sim.speed() as f32,
        roofed: sim.roofed(),
    }
}
