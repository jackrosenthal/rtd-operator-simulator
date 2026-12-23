//! Combined-slip brush tire with relaxation length.
//!
//! The state is the contact patch's elastic deflection, so the tire acts as a
//! spring at rest and as a slip-based tire at speed.

use crate::smoothstep;

/// Slip stiffness per unit load.
const LONGITUDINAL_STIFFNESS: f64 = 12.0;
const CORNERING_STIFFNESS: f64 = 6.5;
const LONGITUDINAL_RELAXATION: f64 = 0.35;
const LATERAL_RELAXATION: f64 = 0.50;
/// Normalized slip at which the whole contact patch slides.
const FULL_SLIDE: f64 = 3.0;
/// Friction of a fully sliding tire relative to the peak.
const SLIDING_RATIO: f64 = 0.74;

#[derive(Clone, Copy, Debug, Default)]
pub struct Tire {
    deflection: [f64; 2],
}

pub struct Contact {
    pub load: f64,
    /// Static load for which the tire is sized.
    pub rated_load: f64,
    /// Peak coefficient at the present speed.
    pub friction: f64,
    /// Hub velocity over the ground in the wheel frame.
    pub vx: f64,
    pub vy: f64,
    /// Tread speed: angular velocity times radius.
    pub tread: f64,
}

impl Tire {
    /// Returns longitudinal and lateral force on the wheel.
    pub fn step(&mut self, c: &Contact, dt: f64) -> [f64; 2] {
        if c.load <= 0.0 || c.friction <= 0.0 {
            self.deflection = [0.0; 2];
            return [0.0; 2];
        }
        let overload = c.load / c.rated_load - 1.0;
        let sensitivity = (1.0 - 0.08 * overload).clamp(0.7, 1.15);
        let friction = c.friction * sensitivity;
        let stiffness = [
            LONGITUDINAL_STIFFNESS / LONGITUDINAL_RELAXATION,
            CORNERING_STIFFNESS * sensitivity / LATERAL_RELAXATION,
        ];
        let relaxation = [LONGITUDINAL_RELAXATION, LATERAL_RELAXATION];
        let slip = [c.tread - c.vx, -c.vy];
        let travel = c.vx.abs();
        let damping = 0.02 / (1.0 + travel);

        let mut demand = [0.0; 2];
        for i in 0..2 {
            let before = self.deflection[i];
            let after = (before + slip[i] * dt) / (1.0 + travel * dt / relaxation[i]);
            self.deflection[i] = after;
            demand[i] = stiffness[i] * (after + damping * (after - before) / dt);
        }
        let elastic = (stiffness[0] * self.deflection[0]).hypot(stiffness[1] * self.deflection[1]);
        let limit = FULL_SLIDE * friction;
        if elastic > limit {
            self.deflection = self.deflection.map(|d| d * limit / elastic);
        }

        let magnitude = demand[0].hypot(demand[1]);
        if magnitude < 1e-12 {
            return [0.0; 2];
        }
        let rho = (magnitude / friction).min(FULL_SLIDE);
        let grip = rho - rho * rho / 3.0 + rho * rho * rho / 27.0;
        let slip_ratio = slip[0].hypot(slip[1]) / travel.max(c.tread.abs()).max(1.5);
        let sliding = 1.0 - (1.0 - SLIDING_RATIO) * smoothstep(0.2, 0.9, slip_ratio);
        let force = c.load * friction * grip * sliding;
        demand.map(|d| d / magnitude * force)
    }
}
