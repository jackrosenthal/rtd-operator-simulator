//! Vehicle specifications, operator controls, and simulated state: the
//! interface between physics, rendering, audio, cab displays, and operations.

use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// Loaded from `assets/vehicles/<id>.toml`.  Units are SI.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VehicleSpec {
    pub id: String,
    pub name: String,
    pub manufacturer: String,
    pub model: String,
    pub model_years: String,
    pub class: VehicleClass,
    pub fleet_numbers: Vec<String>,
    pub length: f32,
    pub width: f32,
    /// Including roof equipment.
    pub height: f32,
    pub floor_height: f32,
    #[serde(default)]
    pub right_hand_drive: bool,
    pub curb_mass: f32,
    pub gross_mass: f32,
    pub seats: u16,
    pub standees: u16,
    pub wheelchair_positions: u8,
    /// Distances behind the front bumper, front to rear.
    pub axles: Vec<Axle>,
    /// Distance of the articulation joint behind the front bumper.
    pub articulation: Option<f32>,
    pub doors: Vec<Door>,
    /// Bicycles ride on racks inside, and the front bumper has no rack.
    #[serde(default)]
    pub bikes_inside: bool,
    /// Doors to the luggage bays under a coach's floor.
    #[serde(default)]
    pub luggage_doors: Vec<LuggageDoor>,
    pub powertrain: Powertrain,
    pub performance: Performance,
}

impl VehicleSpec {
    /// Whether the passenger lights stay on by day.  Photos from 2024 to 2026
    /// show so for RTD's buses and coaches, and the opposite for the HOP.
    pub fn lit_by_day(&self) -> bool {
        use VehicleClass::*;
        matches!(self.class, TransitBus | ArticulatedBus | Coach | ShuttleBus)
            && !self.id.ends_with("-hop")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VehicleClass {
    TransitBus,
    ArticulatedBus,
    Coach,
    ShuttleBus,
    Cutaway,
    LightRail,
    CommuterRail,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Axle {
    pub offset: f32,
    pub track: f32,
    pub wheel_radius: f32,
    pub steered: bool,
    pub driven: bool,
    pub dual: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Door {
    /// Center of the opening behind the front bumper.
    pub offset: f32,
    pub width: f32,
    pub right_side: bool,
    pub kind: DoorKind,
    #[serde(default)]
    pub mobility_aid: Option<MobilityAid>,
}

/// Opened by hand from outside, and hinged at the top.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct LuggageDoor {
    /// Center of the opening behind the front bumper.
    pub offset: f32,
    pub width: f32,
    pub right_side: bool,
}

/// How a wheelchair boards through a door.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MobilityAid {
    /// Folds or slides out to the curb.
    Ramp,
    /// Platform that travels between the ground and the floor.
    Lift,
    /// Cover over the steps and plate to a high block, which the operator folds
    /// out by hand.
    Plate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DoorKind {
    Slide,
    SwingIn,
    SwingOut,
    Plug,
    Folding,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Powertrain {
    Diesel {
        engine: String,
        power: f32,
        peak_torque: f32,
        idle_rpm: f32,
        max_rpm: f32,
        transmission: String,
        gears: Vec<f32>,
        final_drive: f32,
    },
    DieselHybrid {
        engine: String,
        power: f32,
        motor_power: f32,
        system: String,
    },
    BatteryElectric {
        motor_power: f32,
        peak_torque: f32,
        battery_kwh: f32,
    },
    ElectricRail {
        /// Line voltage, e.g., 750 DC or 25000 AC.
        voltage: f32,
        power: f32,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Performance {
    pub top_speed: f32,
    /// Peak launch at full throttle with every seat taken.
    pub acceleration: f32,
    pub service_brake: f32,
    pub emergency_brake: f32,
    /// Curb-to-curb, outside front wheel; 0 for rail.
    pub turning_radius: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gear {
    Reverse,
    #[default]
    Neutral,
    Drive,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blinker {
    #[default]
    Off,
    Left,
    Right,
    Hazard,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wipers {
    #[default]
    Off,
    Intermittent,
    Low,
    High,
}

/// What the operator is commanding this tick.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Controls {
    /// -1 (full left) to 1 (full right).
    pub steering: f32,
    pub throttle: f32,
    pub brake: f32,
    /// Rail master controller: 1 full power, 0 coast, -1 full service brake.
    pub master: f32,
    pub emergency_brake: bool,
    pub deadman_held: bool,
    pub parking_brake: bool,
    pub gear: Gear,
    /// One entry per `VehicleSpec::doors`; a train applies the entry to the
    /// matching door of every car.
    pub doors_open: Vec<bool>,
    /// One entry per `VehicleSpec::luggage_doors`.
    #[serde(default)]
    pub luggage_doors_open: Vec<bool>,
    pub kneel: bool,
    /// Deploys the ramp, lowers the lift, or folds out the plate.
    pub ramp: bool,
    pub blinker: Blinker,
    pub headlights: bool,
    pub high_beams: bool,
    pub interior_lights: bool,
    /// How far the lights of the gauges are turned down: 0 full, 1 off.
    #[serde(default)]
    pub panel_dim: f32,
    pub wipers: Wipers,
    pub horn: bool,
    pub bell: bool,
}

/// Pose of the section which holds `x`, on the front section's axes, so that a
/// point keeps the coordinates of the straight vehicle.  `front` is the pose of
/// the front section, `joint` is `VehicleSpec::articulation`, and `bend` is
/// `VehicleState::articulation`.
pub fn section_at(front: (DVec3, DQuat), joint: Option<f32>, bend: f32, x: f32) -> (DVec3, DQuat) {
    let (p, q) = front;
    let Some(joint) = joint.filter(|j| x < -j) else {
        return front;
    };
    let pivot = DVec3::X * -f64::from(joint);
    let turned = q * DQuat::from_rotation_z(f64::from(bend));
    (p + q * pivot - turned * pivot, turned)
}

/// Simulated state of a bus, or of one car in a train.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VehicleState {
    /// Body origin: the ground point below the center of the front bumper, at
    /// tire contact or top of rail, when the suspension sits at ride height.
    /// Kneeling and body motion move the origin with the body.
    pub position: DVec3,
    /// Rotates body axes (x forward, y left, z up) into the world.
    pub orientation: DQuat,
    pub velocity: DVec3,
    /// Signed, along body x.
    pub speed: f32,
    pub acceleration: f32,
    pub lateral_acceleration: f32,
    /// Radians, positive to the left; the rear section relative to the front.
    pub articulation: f32,
    /// Front road-wheel angle in radians, positive to the left.
    pub steer_angle: f32,
    /// Accumulated rotation per axle, in radians.
    pub wheel_rotation: Vec<f32>,
    /// Suspension travel per axle in meters, positive in compression: wheel
    /// centers sit at `wheel_radius + suspension` above the body origin.
    pub suspension: Vec<f32>,
    /// 0 closed to 1 open, one per `VehicleSpec::doors`.
    pub doors: Vec<f32>,
    /// 0 latched to 1 open, one per `VehicleSpec::luggage_doors`.
    #[serde(default)]
    pub luggage_doors: Vec<f32>,
    pub kneel: f32,
    pub ramp: f32,
    pub engine_rpm: f32,
    pub gear_number: i8,
    /// Brake reservoir pressures in psi: primary, secondary.
    pub air_pressure: [f32; 2],
    /// Doors open or the ramp out prevents the vehicle from moving.
    pub interlock: bool,
    pub wheel_slip: bool,
    pub load_mass: f32,
}
