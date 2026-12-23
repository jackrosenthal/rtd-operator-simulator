//! Where riders sit, stand, and pay, from the vehicle's model.

use glam::Vec3;
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::{Doorway, Interior};
use rtd_people::Wheel;
use rtd_vehicles::{VehicleModel, bus::Detail, rail};

/// One car, in the coordinates of the car's body.
#[derive(Clone, Debug)]
pub struct Cabin {
    pub interior: Interior,
    /// What a hand touches to pay.
    pub validator: Option<Vec3>,
    pub farebox: Option<Vec3>,
    /// The operator's eyes.
    pub operator: Vec3,
    pub wheel: Option<Wheel>,
}

/// The cars of a vehicle from front to rear; `numbers` may be too short.
pub fn cabins(spec: &VehicleSpec, numbers: &[u32], cars: usize) -> Vec<Cabin> {
    (0..cars)
        .map(|i| {
            let number = numbers.get(i).copied().unwrap_or(0);
            let model = rtd_vehicles::build(spec, number, Detail::Player);
            let cabin = Cabin::new(model);
            if rail::turned(spec.class, i) {
                cabin.turned(spec)
            } else {
                cabin
            }
        })
        .collect()
}

impl Cabin {
    /// The eye of a rider on the aisle who sees most of the cabin, and the
    /// direction to look.
    pub fn outlook(&self) -> Option<(Vec3, f32)> {
        let front = self.operator.x;
        let seat = self
            .interior
            .seats
            .iter()
            .filter(|s| !s.window && s.facing.abs() < 0.1)
            .min_by_key(|s| ((front - 6.0 - s.pos.x).abs() * 100.0) as i32)?;
        let inward = -seat.pos.y.signum();
        let eye = seat.pos + Vec3::new(0.05, 0.27 * inward, 1.24);
        Some((eye, 0.08 * inward))
    }

    fn new(model: VehicleModel) -> Self {
        let place = |name: &str| {
            let screen = model.screens.iter().find(|s| s.name == name)?;
            Some(model.rest(screen.node).translation.into())
        };
        Self {
            wheel: steering(&model),
            validator: place("validator"),
            farebox: place("farebox"),
            operator: model.eye,
            interior: model.interior,
        }
    }

    /// The same car running backward.
    fn turned(mut self, spec: &VehicleSpec) -> Self {
        let turn = |p: &mut Vec3| *p = Vec3::new(-spec.length - p.x, -p.y, p.z);
        let i = &mut self.interior;
        i.aisle.iter_mut().for_each(turn);
        i.aisle.reverse();
        for s in &mut i.seats {
            turn(&mut s.pos);
            s.facing += std::f32::consts::PI;
        }
        i.standing.iter_mut().for_each(|s| turn(&mut s.pos));
        i.securements.iter_mut().for_each(|s| turn(&mut s.pos));
        i.stowage.iter_mut().for_each(turn);
        i.farebox.iter_mut().for_each(turn);
        i.bays.iter_mut().for_each(|b| turn(&mut b.center));
        i.doors.iter_mut().for_each(|d| turn(&mut d.sill));
        // Doors keep the order of the specification.
        let nearest = |offset: f32, right: bool| -> Option<Doorway> {
            let far = |d: &&Doorway| (d.sill.x + offset).abs();
            i.doors
                .iter()
                .filter(|d| (d.sill.y < 0.0) == right)
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .copied()
        };
        let doors: Option<Vec<Doorway>> = spec
            .doors
            .iter()
            .map(|d| nearest(d.offset, d.right_side))
            .collect();
        if let Some(doors) = doors {
            i.doors = doors;
        }
        self.validator.iter_mut().for_each(turn);
        self.farebox.iter_mut().for_each(turn);
        turn(&mut self.operator);
        self
    }
}

/// The steering wheel, centered.
pub fn steering(model: &VehicleModel) -> Option<Wheel> {
    let c = model.controls.iter().find(|c| c.name == "steering")?;
    let at = model.rest(c.node);
    Some(Wheel {
        center: at.translation.into(),
        normal: at.transform_vector3(Vec3::Z),
        radius: c.half.x,
        turn: 0.0,
    })
}
