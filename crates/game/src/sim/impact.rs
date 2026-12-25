//! Contacts between the player's bus, other vehicles, and fixed things.

use glam::DVec2;
use rtd_physics::Bus;
use rtd_physics::collision::{Body, Collider, Contact, Obstacles, Other};
use rtd_traffic::{Shape, VehicleId};

/// What an impact did to another vehicle.
#[derive(Clone, Copy, Debug)]
pub struct Blow {
    pub vehicle: VehicleId,
    /// Speed in m/s which the vehicle lost.
    pub lost: f64,
    /// Speed in m/s at which both met.
    pub closing: f64,
}

/// A vehicle which the bus met.
#[derive(Clone, Copy, Debug)]
pub struct Contacted {
    pub vehicle: VehicleId,
    /// From the player to the other vehicle.
    pub toward: DVec2,
    /// Before the impact.
    pub velocity: DVec2,
}

/// Pushes the bus out of other vehicles and fixed things, and slows the
/// vehicles which the bus meets.  Returns the hardest contact, and the vehicle
/// unless something fixed was hit.
///
/// The bus never speeds up another vehicle, since traffic keeps to the streets.
pub fn resolve(
    bus: &mut Bus,
    collider: &mut Collider,
    still: &Obstacles,
    shapes: &mut [Shape],
    bodies: &mut Vec<Body>,
    blows: &mut Vec<Blow>,
) -> Option<(Contact, Option<Contacted>)> {
    bodies.clear();
    bus.collision_bodies(0, bodies);
    let own = bodies.len();
    bodies.extend(shapes.iter().map(|s| {
        let r = &s.rect;
        let mut b = Body::new(
            1 + s.vehicle.0,
            r.center,
            r.axis.to_angle(),
            r.half * 2.0,
            s.z,
            s.mass,
        );
        b.velocity = s.velocity;
        b
    }));
    let contacts = collider.step(bodies, still);
    bus.apply_collision(&bodies[..own]);
    let mut hardest: Option<(Contact, Option<Contacted>)> = None;
    for c in contacts {
        let (k, outward) = match c.other {
            Other::Body(b) if c.body < own && b >= own => (Some(b - own), -1.0),
            Other::Body(b) if c.body >= own && b < own => (Some(c.body - own), 1.0),
            Other::Obstacle(_) if c.body < own => (None, -1.0),
            _ => continue,
        };
        let met = k.map(|k| {
            let shape = &mut shapes[k];
            let velocity = shape.velocity;
            let (before, way) = (velocity.length(), velocity.normalize_or_zero());
            let after = bodies[own + k].velocity.dot(way).clamp(0.0, before);
            shape.velocity = way * after;
            blows.push(Blow {
                vehicle: shape.vehicle,
                lost: before - after,
                closing: c.closing_speed,
            });
            Contacted {
                vehicle: shape.vehicle,
                toward: c.normal * outward,
                velocity,
            }
        });
        if hardest.is_none_or(|(h, _)| c.closing_speed > h.closing_speed) {
            hardest = Some((*c, met));
        }
    }
    hardest
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use rtd_core::assets::vehicle_specs;
    use rtd_core::vehicle::{Controls, Gear};
    use rtd_physics::{DT, Plane};

    use super::*;

    /// A pickup of 2.5 t meets a bus head on at 15 m/s.  Returns how far the bus
    /// moved in four seconds.
    fn moved(speed: f64, brake: f32) -> f64 {
        let specs = vehicle_specs().expect("vehicle specs parse");
        let spec = specs.iter().find(|s| s.id == "gillig-lf40-6500").unwrap();
        let ground = Plane::default();
        let mut bus = Bus::new(spec);
        bus.place(DVec3::ZERO, 0.0, speed, Gear::Drive, &ground);
        let mut controls = Controls {
            gear: Gear::Drive,
            brake,
            ..Controls::default()
        };
        // The brake chambers fill first.
        for _ in 0..(1.0 / DT) as usize {
            bus.step(&controls, &ground);
        }
        controls.brake = 0.7;
        let start = bus.state().position;
        let mut bodies = Vec::new();
        bus.collision_bodies(0, &mut bodies);
        let front = bodies[0].center.x + bodies[0].half.x;
        let mut shapes = [Shape {
            vehicle: VehicleId(1),
            rect: rtd_traffic::Rect {
                center: DVec2::new(front + 2.8, 0.4),
                axis: DVec2::NEG_X,
                half: DVec2::new(2.8, 1.0),
            },
            z: (0.2, 1.9),
            velocity: DVec2::NEG_X * 15.0,
            mass: 2500.0,
        }];
        let (mut collider, mut blows) = (Collider::new(), Vec::new());
        for _ in 0..(4.0 / DT) as usize {
            bus.step(&controls, &ground);
            for s in &mut shapes {
                s.rect.center += s.velocity * DT;
            }
            let still = Obstacles::default();
            resolve(
                &mut bus,
                &mut collider,
                &still,
                &mut shapes,
                &mut bodies,
                &mut blows,
            );
        }
        let lost: f64 = blows.iter().map(|b| b.lost).sum();
        assert!(lost > 14.0, "the pickup lost {lost} m/s");
        (bus.state().position - start).length()
    }

    #[test]
    fn a_pickup_hardly_moves_a_bus() {
        let braked = moved(0.0, 0.7);
        assert!(braked < 1.5, "{braked} m with the brake on");
        let rolling = moved(5.0, 0.0);
        assert!(rolling < 4.0, "{rolling} m while rolling");
    }
}
