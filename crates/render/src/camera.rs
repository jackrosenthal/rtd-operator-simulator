use glam::{DVec3, Mat3, Mat4, Quat, Vec3, Vec4};

use crate::mesh::facing;

/// Perspective camera.  Depth is reversed with an infinite far plane.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub position: DVec3,
    /// Rotates camera axes (x forward, y left, z up) into the world.
    pub rotation: Quat,
    /// Vertical field of view in radians.
    pub fov_y: f32,
    pub near: f32,
    /// Offsets the image, in half-viewport units; see [`mirror_camera`].
    pub shift: [f32; 2],
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            rotation: Quat::IDENTITY,
            fov_y: 55f32.to_radians(),
            near: 0.05,
            shift: [0.0; 2],
        }
    }
}

impl Camera {
    pub fn look_at(position: DVec3, target: DVec3) -> Self {
        Self {
            position,
            rotation: facing((target - position).as_vec3(), Vec3::Z),
            ..Self::default()
        }
    }

    pub fn forward(&self) -> Vec3 {
        self.rotation * Vec3::X
    }

    /// World to view rotation; view space is x right, y up, z backward.
    pub(crate) fn view(&self) -> Mat4 {
        let r = Mat3::from_quat(self.rotation);
        Mat4::from_mat3(Mat3::from_cols(-r.y_axis, r.z_axis, -r.x_axis).transpose())
    }

    pub(crate) fn projection(&self, aspect: f32) -> Mat4 {
        let f = 1.0 / (self.fov_y * 0.5).tan();
        let x = f / aspect;
        Mat4::from_cols(
            Vec4::new(x, 0.0, 0.0, 0.0),
            Vec4::new(0.0, f, 0.0, 0.0),
            Vec4::new(-self.shift[0], -self.shift[1], 0.0, -1.0),
            Vec4::new(0.0, 0.0, self.near, 0.0),
        )
    }

    /// Side, top, bottom, and near planes of the view frustum, facing inward,
    /// relative to the camera position.
    pub(crate) fn planes(&self, aspect: f32) -> [Vec4; 5] {
        frustum_planes(self.projection(aspect) * self.view())
    }
}

pub(crate) fn frustum_planes(m: Mat4) -> [Vec4; 5] {
    let r = [m.row(0), m.row(1), m.row(2), m.row(3)];
    [
        r[3] + r[0],
        r[3] - r[0],
        r[3] + r[1],
        r[3] - r[1],
        r[3] - r[2],
    ]
    .map(|p| {
        let n = p.truncate().length();
        if n > 1e-9 {
            p / n
        } else {
            Vec4::new(0.0, 0.0, 0.0, 1.0)
        }
    })
}

/// Camera that sees what `eye` sees in a mirror.  The mirror is a rectangle
/// of `width` x `height` meters at `center`, facing along `rotation`'s x axis
/// with z up.  `curvature` of 0 is flat; a convex transit mirror is near 1,
/// and widens the view.  Returns the camera and the mirror's aspect ratio.
pub fn mirror_camera(
    eye: DVec3,
    center: DVec3,
    rotation: Quat,
    width: f32,
    height: f32,
    curvature: f32,
) -> (Camera, f32) {
    let to_eye = rotation.inverse() * (eye - center).as_vec3();
    let distance = to_eye.x.max(0.02) / (1.0 + 2.0 * curvature);
    // The eye reflected through the mirror plane looks out along the mirror's
    // normal; the rectangle's edges bound the frustum.
    let side = to_eye.y / (1.0 + 2.0 * curvature);
    let up = to_eye.z / (1.0 + 2.0 * curvature);
    let position = center + (rotation * Vec3::new(-distance, side, up)).as_dvec3();
    let camera = Camera {
        position,
        rotation,
        fov_y: 2.0 * (height * 0.5 / distance).atan(),
        near: distance,
        shift: [-side / (width * 0.5), up / (height * 0.5)],
    };
    (camera, width / height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ndc(c: &Camera, aspect: f32, world: DVec3) -> Vec3 {
        (c.projection(aspect) * c.view()).project_point3((world - c.position).as_vec3())
    }

    #[test]
    fn mirror_rectangle_fills_the_view() {
        let rot = Quat::from_rotation_z(0.4);
        let center = DVec3::new(100.0, 5.0, 2.0);
        let eye = center + (rot * Vec3::new(0.8, 0.5, 0.2)).as_dvec3();
        let (c, aspect) = mirror_camera(eye, center, rot, 0.25, 0.4, 0.0);
        for (y, z) in [(-1.0f32, -1.0f32), (1.0, 1.0)] {
            let corner = center + (rot * Vec3::new(0.0, y * 0.125, z * 0.2)).as_dvec3();
            let p = ndc(&c, aspect, corner);
            assert!((p.x + y).abs() < 1e-3 && (p.y - z).abs() < 1e-3, "{p}");
        }
    }

    #[test]
    fn mirror_reflects_the_line_of_sight() {
        // A ray from the eye that bounces off the mirror's center must reach
        // the view's center of the rectangle.
        let rot = Quat::IDENTITY;
        let eye = DVec3::new(1.0, 0.6, 0.0);
        let (c, aspect) = mirror_camera(eye, DVec3::ZERO, rot, 0.4, 0.4, 0.0);
        let hit = DVec3::new(10.0, -6.0, 0.0);
        let p = ndc(&c, aspect, hit);
        assert!(p.x.abs() < 1e-3 && p.y.abs() < 1e-3, "{p}");
    }
}
