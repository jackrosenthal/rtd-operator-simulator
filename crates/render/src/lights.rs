//! Chooses the lights of a frame, and sorts them into a world-aligned grid
//! that every view shares.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Quat, Vec3};

use crate::camera::Camera;
use crate::light::LightKind;
use crate::mesh::facing;
use crate::scene::Scene;

const MAX_LIGHTS: usize = 2048;
/// Matches `lighting.wgsl`.
const GRID: usize = 48;
const GRID_CELL: f32 = 8.0;
const LEVELS: [f32; 2] = [GRID_CELL, GRID_CELL * 4.0];
const MAX_PER_CELL: usize = 48;

/// Mirrors `Light` in `lighting.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuLight {
    pub position: [f32; 3],
    pub range: f32,
    pub color: [f32; 3],
    pub radius: f32,
    pub direction: [f32; 3],
    pub cos_outer: f32,
    pub cos_inner: f32,
    pub shadow: i32,
    pub floor: f32,
    pub pattern: u32,
}

pub(crate) struct SpotShadow {
    pub camera: Camera,
    /// Relative to the main camera, to clip space.
    pub sample: Mat4,
}

#[derive(Default)]
pub(crate) struct LightSet {
    pub lights: Vec<GpuLight>,
    /// First index and count per cell, fine level first.
    pub grid: Vec<[u32; 2]>,
    pub indices: Vec<u32>,
    pub shadows: Vec<SpotShadow>,
}

pub(crate) fn gather(scene: &Scene, eye: DVec3, max_shadows: usize) -> LightSet {
    let reach = GRID as f32 * 0.5 * LEVELS[1];
    let mut found: Vec<(f32, GpuLight, Option<Camera>)> = Vec::new();
    for light in scene.lights.iter().flatten() {
        if !light.enabled || light.intensity <= 0.0 {
            continue;
        }
        let (world, basis) = scene.light_world(light);
        let p = (world - eye).as_vec3();
        let distance = p.length();
        if distance > reach + light.range {
            continue;
        }
        let (direction, inner, outer) = match light.kind {
            LightKind::Point => (Vec3::ZERO, 1.0, 0.0),
            LightKind::Spot {
                direction,
                inner,
                outer,
            } => {
                let d = basis.map_or(direction, |m| m * direction);
                (d.normalize_or(Vec3::NEG_Z), inner, outer)
            }
        };
        let is_point = matches!(light.kind, LightKind::Point);
        let gpu = GpuLight {
            position: p.to_array(),
            range: light.range,
            color: light.color.map(|c| c * light.intensity),
            radius: light.radius,
            direction: direction.to_array(),
            // A point light passes every direction.
            cos_outer: if is_point { -2.0 } else { outer.cos() },
            cos_inner: if is_point {
                -1.5
            } else {
                inner.min(outer - 0.01).cos()
            },
            shadow: -1,
            floor: light.floor,
            pattern: light.pattern as u32,
        };
        let camera =
            (light.shadows && !is_point && distance < light.range + 40.0).then(|| Camera {
                position: world,
                rotation: spot_rotation(direction),
                fov_y: (outer * 2.0).clamp(0.2, 2.8),
                near: 0.08,
                shift: [0.0; 2],
            });
        let score = (distance - light.range * 0.5).max(1.0) / light.intensity.powf(0.25);
        found.push((score, gpu, camera));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.truncate(MAX_LIGHTS);

    let mut set = LightSet::default();
    for (_, mut light, camera) in found {
        if let Some(c) = camera.filter(|_| set.shadows.len() < max_shadows) {
            light.shadow = set.shadows.len() as i32;
            let offset = Mat4::from_translation((eye - c.position).as_vec3());
            set.shadows.push(SpotShadow {
                camera: c,
                sample: c.projection(1.0) * c.view() * offset,
            });
        }
        set.lights.push(light);
    }
    build_grid(&mut set);
    set
}

fn spot_rotation(direction: Vec3) -> Quat {
    let up = if direction.z.abs() > 0.95 {
        Vec3::Y
    } else {
        Vec3::Z
    };
    facing(direction, up)
}

fn build_grid(set: &mut LightSet) {
    let mut cells: Vec<Vec<u32>> = vec![Vec::new(); GRID * GRID * LEVELS.len()];
    for (i, l) in set.lights.iter().enumerate() {
        for (level, size) in LEVELS.iter().enumerate() {
            let cell = |v: f32| v / size + GRID as f32 * 0.5;
            let clamp = |v: f32| v.floor().clamp(0.0, GRID as f32) as usize;
            let (x, y) = (l.position[0], l.position[1]);
            let (x0, x1) = (clamp(cell(x - l.range)), clamp(cell(x + l.range) + 1.0));
            let (y0, y1) = (clamp(cell(y - l.range)), clamp(cell(y + l.range) + 1.0));
            for cy in y0..y1 {
                for cx in x0..x1 {
                    // Nearest point of the cell to the light.
                    let near = |c: usize, v: f32| {
                        let lo = (c as f32 - GRID as f32 * 0.5) * size;
                        v.clamp(lo, lo + size) - v
                    };
                    let (dx, dy) = (near(cx, x), near(cy, y));
                    if dx * dx + dy * dy < l.range * l.range {
                        let list = &mut cells[level * GRID * GRID + cy * GRID + cx];
                        if list.len() < MAX_PER_CELL {
                            list.push(i as u32);
                        }
                    }
                }
            }
        }
    }
    for c in cells {
        set.grid.push([set.indices.len() as u32, c.len() as u32]);
        set.indices.extend(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::light::Light;

    #[test]
    fn cells_list_the_lights_that_reach_them() {
        let mut scene = Scene::new();
        let at = |x: f64, y: f64| DVec3::new(5000.0 + x, y, 5.0);
        scene.add_light(Light::point(at(20.0, 0.0), [1.0; 3], 100.0, 10.0));
        scene.add_light(Light::point(at(3000.0, 0.0), [1.0; 3], 100.0, 10.0));
        let set = gather(&scene, at(0.0, 0.0), 0);
        assert_eq!(set.lights.len(), 1);
        let fine = |x: usize, y: usize| set.grid[y * GRID + x][1];
        // The light's cell is 20 / 8 = 2 past the center.
        assert_eq!((fine(26, 24), fine(24, 24), fine(29, 24)), (1, 0, 0));
        assert_eq!(set.grid[GRID * GRID + 24 * GRID + 24][1], 1);
    }
}
