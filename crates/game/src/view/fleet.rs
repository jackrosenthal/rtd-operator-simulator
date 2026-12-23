//! Vehicles which somebody else drives.

use std::sync::Arc;

use rtd_core::vehicle::{Blinker, Controls, Gear, VehicleSpec, VehicleState};
use rtd_render::{Instance, InstanceId, MeshHandle, Scene, Transform, Uploader};
use rtd_traffic::{Activity, Turning, Vehicle};
use rtd_vehicles::{Animator, Identity, Placed, Signals, road};

use super::consist::Car;
use super::displays::{Lapse, Signs};
use super::shop::Product;
use crate::sim::street::rotation;

/// Doors, wheels, and lamps of buses farther away stay as they are.
const LIVELY: f64 = 220.0;
const SIGNS: f64 = 160.0;

pub enum Drawn {
    /// One per bus or rail car, front first.
    Modeled(Vec<Unit>),
    /// Somebody else's car, truck, or bicycle.
    Road(Box<road::Placed>),
    /// One instance per section.
    Plain(Vec<InstanceId>),
}

pub struct Unit {
    car: Car,
    spec: VehicleSpec,
    signals: Signals,
    product: Arc<Product>,
    placed: Placed,
    animator: Animator,
    signs: Signs,
    state: VehicleState,
    controls: Controls,
    radius: f32,
}

impl Unit {
    pub fn new(
        product: Arc<Product>,
        who: &Identity,
        spec: &VehicleSpec,
        car: Car,
        up: &Uploader,
        scene: &mut Scene,
    ) -> Self {
        let model = &product.model;
        let home = Transform::default();
        let mut signals = Signals::default();
        car.equip(spec, &mut signals);
        Self {
            car,
            spec: spec.clone(),
            signals,
            placed: Placed::new(model, &product.uploaded, up, scene, home, 0, who),
            animator: Animator::new(model),
            signs: Signs::new(spec.class),
            state: VehicleState {
                doors: vec![0.0; spec.doors.len()],
                luggage_doors: vec![0.0; spec.luggage_doors.len()],
                wheel_rotation: vec![0.0; spec.axles.len()],
                suspension: vec![0.0; spec.axles.len()],
                engine_rpm: 700.0,
                air_pressure: [118.0, 108.0],
                ..VehicleState::default()
            },
            controls: Controls {
                doors_open: vec![false; spec.doors.len()],
                gear: Gear::Drive,
                ..Controls::default()
            },
            radius: spec.axles.first().map_or(0.48, |a| a.wheel_radius),
            product,
        }
    }

    fn update(
        &mut self,
        scene: &mut Scene,
        v: &Vehicle,
        sign: Option<(&str, &str)>,
        up: &Uploader,
        at: Moment,
    ) {
        let Moment {
            t,
            away,
            dt,
            ambient,
            ..
        } = at;
        let Some(section) = v.sections.get(self.car.index) else {
            return;
        };
        let pose = section.pose_at(t);
        let transform = self.car.place(&self.spec, pose.position, rotation(&pose));
        if away > LIVELY {
            scene.set_model_transform(self.placed.id, transform);
            return;
        }
        let s = &mut self.state;
        s.doors.fill(v.doors as f32);
        let turned = v.odometer / f64::from(self.radius);
        s.wheel_rotation
            .fill(turned.rem_euclid(std::f64::consts::TAU) as f32);
        s.speed = v.speed as f32;
        if self.car.count == 1
            && let [_, rear, ..] = &v.sections[..]
        {
            let bend = rear.pose_at(t).heading - pose.heading;
            s.articulation = bend.sin().atan2(bend.cos()) as f32;
        }
        let c = &mut self.controls;
        c.headlights = v.lights.head;
        c.interior_lights = v.lights.interior;
        c.brake = if v.lights.brake { 0.3 } else { 0.0 };
        c.blinker = blinker(v);
        let model = &self.product.model;
        let state = self.car.state(&self.spec, s);
        let pose = self.animator.update(model, &state, c, &self.signals, dt);
        self.placed.update(scene, transform, &pose);
        if away < SIGNS {
            let lapse = Lapse { dt, ambient };
            self.signs.update(scene, sign, &self.placed, up, lapse);
        }
    }
}

fn blinker(v: &Vehicle) -> Blinker {
    match v.lights.turning {
        _ if v.lights.hazard => Blinker::Hazard,
        Turning::Left => Blinker::Left,
        Turning::Right => Blinker::Right,
        Turning::Straight => Blinker::Off,
    }
}

/// When, and from where, a vehicle is seen.
#[derive(Clone, Copy)]
pub struct Moment {
    /// Fraction of the way from the last step of traffic to the next.
    pub t: f64,
    /// Meters from the camera.
    pub away: f64,
    /// Seconds on the clock.
    pub time: f64,
    /// Seconds since the last frame.
    pub dt: f32,
    /// Daylight from 0 to 1.
    pub ambient: f32,
}

impl Drawn {
    pub fn plain(meshes: &[MeshHandle], scene: &mut Scene) -> Self {
        let add = |&mesh: &MeshHandle| scene.add(Instance::new(mesh, Transform::default()));
        Self::Plain(meshes.iter().map(add).collect())
    }

    pub fn update(
        &mut self,
        scene: &mut Scene,
        v: &Vehicle,
        sign: Option<(&str, &str)>,
        up: &Uploader,
        at: Moment,
    ) {
        match self {
            Self::Modeled(units) => {
                for u in units {
                    u.update(scene, v, sign, up, at);
                }
            }
            Self::Road(placed) => {
                let poses: Vec<_> = v
                    .sections
                    .iter()
                    .map(|s| s.pose_at(at.t))
                    .map(|p| (p.position, rotation(&p)))
                    .collect();
                let parked = v.activity == Activity::Parked;
                let turns = |side| v.lights.hazard || v.lights.turning == side;
                let state = road::State {
                    poses: &poses,
                    acceleration: v.acceleration as f32,
                    odometer: v.odometer,
                    head: v.lights.head && !parked,
                    brake: v.lights.brake && !parked,
                    left: turns(Turning::Left),
                    right: turns(Turning::Right),
                    reverse: v.lights.reverse,
                    beacon: v.lights.beacon,
                    time: at.time,
                    away: at.away as f32,
                };
                placed.update(scene, &state, at.dt);
            }
            Self::Plain(list) => {
                for (&id, s) in list.iter().zip(&v.sections) {
                    let pose = s.pose_at(at.t);
                    let r = rotation(&pose).as_quat();
                    scene.set_transform(id, Transform::new(pose.position, r));
                }
            }
        }
    }

    pub fn remove(self, scene: &mut Scene, up: &Uploader) {
        match self {
            Self::Modeled(units) => {
                for u in units {
                    u.placed.remove(scene, up);
                }
            }
            Self::Road(placed) => placed.remove(scene),
            Self::Plain(list) => {
                for id in list {
                    scene.remove(id);
                }
            }
        }
    }
}
