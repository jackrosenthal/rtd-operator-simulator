use glam::Vec3;

use crate::trees::Species;

/// A crown or a pole, which spoils a view from outside of a vehicle.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub foot: Vec3,
    pub height: f32,
    /// Radius of a pole, and otherwise what the species' `spread` multiplies.
    wide: f32,
    species: Option<Species>,
}

impl Screen {
    pub fn crown(foot: Vec3, height: f32, wide: f32, species: Species) -> Self {
        Self {
            foot,
            height,
            wide,
            species: Some(species),
        }
    }

    pub fn pole(foot: Vec3, height: f32, radius: f32) -> Self {
        Self {
            foot,
            height,
            wide: radius,
            species: None,
        }
    }

    pub fn widest(&self) -> f32 {
        self.species.map_or(self.wide, |s| self.wide * s.spread())
    }

    /// Radius at the elevation `z`.
    pub fn reach(&self, z: f32) -> f32 {
        let up = (z - self.foot.z) / self.height;
        match self.species {
            _ if !(0.0..=1.0).contains(&up) => 0.0,
            Some(s) => self.wide * s.outline(up),
            None => self.wide,
        }
    }
}
