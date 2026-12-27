//! Cars in a train: which way each faces, and what follows from that.

use glam::{DQuat, DVec3, Vec3};
use rtd_core::vehicle::{VehicleClass, VehicleSpec, VehicleState};
use rtd_core::world::RailKind;
use rtd_render::Transform;
use rtd_vehicles::{Signals, rail};
use rtd_world::Overhead;

/// Place of a car in a train.
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub index: usize,
    pub count: usize,
}

impl Car {
    pub fn turned(self, spec: &VehicleSpec) -> bool {
        rail::turned(spec.class, self.index)
    }

    /// Where the model goes, given the leading end of the car.
    pub fn place(self, spec: &VehicleSpec, p: DVec3, q: DQuat) -> Transform {
        if !self.turned(spec) {
            return Transform::new(p, q.as_quat());
        }
        let back = p - q * DVec3::X * f64::from(spec.length);
        let q = q * DQuat::from_rotation_z(std::f64::consts::PI);
        Transform::new(back, q.as_quat())
    }

    /// The car's state as seen from the end where the model begins.
    pub fn state(self, spec: &VehicleSpec, s: &VehicleState) -> VehicleState {
        let mut out = s.clone();
        if !self.turned(spec) {
            return out;
        }
        for (i, d) in spec.doors.iter().enumerate() {
            let mirrored = spec.doors.iter().position(|o| {
                o.right_side != d.right_side && (o.offset + d.offset - spec.length).abs() < 0.6
            });
            if let Some(k) = mirrored {
                out.doors[i] = s.doors[k];
            }
        }
        for r in &mut out.wheel_rotation {
            *r = -*r;
        }
        out.wheel_rotation.reverse();
        out
    }

    /// Lamps and equipment which depend on the place in the train.
    pub fn equip(self, spec: &VehicleSpec, signals: &mut Signals) {
        if !crate::sim::is_rail(spec.class) {
            return;
        }
        rail::end_lamps(signals, spec.class, self.index, self.count);
    }

    /// Lifts the pantograph of a car whose model stands at `at` to the wire.
    pub fn collect(
        self,
        spec: &VehicleSpec,
        signals: &mut Signals,
        at: &Transform,
        overhead: &Overhead,
    ) {
        let kind = match spec.class {
            VehicleClass::LightRail => RailKind::LightRail,
            VehicleClass::CommuterRail => RailKind::CommuterRail,
            _ => return,
        };
        let back = at.rotation * Vec3::X * rail::collector(spec.class);
        let wire = overhead.height(at.position.as_vec3() - back, kind);
        signals.readings.insert("pantograph".into(), wire);
    }
}
