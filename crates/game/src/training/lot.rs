//! The training lot: where the lot lies, what stands there, and where the bus
//! is.  Places count meters along the lot and to the left of the middle, or the
//! same for the track of a train.

use glam::{DVec2, DVec3, dvec2};
use rtd_core::vehicle::{VehicleSpec, VehicleState};
use rtd_world::World;

use crate::sim::Sim;
use crate::sim::surface::Pad;

pub const LENGTH: f64 = 160.0;
pub const WIDTH: f64 = 60.0;

/// The middle of the near end, and the direction along the lot: west, on a
/// paved field near 39.7500, -104.8844, which aerial photos show empty.
const ORIGIN: DVec2 = dvec2(9989.0, -291.0);
const HEADING: f64 = std::f64::consts::PI;

pub fn world(p: DVec2) -> DVec2 {
    ORIGIN + DVec2::from_angle(HEADING).rotate(p)
}

pub fn world_heading(heading: f64) -> f64 {
    HEADING + heading
}

pub fn local(p: DVec2) -> DVec2 {
    DVec2::from_angle(-HEADING).rotate(p - ORIGIN)
}

/// Elevation of the pavement.  The coarse terrain lies up to a meter off.
pub fn height(world: &World, at: DVec2) -> Option<f64> {
    let near = world.horizon_height(at)?;
    Some(world.ground_within(at, near, 3.0).map_or(near, |h| h.z))
}

/// What the places of a lesson lie on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ground {
    Lot,
    /// The line of the trip, from this many meters on.
    Track(f64),
}

impl Ground {
    /// The place in the world, and the direction ahead there.
    pub fn place(self, sim: &Sim, at: DVec2) -> (DVec3, f64) {
        /// Meters which a platform lies above the rails, at most.
        const STEP: f64 = 1.6;
        let streets = sim.world.as_ref();
        match self {
            Self::Lot => {
                let q = world(at);
                let z = streets.and_then(|w| height(w, q)).unwrap_or(0.0);
                (q.extend(z), HEADING)
            }
            Self::Track(from) => {
                let (p, h) = sim.leg.line.at(from + at.x);
                let q = p.truncate() + DVec2::from_angle(h).perp() * at.y;
                let hit = streets.and_then(|w| w.ground_within(q, p.z, STEP));
                (q.extend(hit.map_or(p.z, |g| g.z)), h)
            }
        }
    }
}

/// Where the bus starts: the middle of the front, and the direction in
/// degrees to the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose(pub f64, pub f64, pub f64);

/// The practice curb, at the right of the lot.
pub const CURB_FACE: f64 = -20.0;
pub const CURB_ENDS: [f64; 2] = [76.0, 106.0];
pub const CURB_WIDTH: f64 = 3.0;
/// The pole of the stop sign.
pub const SIGN: DVec2 = dvec2(100.0, CURB_FACE - 0.6);

/// The practice curb as the tires feel the curb.
pub fn curb() -> Pad {
    let [from, to] = CURB_ENDS;
    let middle = dvec2((from + to) / 2.0, CURB_FACE - CURB_WIDTH / 2.0);
    Pad {
        center: world(middle),
        heading: HEADING,
        half: dvec2((to - from) / 2.0, CURB_WIDTH / 2.0),
        height: 0.15,
    }
}

/// Something to draw in the lot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    /// Lies on its side, away from the bus, once the bus has touched it.
    Cone {
        at: DVec2,
        fallen: Option<f64>,
    },
    /// Tall and green, at both ends of the line where the front belongs.
    Post(DVec2),
    /// Painted on the ground.
    Arrow(DVec2, f64),
    Line(DVec2, DVec2),
}

pub fn cone(u: f64, v: f64) -> Piece {
    Piece::Cone {
        at: dvec2(u, v),
        fallen: None,
    }
}

/// Two posts at a line across the way.
pub fn posts(at: DVec2, heading: f64, half: f64) -> [Piece; 2] {
    let side = DVec2::from_angle(heading).perp() * half;
    [Piece::Post(at + side), Piece::Post(at - side)]
}

/// The bus on the ground of the lot.
#[derive(Clone, Copy, Debug)]
pub struct Footprint {
    /// Middle of the front bumper.
    pub front: DVec2,
    pub ahead: DVec2,
    pub length: f64,
    pub half: f64,
    front_axle: f64,
    rear_axle: f64,
}

impl Footprint {
    pub fn new(spec: &VehicleSpec, state: &VehicleState) -> Self {
        let forward = (state.orientation * glam::DVec3::X).truncate();
        let axle = |steered: bool, or: f32| {
            let found = spec.axles.iter().find(|a| a.steered == steered);
            f64::from(found.map_or(or, |a| a.offset))
        };
        Self {
            front: local(state.position.truncate()),
            ahead: DVec2::from_angle(-HEADING)
                .rotate(forward)
                .normalize_or(DVec2::X),
            length: f64::from(spec.length),
            half: f64::from(spec.width) / 2.0,
            front_axle: axle(true, spec.length * 0.2),
            rear_axle: axle(false, spec.length * 0.75),
        }
    }

    /// A train with the front at `at` meters along the track.
    pub fn on_track(spec: &VehicleSpec, at: f64) -> Self {
        Self {
            front: dvec2(at, 0.0),
            ahead: DVec2::X,
            ..Self::new(spec, &VehicleState::default())
        }
    }

    /// The point `back` meters behind the front and `left` of the middle.
    pub fn at(&self, back: f64, left: f64) -> DVec2 {
        self.front - self.ahead * back + self.ahead.perp() * left
    }

    pub fn corners(&self) -> [DVec2; 4] {
        [
            self.at(0.0, self.half),
            self.at(0.0, -self.half),
            self.at(self.length, -self.half),
            self.at(self.length, self.half),
        ]
    }

    pub fn front_wheels(&self) -> [DVec2; 2] {
        [1.0, -1.0].map(|s| self.at(self.front_axle, s * (self.half - 0.15)))
    }

    pub fn rear_wheels(&self) -> [DVec2; 2] {
        [1.0, -1.0].map(|s| self.at(self.rear_axle, s * (self.half - 0.15)))
    }

    pub fn touches(&self, p: DVec2, radius: f64) -> bool {
        let d = p - self.front;
        let (back, left) = (-d.dot(self.ahead), self.ahead.perp_dot(d));
        (-radius..self.length + radius).contains(&back) && left.abs() < self.half + radius
    }

    /// Meters from the side at the front door and at the rear axle to the
    /// practice curb.
    pub fn curb_gaps(&self) -> [f64; 2] {
        [1.0, self.rear_axle].map(|back| self.at(back, -self.half).y - CURB_FACE)
    }

    pub fn inside_lot(&self) -> bool {
        const MARGIN: f64 = 4.0;
        self.corners()
            .iter()
            .all(|c| (-MARGIN..LENGTH + MARGIN).contains(&c.x) && c.y.abs() < WIDTH / 2.0 + MARGIN)
    }
}
