//! Switches of the stand-in cab, which the player can click.

use glam::Vec3;
use rtd_core::vehicle::VehicleSpec;

use crate::input::Command;
use crate::sim::cab::doors;
use crate::sim::is_rail;

pub struct Switch {
    pub command: Command,
    /// Body coordinates.
    pub at: Vec3,
    pub color: u32,
}

/// Rows of switches around the operator at `eye`.
pub fn switches(spec: &VehicleSpec, eye: Vec3) -> Vec<Switch> {
    use Command::*;
    let left = [
        (FrontDoor, 0xd8b13a),
        (RearDoor, 0xc7c9cc),
        (ParkingBrake, 0xd9c22e),
    ];
    let right = [
        (Engine, 0x4f9a58),
        (Headlights, 0xc7c9cc),
        (InteriorLights, 0xc7c9cc),
        (Wipers, 0xc7c9cc),
        (Hazards, 0xc23b30),
        (Kneel, 0x3f78b8),
        (Ramp, 0x3f78b8),
    ];
    let gears = [
        (GearReverse, 0x9a9da1),
        (GearNeutral, 0x9a9da1),
        (GearDrive, 0x9a9da1),
    ];
    let row = |list: &[(Command, u32)], x: f32, y: f32, z: f32| {
        list.iter()
            .enumerate()
            .map(|(i, &(command, color))| Switch {
                command,
                at: Vec3::new(x, eye.y + y - i as f32 * 0.075, eye.z + z),
                color,
            })
            .collect::<Vec<_>>()
    };
    let rail = is_rail(spec.class);
    let mut out = row(&left, -0.73, 0.41, -0.57);
    out.extend(row(&right, -0.63, -0.45, -0.56));
    if !rail {
        out.extend(row(&gears, -0.7, -0.47, -0.66));
    }
    out.retain(|s| !(rail && matches!(s.command, Kneel | Ramp | RearDoor | Engine)));
    if doors(spec, false).next().is_none() {
        out.retain(|s| s.command != RearDoor);
    }
    out.push(Switch {
        command: Terminal,
        at: Vec3::new(-0.6, eye.y - 0.78, eye.z - 0.4),
        color: 0x2f6f9f,
    });
    out
}
