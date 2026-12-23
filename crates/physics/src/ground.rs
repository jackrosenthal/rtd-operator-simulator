use glam::DVec3;
use rtd_core::world::Surface;

/// The drivable world as a height field.
pub trait Ground {
    /// Samples the surface at `(x, y)` nearest to the elevation `near_z`, so a
    /// vehicle below a bridge stays below.  Curbs are steps in `height`; the
    /// `normal` describes the surface away from the step.
    fn sample(&self, x: f64, y: f64, near_z: f64) -> GroundSample;
}

#[derive(Clone, Copy, Debug)]
pub struct GroundSample {
    pub height: f64,
    pub normal: DVec3,
    /// Peak tire friction coefficient; see [`road_friction`].
    pub friction: f32,
    pub surface: Surface,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoadCondition {
    #[default]
    Dry,
    Wet,
    /// Loose or lightly packed.
    Snow,
    Ice,
}

/// Peak friction coefficient of a truck tire.
pub fn road_friction(surface: Surface, condition: RoadCondition) -> f32 {
    let dry = match surface {
        Surface::Concrete => 0.82,
        Surface::Asphalt => 0.80,
        Surface::Pavers => 0.70,
        Surface::Gravel => 0.55,
        Surface::Dirt => 0.50,
    };
    match condition {
        RoadCondition::Dry => dry,
        RoadCondition::Wet => dry * 0.70,
        RoadCondition::Snow => dry.min(0.26),
        RoadCondition::Ice => dry.min(0.10),
    }
}

/// Rolling resistance as a fraction of the wheel load.
pub(crate) fn rolling_resistance(surface: Surface) -> f64 {
    match surface {
        Surface::Asphalt | Surface::Concrete => 0.0075,
        Surface::Pavers => 0.010,
        Surface::Gravel => 0.020,
        Surface::Dirt => 0.035,
    }
}

/// Fine surface unevenness, which the height field cannot resolve.
pub(crate) fn roughness(x: f64, y: f64, surface: Surface) -> f64 {
    let amplitude = match surface {
        Surface::Concrete => 0.0020,
        Surface::Asphalt => 0.0025,
        Surface::Pavers => 0.0040,
        Surface::Gravel => 0.0080,
        Surface::Dirt => 0.0120,
    };
    amplitude * (value_noise(x / 0.9, y / 0.9) + 2.0 * value_noise(x / 5.0, y / 5.0))
}

/// Smooth noise from -1 to 1 on a unit lattice.
fn value_noise(x: f64, y: f64) -> f64 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let corner = |dx: i64, dy: i64| {
        let mut h = (ix as i64 + dx).wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as i64)
            ^ (iy as i64 + dy).wrapping_mul(0xC2B2_AE3D_27D4_EB4F_u64 as i64);
        h = (h ^ ((h as u64) >> 29) as i64).wrapping_mul(0xBF58_476D_1CE4_E5B9_u64 as i64);
        ((h as u64) >> 40) as f64 / (1u64 << 23) as f64 - 1.0
    };
    let near = crate::lerp(corner(0, 0), corner(1, 0), sx);
    let far = crate::lerp(corner(0, 1), corner(1, 1), sx);
    crate::lerp(near, far, sy)
}

/// An infinite plane, for tests and tools.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    /// Rise per meter toward positive x.
    pub grade: f64,
    /// Rise per meter toward positive y.
    pub cross: f64,
    pub surface: Surface,
    pub condition: RoadCondition,
}

impl Default for Plane {
    fn default() -> Self {
        Self {
            grade: 0.0,
            cross: 0.0,
            surface: Surface::Asphalt,
            condition: RoadCondition::Dry,
        }
    }
}

impl Ground for Plane {
    fn sample(&self, x: f64, y: f64, _near_z: f64) -> GroundSample {
        GroundSample {
            height: self.grade * x + self.cross * y,
            normal: DVec3::new(-self.grade, -self.cross, 1.0).normalize(),
            friction: road_friction(self.surface, self.condition),
            surface: self.surface,
        }
    }
}
