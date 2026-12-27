//! Shadow map placement.

use glam::{DVec3, Mat4, Vec3, Vec4};

use crate::camera::Camera;
use crate::draws::{CullView, FLAG_SHADOW};
use crate::material::Bucket;

pub(crate) const CASTERS: [Bucket; 4] =
    [Bucket::Opaque, Bucket::Cutout, Bucket::Shade, Bucket::Wire];

/// Factor by which the maps grow in each step.
const STEP: f32 = 1.2;

pub(crate) struct Cascade {
    /// Camera-relative position to clip space.
    pub render: Mat4,
    /// Camera-relative position to UV and depth.
    pub sample: Mat4,
    pub texel: f32,
    pub depth: f32,
    /// Where the camera was.
    pub eye: DVec3,
    pub planes: Vec<Vec4>,
    /// Meters from the middle to each side.
    pub radius: f32,
}

/// UV from clip space, with v down.
fn to_uv() -> Mat4 {
    Mat4::from_translation(Vec3::new(0.5, 0.5, 0.0)) * Mat4::from_scale(Vec3::new(0.5, -0.5, 1.0))
}

/// Box seen along `-toward`, `radius` meters to each side, whose texels stay
/// fixed in the world as the camera moves.  Depth runs from 1 at `above`
/// meters toward the light, to 0 at `below` meters past the center.
pub(crate) fn ortho(
    eye: DVec3,
    center: DVec3,
    toward: Vec3,
    radius: f32,
    (above, below): (f32, f32),
    resolution: u32,
) -> Cascade {
    let z = toward.as_dvec3();
    let up = if z.z.abs() > 0.99 { DVec3::Y } else { DVec3::Z };
    let x = up.cross(z).normalize();
    let y = z.cross(x);
    let texel = 2.0 * radius as f64 / resolution as f64;
    // Snap across the light in texels, and along the light in whole meters.
    let snap = |axis: DVec3, step: f64| (center.dot(axis) / step).floor() * step - eye.dot(axis);
    let (cx, cy, cz) = (
        snap(x, texel) as f32,
        snap(y, texel) as f32,
        snap(z, 16.0) as f32,
    );
    let (x, y, z) = (x.as_vec3(), y.as_vec3(), toward);
    let range = above + below;
    let render = Mat4::from_cols(
        Vec4::new(x.x / radius, y.x / radius, z.x / range, 0.0),
        Vec4::new(x.y / radius, y.y / radius, z.y / range, 0.0),
        Vec4::new(x.z / radius, y.z / radius, z.z / range, 0.0),
        Vec4::new(-cx / radius, -cy / radius, (below - cz) / range, 1.0),
    );
    let planes = vec![
        x.extend(radius - cx),
        (-x).extend(radius + cx),
        y.extend(radius - cy),
        (-y).extend(radius + cy),
        z.extend(below - cz),
    ];
    Cascade {
        render,
        sample: to_uv() * render,
        texel: texel as f32,
        depth: range,
        eye,
        planes,
        radius,
    }
}

/// Steps by which the sun's shadow maps grow for a camera `aloft` meters over
/// the ground, after `kept` steps in the last frame.  Texels only stay fixed in
/// the world while the size of a map stays.
pub(crate) fn growth(kept: i32, aloft: f32) -> i32 {
    let wanted = (1.0 + (aloft - 10.0).max(0.0) / 40.0).min(4.0).log(STEP);
    // Hovering near a limit must not switch back and forth.
    if (wanted - kept as f32).abs() > 0.7 {
        wanted.round() as i32
    } else {
        kept
    }
}

/// The sun's shadow maps, from narrow to wide.  They reach `distance` meters,
/// and farther after steps of [`growth`].
pub(crate) fn cascades(
    camera: &Camera,
    (aloft, steps): (f32, i32),
    toward: Vec3,
    distance: f32,
    resolution: u32,
) -> Vec<Cascade> {
    let ahead = camera.forward().with_z(0.0).normalize_or_zero();
    let more = STEP.powi(steps);
    let first = 9.0 + 16.0 * (more - 1.0);
    let ratio = (distance * more / first).powf(1.0 / 3.0);
    let lift = (aloft - 10.0).max(0.0);
    (0..4)
        .map(|i| {
            let radius = first * ratio.powi(i) * 0.62;
            // The narrow maps serve the roofs beside the camera, and the wide
            // ones the ground far below.
            let down = Vec3::Z * lift * (i as f32 / 2.0).min(1.0);
            let center = camera.position + (ahead * radius * 0.62 - down).as_dvec3();
            ortho(
                camera.position,
                center,
                toward,
                radius,
                (radius + 700.0, radius + 200.0),
                resolution,
            )
        })
        .collect()
}

/// Depth from above around the camera, for rain, snow, and the shade below
/// roofs.  Grows like [`cascades`], and reaches the ground below the camera.
pub(crate) fn precipitation(
    camera: &Camera,
    (aloft, steps): (f32, i32),
    resolution: u32,
) -> Cascade {
    let center = camera.position.with_z(camera.position.z.floor());
    ortho(
        camera.position,
        center,
        Vec3::Z,
        48.0 * STEP.powi(steps),
        // Slopes and bridges leave the ground beside the camera deeper.
        (60.0, 40.0 + 1.5 * aloft),
        resolution,
    )
}

impl Cascade {
    /// The same map for positions relative to a camera that has moved to `eye`.
    pub fn seen_from(&self, eye: DVec3) -> Self {
        let shift = (eye - self.eye).as_vec3();
        let moved = Mat4::from_translation(shift);
        let plane = |p: &Vec4| p.truncate().extend(p.w + p.truncate().dot(shift));
        Self {
            render: self.render * moved,
            sample: self.sample * moved,
            planes: self.planes.iter().map(plane).collect(),
            eye,
            ..*self
        }
    }

    pub fn cull(&self, camera: &Camera, min_size: f32, lod_scale: f32) -> CullView {
        let mut v = CullView::new(
            camera.position,
            &self.planes,
            &CASTERS,
            camera.position,
            lod_scale,
        );
        v.flags |= FLAG_SHADOW;
        v.min_size = min_size;
        // Detail finer than the map's texels would go to waste.
        v.size_cap = 1.0 / self.radius;
        v.min_radius = self.texel * 1.5;
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texels_stay_fixed_in_the_world() {
        let toward = Vec3::new(0.3, -0.5, 0.8).normalize();
        let world = DVec3::new(20_010.0, -5_003.0, 1_600.0);
        let texel_of = |x: f64| {
            let camera = Camera {
                position: DVec3::new(x, -5_000.0, 1_601.0),
                ..Default::default()
            };
            let c = &cascades(&camera, (0.0, 0), toward, 300.0, 2048)[2];
            let p = c.sample.project_point3((world - camera.position).as_vec3());
            (p.truncate() * 2048.0).fract()
        };
        let (a, b) = (texel_of(20_000.0), texel_of(20_003.7));
        let d = (a - b).abs();
        assert!(
            d.x.min(1.0 - d.x) < 0.02 && d.y.min(1.0 - d.y) < 0.02,
            "{d}"
        );
    }

    #[test]
    fn hovering_changes_the_maps_at_most_once() {
        let mut steps = 0;
        for height in (0..150).chain((0..150).rev()) {
            let height = height as f32;
            let up = growth(growth(steps, height), height + 1.0);
            assert_eq!(growth(up, height), up);
            steps = up;
        }
        assert_eq!(growth(steps, 0.0), 0);
    }

    #[test]
    fn depth_grows_toward_the_light() {
        let camera = Camera::default();
        let toward = Vec3::new(0.6, 0.0, 0.8);
        let c = &cascades(&camera, (0.0, 0), toward, 300.0, 1024)[0];
        let near = c.sample.project_point3(toward * 5.0);
        let far = c.sample.project_point3(-toward * 5.0);
        assert!(near.z > far.z && near.z < 1.0 && far.z > 0.0);
        assert!((near - far).truncate().length() < 1e-4);
    }
}
