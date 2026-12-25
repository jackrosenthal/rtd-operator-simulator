use std::f64::consts::TAU;

use glam::{DQuat, DVec2, DVec3};
use rtd_core::vehicle::{
    Controls, DoorKind, Gear, Powertrain, VehicleClass, VehicleSpec, VehicleState,
};

use crate::air::AirBrakes;
use crate::body::{DOOR_ENABLE_SPEED, DoorLeaf};
use crate::collision::Body;
use crate::comfort::Comfort;
use crate::ground::{Footing, Ground, rolling_resistance, roughness};
use crate::powertrain::{Drive, DriveInput};
use crate::tire::{Contact, Tire};
use crate::{DT, GRAVITY, SUB_DT, SUBSTEPS, approach, lerp, smoothstep};

/// Handling parameters which `VehicleSpec` does not cover.
#[derive(Clone, Debug)]
pub struct BusConfig {
    /// Steering wheel turns from center to lock.
    pub steering_turns: f64,
    /// Fastest steering wheel speed, in turns per second.
    pub steering_rate: f64,
    pub drag_coefficient: f64,
    /// Height of the empty body's center of mass over the vehicle's height.
    pub mass_height: f64,
    /// Front axle drop when kneeling.
    pub kneel_drop: f64,
    pub kneel_time: f64,
    pub raise_time: f64,
    pub ramp_time: f64,
    /// Brake chamber pressure which the door interlock applies, in psi.
    pub interlock_pressure: f64,
    /// Pedal pressure which releases the interlock, in psi.
    pub interlock_release: f64,
    /// Adds fine road unevenness to the ground's height.
    pub road_texture: bool,
}

impl BusConfig {
    pub fn for_spec(spec: &VehicleSpec) -> Self {
        let small = spec.class == VehicleClass::Cutaway;
        let high_floor = spec.class == VehicleClass::Coach;
        Self {
            steering_turns: if small { 1.9 } else { 2.5 },
            steering_rate: 1.3,
            drag_coefficient: if high_floor { 0.55 } else { 0.65 },
            mass_height: match spec.powertrain {
                Powertrain::BatteryElectric { .. } => 0.42,
                _ => 0.36,
            },
            // Lowers the front step by 4 in or 3 in.
            kneel_drop: match spec.class {
                VehicleClass::ArticulatedBus => 0.084,
                _ => 0.065,
            },
            kneel_time: 3.5,
            raise_time: 4.5,
            ramp_time: 5.0,
            interlock_pressure: INTERLOCK_PRESSURE,
            // New Flyer's valve wants 10 psi more than the interlock holds,
            // and the others watch the brake light switch.
            interlock_release: match spec.class {
                VehicleClass::ArticulatedBus => INTERLOCK_PRESSURE + 10.0,
                _ => 6.0,
            },
            road_texture: true,
        }
    }
}

const INTERLOCK_PRESSURE: f64 = 23.0;
/// Seconds in which the released interlock lets the brakes go.
const INTERLOCK_FADE: f64 = 0.6;
/// Lifting a luggage door by hand.
const LUGGAGE_DOOR_TIME: f64 = 1.6;

/// Values for cab displays, audio, and evaluation which `VehicleState` lacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct BusTelemetry {
    /// Radians from center, positive to the left.
    pub steering_wheel: f64,
    /// Engine plus motor torque at the driven axles, in N·m.
    pub axle_torque: f64,
    /// Retarder or regeneration, from 0 to 1.
    pub retarder: f64,
    pub converter_locked: bool,
    pub abs_active: bool,
    pub traction_control_active: bool,
    /// Traction energy since construction in kWh, net of regeneration.
    pub energy_kwh: f64,
    /// Battery charge from 0 to 1, on battery-electric buses.
    pub state_of_charge: Option<f64>,
    /// Approach speed of a tire against a curb face during this step.
    pub curb_strike: f64,
    /// Largest sideways tire slide speed, for tire squeal.
    pub tire_scrub: f64,
    /// The articulation joint nears the angle at which the bus jackknifes.
    pub joint_warning: bool,
}

/// The treadle valve gives fine control over the first half of the stroke.
const PEDAL_EXPONENT: f64 = 2.0;
const JOINT_HEIGHT: f64 = 0.75;
const JOINT_WARNING: f64 = 0.80;
const JOINT_STOP: f64 = 0.92;
/// Height rises the tire rolls over; higher steps are walls, which the
/// collision module handles.
const CLIMBABLE: f64 = 0.35;
/// Up to 25 mph, traction control brakes the wheels of a side which spins alone:
/// Bendix SD-13-4986, page 11,
/// <https://static.nhtsa.gov/odi/tsbs/2015/SB-10057460-3833.pdf>.
const DIFFERENTIAL_BRAKING: f64 = 11.2;

/// One rigid body: the whole bus, or half of an articulated bus.
#[derive(Clone, Debug)]
struct Section {
    /// Extent behind the front bumper.
    front: f64,
    rear: f64,
    empty_mass: f64,
    empty_center: f64,

    mass: f64,
    /// Center of mass behind the front bumper.
    center: f64,
    height: f64,
    sprung_mass: f64,
    yaw_inertia: f64,
    roll_inertia: f64,
    pitch_inertia: f64,

    position: DVec2,
    yaw: f64,
    velocity: DVec2,
    yaw_rate: f64,
    /// Height of the body's ground plane below the center of mass.
    z: f64,
    /// Positive lifts the left side.
    roll: f64,
    /// Positive lowers the front.
    pitch: f64,
    vz: f64,
    roll_rate: f64,
    pitch_rate: f64,
}

impl Section {
    /// Body x of a point behind the front bumper, from the center of mass.
    fn local_x(&self, offset: f64) -> f64 {
        self.center - offset
    }

    fn forward(&self) -> DVec2 {
        DVec2::from_angle(self.yaw)
    }

    fn point_velocity(&self, arm: DVec2) -> DVec2 {
        self.velocity + arm.perp() * self.yaw_rate
    }

    fn push(&mut self, arm: DVec2, impulse: DVec2) {
        self.velocity += impulse / self.mass;
        self.yaw_rate += arm.perp_dot(impulse) / self.yaw_inertia;
    }

    fn plane_height(&self, x: f64, y: f64) -> f64 {
        self.z + self.roll * y - self.pitch * x
    }

    fn plane_rate(&self, x: f64, y: f64) -> f64 {
        self.vz + self.roll_rate * y - self.pitch_rate * x
    }

    fn orientation(&self) -> DQuat {
        DQuat::from_rotation_z(self.yaw)
            * DQuat::from_rotation_y(self.pitch)
            * DQuat::from_rotation_x(self.roll)
    }

    /// World position of the body frame's origin, shifted `offset` behind the
    /// front bumper.
    fn origin(&self, offset: f64) -> DVec3 {
        let x = self.local_x(offset);
        (self.position + self.forward() * x).extend(self.plane_height(x, 0.0))
    }
}

#[derive(Clone, Copy, Debug)]
struct AxleModel {
    section: usize,
    offset: f64,
    track: f64,
    radius: f64,
    /// Half of the tread width, across both tires of a dual.
    half_width: f64,
    steered: bool,
    driven: bool,
    unsprung: f64,
    load_share: f64,
    /// Static load on the ground.
    static_load: f64,
    /// Load for which brakes and suspension are sized.
    rated_load: f64,
    /// Leveled suspension force per wheel; the leveling valve is slow.
    preload: f64,
    stiffness: f64,
    damping: f64,
    antiroll: f64,
    tire_stiffness: f64,
    wheel_inertia: f64,
    /// Brake torque per wheel per psi of chamber pressure.
    brake_gain: f64,
    spring_brake_torque: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Wheel {
    tire: Tire,
    /// Height of the tread bottom, and its rate.
    z: f64,
    vz: f64,
    omega: f64,
    angle: f64,
    load: f64,
    anti_lock: f64,
    /// Share of the brake which traction control may use, from 0 to 1.
    spin_brake: f64,
    road: Road,
    previous_height: f64,
}

/// The ground as one wheel feels it.
#[derive(Clone, Copy, Debug, Default)]
struct Road {
    height: f64,
    /// Horizontal over vertical force of the smooth surface.
    slope: DVec2,
    /// Rearward force per unit load while rolling over an edge.
    edge: f64,
    /// Overlap of the tire sidewall with a curb face, positive on the left.
    curb: f64,
    footing: Footing,
    rolling: f64,
}

/// Friction of a tire with chains, which bite where the road is slippery: about
/// 0.40 on snow and 0.34 on ice.
fn chained(friction: f32) -> f32 {
    friction + 0.6 * (0.5 - friction).max(0.0)
}

/// A bus on a [`Ground`].
///
/// Each section moves as a planar rigid body, and heaves, rolls, and pitches
/// on its suspension.  Articulated buses join two sections with a damped
/// hinge.
///
/// Opening a door, deploying the ramp, or kneeling sets the interlock, which
/// applies the brakes and cuts the throttle.  After the bus is closed up, the
/// next firm application of the brake pedal releases the interlock, and the
/// brakes then follow the pedal up as the foot comes off.
#[derive(Clone, Debug)]
pub struct Bus {
    spec: VehicleSpec,
    config: BusConfig,
    sections: Vec<Section>,
    axles: Vec<AxleModel>,
    /// Left and right wheel of each axle.
    wheels: Vec<[Wheel; 2]>,
    drive: Drive,
    air: Option<AirBrakes>,
    /// Hydraulic line pressure as a psi equivalent, without air brakes.
    hydraulic: f64,
    doors: Vec<DoorLeaf>,
    interlock: bool,
    /// Brake pressure which the interlock holds, in psi.
    interlock_hold: f64,
    altitude: f64,
    kneel: f64,
    ramp: f64,
    load: f64,
    target_load: f64,
    /// Equivalent bicycle steering angle, positive to the left.
    steer: f64,
    max_steer: f64,
    steer_base: f64,
    drag_area: f64,
    traction_limit: f64,
    retard_limit: f64,
    engine_running: bool,
    chains: bool,
    comfort: Comfort,
    telemetry: BusTelemetry,
    state: VehicleState,
}

impl Bus {
    pub fn new(spec: &VehicleSpec) -> Self {
        Self::with_config(spec, BusConfig::for_spec(spec))
    }

    /// # Panics
    ///
    /// Panics when the spec is a rail vehicle, or lacks a steered and a driven
    /// axle.
    pub fn with_config(spec: &VehicleSpec, config: BusConfig) -> Self {
        assert!(
            !matches!(spec.powertrain, Powertrain::ElectricRail { .. }),
            "{} is a rail vehicle",
            spec.id
        );
        assert!(
            spec.axles.iter().any(|a| a.steered) && spec.axles.iter().any(|a| a.driven),
            "{} needs a steered and a driven axle",
            spec.id
        );
        let length = f64::from(spec.length);
        let width = f64::from(spec.width);
        let curb = f64::from(spec.curb_mass);
        let gross = f64::from(spec.gross_mass);
        let joint = spec.articulation.map(f64::from);

        let extents: &[(f64, f64)] = match joint {
            Some(j) => &[(0.0, j), (j, length)],
            None => &[(0.0, length)],
        };
        let axles: Vec<AxleModel> = spec
            .axles
            .iter()
            .map(|a| {
                let offset = f64::from(a.offset);
                let radius = f64::from(a.wheel_radius);
                let section = usize::from(joint.is_some_and(|j| offset > j));
                let tires = if a.dual { 2.0 } else { 1.0 };
                let scale = (radius / 0.48).powi(3);
                AxleModel {
                    section,
                    offset,
                    track: f64::from(a.track),
                    radius,
                    half_width: if a.dual { 0.29 } else { 0.14 } * radius / 0.48,
                    steered: a.steered,
                    driven: a.driven,
                    unsprung: scale * if a.driven { 1150.0 } else { 650.0 },
                    load_share: 0.0,
                    static_load: 0.0,
                    rated_load: 0.0,
                    preload: 0.0,
                    stiffness: 0.0,
                    damping: 0.0,
                    antiroll: 0.0,
                    tire_stiffness: 0.95e6 * tires * scale,
                    wheel_inertia: 14.0 * tires * scale * (radius / 0.48).powi(2),
                    brake_gain: 0.0,
                    spring_brake_torque: 0.0,
                }
            })
            .collect();

        // Rear-engined buses carry most of their empty weight behind; an
        // articulated bus splits the weight between its halves.
        let share = |a: &AxleModel| -> f64 {
            if joint.is_some() {
                if a.steered { 0.44 } else { 0.56 }
            } else {
                let rear = axles.iter().filter(|a| !a.steered).count() as f64;
                let front = match spec.class {
                    VehicleClass::Cutaway => 0.38,
                    VehicleClass::Coach => 0.29,
                    _ => 0.34,
                };
                if a.steered {
                    front
                } else if rear < 2.0 {
                    1.0 - front
                } else if a.driven {
                    (1.0 - front) * 0.68
                } else {
                    (1.0 - front) * 0.32 / (rear - 1.0)
                }
            }
        };
        let shares: Vec<f64> = axles.iter().map(share).collect();
        let sections: Vec<Section> = extents
            .iter()
            .enumerate()
            .map(|(i, &(front, rear))| {
                let (mass, center) = match (joint, i) {
                    (Some(j), 1) => {
                        let axle = axles.iter().find(|a| a.section == 1);
                        let axle = axle.map_or(lerp(front, rear, 0.5), |a| a.offset);
                        (curb * 0.42, lerp(j, axle, 0.9))
                    }
                    (joint, _) => {
                        let on_section =
                            || axles.iter().zip(&shares).filter(|(a, _)| a.section == 0);
                        let total: f64 = on_section().map(|(_, s)| s).sum();
                        let center = on_section().map(|(a, s)| a.offset * s).sum::<f64>() / total;
                        (if joint.is_some() { curb * 0.58 } else { curb }, center)
                    }
                };
                Section {
                    front,
                    rear,
                    empty_mass: mass,
                    empty_center: center,
                    mass,
                    center,
                    height: 0.0,
                    sprung_mass: mass,
                    yaw_inertia: 1.0,
                    roll_inertia: 1.0,
                    pitch_inertia: 1.0,
                    position: DVec2::ZERO,
                    yaw: 0.0,
                    velocity: DVec2::ZERO,
                    yaw_rate: 0.0,
                    z: 0.0,
                    roll: 0.0,
                    pitch: 0.0,
                    vz: 0.0,
                    roll_rate: 0.0,
                    pitch_rate: 0.0,
                }
            })
            .collect();

        let (steer_base, max_steer) = steering_geometry(spec, &axles);
        let driven_radius = axles.iter().find(|a| a.driven).map_or(0.5, |a| a.radius);
        let drive = Drive::new(spec, driven_radius);
        let air_braked = spec.class != VehicleClass::Cutaway;
        let emergency = f64::from(spec.performance.emergency_brake);
        let drag_area = config.drag_coefficient * width * f64::from(spec.height);

        let axle_count = axles.len();
        let mut bus = Self {
            config,
            sections,
            wheels: vec![
                [Wheel {
                    anti_lock: 1.0,
                    ..Wheel::default()
                }; 2];
                axle_count
            ],
            drive,
            air: air_braked.then(AirBrakes::new),
            hydraulic: 0.0,
            doors: spec.doors.iter().map(DoorLeaf::new).collect(),
            interlock: false,
            interlock_hold: 0.0,
            altitude: 1600.0,
            kneel: 0.0,
            ramp: 0.0,
            load: 0.0,
            target_load: 0.0,
            steer: 0.0,
            max_steer,
            steer_base,
            drag_area,
            traction_limit: 1.0,
            retard_limit: 1.0,
            chains: false,
            engine_running: true,
            comfort: Comfort::default(),
            telemetry: BusTelemetry::default(),
            state: VehicleState {
                position: DVec3::ZERO,
                orientation: DQuat::IDENTITY,
                velocity: DVec3::ZERO,
                speed: 0.0,
                acceleration: 0.0,
                lateral_acceleration: 0.0,
                articulation: 0.0,
                steer_angle: 0.0,
                wheel_rotation: vec![0.0; axle_count],
                suspension: vec![0.0; axle_count],
                doors: vec![0.0; spec.doors.len()],
                luggage_doors: vec![0.0; spec.luggage_doors.len()],
                kneel: 0.0,
                ramp: 0.0,
                engine_rpm: 0.0,
                gear_number: 0,
                air_pressure: [0.0; 2],
                interlock: false,
                wheel_slip: false,
                load_mass: 0.0,
            },
            axles,
            spec: spec.clone(),
        };
        for (axle, share) in bus.axles.iter_mut().zip(shares) {
            axle.load_share = share;
        }
        bus.size_chassis(gross - curb, emergency);
        bus.distribute_load(0.0);
        for axle in &mut bus.axles {
            axle.preload = (axle.static_load - axle.unsprung * GRAVITY) / 2.0;
        }
        bus.refresh_state();
        bus
    }

    /// Sizes suspension and brakes for the gross load.
    fn size_chassis(&mut self, payload: f64, emergency: f64) {
        self.distribute_load(payload);
        for axle in &mut self.axles {
            axle.rated_load = axle.static_load;
        }
        self.distribute_load(payload * 0.3);
        let total: f64 = self.axles.iter().map(|a| a.static_load).sum();
        let driven: f64 = self
            .axles
            .iter()
            .filter(|a| a.driven)
            .map(|a| a.rated_load * a.radius)
            .sum();
        let gross_weight: f64 = self.axles.iter().map(|a| a.rated_load).sum();
        let height = self.sections[0].height;
        for axle in &mut self.axles {
            let sprung = axle.static_load / GRAVITY - axle.unsprung;
            let sprung = sprung.max(200.0) / 2.0;
            let frequency = 1.15 * TAU;
            axle.stiffness = sprung * frequency * frequency;
            axle.damping = 2.0 * 0.28 * sprung * frequency;
            // The body leans 5.5 degrees per g.
            let lean = 0.096;
            let needed = axle.static_load * height * (1.0 / lean + 1.0);
            let springs = axle.stiffness * axle.track * axle.track / 2.0;
            axle.antiroll = (needed - springs).max(0.0);

            // A 100 psi application stops a full bus at the emergency rate,
            // with a margin for fade and the chambers' push-out pressure.
            let share = axle.rated_load * emergency / GRAVITY * 1.12;
            axle.brake_gain = share * axle.radius / 2.0 / 95.0;
            if axle.driven {
                // FMVSS 121 requires holding a full bus on a 20% grade.
                let hold = 0.27 * gross_weight * axle.radius;
                axle.spring_brake_torque = hold * axle.rated_load * axle.radius / driven / 2.0;
            }
        }
        debug_assert!(total > 0.0);
    }

    /// Recomputes section masses and static axle loads for a passenger load.
    fn distribute_load(&mut self, load: f64) {
        let length = f64::from(self.spec.length);
        let width = f64::from(self.spec.width);
        let body_height = f64::from(self.spec.height);
        let empty_height = body_height * self.config.mass_height;
        let load_height = f64::from(self.spec.floor_height) + 0.95;
        for (i, s) in self.sections.iter_mut().enumerate() {
            let extent = s.rear - s.front;
            let part = load * extent / length;
            let cabin = lerp(s.front, s.rear, 0.48);
            s.mass = s.empty_mass + part;
            s.center = (s.empty_mass * s.empty_center + part * cabin) / s.mass;
            s.height = (s.empty_mass * empty_height + part * load_height) / s.mass;
            let unsprung: f64 = self
                .axles
                .iter()
                .filter(|a| a.section == i)
                .map(|a| a.unsprung)
                .sum();
            s.sprung_mass = s.mass - unsprung;
            s.yaw_inertia = s.mass * (extent * extent + width * width) / 12.0;
            s.pitch_inertia = s.sprung_mass * (extent * extent + body_height * body_height) / 12.0;
            s.roll_inertia = s.sprung_mass * (width * width + body_height * body_height) / 12.0;
        }

        // The rear section leans on its axle and the joint, and the front
        // section carries the joint.
        let mut joint_load = 0.0;
        if let (Some(joint), [_, rear]) = (self.spec.articulation, &self.sections[..]) {
            let joint = f64::from(joint);
            if let Some(axle) = self.axles.iter_mut().find(|a| a.section == 1) {
                let weight = rear.mass * GRAVITY;
                axle.static_load = weight * (rear.center - joint) / (axle.offset - joint);
                joint_load = weight - axle.static_load;
            }
        }
        let front = &self.sections[0];
        let joint = self.spec.articulation.map_or(0.0, f64::from);
        let weight = front.mass * GRAVITY + joint_load;
        let moment = front.mass * GRAVITY * front.center + joint_load * joint;
        // Solve load = share * (a + b * offset) for force and moment balance.
        let (mut s0, mut s1, mut s2) = (0.0, 0.0, 0.0);
        for a in self.axles.iter().filter(|a| a.section == 0) {
            s0 += a.load_share;
            s1 += a.load_share * a.offset;
            s2 += a.load_share * a.offset * a.offset;
        }
        let det = s0 * s2 - s1 * s1;
        let a0 = (weight * s2 - moment * s1) / det;
        let b0 = (moment * s0 - weight * s1) / det;
        for a in self.axles.iter_mut().filter(|a| a.section == 0) {
            a.static_load = a.load_share * (a0 + b0 * a.offset);
        }
    }

    pub fn spec(&self) -> &VehicleSpec {
        &self.spec
    }

    pub fn state(&self) -> &VehicleState {
        &self.state
    }

    pub fn telemetry(&self) -> &BusTelemetry {
        &self.telemetry
    }

    pub fn comfort(&self) -> &Comfort {
        &self.comfort
    }

    /// `None` on vehicles with hydraulic brakes, whose
    /// `VehicleState::air_pressure` stays 0.
    pub fn air(&self) -> Option<&AirBrakes> {
        self.air.as_ref()
    }

    /// Sets the reservoir pressures, e.g., for a bus parked overnight.
    pub fn set_air_pressure(&mut self, psi: [f64; 2]) {
        if let Some(air) = &mut self.air {
            air.reservoirs = psi;
        }
    }

    /// Lets each reservoir lose this much more air, in psi per second.
    pub fn set_air_leak(&mut self, psi: f64) {
        if let Some(air) = &mut self.air {
            air.leak = psi;
        }
    }

    /// Sets the mass of passengers and baggage in kilograms.  The suspension
    /// settles, and levels, over the following seconds.
    pub fn set_load(&mut self, mass: f64) {
        self.target_load = mass.max(0.0);
    }

    /// Off removes propulsion and the compressor.
    pub fn set_engine_running(&mut self, running: bool) {
        self.engine_running = running;
    }

    /// Road-wheel angle of `VehicleState::steer_angle` at full lock.
    pub fn max_steer(&self) -> f64 {
        self.max_steer
    }

    /// Fastest change of `VehicleState::steer_angle`, in radians per second.
    pub fn steer_rate(&self) -> f64 {
        self.config.steering_rate / self.config.steering_turns * self.max_steer
    }

    pub fn section_count(&self) -> usize {
        self.sections.len()
    }

    /// World pose of a section's body frame.  The origin of section 1, an
    /// articulated bus's rear half, is on the ground plane below the joint.
    pub fn section_pose(&self, section: usize) -> (DVec3, DQuat) {
        let s = &self.sections[section];
        (s.origin(s.front), s.orientation())
    }

    /// Places the bus straight on the ground, with the center of the front
    /// bumper at `(x, y)`, rolling at `speed` with the transmission matched.
    pub fn place<G: Ground + ?Sized>(
        &mut self,
        front: DVec3,
        heading: f64,
        speed: f64,
        gear: Gear,
        ground: &G,
    ) {
        let direction = DVec2::from_angle(heading);
        self.steer = 0.0;
        for i in 0..self.sections.len() {
            let s = &mut self.sections[i];
            s.yaw = heading;
            s.position = front.truncate() - direction * s.center;
            s.velocity = direction * speed;
            (s.yaw_rate, s.vz, s.roll_rate, s.pitch_rate) = (0.0, 0.0, 0.0, 0.0);
            let half_track = 1.0;
            let probe = |x: f64, y: f64| {
                let p = s.position + direction * x + direction.perp() * y;
                ground.sample(p.x, p.y, front.z).height
            };
            let ahead = s.local_x(s.front) * 0.6;
            let behind = s.local_x(s.rear) * 0.6;
            let left = (probe(ahead, half_track) + probe(behind, half_track)) / 2.0;
            let right = (probe(ahead, -half_track) + probe(behind, -half_track)) / 2.0;
            let (front_z, rear_z) = (probe(ahead, 0.0), probe(behind, 0.0));
            s.pitch = -(front_z - rear_z) / (ahead - behind);
            s.roll = (left - right) / (2.0 * half_track);
            s.z = rear_z - s.pitch * -behind;
        }
        for (axle, wheels) in self.axles.iter().zip(&mut self.wheels) {
            let s = &self.sections[axle.section];
            for (side, w) in wheels.iter_mut().enumerate() {
                let y = axle.track / 2.0 * side_sign(side);
                let height = s.plane_height(s.local_x(axle.offset), y);
                *w = Wheel {
                    z: height,
                    omega: speed / axle.radius,
                    angle: w.angle,
                    load: axle.static_load / 2.0,
                    anti_lock: 1.0,
                    previous_height: height,
                    ..Wheel::default()
                };
            }
        }
        let radius = self.driven_radius();
        self.drive.synchronize(gear, speed / radius);
        if let Some(air) = &mut self.air
            && speed.abs() > 0.1
        {
            air.spring_hold = air.reservoirs[0];
        }
        self.interlock = false;
        self.interlock_hold = 0.0;
        self.comfort = Comfort::default();
        self.refresh_state();
    }

    fn driven_radius(&self) -> f64 {
        self.axles
            .iter()
            .find(|a| a.driven)
            .map_or(0.5, |a| a.radius)
    }

    /// Advances the simulation by [`DT`].
    pub fn step<G: Ground + ?Sized>(&mut self, controls: &Controls, ground: &G) {
        let start = (self.sections[0].velocity, self.sections[0].vz);
        self.altitude = ground.altitude(self.sections[0].z);
        self.telemetry.curb_strike = 0.0;
        self.telemetry.tire_scrub = 0.0;
        let speed = start.0.dot(self.sections[0].forward());

        let interlock = self.step_equipment(controls, speed.abs());
        self.step_load();
        self.step_steering(controls.steering);

        let held = interlock || !self.spring_brake_released();
        let throttle = if held && controls.gear != Gear::Neutral {
            0.0
        } else {
            f64::from(controls.throttle).clamp(0.0, 1.0)
        };
        let over = speed.abs() - f64::from(self.spec.performance.top_speed);
        let throttle = throttle * (0.5 - over).clamp(0.0, 1.0) * self.traction_limit;
        let pedal = if controls.emergency_brake {
            1.0
        } else {
            f64::from(controls.brake).clamp(0.0, 1.0)
        };
        let brakes = self.step_brakes(controls, pedal);

        for i in 0..self.axles.len() {
            for side in 0..2 {
                let road = self.sample_road(i, side, ground);
                self.wheels[i][side].previous_height = self.wheels[i][side].road.height;
                if self.wheels[i][side].road.footing.friction == 0.0 {
                    self.wheels[i][side].previous_height = road.height;
                }
                self.wheels[i][side].road = road;
            }
        }

        let input = DriveInput {
            throttle,
            pedal,
            gear: controls.gear,
            axle_speed: 0.0,
            retard_limit: self.retard_limit,
            engine_running: self.engine_running,
            altitude: self.altitude,
        };
        let mut torque = 0.0;
        for i in 0..SUBSTEPS {
            let blend = (i + 1) as f64 / SUBSTEPS as f64;
            torque = self.substep(&input, &brakes, blend);
        }

        self.step_slip_control(pedal > 0.0 || interlock, throttle);
        self.telemetry.axle_torque = torque;
        self.finish_step(start, interlock);
    }

    fn spring_brake_released(&self) -> bool {
        self.air.as_ref().is_none_or(|air| air.spring_brake() < 0.5)
    }

    fn step_equipment(&mut self, controls: &Controls, speed: f64) -> bool {
        let stopped = speed < DOOR_ENABLE_SPEED;
        let has_ramp = self.spec.doors.iter().any(|d| d.mobility_aid.is_some());
        let ramp_door_open = self
            .doors
            .iter()
            .zip(&self.spec.doors)
            .any(|(leaf, door)| door.mobility_aid.is_some() && leaf.fully_open());
        let ramp_target = f64::from(controls.ramp && has_ramp && ramp_door_open);
        self.ramp = approach(self.ramp, ramp_target, DT / self.config.ramp_time);

        let mut air_used = 0.0;
        for (i, (leaf, door)) in self.doors.iter_mut().zip(&self.spec.doors).enumerate() {
            let wanted = controls.doors_open.get(i).copied().unwrap_or(false);
            let blocked = door.mobility_aid.is_some() && self.ramp > 0.0;
            let open = blocked || (wanted && (stopped || !leaf.closed()));
            let before = leaf.opening();
            let after = leaf.step(open, DT);
            if door.kind != DoorKind::Folding {
                air_used += f64::from((after - before).abs()) * 0.4;
            }
        }

        for (i, opening) in self.state.luggage_doors.iter_mut().enumerate() {
            let open = controls.luggage_doors_open.get(i).copied().unwrap_or(false);
            let target = f64::from(u8::from(open));
            *opening = approach(f64::from(*opening), target, DT / LUGGAGE_DOOR_TIME) as f32;
        }

        let kneel = controls.kneel && (stopped || self.kneel > 0.0);
        let before = self.kneel;
        self.kneel = if kneel {
            approach(self.kneel, 1.0, DT / self.config.kneel_time)
        } else {
            approach(self.kneel, 0.0, DT / self.config.raise_time)
        };
        // Raising refills the air springs.
        air_used += (before - self.kneel).max(0.0) * 7.0;
        if let Some(air) = &mut self.air {
            air.draw_accessory(air_used);
        }

        if self.doors.iter().any(|d| !d.closed()) || self.ramp > 0.0 || self.kneel > 0.1 {
            self.interlock = true;
        } else if pedal_pressure(f64::from(controls.brake)) > self.config.interlock_release {
            self.interlock = false;
        }
        self.interlock_hold = if self.interlock {
            self.config.interlock_pressure
        } else {
            let fade = self.config.interlock_pressure / INTERLOCK_FADE;
            (self.interlock_hold - fade * DT).max(0.0)
        };
        self.interlock
    }

    fn step_load(&mut self) {
        if self.load != self.target_load {
            self.load = approach(self.load, self.target_load, 600.0 * DT);
            // Resizing a section about its moving center of mass must leave
            // the body where the body is.
            let origins: [(DVec2, f64); 2] = std::array::from_fn(|i| {
                self.sections.get(i).map_or((DVec2::ZERO, 0.0), |s| {
                    let o = s.origin(s.front);
                    (o.truncate(), o.z)
                })
            });
            self.distribute_load(self.load);
            for (s, (position, z)) in self.sections.iter_mut().zip(origins) {
                let x = s.local_x(s.front);
                s.position = position - s.forward() * x;
                s.z = z + s.pitch * x;
            }
        }
        for axle in &mut self.axles {
            let level = (axle.static_load - axle.unsprung * GRAVITY) / 2.0;
            axle.preload += (level - axle.preload) * (DT / 4.0);
        }
    }

    fn step_steering(&mut self, command: f32) {
        let target = -f64::from(command.clamp(-1.0, 1.0)) * self.max_steer;
        self.steer = approach(self.steer, target, self.steer_rate() * DT);
        self.telemetry.steering_wheel =
            self.steer / self.max_steer * self.config.steering_turns * TAU;
    }

    /// Returns brake chamber pressure for the driven-or-rear and front axles,
    /// and spring brake application.
    fn step_brakes(&mut self, controls: &Controls, pedal: f64) -> [f64; 3] {
        let demand = pedal_pressure(pedal).max(self.interlock_hold);
        match &mut self.air {
            Some(air) => {
                let thin_air = 1.0 - self.altitude * 1e-4;
                let fill = match (&self.spec.powertrain, self.engine_running) {
                    (_, false) => 0.0,
                    (Powertrain::BatteryElectric { .. }, _) => 0.8,
                    _ => (self.drive.rpm() / 2100.0).clamp(0.0, 1.2) * 1.6 * thin_air,
                };
                air.step(demand, controls.parking_brake, fill);
                [air.chambers[0], air.chambers[1], air.spring_brake()]
            }
            None => {
                self.hydraulic += (demand - self.hydraulic) * (1.0 - (-DT / 0.06_f64).exp());
                let parking = f64::from(controls.parking_brake);
                [self.hydraulic, self.hydraulic, parking]
            }
        }
    }

    /// Puts chains around the driven tires, or takes them off.
    pub fn set_chains(&mut self, on: bool) {
        self.chains = on;
    }

    fn wheel_steer(&self, axle: &AxleModel, side: usize) -> f64 {
        if !axle.steered || self.steer == 0.0 {
            return 0.0;
        }
        // Ackermann geometry: the inner wheel turns farther.
        let cot = 1.0 / self.steer.tan();
        let y = axle.track / 2.0 * side_sign(side);
        (1.0 / (cot - y / self.steer_base)).atan()
    }

    fn sample_road<G: Ground + ?Sized>(&mut self, i: usize, side: usize, ground: &G) -> Road {
        let axle = self.axles[i];
        let s = &self.sections[axle.section];
        let y = axle.track / 2.0 * side_sign(side);
        let arm = s.forward() * s.local_x(axle.offset) + s.forward().perp() * y;
        let hub = s.position + arm;
        let dir = DVec2::from_angle(s.yaw + self.wheel_steer(&axle, side));
        let near = self.wheels[i][side].z;
        let height_at = |along: f64, across: f64| {
            let p = hub + dir * along + dir.perp() * across;
            ground.sample(p.x, p.y, near).height
        };

        let center = ground.sample(hub.x, hub.y, near);
        let normal = center.normal;
        let slope = DVec2::new(normal.x, normal.y) / normal.z.max(0.5);
        // Removes the smooth surface's slope, so only steps remain.
        let step_at = |along: f64, across: f64| {
            let offset = dir * along + dir.perp() * across;
            height_at(along, across) - (center.height - slope.dot(offset))
        };

        let mut footing = ground.footing(hub.x, hub.y, &center);
        if self.chains && axle.driven {
            footing.friction = chained(footing.friction);
        }
        let mut road = Road {
            height: center.height,
            slope,
            edge: 0.0,
            curb: 0.0,
            footing,
            rolling: rolling_resistance(center.surface) + footing.plowing(),
        };
        if self.config.road_texture {
            road.height += roughness(hub.x, hub.y, center.surface);
        }

        let r = axle.radius;
        let mut lift = 0.0;
        for sign in [1.0, -1.0] {
            let reach = 0.78 * r;
            let step = step_at(sign * reach, 0.0);
            let near_step = step_at(sign * reach * 0.5, 0.0);
            let rise = if (0.03..CLIMBABLE).contains(&near_step) {
                near_step
            } else {
                step
            };
            if !(0.03..CLIMBABLE).contains(&rise) {
                continue;
            }
            let edge = bisect(0.0, reach, |a| step_at(sign * a, 0.0) > rise / 2.0);
            let root = (r * r - edge * edge).sqrt();
            let height = rise + root - r;
            if height > lift {
                lift = height;
                road.edge = sign * (edge / root).min(1.5);
            }
        }
        for sign in [1.0, -1.0] {
            let half = axle.half_width;
            let rise = step_at(0.0, sign * half);
            if !(0.05..CLIMBABLE).contains(&rise) {
                continue;
            }
            let edge = bisect(0.0, half, |a| step_at(0.0, sign * a) > rise / 2.0);
            let overlap = half - edge;
            road.curb = sign * overlap;
            // The shoulder climbs as the tread moves over the curb.
            lift = f64::max(lift, rise * (overlap / half).powi(2));
            // The curb face's direction is unknown, so the growing overlap
            // measures the approach.
            let before = (self.wheels[i][side].road.curb * sign).max(0.0);
            let toward = (overlap - before) / DT;
            self.telemetry.curb_strike = self.telemetry.curb_strike.max(toward);
        }
        if road.edge != 0.0 {
            let toward = s.point_velocity(arm).dot(dir) * road.edge.signum();
            self.telemetry.curb_strike = self.telemetry.curb_strike.max(toward);
        }
        road.height += lift;
        road
    }

    /// Returns the drive torque at the axles.
    fn substep(&mut self, input: &DriveInput, brakes: &[f64; 3], blend: f64) -> f64 {
        let dt = SUB_DT;
        let mut force = [DVec2::ZERO; 2];
        let mut yaw_moment = [0.0; 2];
        // Vertical force, roll moment, and pitch moment.
        let mut heave = [[0.0; 3]; 2];

        let driven = self.axles.iter().filter(|a| a.driven).count() as f64;
        let axle_speed = self
            .axles
            .iter()
            .zip(&self.wheels)
            .filter(|(a, _)| a.driven)
            .map(|(_, w)| (w[0].omega + w[1].omega) / 2.0)
            .sum::<f64>()
            / driven;
        let output = self.drive.step(
            &DriveInput {
                axle_speed,
                ..*input
            },
            dt,
        );

        for i in 0..self.axles.len() {
            let axle = self.axles[i];
            let s = &self.sections[axle.section];
            let x = s.local_x(axle.offset);
            let forward = s.forward();
            let kneel = if axle.steered && axle.section == 0 {
                self.kneel * self.config.kneel_drop
            } else {
                0.0
            };

            let travel: [f64; 2] = std::array::from_fn(|side| {
                let y = axle.track / 2.0 * side_sign(side);
                self.wheels[i][side].z - s.plane_height(x, y)
            });
            let bar = axle.antiroll * (travel[0] - travel[1]) / (axle.track * axle.track);

            let mut longitudinal = [0.0; 2];
            let mut lateral = 0.0;
            let mut suspension = [0.0; 2];
            for side in 0..2 {
                let y = axle.track / 2.0 * side_sign(side);
                let arm = forward * x + forward.perp() * y;
                let dir = DVec2::from_angle(s.yaw + self.wheel_steer(&axle, side));
                let velocity = s.point_velocity(arm);
                let w = &mut self.wheels[i][side];

                let rate = w.vz - s.plane_rate(x, y);
                let offset = travel[side] - kneel;
                let stop = (offset.abs() - 0.08).max(0.0) * offset.signum();
                suspension[side] = axle.preload
                    + axle.stiffness * (offset + 7.0 * stop)
                    + axle.damping * rate
                    + bar * side_sign(side);

                let before = w.previous_height;
                let height = lerp(before, w.road.height, blend);
                let ground_rate = (w.road.height - before) / DT;
                w.load = (axle.static_load / 2.0
                    + axle.tire_stiffness * (height - w.z)
                    + 0.003 * axle.tire_stiffness * (ground_rate - w.vz))
                    .clamp(0.0, 8.0 * axle.rated_load);

                let (vx, vy) = (velocity.dot(dir), velocity.dot(dir.perp()));
                let [fx, fy] = w.tire.step(
                    &Contact {
                        load: w.load,
                        rated_load: axle.rated_load / 2.0,
                        friction: f64::from(w.road.footing.friction)
                            * w.road.footing.fade(vx.abs()),
                        vx,
                        vy,
                        tread: w.omega * axle.radius,
                    },
                    dt,
                );
                longitudinal[side] = fx;
                self.telemetry.tire_scrub = self.telemetry.tire_scrub.max(vy.abs());

                let mut planar = dir * fx + dir.perp() * fy + w.road.slope * w.load;
                planar -= dir * (w.road.edge * w.load);
                if w.road.curb != 0.0 {
                    let sign = w.road.curb.signum();
                    let squeeze = 4e5 * w.road.curb.abs() + 6e3 * (vy * sign);
                    planar -= dir.perp() * (sign * squeeze.clamp(0.0, 1.1 * w.load));
                }
                force[axle.section] += planar;
                yaw_moment[axle.section] += arm.perp_dot(planar);
                lateral += planar.dot(forward.perp());
            }

            // The linkage passes part of the overturning moment straight to
            // the wheels, through the roll center.
            let roll_center = 0.5 * s.height;
            let transfer = lateral * roll_center / axle.track;
            let h = &mut heave[axle.section];
            h[1] -= lateral * roll_center;
            for side in 0..2 {
                let y = axle.track / 2.0 * side_sign(side);
                h[0] += suspension[side];
                h[1] += suspension[side] * y;
                h[2] -= suspension[side] * x;
                let w = &mut self.wheels[i][side];
                let down =
                    suspension[side] + axle.unsprung / 2.0 * GRAVITY - transfer * side_sign(side);
                w.vz += (w.load - down) / (axle.unsprung / 2.0) * dt;
                w.z += w.vz * dt;
            }

            let (torque, inertia, retard) = if axle.driven {
                (
                    output.torque / driven,
                    output.inertia / driven,
                    output.retard / driven,
                )
            } else {
                (0.0, 0.0, 0.0)
            };
            let wheels = &mut self.wheels[i];
            let own = axle.wheel_inertia;
            // Traction control brakes whichever driven wheel spins faster.  The
            // torque acts on that wheel's side of the differential, so the other
            // wheel keeps its half of the drive torque.
            let spread = wheels[0].omega - wheels[1].omega;
            let net: [f64; 2] = std::array::from_fn(|side| {
                let w = &wheels[side];
                let direction = w.omega.signum();
                let excess = (spread * side_sign(side) * direction - 0.5).max(0.0);
                let bias = (excess * 2500.0 * w.spin_brake).min(9000.0);
                torque / 2.0 - longitudinal[side] * axle.radius - bias * direction
            });
            let mean = (net[0] + net[1]) / (2.0 * own + inertia);
            let differ = (net[0] - net[1]) / (2.0 * own);
            wheels[0].omega += (mean + differ) * dt;
            wheels[1].omega += (mean - differ) * dt;

            let chamber = (brakes[usize::from(axle.section == 0 && axle.steered)] - 5.0).max(0.0);
            for w in wheels.iter_mut() {
                let service = chamber * axle.brake_gain * w.anti_lock;
                let spring = brakes[2] * axle.spring_brake_torque;
                let rolling = w.road.rolling * w.load * axle.radius;
                let opposing = service.max(spring) + rolling + retard / 2.0;
                w.omega = approach(w.omega, 0.0, opposing / (own + inertia / 2.0) * dt);
                w.angle = (w.angle + w.omega * dt).rem_euclid(TAU);
            }
        }

        let density = 1.225 * (-self.altitude / 8500.0).exp();
        let count = self.sections.len() as f64;
        for (i, s) in self.sections.iter_mut().enumerate() {
            let axis = s.forward();
            let along = force[i].dot(axis);
            let across = force[i].dot(axis.perp());
            let drag = 0.5 * density * self.drag_area / count * s.velocity.length();
            let total = force[i] - s.velocity * drag;
            s.velocity += total / s.mass * dt;
            s.yaw_rate += yaw_moment[i] / s.yaw_inertia * dt;

            // Ground forces act a center-of-mass height below the body.
            let [lift, roll, pitch] = heave[i];
            s.vz += (lift / s.sprung_mass - GRAVITY) * dt;
            s.roll_rate += (roll + across * s.height) / s.roll_inertia * dt;
            s.pitch_rate += (pitch - along * s.height) / s.pitch_inertia * dt;
        }
        self.solve_joint(dt);
        for s in &mut self.sections {
            s.position += s.velocity * dt;
            s.yaw += s.yaw_rate * dt;
            s.z += s.vz * dt;
            // Roll and pitch exchange as the body yaws on a slope.
            let (roll, pitch) = (s.roll, s.pitch);
            s.roll += (s.roll_rate + s.yaw_rate * pitch) * dt;
            s.pitch += (s.pitch_rate - s.yaw_rate * roll) * dt;
        }
        output.torque
    }

    fn solve_joint(&mut self, dt: f64) {
        let Some(joint) = self.spec.articulation.map(f64::from) else {
            return;
        };
        let [front, rear] = &mut self.sections[..] else {
            return;
        };

        // The turntable's dampers stiffen as the joint folds, and stops limit
        // the angle.
        let angle = rear.yaw - front.yaw;
        let rate = rear.yaw_rate - front.yaw_rate;
        let speed = front.velocity.length();
        let damping = 1.5e4 + 9e4 * smoothstep(3.0, 15.0, speed) + 1.5e5 * angle.powi(4);
        let stop = (angle.abs() - JOINT_STOP).max(0.0) * angle.signum();
        let moment = damping * rate + 6e6 * stop;
        front.yaw_rate += moment / front.yaw_inertia * dt;
        rear.yaw_rate -= moment / rear.yaw_inertia * dt;

        let arms = [
            front.forward() * front.local_x(joint),
            rear.forward() * rear.local_x(joint),
        ];
        let gap = rear.position + arms[1] - front.position - arms[0];
        let relative = rear.point_velocity(arms[1]) - front.point_velocity(arms[0]);
        let target = -(relative + gap * (0.2 / dt));
        let inverse = 1.0 / front.mass + 1.0 / rear.mass;
        let (p, q) = (arms[0].perp(), arms[1].perp());
        let (fi, ri) = (1.0 / front.yaw_inertia, 1.0 / rear.yaw_inertia);
        let xx = inverse + p.x * p.x * fi + q.x * q.x * ri;
        let yy = inverse + p.y * p.y * fi + q.y * q.y * ri;
        let xy = p.x * p.y * fi + q.x * q.y * ri;
        let det = xx * yy - xy * xy;
        let impulse = DVec2::new(
            (yy * target.x - xy * target.y) / det,
            (xx * target.y - xy * target.x) / det,
        );
        rear.push(arms[1], impulse);
        front.push(arms[0], -impulse);
        for (s, impulse) in [(&mut *front, -impulse), (&mut *rear, impulse)] {
            let axis = s.forward();
            let lever = s.height - JOINT_HEIGHT;
            s.pitch_rate -= impulse.dot(axis) * lever / s.pitch_inertia;
            s.roll_rate += impulse.dot(axis.perp()) * lever / s.roll_inertia;
        }

        // The joint carries weight and lets the halves pitch, and twists only
        // a little.
        let (xf, xr) = (front.local_x(joint), rear.local_x(joint));
        let gap = rear.plane_height(xr, 0.0) - front.plane_height(xf, 0.0);
        let relative = rear.plane_rate(xr, 0.0) - front.plane_rate(xf, 0.0);
        let compliance = 1.0 / front.sprung_mass
            + 1.0 / rear.sprung_mass
            + xf * xf / front.pitch_inertia
            + xr * xr / rear.pitch_inertia;
        let impulse = -(relative + gap * (0.2 / dt)) / compliance;
        rear.vz += impulse / rear.sprung_mass;
        rear.pitch_rate -= impulse * xr / rear.pitch_inertia;
        front.vz -= impulse / front.sprung_mass;
        front.pitch_rate += impulse * xf / front.pitch_inertia;

        let twist = 4e5 * (rear.roll - front.roll) + 4e4 * (rear.roll_rate - front.roll_rate);
        let twist = twist * angle.cos().max(0.0);
        front.roll_rate += twist / front.roll_inertia * dt;
        rear.roll_rate -= twist / rear.roll_inertia * dt;
    }

    fn step_slip_control(&mut self, braking: bool, throttle: f64) {
        let mut slipping = false;
        let mut abs_active = false;
        let mut retard_slip = false;
        let mut spinning = [false; 2];
        let slow = self.sections[0].velocity.length() < DIFFERENTIAL_BRAKING;
        for i in 0..self.axles.len() {
            let axle = self.axles[i];
            let s = &self.sections[axle.section];
            for side in 0..2 {
                let y = axle.track / 2.0 * side_sign(side);
                let arm = s.forward() * s.local_x(axle.offset) + s.forward().perp() * y;
                let dir = DVec2::from_angle(s.yaw + self.wheel_steer(&axle, side));
                let vx = s.point_velocity(arm).dot(dir);
                let w = &mut self.wheels[i][side];
                let tread = w.omega * axle.radius;
                let slip = (tread - vx) * vx.signum() / vx.abs().max(1.5);
                if slip.abs() > 0.25 && w.load > 0.0 {
                    slipping = true;
                }
                let rate = if !braking || vx.abs() < 1.5 {
                    3.0
                } else if slip < -0.20 {
                    abs_active = true;
                    -12.0
                } else if slip < -0.12 {
                    0.0
                } else {
                    3.0
                };
                w.anti_lock = (w.anti_lock + rate * DT).clamp(0.05, 1.0);
                if axle.driven {
                    retard_slip |= slip < -0.12;
                    let spins = slip.abs() > 0.18 && slip * vx.signum() * tread.signum() > 0.0;
                    spinning[side] |= spins;
                    let brakes = spins && slow && throttle > 0.0;
                    let rate = if brakes { 4.0 } else { -2.0 };
                    w.spin_brake = (w.spin_brake + rate * DT).clamp(0.0, 1.0);
                }
            }
        }
        let retard_rate = if retard_slip { -5.0 } else { 0.8 };
        self.retard_limit = (self.retard_limit + retard_rate * DT).clamp(0.0, 1.0);
        let spin = spinning.contains(&true) && throttle > 0.0;
        let cut = spin && (!slow || spinning == [true; 2]);
        let traction_rate = if cut { -4.0 } else { 0.7 };
        self.traction_limit = (self.traction_limit + traction_rate * DT).clamp(0.08, 1.0);
        self.telemetry.abs_active = abs_active;
        self.telemetry.traction_control_active = spin;
        self.state.wheel_slip = slipping;
    }

    fn finish_step(&mut self, start: (DVec2, f64), interlock: bool) {
        let s = &self.sections[0];
        let axis = s.forward();
        let acceleration = (s.velocity - start.0) / DT;
        // Gravity along the tilted floor pushes passengers as well.
        let up = s.orientation() * DVec3::Z;
        let tilt = up.truncate().dot(axis.perp()) * GRAVITY;
        self.comfort.update(
            s.velocity.dot(axis),
            acceleration.dot(axis),
            acceleration.dot(axis.perp()) - tilt,
            (s.vz - start.1) / DT,
        );
        self.telemetry.retarder = self.drive.retarder();
        self.telemetry.converter_locked = self.drive.converter_locked();
        self.telemetry.energy_kwh = self.drive.energy() / 3.6e6;
        self.telemetry.state_of_charge = match self.spec.powertrain {
            Powertrain::BatteryElectric { battery_kwh, .. } => {
                Some((1.0 - self.telemetry.energy_kwh / f64::from(battery_kwh)).clamp(0.0, 1.0))
            }
            _ => None,
        };
        self.state.interlock = interlock;
        self.refresh_state();
    }

    fn refresh_state(&mut self) {
        let front = &self.sections[0];
        let axis = front.forward();
        let state = &mut self.state;
        state.position = front.origin(0.0);
        state.orientation = front.orientation();
        let x = front.local_x(0.0);
        state.velocity = front
            .point_velocity(axis * x)
            .extend(front.plane_rate(x, 0.0));
        state.speed = front.velocity.dot(axis) as f32;
        state.acceleration = self.comfort.longitudinal as f32;
        state.lateral_acceleration = self.comfort.lateral as f32;
        state.articulation = self
            .sections
            .get(1)
            .map_or(0.0, |rear| (rear.yaw - front.yaw) as f32);
        self.telemetry.joint_warning = f64::from(state.articulation).abs() > JOINT_WARNING;
        state.steer_angle = self.steer as f32;
        for (i, (axle, wheels)) in self.axles.iter().zip(&self.wheels).enumerate() {
            let s = &self.sections[axle.section];
            let x = s.local_x(axle.offset);
            state.wheel_rotation[i] = wheels[0].angle as f32;
            let mean = (wheels[0].z + wheels[1].z) / 2.0;
            state.suspension[i] = (mean - s.plane_height(x, 0.0)) as f32;
        }
        for (opening, leaf) in state.doors.iter_mut().zip(&self.doors) {
            *opening = leaf.opening();
        }
        state.kneel = self.kneel as f32;
        state.ramp = self.ramp as f32;
        state.engine_rpm = self.drive.rpm() as f32;
        state.gear_number = self.drive.gear_number();
        if let Some(air) = &self.air {
            state.air_pressure = air.reservoirs.map(|p| p as f32);
        }
        state.load_mass = self.load as f32;
    }

    /// Appends one collision body per section, tagged with `group`.
    pub fn collision_bodies(&self, group: u32, out: &mut Vec<Body>) {
        let half_width = f64::from(self.spec.width) / 2.0;
        for s in &self.sections {
            let middle = s.local_x(lerp(s.front, s.rear, 0.5));
            out.push(Body {
                group,
                center: s.position + s.forward() * middle,
                yaw: s.yaw,
                half: DVec2::new((s.rear - s.front) / 2.0, half_width),
                z: (s.z + 0.2, s.z + f64::from(self.spec.height)),
                velocity: s.velocity,
                yaw_rate: s.yaw_rate,
                mass_offset: -middle,
                inverse_mass: 1.0 / s.mass,
                inverse_inertia: 1.0 / s.yaw_inertia,
                rail: None,
            });
        }
    }

    /// Takes back the bodies from [`Bus::collision_bodies`], in the same
    /// order, after the collision solver moved them.
    pub fn apply_collision(&mut self, bodies: &[Body]) {
        for (s, body) in self.sections.iter_mut().zip(bodies) {
            s.velocity = body.velocity;
            s.yaw_rate = body.yaw_rate;
            s.position = body.mass_center();
        }
        self.refresh_state();
    }

    /// Adds an impulse in N·s at a world point, e.g., from a pedestrian or a
    /// wind gust.
    pub fn apply_impulse(&mut self, section: usize, point: DVec2, impulse: DVec2) {
        let s = &mut self.sections[section];
        s.push(point - s.position, impulse);
    }
}

/// Effective wheelbase, and the bicycle steering angle at full lock.
fn steering_geometry(spec: &VehicleSpec, axles: &[AxleModel]) -> (f64, f64) {
    let front = axles
        .iter()
        .find(|a| a.steered)
        .expect("caller checked for a steered axle");
    // Tandem axles scrub, which lengthens the effective wheelbase.
    let (mut sum, mut squares) = (0.0, 0.0);
    for a in axles.iter().filter(|a| !a.steered && a.section == 0) {
        let base = a.offset - front.offset;
        sum += base;
        squares += base * base;
    }
    let base = if sum > 0.0 {
        squares / sum
    } else {
        f64::from(spec.length) / 2.0
    };
    let radius = f64::from(spec.performance.turning_radius);
    let along = radius * radius - base * base;
    let to_center = along.max(0.0).sqrt() - front.track / 2.0;
    let steer = (base / to_center.max(0.5 * base)).atan();
    (base, steer)
}

/// Treadle valve pressure in psi for a pedal travel from 0 to 1.
fn pedal_pressure(pedal: f64) -> f64 {
    100.0 * pedal.clamp(0.0, 1.0).powf(PEDAL_EXPONENT)
}

fn side_sign(side: usize) -> f64 {
    if side == 0 { 1.0 } else { -1.0 }
}

/// Finds where `above` turns true between `low` and `high`.
fn bisect(mut low: f64, mut high: f64, above: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..8 {
        let middle = (low + high) / 2.0;
        if above(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    (low + high) / 2.0
}
