//! A leak of air or a flat tire, the reflectors behind the bus, and a trade.

use glam::{DVec2, DVec3};
use rtd_core::vehicle::Gear;
use rtd_ops::incidents::{Incident, Trouble};
use rtd_traffic::{Prop, PropKind};

use super::{Line, Player, Sim};

/// Pressure of both tanks in psi just after the alarm.
const ALARM: f64 = 58.0;
/// Leaks in psi per second of each tank.  A fast idle outruns the first, and
/// nothing outruns the second.
const SEEPS: f64 = 0.15;
const POURS: f64 = 0.8;

impl Sim {
    /// Brings trouble about, or ends the trouble.
    pub(super) fn heed(&mut self, incident: &Incident) {
        let lasts = (self.job.seed ^ self.time as u64).is_multiple_of(2);
        let Player::Bus(bus) = &mut self.player else {
            return;
        };
        match incident {
            Incident::Breakdown(Trouble::LowAir) => {
                bus.set_air_pressure([ALARM, ALARM - 1.0]);
                bus.set_air_leak(if lasts { POURS } else { SEEPS });
            }
            Incident::Repaired => {
                bus.set_air_leak(0.0);
                if bus.air().is_some_and(rtd_physics::AirBrakes::low_air) {
                    bus.set_air_pressure([120.0; 2]);
                }
            }
            _ => {}
        }
    }

    /// Fleet number of the bus which the garage sends for a trade.
    pub(super) fn spare_bus(&self) -> String {
        let spec = self.job.spec;
        let spec = spec.or(self.day.vehicle(self.vehicle).equipment.spec);
        let livery = self.job.livery.as_deref();
        let number = spec.and_then(|s| {
            crate::fleet::candidates(&self.day, self.vehicle, s, livery)
                .into_iter()
                .find(|n| !self.numbers.contains(n))
        });
        number.map_or_else(|| self.ops.status().vehicle, |n| n.to_string())
    }

    pub(super) fn change_bus(&mut self, number: &str) {
        self.numbers = number.parse().into_iter().collect();
        self.printer.renew();
        if let Player::Bus(bus) = &mut self.player {
            bus.set_air_leak(0.0);
            bus.set_air_pressure([120.0; 2]);
        }
    }

    /// Lowest pressure of the air tanks in psi, or `None` without air brakes.
    pub fn air(&self) -> Option<f64> {
        let Player::Bus(bus) = &self.player else {
            return None;
        };
        let tanks = bus.air()?.reservoirs;
        Some(tanks[0].min(tanks[1]))
    }

    /// Neutral, with a light foot for a fast idle while the tanks fill.
    pub fn idle_fast(&mut self) {
        let fills = self.air().is_some_and(|p| p < 105.0);
        self.controls.gear = Gear::Neutral;
        self.controls.throttle = if fills { 0.3 } else { 0.0 };
    }

    /// The places of the three reflectors under 49 CFR 392.22.
    pub(super) fn reflectors(&self) -> Vec<Prop> {
        const FEET: f64 = 0.3048;
        let Line::Road(course) = &self.leg.line else {
            return Vec::new();
        };
        let one_way = self
            .world
            .as_ref()
            .is_some_and(|w| course.one_way(&w.roads, self.dist));
        let rear = -f64::from(self.spec.length);
        let far = if one_way {
            rear - 200.0 * FEET
        } else {
            100.0 * FEET
        };
        let beside = f64::from(self.spec.width) / 2.0;
        [
            (rear - 10.0 * FEET, beside),
            (rear - 100.0 * FEET, 0.0),
            (far, 0.0),
        ]
        .into_iter()
        .filter(|(along, _)| self.dist + along > 0.0)
        .map(|(along, left)| {
            let (p, h) = course.at(self.dist + along);
            let out = DVec2::from_angle(h).perp() * (self.aside + left);
            // Against the traffic which comes up to the bus.
            let back = if along < 0.0 {
                std::f64::consts::PI
            } else {
                0.0
            };
            Prop {
                kind: PropKind::Reflector,
                position: self.on_ground(p + DVec3::new(out.x, out.y, 0.0)),
                heading: h + back,
            }
        })
        .collect()
    }
}
