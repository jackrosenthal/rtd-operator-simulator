//! Doors which people push open.

use std::f32::consts::FRAC_PI_2;

use glam::{DVec3, Quat};
use rtd_procgen::props::Door;
use rtd_render::{InstanceId, Scene};

/// People this close open the door, in meters.
const NEAR: f64 = 1.5;
/// Share of the swing per second.
const SWING: f32 = 1.4;

struct Leaf {
    id: InstanceId,
    door: Door,
    shut: Quat,
    /// 0 to 1.
    open: f32,
}

pub struct Doors(Vec<Leaf>);

impl Doors {
    pub fn new(doors: &[Door], instances: &[InstanceId], scene: &Scene) -> Self {
        let leaf = |d: &Door| Leaf {
            id: instances[d.leaf],
            door: *d,
            shut: scene.instance(instances[d.leaf]).transform.rotation,
            open: 0.0,
        };
        Self(doors.iter().map(leaf).collect())
    }

    pub fn update(&mut self, scene: &mut Scene, people: &[DVec3], dt: f32) {
        for l in &mut self.0 {
            let passes = people.iter().any(|p| p.distance(l.door.sill) < NEAR);
            let goal = if passes { 1.0 } else { 0.0 };
            let open = l.open + (goal - l.open).clamp(-SWING * dt, SWING * dt);
            if open != l.open {
                l.open = open;
                let swing = Quat::from_rotation_z(l.door.turn * FRAC_PI_2 * 0.95 * open);
                let mut t = scene.instance(l.id).transform;
                t.rotation = l.shut * swing;
                scene.set_transform(l.id, t);
            }
        }
    }
}
