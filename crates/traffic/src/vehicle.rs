use glam::{DVec2, DVec3};
use rtd_schedule::{SpecIx, VehicleIx};

use crate::geom::Rect;
use crate::others::Visitor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VehicleId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Sedan,
    Hatchback,
    Suv,
    Pickup,
    Minivan,
    CargoVan,
    DeliveryTruck,
    GarbageTruck,
    DumpTruck,
    Semi,
    SchoolBus,
    Motorcycle,
    Scooter,
    Bicycle,
    PoliceCar,
    FireEngine,
    Ambulance,
    Snowplow,
    /// An RTD bus; see [`Vehicle::service`].
    Bus,
    /// An RTD train; one section per car.
    Train,
    /// A bus of another operator, e.g., Transfort's FLEX.
    OtherBus,
}

/// Size and temperament of a kind of vehicle, in SI units.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Traits {
    pub length: f64,
    pub width: f64,
    pub height: f64,
    /// Length of a towed section, which the total length includes.
    pub trailer: f64,
    pub accel: f64,
    pub mass: f64,
    /// Greatest comfortable lateral acceleration.
    pub lateral: f64,
}

impl Kind {
    pub(crate) fn traits(self) -> Traits {
        let t = |length, width, height, trailer, accel, mass, lateral| Traits {
            length,
            width,
            height,
            trailer,
            accel,
            mass,
            lateral,
        };
        match self {
            Self::Sedan => t(4.8, 1.84, 1.45, 0.0, 2.0, 1600.0, 2.6),
            Self::Hatchback => t(4.3, 1.80, 1.50, 0.0, 2.0, 1400.0, 2.6),
            Self::Suv => t(4.8, 1.92, 1.75, 0.0, 1.9, 2000.0, 2.4),
            Self::Pickup => t(5.9, 2.03, 1.95, 0.0, 1.8, 2400.0, 2.2),
            Self::Minivan => t(5.2, 2.00, 1.80, 0.0, 1.7, 2100.0, 2.2),
            Self::CargoVan => t(6.0, 2.03, 2.70, 0.0, 1.5, 3000.0, 2.0),
            Self::DeliveryTruck => t(7.6, 2.40, 3.10, 0.0, 1.2, 6000.0, 1.6),
            Self::GarbageTruck => t(9.8, 2.50, 3.60, 0.0, 0.9, 18_000.0, 1.3),
            Self::DumpTruck => t(8.5, 2.50, 3.20, 0.0, 0.9, 20_000.0, 1.3),
            Self::Semi => t(20.5, 2.59, 4.10, 14.6, 0.6, 30_000.0, 1.1),
            Self::SchoolBus => t(11.6, 2.44, 3.15, 0.0, 1.0, 11_000.0, 1.4),
            Self::Motorcycle => t(2.2, 0.80, 1.40, 0.0, 3.0, 300.0, 3.0),
            Self::Scooter => t(1.2, 0.55, 1.75, 0.0, 1.2, 90.0, 1.8),
            Self::Bicycle => t(1.8, 0.60, 1.75, 0.0, 0.8, 95.0, 1.8),
            Self::PoliceCar => t(5.1, 2.00, 1.85, 0.0, 2.8, 2200.0, 3.0),
            Self::FireEngine => t(10.0, 2.50, 3.30, 0.0, 1.2, 18_000.0, 1.6),
            Self::Ambulance => t(6.8, 2.30, 2.80, 0.0, 1.5, 5000.0, 1.8),
            Self::Snowplow => t(9.0, 3.20, 3.30, 0.0, 0.9, 20_000.0, 1.3),
            Self::Bus => t(12.2, 2.59, 3.20, 0.0, 1.0, 14_000.0, 1.2),
            Self::Train => t(24.4, 2.65, 3.90, 0.0, 1.0, 40_000.0, 1.0),
            Self::OtherBus => t(10.7, 2.59, 3.10, 0.0, 1.0, 12_000.0, 1.2),
        }
    }
}

/// Where a vehicle's front is: the ground point below the center of the front
/// bumper, as in [`rtd_core::vehicle::VehicleState`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub position: DVec3,
    /// Radians counterclockwise from east.
    pub heading: f64,
    /// Radians, positive when the front is higher.
    pub pitch: f64,
}

impl Pose {
    fn blend(self, next: Self, t: f64) -> Self {
        let turn = (next.heading - self.heading)
            .sin()
            .atan2((next.heading - self.heading).cos());
        Self {
            position: self.position.lerp(next.position, t),
            heading: self.heading + turn * t,
            pitch: self.pitch + (next.pitch - self.pitch) * t,
        }
    }
}

/// A rigid part: a whole car, a tractor or a trailer, half of an articulated
/// bus, or a rail car.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    /// Front end of the section, now and one step ago.
    pub pose: Pose,
    pub previous: Pose,
    pub length: f64,
    pub width: f64,
    pub height: f64,
}

impl Section {
    /// Blends from the previous step (0) to the current step (1).
    pub fn pose_at(&self, t: f64) -> Pose {
        self.previous.blend(self.pose, t)
    }

    /// Outline on the ground.
    pub fn rect(&self) -> Rect {
        let axis = DVec2::from_angle(self.pose.heading);
        Rect {
            center: self.pose.position.truncate() - axis * (self.length / 2.0),
            axis,
            half: DVec2::new(self.length, self.width) / 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turning {
    #[default]
    Straight,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lights {
    pub head: bool,
    pub brake: bool,
    pub turning: Turning,
    pub hazard: bool,
    pub reverse: bool,
    /// Emergency beacons, a plow's amber light, or a school bus's red lights.
    pub beacon: bool,
    pub interior: bool,
}

/// What a vehicle is doing, for sound and animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    #[default]
    Driving,
    /// At a curb, without a driver.
    Parked,
    /// Stopped in a lane or a bus stop, with the driver nearby.
    Standing,
    /// Serving a stop with doors open.
    Boarding,
    /// Waiting for the departure time.
    Layover,
    /// Responding with lights and siren.
    Responding,
    /// Broken down, or part of a collision.
    Disabled,
}

/// The trip that a scheduled vehicle works.
#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub vehicle: VehicleIx,
    /// Position in [`rtd_schedule::Vehicle::trips`]: the current trip, or the
    /// next one while not in service.
    pub trip: usize,
    pub on_trip: bool,
    pub spec: Option<SpecIx>,
    /// One number for a bus, and one per car for a train.
    pub fleet_numbers: Vec<u32>,
    /// Position in [`rtd_core::network::Pattern::stops`] of the stop being
    /// served or approached.
    pub next_stop: usize,
    /// Meters along the trip's shape.
    pub dist: f64,
    /// Seconds behind schedule; negative when early.
    pub late: f64,
}

/// Outline for physics.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub vehicle: VehicleId,
    pub rect: Rect,
    /// Bottom and top elevation.
    pub z: (f64, f64),
    pub velocity: DVec2,
    pub mass: f64,
}

#[derive(Clone, Debug)]
pub struct Vehicle {
    pub id: VehicleId,
    pub kind: Kind,
    /// Seed for paint, wear, and driver.
    pub look: u32,
    pub sections: Vec<Section>,
    /// m/s along the heading, and m/s2.
    pub speed: f64,
    pub acceleration: f64,
    /// Meters driven, for turning wheels.
    pub odometer: f64,
    pub lights: Lights,
    /// 0 closed to 1 open.
    pub doors: f64,
    pub activity: Activity,
    pub horn: bool,
    /// Rises from 0 when a vehicle enters the simulated area, and falls to 0
    /// before leaving.
    pub presence: f64,
    /// For RTD's buses and trains.
    pub service: Option<Service>,
    /// For buses of other operators.
    pub visitor: Option<Visitor>,
}

impl Vehicle {
    pub fn front(&self) -> DVec3 {
        self.sections[0].pose.position
    }

    pub fn heading(&self) -> DVec2 {
        DVec2::from_angle(self.sections[0].pose.heading)
    }

    /// Meters behind the front bumper of the point which follows the way.  Bus
    /// paths are drawn for the front axle.
    pub(crate) fn steered(&self) -> f64 {
        if self.kind == Kind::Bus { 2.2 } else { 0.0 }
    }

    pub fn velocity(&self) -> DVec2 {
        self.heading() * self.speed
    }

    pub fn length(&self) -> f64 {
        self.sections.iter().map(|s| s.length).sum()
    }

    pub fn shapes(&self) -> impl Iterator<Item = Shape> + '_ {
        let mass = self.kind.traits().mass / self.sections.len() as f64;
        self.sections.iter().map(move |s| Shape {
            vehicle: self.id,
            rect: s.rect(),
            z: (s.pose.position.z + 0.2, s.pose.position.z + s.height),
            velocity: DVec2::from_angle(s.pose.heading) * self.speed,
            mass: if self.kind == Kind::Train {
                self.kind.traits().mass
            } else {
                mass
            },
        })
    }
}
