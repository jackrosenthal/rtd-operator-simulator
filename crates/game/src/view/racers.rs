//! Buses in a race.

use std::sync::Arc;

use glam::{DQuat, DVec3};
use rtd_core::vehicle::{Blinker, Controls, Gear, VehicleSpec, VehicleState};
use rtd_render::{Scene, Transform, Uploader};
use rtd_vehicles::{Animator, Placed, Signals};

use super::displays::{Lapse, Signs};
use super::shop::Product;
use super::{View, numbered};

/// How a racer's bus looks.
#[derive(Clone, Debug)]
pub struct Look {
    pub spec: Arc<VehicleSpec>,
    /// Id, or empty for the livery which belongs to the number.
    pub livery: String,
    pub number: Option<u32>,
    /// Route and headsign.
    pub sign: (String, String),
    /// Paints the livery as finely as that of the vehicle which a player drives.
    pub fine: bool,
}

/// What a bus does in one frame.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    /// The leading end on the ground.
    pub place: (DVec3, DQuat),
    /// The section behind the joint relative to the front one, to the left.
    pub bend: f32,
    /// Meters per second.
    pub speed: f32,
    pub velocity: DVec3,
    /// Radians to the left.
    pub steer: f32,
    /// From -1 to 1.
    pub pedal: f32,
    pub horn: bool,
    /// Flashes on both sides.
    pub hazard: bool,
}

struct Unit {
    product: Arc<Product>,
    placed: Placed,
    animator: Animator,
    signals: Signals,
    signs: Signs,
}

struct Racer {
    look: Look,
    unit: Option<Unit>,
    state: VehicleState,
    controls: Controls,
    /// Radians which the wheels have turned.
    rolled: f64,
}

/// A bus as the ear needs the bus.
pub struct Heard<'a> {
    pub spec: &'a VehicleSpec,
    pub state: &'a VehicleState,
    pub controls: &'a Controls,
}

#[derive(Default)]
pub struct Racers {
    all: Vec<Racer>,
}

impl Racers {
    pub fn new(looks: Vec<Look>) -> Self {
        let racer = |look: Look| {
            let spec = &look.spec;
            Racer {
                state: VehicleState {
                    doors: vec![0.0; spec.doors.len()],
                    luggage_doors: vec![0.0; spec.luggage_doors.len()],
                    wheel_rotation: vec![0.0; spec.axles.len()],
                    suspension: vec![0.0; spec.axles.len()],
                    engine_rpm: 700.0,
                    air_pressure: [118.0, 108.0],
                    load_mass: 500.0,
                    ..VehicleState::default()
                },
                controls: Controls {
                    doors_open: vec![false; spec.doors.len()],
                    luggage_doors_open: vec![false; spec.luggage_doors.len()],
                    gear: Gear::Drive,
                    headlights: true,
                    interior_lights: true,
                    ..Controls::default()
                },
                rolled: 0.0,
                unit: None,
                look,
            }
        };
        Self {
            all: looks.into_iter().map(racer).collect(),
        }
    }

    /// Orders models, and returns whether every bus has one.
    pub fn dress(&mut self, view: &mut View) -> bool {
        let snow = view.scene.environment.weather.snow_cover;
        let up = view.palette.uploader().clone();
        view.scene.label = "racing buses";
        let mut done = true;
        for r in self.all.iter_mut().filter(|r| r.unit.is_none()) {
            let l = &r.look;
            let who = numbered(&l.spec, l.number);
            let livery = Some(l.livery.as_str()).filter(|l| !l.is_empty());
            let Some(product) = view.shop.get(&l.spec, l.fine, &who, livery, snow) else {
                done = false;
                continue;
            };
            let model = &product.model;
            let home = Transform::default();
            r.unit = Some(Unit {
                placed: Placed::new(
                    model,
                    &product.uploaded,
                    &up,
                    &mut view.scene,
                    home,
                    0,
                    &who,
                ),
                animator: Animator::new(model),
                signals: Signals::default(),
                signs: Signs::new(l.spec.class),
                product,
            });
        }
        done
    }

    /// Whether every bus has a model.
    pub fn dressed(&self) -> bool {
        self.all.iter().all(|r| r.unit.is_some())
    }

    /// `ambient` is the daylight from 0 to 1.
    pub fn update(&mut self, view: &mut View, motions: &[Motion], ambient: f32, dt: f32) {
        let up = view.palette.uploader().clone();
        for (r, m) in self.all.iter_mut().zip(motions) {
            r.step(m, dt);
            r.draw(&mut view.scene, &up, m, ambient, dt);
        }
    }

    pub fn heard(&self) -> impl Iterator<Item = Heard<'_>> {
        self.all.iter().map(|r| Heard {
            spec: &r.look.spec,
            state: &r.state,
            controls: &r.controls,
        })
    }

    pub fn strike(&mut self, view: &mut View) {
        let up = view.palette.uploader().clone();
        for u in self.all.drain(..).filter_map(|r| r.unit) {
            u.placed.remove(&mut view.scene, &up);
        }
        view.shop.tidy([1, 8]);
    }
}

impl Racer {
    fn step(&mut self, m: &Motion, dt: f32) {
        /// Meters per second in each gear.
        const GEAR: f32 = 6.5;
        let axle = self.look.spec.axles.first();
        let radius = axle.map_or(0.48, |a| a.wheel_radius);
        self.rolled += f64::from(m.speed * dt / radius);
        let s = &mut self.state;
        let turn = self.rolled.rem_euclid(std::f64::consts::TAU) as f32;
        s.wheel_rotation.fill(turn);
        (s.position, s.orientation) = m.place;
        s.velocity = m.velocity;
        let rate = (m.speed - s.speed) / dt.max(1e-3);
        s.acceleration += (rate.clamp(-30.0, 30.0) - s.acceleration) * (dt * 8.0).min(1.0);
        s.speed = m.speed;
        s.articulation = m.bend;
        s.steer_angle = m.steer;
        let ahead = m.speed.max(0.0);
        let gear = (ahead / GEAR).floor().min(4.0);
        let share = (ahead / GEAR - gear).clamp(0.0, 1.2);
        let revs = 800.0 + 1300.0 * share + 250.0 * m.pedal.max(0.0);
        s.engine_rpm += (revs - s.engine_rpm) * (dt * 7.0).min(1.0);
        s.gear_number = gear as i8 + 1;
        let c = &mut self.controls;
        c.throttle = m.pedal.max(0.0);
        c.brake = (-m.pedal).max(0.0) * 0.8;
        c.steering = -m.steer;
        c.horn = m.horn;
        c.blinker = if m.hazard {
            Blinker::Hazard
        } else {
            Blinker::Off
        };
    }

    fn draw(&mut self, scene: &mut Scene, up: &Uploader, m: &Motion, ambient: f32, dt: f32) {
        let Some(u) = &mut self.unit else { return };
        let model = &u.product.model;
        let pose = u
            .animator
            .update(model, &self.state, &self.controls, &u.signals, dt);
        let (p, q) = m.place;
        u.placed
            .update(scene, Transform::new(p, q.as_quat()), &pose);
        let (route, headsign) = &self.look.sign;
        let lapse = Lapse { dt, ambient };
        let sign = Some((route.as_str(), headsign.as_str()));
        u.signs.update(scene, sign, &u.placed, up, lapse);
        if self.look.fine {
            scene.windshield = rtd_render::Windshield {
                size: model.windshield,
                wipers: pose.wipers,
            };
        }
    }
}
