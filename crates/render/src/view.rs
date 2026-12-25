use glam::{DVec3, Quat, Vec2, Vec3};

use crate::camera::{Camera, mirror_camera};

/// Slot for a secondary view, shown by `Shading::Mirror` or as a camera
/// monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId(pub u32);

pub const MAX_VIEWS: usize = 6;

/// Scene rendered to a texture before the main view.
///
/// Views take turns, as `Settings::mirrors_per_frame` allows.
#[derive(Clone, Copy, Debug)]
pub struct SecondaryView {
    pub id: ViewId,
    pub camera: Camera,
    /// Width over height of the surface that shows the view.
    pub aspect: f32,
    /// Farthest distance drawn, in meters.
    pub distance: f32,
    /// Corners of the surface that shows the view.  Without a corner in the
    /// picture's reach, the view is not rendered.
    pub corners: [DVec3; 4],
}

impl SecondaryView {
    /// What `eye` sees in a mirror, as [`mirror_camera`] describes the mirror.
    pub fn mirror(
        id: ViewId,
        eye: DVec3,
        (center, rotation): (DVec3, Quat),
        size: Vec2,
        curvature: f32,
        distance: f32,
    ) -> Self {
        let (camera, aspect) = mirror_camera(eye, center, rotation, size.x, size.y, curvature);
        let corner = |(y, z)| {
            let at = Vec3::new(0.0, y * size.x, z * size.y);
            center + (rotation * at).as_dvec3()
        };
        Self {
            id,
            camera,
            aspect,
            distance,
            corners: [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(corner),
        }
    }
}
