//! Vehicles which somebody else drives.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use glam::Vec3;
use rtd_core::vehicle::{Blinker, Controls, Gear, VehicleSpec, VehicleState};
use rtd_passengers::{ActivityKind, BagKind, CLEAR_OF_DOOR, LuggageBay, Place, at_work};
use rtd_people::{Prop, Stage, Task, Wheel};
use rtd_render::{Instance, InstanceId, MeshHandle, Scene, Transform, Uploader};
use rtd_traffic::{Activity, Turning, Vehicle};
use rtd_vehicles::{Animator, Identity, Placed, Signals, road};
use rtd_world::Overhead;

use super::consist::Car;
use super::displays::{Lapse, Signs};
use super::shop::Product;
use crate::sim::cabin::steering;
use crate::sim::street::rotation;
use crate::sim::{PLAYER, Sim, yield_light};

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

/// Whoever drives a bus.
pub struct Driver {
    pub id: u64,
    pub frame: Transform,
    pub post: Post,
}

/// What a driver is busy with, in the vehicle's coordinates.
#[derive(Clone)]
pub enum Post {
    Wheel(Wheel),
    /// Loads bags from the ground beside the bus.
    Bay(Box<Stage>),
    /// Straps a wheelchair to the floor.
    Chair {
        at: Vec3,
        facing: f32,
    },
    /// Helps customers at the front door of a train.
    Door {
        at: Vec3,
        facing: f32,
    },
}

/// Seconds before departure when a coach's operator starts to load bags.
const LOADS_BEFORE: f64 = 210.0;

/// What a coach's operator loads during a layover.
struct Loading {
    bay: LuggageBay,
    /// Where the operator steps out, in the vehicle's coordinates.
    entrance: Vec3,
    /// Meters from the front bumper back to the handle.
    handle: f32,
    bags: Vec<Prop>,
    began: f64,
}

impl Loading {
    const PACE: f32 = 1.25;
    const DOOR: f32 = 2.5;
    const BAG: f32 = 9.0;

    /// How far open the bay is, and the operator, until the work is done.
    fn at(&self, time: f64) -> Option<(f32, Stage)> {
        let sill = self.bay.sill.with_z(0.0);
        let out = Vec3::Y * sill.y.signum();
        let from = sill + out * CLEAR_OF_DOOR;
        let near = sill + out * at_work(1.72);
        let walk = self.entrance.distance(from) / Self::PACE;
        let step = from.distance(near) / 0.8;
        let work = Self::BAG * self.bags.len() as f32;
        let spans = [walk, Self::DOOR, step, work, step, Self::DOOR, walk];
        let mut t = (time - self.began) as f32;
        let mut phase = 0;
        while t >= *spans.get(phase)? {
            t -= spans[phase];
            phase += 1;
        }
        let s = t / spans[phase];
        let mut stage = Stage::standing(Transform::default());
        stage.facing = -out.y * FRAC_PI_2;
        stage.elapsed = t;
        let (ends, open) = match phase {
            0 => ([self.entrance, from], 0.0),
            1 => ([from; 2], s),
            2 => ([from, near], 1.0),
            3 => ([near; 2], 1.0),
            4 => ([near, from], 1.0),
            5 => ([from; 2], 1.0 - s),
            _ => ([from, self.entrance], 0.0),
        };
        stage.position = ends[0].lerp(ends[1], s);
        let way = ends[1] - ends[0];
        if way != Vec3::ZERO {
            stage.activity = ActivityKind::Walk;
            stage.speed = way.length() / spans[phase];
            // Backs away from the bay.
            if phase == 4 {
                stage.speed = -stage.speed;
            } else {
                stage.facing = way.y.atan2(way.x);
            }
        }
        if phase == 3 {
            stage.activity = ActivityKind::StowBag;
            stage.duration = Some(work);
            stage.target = Some(self.bay.sill);
            stage.props.clone_from(&self.bags);
        } else if open > 0.0 && open < 1.0 {
            let (away, up) = LuggageBay::handle(open);
            let side = self.bay.sill + out * away;
            stage.task = Some(Task::Raise(Vec3::new(-self.handle, side.y, up)));
        }
        Some((open, stage))
    }
}

/// Radians from the middle to the end of the steering.
const LOCK: f32 = 8.0;

impl Driver {
    /// The player's operator, unless out of the seat.
    pub fn player(sim: &Sim, f: f64) -> Option<Self> {
        let mut wheel = sim.cabins.first()?.wheel?;
        if sim.foot.is_some() || sim.riders.attendant(PLAYER).is_some() {
            return None;
        }
        wheel.turn = -sim.controls.steering * LOCK;
        let chair = sim.riders.riders().iter().find_map(|r| match r.place {
            Place::Aboard { vehicle, pos, .. }
                if vehicle == PLAYER
                    && matches!(r.activity.kind, ActivityKind::Securement { .. }) =>
            {
                Some(Post::Chair {
                    at: pos,
                    facing: r.facing,
                })
            }
            _ => None,
        });
        let door = sim.beside_plate().filter(|_| sim.porter.at_plate());
        let door = door.map(|(at, facing)| Post::Door { at, facing });
        let (p, q) = sim.poses(f)[0];
        Some(Self {
            id: PLAYER_SEAT,
            frame: Transform::new(p, q.as_quat()),
            post: chair.or(door).unwrap_or(Post::Wheel(wheel)),
        })
    }
}

pub const PLAYER_SEAT: u64 = 1 << 33;
/// Meters from which operators show behind the glass.
const PEEK: f64 = 45.0;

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
    loading: Option<Loading>,
}

impl Unit {
    /// Where the operator sits, in a bus which is close enough to look into.
    pub fn driver(&self, v: &Vehicle, at: Moment) -> Option<Driver> {
        let driven = v.kind == rtd_traffic::Kind::Bus && self.car.index == 0;
        if at.away > PEEK || !driven || v.service.is_none() {
            return None;
        }
        let pose = v.sections.first()?.pose_at(at.t);
        let afoot = self.loading.as_ref().and_then(|l| l.at(at.time));
        Some(Driver {
            id: u64::from(v.id.0),
            frame: self.car.place(&self.spec, pose.position, rotation(&pose)),
            post: match afoot {
                Some((_, stage)) => Post::Bay(Box::new(stage)),
                None => Post::Wheel(steering(&self.product.model)?),
            },
        })
    }

    /// Opens a bay for a few bags shortly before a coach departs.
    fn load(&mut self, v: &Vehicle, at: Moment) {
        if v.activity != Activity::Layover {
            self.loading = None;
        } else if self.loading.is_none()
            && at.away < PEEK
            && at
                .due
                .is_some_and(|d| (LOADS_BEFORE - 20.0..LOADS_BEFORE).contains(&(d - at.time)))
            && let Some(&bay) = self.product.model.interior.bays.first()
            && let Some(door) = self.product.model.interior.doors.first()
        {
            let bag = |k: u32| {
                let n = (v.look >> (8 + 4 * k)) % 6;
                let color = [[38, 38, 42], [38, 66, 118], [150, 34, 36]][n as usize % 3];
                let (kind, size) = match n {
                    0..=2 => (BagKind::Checked, [480, 290, 720]),
                    3 | 4 => (BagKind::Duffel, [700, 340, 330]),
                    _ => (BagKind::CarryOn, [360, 230, 550]),
                };
                Prop::Bag { kind, color, size }
            };
            let sill = door.sill;
            self.loading = Some(Loading {
                bay,
                entrance: Vec3::new(sill.x, sill.y + 0.7 * sill.y.signum(), 0.0),
                handle: {
                    let door = &self.spec.luggage_doors[bay.door];
                    door.offset - 0.25 * door.width
                },
                bags: (0..1 + v.look % 3).map(bag).collect(),
                began: at.time,
            });
        }
        let work = self
            .loading
            .as_ref()
            .and_then(|l| Some((l.bay.door, l.at(at.time)?.0)));
        for (i, open) in self.state.luggage_doors.iter_mut().enumerate() {
            let to = work.filter(|w| w.0 == i).map_or(0.0, |w| w.1);
            *open += (to - *open).clamp(-0.6 * at.dt, 0.6 * at.dt);
        }
    }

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
            loading: None,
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
            overhead,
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
        self.load(v, at);
        if let Some(overhead) = overhead {
            self.car
                .collect(&self.spec, &mut self.signals, &transform, overhead);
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
        c.interior_lights = v.lights.interior || self.spec.lit_by_day();
        c.brake = if v.lights.brake { 0.3 } else { 0.0 };
        c.blinker = blinker(v);
        let model = &self.product.model;
        let state = self.car.state(&self.spec, s);
        yield_light::show(&mut self.signals, yield_light::pulls_out(state.speed));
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
pub struct Moment<'a> {
    /// Fraction of the way from the last step of traffic to the next.
    pub t: f64,
    /// Meters from the camera.
    pub away: f64,
    /// Seconds on the clock.
    pub time: f64,
    /// See [`super::outdoors::Outdoors::pulse`].
    pub pulse: f64,
    /// When the next trip starts, during a layover.
    pub due: Option<f64>,
    /// Seconds since the last frame.
    pub dt: f32,
    /// Daylight from 0 to 1.
    pub ambient: f32,
    pub overhead: Option<&'a Overhead>,
}

impl Drawn {
    pub fn driver(&self, v: &Vehicle, at: Moment) -> Option<Driver> {
        let Self::Modeled(units) = self else {
            return None;
        };
        units.first()?.driver(v, at)
    }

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
                    time: at.pulse,
                    daylight: at.ambient,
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
