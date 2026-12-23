use crate::camera::Camera;

/// Slot for a secondary view, shown by `Shading::Mirror` or as a camera
/// monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId(pub u32);

pub const MAX_VIEWS: usize = 6;

/// Scene rendered to a texture before the main view.
#[derive(Clone, Copy, Debug)]
pub struct SecondaryView {
    pub id: ViewId,
    pub camera: Camera,
    /// Width over height of the surface that shows the view.
    pub aspect: f32,
    /// Farthest distance drawn, in meters.
    pub distance: f32,
}
