//! The player's vehicle.

use std::sync::Arc;

use glam::{Affine3A, DVec3, Quat, Vec3};
use rtd_core::vehicle::Blinker;
use rtd_procgen::palette::Palette;
use rtd_render::{
    Instance, InstanceId, Light, LightId, MeshHandle, Pattern, Scene, Transform, Uploader,
};
use rtd_vehicles::{Animator, Control, Identity, Placed, Pose, Signals};

use super::bodies::{self, Body};
use super::consist::Car;
use super::displays::Shown;
use super::shop::Product;
use crate::devices::{Devices, Screen};
use crate::sim::{PLAYER, Player, Sim, yield_light};

/// Riders lower the front rack with the first bike, and fold the empty rack.
fn rack_down(sim: &Sim) -> bool {
    use rtd_passengers::ActivityKind as A;
    sim.riders.riders().iter().any(|r| {
        let done = r.activity.progress().unwrap_or(0.0);
        r.journey.vehicle == Some(PLAYER)
            && match r.activity.kind {
                A::LoadBike => done > 0.08,
                A::UnloadBike => done < 0.82,
                _ => r.racked().is_some(),
            }
    })
}

const BARRIER: &str = "barrier";
const CAB_DOOR: &str = "cab_door";
/// Seconds for which the door of a train's cab stays open behind the operator.
const PASSING: f32 = 3.0;

/// A vehicle with a model, a working cab, and mirrors.
pub struct Modeled {
    pub product: Arc<Product>,
    placed: Placed,
    animator: Animator,
    pub signals: Signals,
    pose: Pose,
    /// The operator is out of the seat.
    away: bool,
    /// Seconds until the operator closes the door of the cab.
    passing: f32,
    shown: Shown,
    /// Cars behind the first.
    trailers: Vec<Trailer>,
}

struct Trailer {
    car: Car,
    product: Arc<Product>,
    placed: Placed,
    animator: Animator,
    signals: Signals,
    shown: Shown,
}

impl Trailer {
    fn new(
        product: Arc<Product>,
        who: &Identity,
        car: Car,
        up: &Uploader,
        scene: &mut Scene,
    ) -> Self {
        let home = Transform::default();
        Self {
            car,
            placed: Placed::new(&product.model, &product.uploaded, up, scene, home, 0, who),
            animator: Animator::new(&product.model),
            signals: Signals::default(),
            shown: Shown::default(),
            product,
        }
    }
}

impl Modeled {
    /// Takes one product and identity per car, front first.
    pub fn new(
        cars: Vec<(Arc<Product>, Identity)>,
        up: &Uploader,
        scene: &mut Scene,
    ) -> Option<Self> {
        let count = cars.len();
        let mut cars = cars.into_iter().enumerate();
        let (_, (product, who)) = cars.next()?;
        let trailers = cars
            .map(|(index, (p, who))| Trailer::new(p, &who, Car { index, count }, up, scene))
            .collect();
        let model = &product.model;
        let placed = Placed::new(
            model,
            &product.uploaded,
            up,
            scene,
            Transform::default(),
            0,
            &who,
        );
        Some(Self {
            trailers,
            animator: Animator::new(model),
            placed,
            signals: Signals::default(),
            pose: Pose::default(),
            away: false,
            passing: 0.0,
            shown: Shown::default(),
            product,
        })
    }

    pub fn update(
        &mut self,
        scene: &mut Scene,
        sim: &Sim,
        devices: &Devices,
        up: &Uploader,
        f: f64,
        dt: f32,
    ) {
        let model = &self.product.model;
        self.signals.stop_requested = sim.riders.cabin(PLAYER).is_some_and(|c| c.stop_requested);
        let lowered = self.signals.readings.entry("bike_rack".into()).or_default();
        let goal = if rack_down(sim) { 1.0 } else { 0.0 };
        *lowered += (goal - *lowered).clamp(-dt / 1.1, dt / 1.1);
        show_lift(&mut self.signals, sim, dt);
        let paper = sim.printer.paper_out();
        self.signals.readings.insert("printer.ticket".into(), paper);
        yield_light::show(&mut self.signals, sim.yield_light.on(sim.controls.blinker));
        if self.away != sim.foot.is_some() {
            self.away = !self.away;
            self.passing = PASSING;
            let open = f32::from(u8::from(self.away));
            self.signals.switches.insert(BARRIER.into(), open);
        }
        if sim.rail() {
            let open = self.passing > 0.0 || sim.porter.at_cab_door();
            let open = f32::from(u8::from(open));
            self.signals.switches.insert(CAB_DOOR.into(), open);
            self.passing = (self.passing - dt).max(0.0);
        }
        let count = self.trailers.len() + 1;
        let car = Car { index: 0, count };
        car.equip(&sim.spec, &mut self.signals);
        let poses = sim.poses(f);
        let (p, q) = poses[0];
        let place = Transform::new(p, q.as_quat());
        if let Some(world) = &sim.world {
            car.collect(&sim.spec, &mut self.signals, &place, &world.overhead);
        }
        self.pose =
            self.animator
                .update(model, sim.player.lead(), &sim.controls, &self.signals, dt);
        self.placed.update(scene, place, &self.pose);
        scene.windshield = rtd_render::Windshield {
            size: model.windshield,
            wipers: self.pose.wipers,
        };
        self.shown.update(scene, devices, &self.placed, up);
        for t in &mut self.trailers {
            let (Some(state), Some(&(p, q))) =
                (sim.player.states().get(t.car.index), poses.get(t.car.index))
            else {
                continue;
            };
            t.car.equip(&sim.spec, &mut t.signals);
            let place = t.car.place(&sim.spec, p, q);
            if let Some(world) = &sim.world {
                t.car
                    .collect(&sim.spec, &mut t.signals, &place, &world.overhead);
            }
            t.signals.stop_requested = self.signals.stop_requested;
            let state = t.car.state(&sim.spec, state);
            let pose = t
                .animator
                .update(&t.product.model, &state, &sim.controls, &t.signals, dt);
            t.placed.update(scene, place, &pose);
            t.shown.update(scene, devices, &t.placed, up);
        }
    }

    /// How far the operator's barrier has opened, from 0 to 1.
    pub fn barrier(&self) -> f32 {
        self.animator.position(&self.product.model, BARRIER)
    }

    pub fn eye(&self) -> Vec3 {
        self.product.model.eye
    }

    /// Shows in the mirrors what an eye sees there.
    pub fn mirrors(&self, scene: &mut Scene, eye: DVec3) {
        scene.views = self.placed.views(&self.product.model, scene, eye);
    }

    /// The control on a ray in vehicle coordinates, and where the control is.
    pub fn pick(&self, origin: Vec3, direction: Vec3) -> Option<(&Control, Vec3)> {
        let model = &self.product.model;
        let world = self.pose.world(model);
        if world.is_empty() {
            return None;
        }
        let (_, c) = rtd_vehicles::pick(model, &world, origin, direction)?;
        Some((c, world[c.node].transform_point3(c.center)))
    }

    /// Where a control, a mirror, or a screen is, in vehicle coordinates.
    pub fn place(&self, name: &str) -> Option<Vec3> {
        let model = &self.product.model;
        let world = self.pose.world(model);
        let control = model.controls.iter().find(|c| c.name == name);
        if let Some(c) = control {
            return Some(world.get(c.node)?.transform_point3(c.center));
        }
        let mirror = model.mirrors.iter().find(|m| m.name == name);
        let screen = model.screens.iter().find(|s| s.name == name);
        let node = mirror.map(|m| m.node).or(screen.map(|s| s.node))?;
        Some(world.get(node)?.transform_point3(Vec3::ZERO))
    }

    /// The display on a ray in vehicle coordinates, with the pixel.
    pub fn display(&self, origin: Vec3, direction: Vec3) -> Option<(Screen, [f32; 2])> {
        let model = &self.product.model;
        let world = self.pose.world(model);
        let hits = model.screens.iter().filter(|s| !s.led).filter_map(|s| {
            let screen = Screen::named(&s.name)?;
            let back = world.get(s.node)?.inverse();
            let (o, d) = (
                back.transform_point3(origin),
                back.transform_vector3(direction),
            );
            let t = -o.x / d.x;
            let at = o + d * t;
            let (u, v) = (at.y / s.size.x + 0.5, 0.5 - at.z / s.size.y);
            let [w, h] = s.pixels.map(|p| p as f32);
            let inside = (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v);
            (t > 0.0 && d.x < 0.0 && inside).then_some((t, screen, [u * w, v * h]))
        });
        hits.min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, screen, at)| (screen, at))
    }

    pub fn remove(self, scene: &mut Scene, up: &Uploader) {
        self.placed.remove(scene, up);
        for t in self.trailers {
            t.placed.remove(scene, up);
        }
        scene.views.clear();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum LampKind {
    Brake,
    Left,
    Right,
}

/// A box with a dash, for a vehicle without a model.
pub struct Plain {
    sections: Vec<InstanceId>,
    wheels: Vec<InstanceId>,
    cab: InstanceId,
    steering: InstanceId,
    seat: Affine3A,
    headlights: Vec<LightId>,
    /// Position behind the front, side, and height of each lamp.
    lamps: Vec<(InstanceId, Vec3, LampKind)>,
}

impl Plain {
    pub fn new(
        sim: &Sim,
        body: &Body,
        palette: &Palette,
        lamp: [MeshHandle; 2],
        scene: &mut Scene,
    ) -> Self {
        let spec = &sim.spec;
        let units = if sim.rail() {
            sim.player.states().len()
        } else {
            1
        };
        let add = |scene: &mut Scene, mesh| scene.add(Instance::new(mesh, Transform::default()));
        let mut parts = Vec::new();
        for _ in 0..units {
            parts.extend(body.sections.iter().map(|&m| add(scene, m)));
        }
        let wheels = (0..units * spec.axles.len() * 2)
            .map(|_| add(scene, body.wheel))
            .collect();
        let eye = super::subject(sim, 1.0).eye();
        let (cab, rim, seat) = bodies::cab(palette, spec, eye);
        let half = spec.width / 2.0;
        let mut lamps = Vec::new();
        for side in [-1.0f32, 1.0] {
            let y = side * (half - 0.2);
            let turn = if side > 0.0 {
                LampKind::Left
            } else {
                LampKind::Right
            };
            for (mesh, at, kind) in [
                (0, Vec3::new(-spec.length - 0.02, y, 1.35), LampKind::Brake),
                (1, Vec3::new(-spec.length - 0.02, y, 1.65), turn),
                (1, Vec3::new(0.02, y, 1.0), turn),
            ] {
                lamps.push((add(scene, lamp[mesh]), at, kind));
            }
        }
        let headlights = [-1.0, 1.0]
            .map(|_| {
                scene.add_light(Light {
                    shadows: false,
                    enabled: false,
                    pattern: Pattern::LowBeam,
                    ..Light::spot(
                        DVec3::ZERO,
                        Vec3::X,
                        [1.0, 0.96, 0.9],
                        22_000.0,
                        90.0,
                        0.12,
                        0.45,
                    )
                })
            })
            .to_vec();
        Self {
            sections: parts,
            wheels,
            cab: add(scene, cab),
            steering: add(scene, rim),
            seat,
            headlights,
            lamps,
        }
    }

    pub fn remove(self, scene: &mut Scene) {
        let lamps = self.lamps.iter().map(|l| l.0);
        for id in self.sections.into_iter().chain(self.wheels).chain(lamps) {
            scene.remove(id);
        }
        scene.remove(self.cab);
        scene.remove(self.steering);
        for l in self.headlights {
            scene.remove_light(l);
        }
    }

    pub fn update(&self, scene: &mut Scene, sim: &Sim, f: f64, inside: bool) {
        let poses = sim.poses(f);
        for (&id, &(p, q)) in self.sections.iter().zip(&poses) {
            scene.set_transform(id, Transform::new(p, q.as_quat()));
            scene.instance_mut(id).visible = !inside;
        }
        let states = sim.player.states();
        let joint = bodies::sections(&sim.spec)[0].1;
        for (i, &id) in self.wheels.iter().enumerate() {
            let axles = sim.spec.axles.len();
            let (unit, k) = (i / (axles * 2), i % (axles * 2));
            let (axle, side) = (&sim.spec.axles[k / 2], if k % 2 == 0 { 1.0 } else { -1.0 });
            let (section, x) = if !sim.rail() && axle.offset > joint {
                (1, axle.offset - joint)
            } else {
                (unit, axle.offset)
            };
            let Some(&(p, q)) = poses.get(section) else {
                continue;
            };
            let state = &states[unit.min(states.len() - 1)];
            let at = DVec3::new(
                -f64::from(x),
                side * f64::from(axle.track) / 2.0,
                f64::from(axle.wheel_radius),
            );
            let steer = if axle.steered { state.steer_angle } else { 0.0 };
            let roll = state.wheel_rotation.get(k / 2).copied().unwrap_or(0.0);
            let turn = Quat::from_rotation_z(steer) * Quat::from_rotation_y(roll);
            scene.set_transform(id, Transform::new(p + q * at, q.as_quat() * turn));
            scene.instance_mut(id).visible = !inside;
        }
        let (p, q) = poses[0];
        scene.set_transform(self.cab, Transform::new(p, q.as_quat()));
        scene.instance_mut(self.cab).visible = inside;
        let wheel = match &sim.player {
            Player::Bus(b) => b.telemetry().steering_wheel as f32,
            Player::Train(_) => 0.0,
        };
        let (_, tilt, at) = self.seat.to_scale_rotation_translation();
        let spin = q.as_quat() * tilt * Quat::from_rotation_x(wheel);
        scene.set_transform(self.steering, Transform::new(p + q * at.as_dvec3(), spin));
        scene.instance_mut(self.steering).visible = inside && !sim.rail();

        let c = &sim.controls;
        let blink = (sim.time * 1.5).fract() < 0.5;
        let last = *poses.last().unwrap_or(&poses[0]);
        let tail = sim.spec.length
            - if poses.len() > 1 && !sim.rail() {
                joint
            } else {
                0.0
            };
        for &(id, at, kind) in &self.lamps {
            let rear = at.x < -1.0;
            let (p, q) = if rear { last } else { poses[0] };
            let at = if rear { at.with_x(-tail - 0.02) } else { at };
            scene.set_transform(id, Transform::new(p + q * at.as_dvec3(), q.as_quat()));
            let on = match kind {
                LampKind::Brake => c.brake > 0.02 || c.master < -0.02,
                LampKind::Left => blink && matches!(c.blinker, Blinker::Left | Blinker::Hazard),
                LampKind::Right => blink && matches!(c.blinker, Blinker::Right | Blinker::Hazard),
            };
            scene.instance_mut(id).visible = on && (!inside || !rear);
        }
        for (&id, side) in self.headlights.iter().zip([-1.0, 1.0]) {
            let light = scene.light_mut(id);
            let y = side * f64::from(sim.spec.width) * 0.36;
            light.position = p + q * DVec3::new(0.05, y, 0.75);
            // The pattern of a low beam includes the dip.
            let (pattern, dip) = if c.high_beams {
                (Pattern::HighBeam, -0.01)
            } else {
                (Pattern::LowBeam, 0.0)
            };
            light.pattern = pattern;
            let to = (q * DVec3::new(1.0, 0.0, dip)).normalize().as_vec3();
            if let rtd_render::LightKind::Spot { direction, .. } = &mut light.kind {
                *direction = to;
            }
            light.enabled = c.headlights;
        }
    }
}

/// Puts the platform of a wheelchair lift where the riders use it.
fn show_lift(signals: &mut Signals, sim: &Sim, dt: f32) {
    let Some((cabin, door)) = sim
        .riders
        .cabin(PLAYER)
        .and_then(|c| Some((c, c.lift_door()?)))
    else {
        return;
    };
    let readings = &mut signals.readings;
    readings.insert("lift".into(), cabin.platform());
    let out = sim.player.lead().ramp > 0.95;
    for (name, ground) in [("lift.outer", true), ("lift.inner", false)] {
        let flat = out && cabin.platform_at(0, door, ground);
        let at = readings.entry(name.into()).or_default();
        *at += (f32::from(u8::from(flat)) - *at).clamp(-dt / 0.8, dt / 0.8);
    }
}
