use glam::DVec3;

/// One train route's track, measured in meters along the rails.
pub trait Track {
    /// `distance` may lie slightly past either end; extrapolate straight.
    fn sample(&self, distance: f64) -> TrackSample;
}

#[derive(Clone, Copy, Debug)]
pub struct TrackSample {
    /// Centerline at top of rail.
    pub position: DVec3,
    /// Unit vector toward increasing distance; the vertical component is the
    /// grade.
    pub tangent: DVec3,
    /// 1/m, positive in a left curve.
    pub curvature: f64,
    /// Radians, positive when the right rail is higher.
    pub cant: f64,
    /// Wheel-rail adhesion coefficient: about 0.30 dry, 0.18 wet, and 0.10
    /// with snow or crushed leaves.
    pub adhesion: f64,
    pub overhead: Overhead,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overhead {
    #[default]
    Live,
    /// A section insulator, phase break, or unwired track.
    Dead,
}

/// Track with a constant curve and grade from the origin toward positive x,
/// for tests and tools.
#[derive(Clone, Copy, Debug)]
pub struct ConstantTrack {
    pub curvature: f64,
    /// Rise per meter along the track.
    pub grade: f64,
    pub cant: f64,
    pub adhesion: f64,
    /// Unpowered extent along the track.
    pub dead: Option<(f64, f64)>,
}

impl Default for ConstantTrack {
    fn default() -> Self {
        Self {
            curvature: 0.0,
            grade: 0.0,
            cant: 0.0,
            adhesion: 0.30,
            dead: None,
        }
    }
}

impl Track for ConstantTrack {
    fn sample(&self, distance: f64) -> TrackSample {
        let angle = distance * self.curvature;
        let (x, y) = if self.curvature == 0.0 {
            (distance, 0.0)
        } else {
            (
                angle.sin() / self.curvature,
                (1.0 - angle.cos()) / self.curvature,
            )
        };
        let live = self
            .dead
            .is_none_or(|(start, end)| !(start..end).contains(&distance));
        TrackSample {
            position: DVec3::new(x, y, distance * self.grade),
            tangent: DVec3::new(angle.cos(), angle.sin(), self.grade).normalize(),
            curvature: self.curvature,
            cant: self.cant,
            adhesion: self.adhesion,
            overhead: if live { Overhead::Live } else { Overhead::Dead },
        }
    }
}
