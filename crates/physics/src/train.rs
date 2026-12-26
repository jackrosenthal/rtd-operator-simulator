use std::f64::consts::TAU;

use glam::{DMat3, DQuat, DVec2, DVec3};
use rtd_core::vehicle::{
    Controls, Gear, MobilityAid, Powertrain, VehicleClass, VehicleSpec, VehicleState,
};

use crate::body::{DOOR_ENABLE_SPEED, DoorLeaf};
use crate::collision::Body;
use crate::comfort::Comfort;
use crate::track::{Overhead, Track, TrackSample};
use crate::{DT, GRAVITY, SUB_DT, SUBSTEPS, approach, lerp, smoothstep};

/// Train parameters which `VehicleSpec` does not cover.
#[derive(Clone, Debug)]
pub struct TrainConfig {
    /// Meters above sea level; thins the air for drag.
    pub altitude: f64,
    /// Rate at which tractive and braking effort builds, in m/s³.
    pub jerk: f64,
    /// Seconds without effort between braking and power, and between power
    /// and braking.
    pub dead_time: (f64, f64),
    /// Short-time power at the wheels over the motors' continuous rating.
    pub overload: f64,
    /// Magnetic track brake deceleration at low speed, 0 when not fitted, in
    /// m/s².
    pub track_brake: f64,
    /// Seconds without the deadman before the emergency brakes apply.
    pub deadman_delay: f64,
    /// Seconds from the return of line voltage to traction.
    pub power_restore: f64,
    /// Heating, cooling, lights, and compressors per car, in watts.
    pub auxiliary_power: f64,
    /// Ohms between the substation and the train.
    pub line_resistance: f64,
    /// Free play in each coupler.
    pub coupler_slack: f64,
    /// Drag coefficient of the leading end, and the increment per trailing
    /// car.
    pub drag: (f64, f64),
}

impl TrainConfig {
    pub fn for_spec(spec: &VehicleSpec) -> Self {
        let light = spec.class == VehicleClass::LightRail;
        let performance = &spec.performance;
        let supplement = performance.emergency_brake - performance.service_brake * 1.1;
        Self {
            altitude: 1600.0,
            jerk: if light { 1.5 } else { 0.9 },
            dead_time: (0.6, 0.3),
            overload: if light { 1.5 } else { 2.0 },
            track_brake: if light {
                f64::from(supplement).max(0.0)
            } else {
                0.0
            },
            deadman_delay: 1.5,
            power_restore: if light { 0.6 } else { 2.5 },
            auxiliary_power: if light { 45e3 } else { 110e3 },
            line_resistance: if light { 0.025 } else { 1.0 },
            coupler_slack: 0.006,
            drag: if light { (0.75, 0.20) } else { (0.80, 0.18) },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrakeState {
    #[default]
    Released,
    Service,
    /// Friction brakes hold the standing train.
    Holding,
    /// Latched until the train stops and the operator returns to coast or
    /// braking with the deadman held.
    Emergency,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TrainTelemetry {
    pub brake: BrakeState,
    /// Total force at the wheels in newtons, positive forward.
    pub tractive_effort: f64,
    /// Share of braking from the motors, from 0 to 1.
    pub dynamic_share: f64,
    /// Volts at the pantograph; 0 in a dead section.
    pub line_voltage: f64,
    /// Amperes drawn by the whole train, negative while regenerating.
    pub line_current: f64,
    /// Net energy from the wire since construction.
    pub energy_kwh: f64,
    pub sanding: bool,
    pub track_brakes: bool,
    /// The deadman is released, and the penalty brake is about to apply.
    pub deadman_warning: bool,
    /// Lateral acceleration which the cant leaves unbalanced, in m/s².
    pub cant_deficiency: f64,
}

/// A group of closely spaced axles which carries the car on a pivot.
#[derive(Clone, Copy, Debug)]
struct Bogie {
    offset: f64,
    powered: bool,
    /// Share of the car's weight.
    weight: f64,
    /// Tread speed in excess of the car's speed.
    slip: f64,
    /// Effort permitted by slip control, from 0 to 1.
    limit: f64,
    /// Seconds of sand left under the wheels after a slide.
    sand: f64,
}

#[derive(Clone, Debug)]
struct Car {
    distance: f64,
    velocity: f64,
    bogies: Vec<Bogie>,
    /// Bogie carrying each axle.
    axle_bogies: Vec<usize>,
    load: f64,
    doors: Vec<DoorLeaf>,
    friction: f64,
    /// Body sway from the track plane.
    sway: f64,
    sway_rate: f64,
    traction: f64,
    since_live: f64,
    live: bool,
    comfort: Comfort,
    lateral_impulse: f64,
}

/// Coupled cars on a [`Track`], leading car first.
///
/// The cars move along the rails with one degree of freedom each, and their
/// bodies span chords between their bogies.
#[derive(Clone, Debug)]
pub struct Train {
    spec: VehicleSpec,
    config: TrainConfig,
    cars: Vec<Car>,
    states: Vec<VehicleState>,
    voltage: f64,
    power: f64,
    pivots: (usize, usize),
    /// Commanded acceleration after jerk limiting, positive forward.
    command: f64,
    /// Direction of the last effort: 1 for power, and -1 for braking.
    mode: f64,
    /// Seconds without effort.
    coasted: f64,
    emergency: bool,
    holding: bool,
    deadman_released: f64,
    sides: (bool, bool),
    /// 0 folded away to 1 on the high block, at a front door of the leading car.
    plate: f64,
    line_current: f64,
    telemetry: TrainTelemetry,
}

pub const MAX_CARS: usize = 8;

/// Rotating wheels, gears, and motors, as a share of the empty mass.
const ROTATING_MASS: f64 = 0.09;
const COUPLER_STIFFNESS: f64 = 9e6;
/// Seconds in which the operator folds the plate out, or back.
const PLATE_TIME: f64 = 6.0;

impl Train {
    /// Couples `cars` vehicles of one type, with the front of the leading car
    /// at `distance` along the track.
    pub fn new(spec: &VehicleSpec, cars: usize, distance: f64) -> Self {
        Self::with_config(spec, TrainConfig::for_spec(spec), cars, distance)
    }

    /// # Panics
    ///
    /// Panics when `cars` is 0 or above [`MAX_CARS`], or when the spec is not a rail vehicle with
    /// at least two bogies.
    pub fn with_config(
        spec: &VehicleSpec,
        config: TrainConfig,
        cars: usize,
        distance: f64,
    ) -> Self {
        assert!(
            (1..=MAX_CARS).contains(&cars),
            "a train has 1 to {MAX_CARS} cars, not {cars}"
        );
        let Powertrain::ElectricRail { voltage, power } = spec.powertrain else {
            panic!("{} is not an electric rail vehicle", spec.id);
        };
        let (bogies, axle_bogies) = group_axles(spec);
        assert!(bogies.len() >= 2, "{} needs two bogies", spec.id);
        // An articulated car's front half rides on the first bogie and the
        // bogie below the joint.
        let pivot = spec.articulation.map_or(bogies.len() - 1, |joint| {
            (1..bogies.len())
                .min_by(|&a, &b| {
                    let gap = |i: usize| (bogies[i].offset - f64::from(joint)).abs();
                    gap(a).total_cmp(&gap(b))
                })
                .unwrap_or(1)
        });
        // Length runs over the couplers.
        let pitch = f64::from(spec.length);
        let car = |i: usize| Car {
            distance: distance - i as f64 * pitch,
            velocity: 0.0,
            bogies: bogies.clone(),
            axle_bogies: axle_bogies.clone(),
            load: 0.0,
            doors: spec.doors.iter().map(DoorLeaf::new).collect(),
            friction: 0.0,
            sway: 0.0,
            sway_rate: 0.0,
            traction: 0.0,
            since_live: 1e3,
            live: true,
            comfort: Comfort::default(),
            lateral_impulse: 0.0,
        };
        let state = VehicleState {
            position: DVec3::ZERO,
            orientation: DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            speed: 0.0,
            acceleration: 0.0,
            lateral_acceleration: 0.0,
            articulation: 0.0,
            steer_angle: 0.0,
            wheel_rotation: vec![0.0; spec.axles.len()],
            suspension: vec![0.0; spec.axles.len()],
            doors: vec![0.0; spec.doors.len()],
            luggage_doors: Vec::new(),
            kneel: 0.0,
            ramp: 0.0,
            engine_rpm: 0.0,
            gear_number: 0,
            air_pressure: [0.0; 2],
            interlock: false,
            wheel_slip: false,
            load_mass: 0.0,
        };
        Self {
            config,
            cars: (0..cars).map(car).collect(),
            states: vec![state; cars],
            voltage: f64::from(voltage),
            power: f64::from(power),
            pivots: (0, pivot),
            command: 0.0,
            mode: -1.0,
            coasted: 1.0,
            emergency: false,
            holding: true,
            deadman_released: 0.0,
            sides: (true, true),
            plate: 0.0,
            line_current: 0.0,
            telemetry: TrainTelemetry::default(),
            spec: spec.clone(),
        }
    }

    pub fn spec(&self) -> &VehicleSpec {
        &self.spec
    }

    /// One state per car, leading car first.  Valid after the first `step` or
    /// [`Train::place`].
    pub fn states(&self) -> &[VehicleState] {
        &self.states
    }

    pub fn telemetry(&self) -> &TrainTelemetry {
        &self.telemetry
    }

    pub fn comfort(&self, car: usize) -> &Comfort {
        &self.cars[car].comfort
    }

    /// Position of the leading car's front along the track.
    pub fn distance(&self) -> f64 {
        self.cars[0].distance
    }

    pub fn speed(&self) -> f64 {
        self.cars[0].velocity
    }

    /// Meters from the front of the leading car to the rear of the last car.
    pub fn length(&self) -> f64 {
        let last = &self.cars[self.cars.len() - 1];
        self.cars[0].distance - last.distance + f64::from(self.spec.length)
    }

    /// Sets the passenger mass in one car, in kilograms.
    pub fn set_load(&mut self, car: usize, mass: f64) {
        self.cars[car].load = mass.max(0.0);
    }

    /// Selects the sides on which the operator's door controls act.  Doors on
    /// a side not enabled close.
    pub fn enable_doors(&mut self, left: bool, right: bool) {
        self.sides = (left, right);
    }

    /// Moves the train along the track, rolling at `speed`.
    pub fn place<T: Track + ?Sized>(&mut self, distance: f64, speed: f64, track: &T) {
        let pitch = f64::from(self.spec.length);
        for (i, car) in self.cars.iter_mut().enumerate() {
            car.distance = distance - i as f64 * pitch;
            car.velocity = speed;
            car.friction = 0.0;
            car.comfort = Comfort::default();
            for b in &mut car.bogies {
                (b.slip, b.limit, b.sand) = (0.0, 1.0, 0.0);
            }
        }
        self.command = 0.0;
        self.coasted = 1.0;
        self.emergency = false;
        self.holding = speed == 0.0;
        self.refresh_states(track);
    }

    /// Advances the simulation by [`DT`].
    pub fn step<T: Track + ?Sized>(&mut self, controls: &Controls, track: &T) {
        let doors_open = self.step_doors(controls);
        self.step_emergency(controls);
        let master = f64::from(controls.master).clamp(-1.0, 1.0);
        let direction = match controls.gear {
            Gear::Drive => 1.0,
            Gear::Reverse => -1.0,
            Gear::Neutral => 0.0,
        };
        let speed = self.speed();
        let traction_allowed =
            !doors_open && !self.emergency && !controls.parking_brake && direction * speed > -0.3;

        let performance = &self.spec.performance;
        let service = f64::from(performance.service_brake);
        let target = if self.emergency {
            -service * 1.1
        } else if doors_open || controls.parking_brake {
            -service
        } else if master > 0.0 && !traction_allowed {
            0.0
        } else if master >= 0.0 {
            master * f64::from(performance.acceleration)
        } else {
            master * service
        };
        let jerk = if self.emergency {
            6.0
        } else {
            self.config.jerk
        };
        // Releasing effort is quicker than building effort.
        let easing = target.abs() < self.command.abs() || target * self.command < 0.0;
        let rate = if easing { jerk * 1.3 } else { jerk };
        let next = approach(self.command, target, rate * DT);
        let next = if next * self.command < 0.0 { 0.0 } else { next };
        let (to_power, to_brake) = self.config.dead_time;
        let wait = if target > 0.0 { to_power } else { to_brake };
        let ready = target * self.mode >= 0.0
            || self.coasted >= wait
            || self.emergency
            || speed.abs() < 0.5;
        self.command = if self.command == 0.0 && !ready {
            0.0
        } else {
            next
        };
        if self.command == 0.0 {
            self.coasted += DT;
        } else {
            self.coasted = 0.0;
            self.mode = self.command.signum();
        }

        let stopped = self.cars.iter().all(|c| c.velocity.abs() < 0.03);
        let idle = master <= 0.0 || !traction_allowed || direction == 0.0;
        if stopped && idle {
            self.holding = true;
        } else if self.holding && self.pulls_away(direction, track) {
            self.holding = false;
        }

        let mut before = [0.0; MAX_CARS];
        for (b, c) in before.iter_mut().zip(&self.cars) {
            *b = c.velocity;
        }
        self.step_cars(direction, track);
        self.settle_bodies(&before, track);
        for state in &mut self.states {
            state.interlock = doors_open;
        }
        self.telemetry.brake = if self.emergency {
            BrakeState::Emergency
        } else if self.holding {
            BrakeState::Holding
        } else if self.command < -0.01 {
            BrakeState::Service
        } else {
            BrakeState::Released
        };
    }

    fn step_doors(&mut self, controls: &Controls) -> bool {
        let stopped = self.speed().abs() < DOOR_ENABLE_SPEED;
        let sides = self.sides;
        let mut any_open = false;
        let mut reached = false;
        for (k, (car, state)) in self.cars.iter_mut().zip(&mut self.states).enumerate() {
            for (i, (leaf, door)) in car.doors.iter_mut().zip(&self.spec.doors).enumerate() {
                let front = k == 0 && door.offset < self.spec.length / 2.0;
                let plate = front && door.mobility_aid == Some(MobilityAid::Plate);
                let enabled = if door.right_side { sides.1 } else { sides.0 };
                let wanted = controls.doors_open.get(i).copied().unwrap_or(false);
                // The plate lies in the open door.
                let held = plate && self.plate > 0.0 && leaf.fully_open();
                state.doors[i] = leaf.step(held || wanted && enabled && stopped, DT);
                any_open |= !leaf.closed();
                reached |= plate && leaf.fully_open();
            }
        }
        let out = f64::from(controls.ramp && reached);
        self.plate = approach(self.plate, out, DT / PLATE_TIME);
        self.states[0].ramp = self.plate as f32;
        any_open
    }

    fn step_emergency(&mut self, controls: &Controls) {
        let moving = self.speed().abs() > 0.1;
        let needed = moving || controls.master > 0.0;
        if controls.deadman_held || !needed {
            self.deadman_released = 0.0;
        } else {
            self.deadman_released += DT;
        }
        self.telemetry.deadman_warning = self.deadman_released > 0.0 && !self.emergency;
        if controls.emergency_brake || self.deadman_released > self.config.deadman_delay {
            self.emergency = true;
        } else if self.emergency && !moving && controls.master <= 0.0 && controls.deadman_held {
            self.emergency = false;
        }
    }

    fn car_mass(&self, car: &Car) -> f64 {
        f64::from(self.spec.curb_mass) + car.load
    }

    /// Whether the motors can hold the train without the friction brakes.
    fn pulls_away<T: Track + ?Sized>(&self, direction: f64, track: &T) -> bool {
        let (mut needed, mut mass) = (0.0, 0.0);
        for car in &self.cars {
            let m = self.car_mass(car);
            let middle = car.distance - f64::from(self.spec.length) / 2.0;
            needed += m * GRAVITY * track.sample(middle).tangent.z * direction;
            mass += m;
        }
        let available = self
            .command
            .min(f64::from(self.spec.performance.acceleration));
        available > 0.02 && available * mass > needed
    }

    fn step_cars<T: Track + ?Sized>(&mut self, direction: f64, track: &T) {
        let count = self.cars.len();
        let performance = self.spec.performance;
        let curb = f64::from(self.spec.curb_mass);
        let rotating = curb * ROTATING_MASS;
        let length = f64::from(self.spec.length);
        let pitch = length;
        let density = 1.225 * (-self.config.altitude / 8500.0).exp();
        let area = f64::from(self.spec.width) * f64::from(self.spec.height) * 0.9;

        let mut external = [0.0; MAX_CARS];
        let mut opposing = [0.0; MAX_CARS];
        let mut effort_total = 0.0;
        let mut dynamic_total = 0.0;
        let mut brake_total = 0.0;
        let mut wire_power = 0.0;
        let mut slipping = false;
        let alternating = self.voltage > 5000.0;
        let rated = self.power * self.config.overload;
        let front = self.cars[0].distance;

        for (i, car) in self.cars.iter_mut().enumerate() {
            let mass = curb + car.load;
            let weight = mass * GRAVITY;
            let v = car.velocity;
            let speed = v.abs();
            let sense = if speed > 1e-6 { v.signum() } else { 0.0 };

            // Cars run in pairs on alternating current, and the second car of
            // a pair carries the pantograph.
            let collector = if alternating {
                (i | 1).min(count - 1)
            } else {
                i
            };
            let middle = track.sample(car.distance - length / 2.0);
            let pantograph = if collector == i {
                middle
            } else {
                track.sample(front - collector as f64 * pitch - length / 2.0)
            };
            car.live = pantograph.overhead == Overhead::Live;
            car.since_live = if car.live { car.since_live + DT } else { 0.0 };
            let restore = self.config.power_restore;
            let supply = if car.live {
                smoothstep(restore, restore + 1.0, car.since_live)
            } else {
                0.0
            };

            // Propulsion follows the load weighing, so a full train
            // accelerates like an empty train until the power limit.
            let moving_mass = mass + rotating;
            let margin = f64::from(performance.top_speed) + 0.3 - speed;
            let limit = rated / speed.max(0.5);
            let pull =
                (self.command.max(0.0) * moving_mass).min(limit) * margin.clamp(0.0, 1.0) * supply;
            car.traction = approach(car.traction, pull, moving_mass * 3.0 * DT);

            // Motors brake first; friction fills the rest after a lag.
            let powered: f64 = car
                .bogies
                .iter()
                .filter(|b| b.powered)
                .map(|b| b.weight)
                .sum();
            let wanted = (-self.command).max(0.0) * moving_mass;
            let fade = smoothstep(1.6, 2.8, speed);
            let accepted = if alternating { supply } else { 1.0 };
            let dynamic = wanted
                .min(rated * 1.3 / speed.max(0.5))
                .min(0.19 * weight * powered)
                * fade
                * accepted;
            let friction_wanted = if self.holding {
                1.3 * moving_mass
            } else {
                let rolling: f64 = car
                    .bogies
                    .iter()
                    .filter(|b| b.powered)
                    .map(|b| b.weight / powered * b.limit)
                    .sum();
                wanted - dynamic * rolling
            };
            let lag = if self.emergency { 0.15 } else { 0.25 };
            car.friction += (friction_wanted - car.friction) * (1.0 - (-DT / lag).exp());

            let sanding = self.emergency;
            let mut drive = 0.0;
            let mut braking = 0.0;
            let mut grade = 0.0;
            let mut curve = 0.0;
            for b in &mut car.bogies {
                let rail = track.sample(car.distance - b.offset);
                let load = weight * b.weight;
                grade -= load * rail.tangent.z;
                curve += load * 0.75 * rail.curvature.abs();

                let share = if b.powered { b.weight / powered } else { 0.0 };
                let pull = car.traction * direction * share * b.limit;
                let hold = (dynamic * share + car.friction * b.weight) * b.limit;
                let sanded = if sanding || b.sand > 0.0 {
                    (rail.adhesion + 0.08).min(rail.adhesion.max(0.25))
                } else {
                    rail.adhesion
                };
                let adhesion = sanded / (1.0 + 0.008 * speed);
                let grip = adhesion * load;
                let demand = pull - hold * sense;
                let inertia = rotating * b.weight;
                let mut force = demand;
                if b.slip != 0.0 || demand.abs() > grip {
                    // Sliding steel holds less than rolling steel.
                    let toward = if b.slip != 0.0 {
                        b.slip.signum()
                    } else {
                        demand.signum()
                    };
                    force = toward * grip * (0.72 + 0.20 * (-b.slip.abs()).exp());
                    let slip = b.slip + (demand - force) / inertia * DT;
                    b.slip = if b.slip * slip < 0.0 { 0.0 } else { slip };
                    // Wheels lock, and no more, under braking.
                    if demand * sense < 0.0 {
                        b.slip = b.slip.clamp(-speed, speed);
                    }
                }
                let sliding = b.slip.abs() > 0.03 * speed + 0.15;
                slipping |= sliding;
                b.sand = if sliding { 4.0 } else { b.sand - DT };
                // The controller drops below what the rail holds until the
                // wheels roll, returns, and feels for more.
                let held = b.limit * grip / demand.abs().max(1.0);
                b.limit = if sliding {
                    approach(b.limit, (0.55 * held).clamp(0.05, 1.0), 6.0 * DT)
                } else if b.slip != 0.0 {
                    b.limit
                } else {
                    let rate = if b.limit < 0.9 * held { 3.0 } else { 0.15 };
                    (b.limit + rate * DT).min(1.0)
                };
                if pull.abs() >= hold {
                    drive += force;
                } else {
                    braking += force.abs();
                }
            }
            if self.emergency && speed > 0.05 {
                let rail = middle.adhesion / 0.30;
                // Sliding iron grips less as the speed rises.
                let grip = lerp(0.7, 1.0, rail.min(1.0)) / (1.0 + 0.03 * speed);
                braking += self.config.track_brake * mass * grip;
            }

            let tonnes = mass / 1000.0;
            let axles = self.spec.axles.len() as f64;
            let mut resistance = 6.4 * tonnes + 130.0 * axles + 0.10 * tonnes * speed;
            let coefficient = if i == 0 {
                self.config.drag.0
            } else {
                self.config.drag.1
            };
            resistance += 0.5 * density * coefficient * area * speed * speed;
            external[i] = grade + drive;
            opposing[i] = resistance + curve + braking;
            if sense == 0.0 {
                opposing[i] += car.friction;
            }

            let traction_power = car.traction * speed / 0.88 + self.config.auxiliary_power;
            let returned = dynamic * speed * 0.80;
            if car.live {
                wire_power += traction_power - returned;
            }
            effort_total += drive - braking * sense;
            dynamic_total += dynamic;
            brake_total += dynamic + car.friction;
        }

        for _ in 0..SUBSTEPS {
            let mut force = external;
            for i in 1..count {
                let gap = self.cars[i - 1].distance - self.cars[i].distance - pitch;
                let rate = self.cars[i - 1].velocity - self.cars[i].velocity;
                let slack = self.config.coupler_slack / 2.0;
                let stretch = gap - gap.clamp(-slack, slack);
                let damping = if stretch == 0.0 { 4e4 } else { 3e5 };
                let tension = COUPLER_STIFFNESS * stretch + damping * rate;
                force[i - 1] -= tension;
                force[i] += tension;
            }
            for (i, car) in self.cars.iter_mut().enumerate() {
                let inertia = curb + car.load + rotating;
                let free = car.velocity + force[i] / inertia * SUB_DT;
                car.velocity = approach(free, 0.0, opposing[i] / inertia * SUB_DT);
                car.distance += car.velocity * SUB_DT;
            }
        }

        let current = wire_power / self.voltage;
        let live = self.cars.iter().any(|c| c.live);
        self.line_current += (current - self.line_current) * (1.0 - (-DT / 0.05_f64).exp());
        let t = &mut self.telemetry;
        t.tractive_effort = effort_total;
        t.dynamic_share = if brake_total > 1.0 {
            dynamic_total / brake_total
        } else {
            0.0
        };
        t.line_current = self.line_current;
        t.line_voltage = if live {
            self.voltage - self.line_current * self.config.line_resistance
        } else {
            0.0
        };
        t.energy_kwh += wire_power * DT / 3.6e6;
        let sand = |c: &Car| c.bogies.iter().any(|b| b.sand > 0.0);
        t.sanding =
            self.cars[0].velocity.abs() > 0.1 && (self.emergency || self.cars.iter().any(sand));
        t.track_brakes = self.emergency && self.config.track_brake > 0.0;
        for state in &mut self.states {
            state.wheel_slip = slipping;
        }
    }

    fn settle_bodies<T: Track + ?Sized>(&mut self, before: &[f64; MAX_CARS], track: &T) {
        let length = f64::from(self.spec.length);
        for (i, car) in self.cars.iter_mut().enumerate() {
            let rail = track.sample(car.distance - length / 2.0);
            let v = car.velocity;
            let lateral = v * v * rail.curvature - GRAVITY * rail.cant.sin();
            let acceleration = (v - before[i]) / DT;
            car.comfort.update(
                v,
                acceleration,
                lateral,
                v * v * vertical_curvature(track, car.distance - length / 2.0),
            );
            if i == 0 {
                self.telemetry.cant_deficiency = lateral;
            }
            // The body leans outward on the secondary springs: 0.7 Hz with
            // light damping.
            let frequency = 0.7 * TAU;
            let target = lateral * 0.018 + car.lateral_impulse;
            car.lateral_impulse = 0.0;
            car.sway_rate += (frequency * frequency * (target - car.sway)
                - 2.0 * 0.3 * frequency * car.sway_rate)
                * DT;
            car.sway += car.sway_rate * DT;
        }
        for (car, state) in self.cars.iter().zip(&mut self.states) {
            for (axle, spec) in self.spec.axles.iter().enumerate() {
                let slip = car.bogies[car.axle_bogies[axle]].slip;
                let turn = (car.velocity + slip) / f64::from(spec.wheel_radius) * DT;
                let angle = f64::from(state.wheel_rotation[axle]) + turn;
                state.wheel_rotation[axle] = angle.rem_euclid(TAU) as f32;
            }
        }
        self.refresh_states(track);
    }

    fn refresh_states<T: Track + ?Sized>(&mut self, track: &T) {
        let (first, second) = self.pivots;
        for (car, state) in self.cars.iter().zip(&mut self.states) {
            let ahead = track.sample(car.distance - car.bogies[first].offset);
            let behind = track.sample(car.distance - car.bogies[second].offset);
            let direction = (ahead.position - behind.position).normalize();
            let cant = (ahead.cant + behind.cant) / 2.0;
            state.position = ahead.position + direction * car.bogies[first].offset;
            state.orientation = body_rotation(direction, car.sway - cant);
            state.velocity = track.sample(car.distance).tangent * car.velocity;
            state.steer_angle = direction.truncate().angle_to(ahead.tangent.truncate()) as f32;
            state.speed = car.velocity as f32;
            state.acceleration = car.comfort.longitudinal as f32;
            state.lateral_acceleration = car.comfort.lateral as f32;
            state.load_mass = car.load as f32;
            if second + 1 < car.bogies.len() {
                let last = &car.bogies[car.bogies.len() - 1];
                let end: TrackSample = track.sample(car.distance - last.offset);
                let rear = behind.position - end.position;
                let (front, rear) = (direction.truncate(), rear.truncate());
                state.articulation = front.angle_to(rear) as f32;
            }
        }
    }

    /// Appends one collision body per car body, tagged with `group`.
    pub fn collision_bodies(&self, group: u32, out: &mut Vec<Body>) {
        let width = f64::from(self.spec.width);
        let length = f64::from(self.spec.length);
        for (car, state) in self.cars.iter().zip(&self.states) {
            let forward = (state.orientation * DVec3::X).truncate().normalize();
            let joint = self.spec.articulation.map_or(length, f64::from);
            let mass = self.car_mass(car);
            let mut add = |front: DVec2, forward: DVec2, extent: f64, mass: f64| {
                let mut body = Body::new(
                    group,
                    front - forward * (extent / 2.0),
                    forward.to_angle(),
                    DVec2::new(extent, width),
                    (
                        state.position.z + 0.1,
                        state.position.z + f64::from(self.spec.height),
                    ),
                    mass,
                );
                body.velocity = forward * car.velocity;
                body.inverse_inertia = 0.0;
                body.rail = Some(forward);
                out.push(body);
            };
            let front = state.position.truncate();
            add(front, forward, joint, mass);
            if joint < length {
                let rear = DVec2::from_angle(f64::from(state.articulation)).rotate(forward);
                add(front - forward * joint, rear, length - joint, mass);
            }
        }
    }

    /// Takes back the bodies from [`Train::collision_bodies`], in the same
    /// order, after the collision solver moved them.
    pub fn apply_collision(&mut self, bodies: &[Body]) {
        let halves = if self.spec.articulation.is_some() {
            2
        } else {
            1
        };
        for (car, bodies) in self.cars.iter_mut().zip(bodies.chunks(halves)) {
            let before = car.velocity;
            for body in bodies {
                let along = body.rail.map_or(before, |rail| rail.dot(body.velocity));
                car.velocity += along - before;
            }
        }
    }
}

fn group_axles(spec: &VehicleSpec) -> (Vec<Bogie>, Vec<usize>) {
    const LONGEST_WHEELBASE: f64 = 3.2;
    let mut bogies: Vec<Bogie> = Vec::new();
    let mut axle_bogies = Vec::new();
    let mut start = f64::NEG_INFINITY;
    let mut members = 0.0;
    for axle in &spec.axles {
        let offset = f64::from(axle.offset);
        if offset - start > LONGEST_WHEELBASE {
            bogies.push(Bogie {
                offset,
                powered: axle.driven,
                weight: 0.0,
                slip: 0.0,
                limit: 1.0,
                sand: 0.0,
            });
            (start, members) = (offset, 1.0);
        } else if let Some(bogie) = bogies.last_mut() {
            bogie.offset = (bogie.offset * members + offset) / (members + 1.0);
            bogie.powered |= axle.driven;
            members += 1.0;
        }
        axle_bogies.push(bogies.len() - 1);
    }
    // The bogie below an articulation carries less than the end bogies.
    let count = bogies.len();
    let relative = |i: usize| {
        if count > 2 && i > 0 && i + 1 < count {
            0.75
        } else {
            1.0
        }
    };
    let total: f64 = (0..count).map(relative).sum();
    for (i, bogie) in bogies.iter_mut().enumerate() {
        bogie.weight = relative(i) / total;
    }
    (bogies, axle_bogies)
}

/// `roll` is positive when the left side is higher.
fn body_rotation(forward: DVec3, roll: f64) -> DQuat {
    let left = DVec3::Z.cross(forward).normalize();
    let up = forward.cross(left);
    DQuat::from_mat3(&DMat3::from_cols(forward, left, up)) * DQuat::from_rotation_x(roll)
}

fn vertical_curvature<T: Track + ?Sized>(track: &T, distance: f64) -> f64 {
    const SPAN: f64 = 6.0;
    let rise = |d: f64| track.sample(d).tangent.z;
    (rise(distance + SPAN) - rise(distance - SPAN)) / (2.0 * SPAN)
}
