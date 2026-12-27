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

/// Lights with shadow maps, at most.
pub(crate) const SHADOWS: usize = 8;
/// Meters from the eye at which the shadows of a street lamp start and end
/// fading out.
const LAMP_SHADOWS: [f32; 2] = [34.0, 48.0];
/// `Light::pattern` of a street lamp that is also in the lamp map.
const LAMP: u32 = 4;

/// A light's shadow map, kept until the light's turn comes to draw another.
#[derive(Clone, Copy)]
pub(crate) struct Kept {
    light: usize,
    camera: Camera,
    /// Frames since drawn.
    age: u32,
}

pub(crate) struct SpotShadow {
    pub camera: Camera,
    /// Meters that the light reaches.
    pub range: f32,
    pub layer: usize,
}

#[derive(Default)]
pub(crate) struct LightSet {
    /// Lights of the grid, and then street lamps for wet pavement to mirror.
    pub lights: Vec<GpuLight>,
    pub in_grid: usize,
    /// First index and count per cell, fine level first.
    pub grid: Vec<[u32; 2]>,
    pub indices: Vec<u32>,
    /// Maps to draw in this frame.
    pub shadows: Vec<SpotShadow>,
    /// Position relative to the main camera, to the clip space of each layer.
    pub samples: [Mat4; SHADOWS],
}

impl LightSet {
    /// Lights in the fullest cell of the fine level.
    pub fn crowd(&self) -> u32 {
        let near = self.grid.iter().take(GRID * GRID);
        near.map(|c| c[1]).max().unwrap_or(0)
    }
}

/// Adds the `count` street lamps that shine brightest on wet pavement near the
/// eye.
pub(crate) fn add_glints(set: &mut LightSet, scene: &Scene, eye: DVec3, count: usize) {
    let mut found: Vec<(f32, GpuLight)> = scene
        .lights
        .iter()
        .flatten()
        .filter(|l| l.enabled)
        .filter_map(|light| {
            let fixed = light.fixed.as_ref()?;
            let p = (light.position - eye).as_vec3();
            let distance = p.length();
            let toward = fixed.road.unwrap_or(0.0);
            let gpu = GpuLight {
                position: p.to_array(),
                range: light.range,
                color: light.color.map(|c| c * light.intensity),
                radius: light.radius.max(0.15),
                direction: [toward.cos(), toward.sin(), 0.0],
                cos_outer: -2.0,
                cos_inner: -1.5,
                shadow: -1,
                floor: 0.0,
                pattern: LAMP,
            };
            (distance < 220.0).then_some((light.intensity / (distance + 15.0).powi(2), gpu))
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(count);
    set.lights.extend(found.into_iter().map(|f| f.1));
}

/// Draws shadow maps for lights new to `kept`, and for the `turns` oldest.
/// `max_shadows` counts lights that move, and street lamps.
pub(crate) fn gather(
    scene: &Scene,
    eye: DVec3,
    max_shadows: [usize; 2],
    turns: usize,
    kept: &mut [Option<Kept>; SHADOWS],
) -> LightSet {
    let reach = GRID as f32 * 0.5 * LEVELS[1];
    let mut found = Vec::new();
    for (index, light) in scene.lights.iter().enumerate() {
        let Some(light) = light else { continue };
        if !light.enabled || light.intensity <= 0.0 || light.fixed.is_some() {
            continue;
        }
        let (world, basis) = scene.light_world(light);
        let p = (world - eye).as_vec3();
        let distance = p.length();
        // Small lamps matter only up close, and crowd the coarse cells far away.
        let near = ((60.0 - distance / light.range) / 10.0).clamp(0.0, 1.0);
        if distance > reach + light.range || near == 0.0 {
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
            color: light.color.map(|c| c * light.intensity * near),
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
        let shadowed = light.shadows && !is_point && distance < light.range + 40.0;
        let camera = shadowed.then(|| {
            let camera = Camera {
                position: world,
                rotation: spot_rotation(direction),
                fov_y: (outer * 2.0).clamp(0.2, 2.8),
                near: 0.08,
                shift: [0.0; 2],
            };
            (index, camera)
        });
        let score = (distance - light.range * 0.5).max(1.0) / light.intensity.powf(0.25);
        found.push((score, gpu, camera));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.truncate(MAX_LIGHTS);

    let mut wanted: Vec<(usize, usize, Camera)> = found
        .iter()
        .enumerate()
        .filter_map(|(i, f)| f.2.map(|(light, camera)| (i, light, camera)))
        .collect();
    wanted.truncate(max_shadows[0]);
    for (index, gpu, camera) in street_lamps(scene, eye, max_shadows[1]) {
        wanted.push((found.len(), index, camera));
        found.push((0.0, gpu, None));
    }
    wanted.truncate(SHADOWS);
    for k in kept.iter_mut() {
        *k = k.filter(|k| wanted.iter().any(|w| w.1 == k.light));
        if let Some(k) = k {
            k.age += 1;
        }
    }
    let mut set = LightSet::default();
    let mut waiting = Vec::new();
    for (i, light, camera) in wanted {
        let old = kept
            .iter()
            .position(|k| k.is_some_and(|k| k.light == light));
        // Another light may have taken over the index.
        let near = |k: &Kept| k.camera.position.distance(camera.position) < 3.0;
        let Some(layer) = old.or_else(|| kept.iter().position(Option::is_none)) else {
            continue;
        };
        let last = old.and_then(|l| kept[l]).filter(near);
        let age = last.map_or(u32::MAX, |k| k.age);
        found[i].1.shadow = layer as i32;
        waiting.push((age, layer, light, camera, found[i].1.range));
        // Holds the layer.
        kept[layer].get_or_insert(Kept {
            light,
            camera,
            age: 0,
        });
    }
    waiting.sort_by_key(|w| std::cmp::Reverse(w.0));
    let fresh = waiting.iter().filter(|w| w.0 == u32::MAX).count();
    for (_, layer, light, camera, range) in waiting.into_iter().take(fresh.max(turns)) {
        kept[layer] = Some(Kept {
            light,
            camera,
            age: 0,
        });
        set.shadows.push(SpotShadow {
            camera,
            range,
            layer,
        });
    }
    for (sample, k) in set.samples.iter_mut().zip(kept) {
        if let Some(Kept { camera: c, .. }) = k {
            let offset = Mat4::from_translation((eye - c.position).as_vec3());
            *sample = c.projection(1.0) * c.view() * offset;
        }
    }
    set.lights = found.into_iter().map(|f| f.1).collect();
    set.in_grid = set.lights.len();
    build_grid(&mut set);
    set
}

/// The street lamps nearest to the eye, for their shadows.
fn street_lamps(scene: &Scene, eye: DVec3, count: usize) -> Vec<(usize, GpuLight, Camera)> {
    if count == 0 {
        return Vec::new();
    }
    let mut near: Vec<(f32, usize, GpuLight)> = scene
        .lights
        .iter()
        .enumerate()
        .filter_map(|(index, light)| {
            let light = light.as_ref().filter(|l| l.enabled)?;
            let toward = light.fixed.as_ref()?.road?;
            let p = (light.position - eye).as_vec3();
            let distance = p.length();
            let fade = (LAMP_SHADOWS[1] - distance) / (LAMP_SHADOWS[1] - LAMP_SHADOWS[0]);
            let gpu = GpuLight {
                position: p.to_array(),
                range: light.range,
                color: light.color.map(|c| c * light.intensity),
                radius: light.radius,
                direction: [toward.cos(), toward.sin(), 0.0],
                cos_outer: -2.0,
                cos_inner: -1.5,
                shadow: -1,
                floor: fade.min(1.0),
                pattern: LAMP,
            };
            (fade > 0.0).then_some((distance, index, gpu))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Fade as the next lamp comes as close, since that lamp takes over.
    let next = near.get(count).map_or(f32::MAX, |n| n.0);
    near.truncate(count);
    for (distance, _, gpu) in &mut near {
        gpu.floor *= ((next - *distance) / 5.0).min(1.0);
    }
    near.into_iter()
        .map(|(_, index, gpu)| {
            let camera = Camera {
                position: eye + Vec3::from(gpu.position).as_dvec3(),
                rotation: spot_rotation(Vec3::NEG_Z),
                fov_y: 2.45,
                near: 0.7,
                shift: [0.0; 2],
            };
            (index, gpu, camera)
        })
        .collect()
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
        let set = gather(&scene, at(0.0, 0.0), [0, 0], 0, &mut [None; SHADOWS]);
        assert_eq!(set.lights.len(), 1);
        let fine = |x: usize, y: usize| set.grid[y * GRID + x][1];
        // The light's cell is 20 / 8 = 2 past the center.
        assert_eq!((fine(26, 24), fine(24, 24), fine(29, 24)), (1, 0, 0));
        assert_eq!(set.grid[GRID * GRID + 24 * GRID + 24][1], 1);
    }

    #[test]
    fn shadow_maps_take_turns_and_keep_their_layers() {
        let mut scene = Scene::new();
        let ids: Vec<_> = (0..3)
            .map(|i| {
                let at = DVec3::new(i as f64 * 3.0, 0.0, 5.0);
                let lamp = Light::spot(at, Vec3::NEG_Z, [1.0; 3], 100.0, 10.0, 0.5, 0.8);
                scene.add_light(Light {
                    shadows: true,
                    ..lamp
                })
            })
            .collect();
        let mut kept = [None; SHADOWS];
        let mut frame = |scene: &Scene| {
            let set = gather(scene, DVec3::ZERO, [4, 0], 1, &mut kept);
            let mut layers: Vec<_> = set.shadows.iter().map(|s| s.layer).collect();
            layers.sort_unstable();
            layers
        };
        assert_eq!(frame(&scene), [0, 1, 2]);
        let mut turns = [frame(&scene), frame(&scene), frame(&scene)].concat();
        turns.sort_unstable();
        assert_eq!(turns, [0, 1, 2]);
        scene.light_mut(ids[1]).enabled = false;
        frame(&scene);
        scene.light_mut(ids[1]).enabled = true;
        assert_eq!(frame(&scene), [1]);
    }
}
