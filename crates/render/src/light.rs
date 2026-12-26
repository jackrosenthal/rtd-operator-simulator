use glam::{DVec3, Vec3};

use crate::scene::ModelId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LightId(pub(crate) u32);

#[derive(Clone, Copy, Debug)]
pub enum LightKind {
    Point,
    /// Half angles in radians; light fades from `inner` to `outer`.
    Spot {
        direction: Vec3,
        inner: f32,
        outer: f32,
    },
}

/// How the light spreads, and what stops the light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Pattern {
    /// As `LightKind` says.
    #[default]
    Spread,
    /// As `LightKind` says, but inside a vehicle: without a shadow map,
    /// surfaces get the share in `MeshData::indoor`.
    Indoor,
    /// Headlamp of a spot aimed level.  The pattern replaces the cone.
    LowBeam,
    HighBeam,
    /// Daylight, on all sides of what stands below a wide deck.  `intensity` is
    /// the share of the light which falls on open ground.
    Daylight = 5,
}

#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub kind: LightKind,
    /// World position, or the position in the node's space when attached.
    pub position: DVec3,
    pub attached: Option<(ModelId, usize)>,
    /// Linear color, normalized to peak at 1.
    pub color: [f32; 3],
    /// Candela at the center of the beam.  A street light is about 4000, a
    /// low beam 20000, a brake lamp 80, and a dome light 100.
    pub intensity: f32,
    /// Meters at which the light fades to 0.
    pub range: f32,
    /// Emitter radius in meters; widens highlights.
    pub radius: f32,
    /// Requests a shadow map.  The renderer shadows the few lights that
    /// matter most.
    pub shadows: bool,
    /// Meters along a spot's direction at which something solid stops the
    /// light, e.g., a bus floor below a ceiling lamp; 0 for no limit.  See
    /// `in_hall` for a point.
    pub floor: f32,
    pub enabled: bool,
    pub pattern: Pattern,
    /// Set for lamps that never move or change.  Such lamps cost next to
    /// nothing, light what stands on the ground around, and give no sharp
    /// highlights.
    pub fixed: Option<Fixed>,
}

/// Where the light of a lamp outdoors falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fixed {
    /// Meters from the ground up to the lamp.
    pub mount: f32,
    /// Street lamps spread light along the road: the angle from the pole
    /// toward the road, in radians counterclockwise from east.  Replaces the
    /// cone, and `intensity` becomes the candela straight down.
    pub road: Option<f32>,
    /// Quarter meters to the nearest wall in 32 directions, counterclockwise
    /// from east.
    pub reach: [u8; 32],
}

impl Fixed {
    /// Without walls around.
    pub fn new(mount: f32) -> Self {
        Self {
            mount,
            road: None,
            reach: [u8::MAX; 32],
        }
    }
}

impl Light {
    pub fn point(position: DVec3, color: [f32; 3], intensity: f32, range: f32) -> Self {
        Self {
            kind: LightKind::Point,
            position,
            attached: None,
            color,
            intensity,
            range,
            radius: 0.05,
            shadows: false,
            floor: 0.0,
            enabled: true,
            pattern: Pattern::Spread,
            fixed: None,
        }
    }

    /// A point which shines down from `height` meters above the floor of a hall,
    /// whose floor, walls, and ceiling throw the light around.
    pub fn in_hall(self, height: f32) -> Self {
        Self {
            floor: height,
            ..self
        }
    }

    /// Daylight which finds the way in below a wide deck with open sides.  The
    /// renderer finds only what comes in from up to 36 meters away.  Lights
    /// which overlap add up, and a `share` of about 0.02 in all suits a deck
    /// 6 meters above the ground.
    pub fn daylight(position: DVec3, share: f32, range: f32) -> Self {
        Self {
            pattern: Pattern::Daylight,
            ..Self::point(position, [1.0; 3], share, range)
        }
    }

    pub fn spot(
        position: DVec3,
        direction: Vec3,
        color: [f32; 3],
        intensity: f32,
        range: f32,
        inner: f32,
        outer: f32,
    ) -> Self {
        Self {
            kind: LightKind::Spot {
                direction,
                inner,
                outer,
            },
            ..Self::point(position, color, intensity, range)
        }
    }

    /// Downward 4000 K LED street light, as Denver installs.  The optics throw
    /// light far along the road.
    pub fn street_light(position: DVec3) -> Self {
        Self {
            radius: 0.2,
            ..Self::spot(
                position,
                Vec3::NEG_Z,
                kelvin(4000.0),
                3500.0,
                45.0,
                1.0,
                1.42,
            )
        }
    }
}

/// Linear RGB of a blackbody at `k` kelvin, normalized to peak at 1.
pub fn kelvin(k: f32) -> [f32; 3] {
    // Planckian locus fit by Kim et al., then CIE xy to linear sRGB.
    let (i, i2, i3) = (1e3 / k, 1e6 / (k * k), 1e9 / (k * k * k));
    let x = if k < 4000.0 {
        -0.266_123_9 * i3 - 0.234_358 * i2 + 0.877_695_6 * i + 0.179_91
    } else {
        -3.025_847 * i3 + 2.107_037_9 * i2 + 0.222_634_7 * i + 0.240_39
    };
    let (x2, x3) = (x * x, x * x * x);
    let y = if k < 2222.0 {
        -1.106_381_4 * x3 - 1.348_110_2 * x2 + 2.185_558_3 * x - 0.202_196_83
    } else if k < 4000.0 {
        -0.954_947_6 * x3 - 1.374_185_9 * x2 + 2.091_37 * x - 0.167_488_67
    } else {
        3.081_758 * x3 - 5.873_387 * x2 + 3.751_13 * x - 0.370_014_83
    };
    let (cx, cz) = (x / y, (1.0 - x - y) / y);
    let rgb = [
        3.2406 * cx - 1.5372 - 0.4986 * cz,
        -0.9689 * cx + 1.8758 + 0.0415 * cz,
        0.0557 * cx - 0.204 + 1.057 * cz,
    ]
    .map(|c: f32| c.max(0.0));
    let peak = rgb[0].max(rgb[1]).max(rgb[2]);
    rgb.map(|c| c / peak)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blackbody_colors_are_ordered() {
        let warm = kelvin(2700.0);
        let day = kelvin(6500.0);
        assert!(warm[0] == 1.0 && warm[2] < 0.45, "{warm:?}");
        assert!(day.iter().all(|&c| c > 0.9), "{day:?}");
    }
}
