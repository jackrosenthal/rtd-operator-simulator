//! Size and weight of the buses which can race.

use std::sync::Arc;

use anyhow::Result;
use rtd_core::assets;
use rtd_core::vehicle::{VehicleClass, VehicleSpec};

/// Mass of a 40-foot bus.
const USUAL: f32 = 12_900.0;

#[derive(Clone, Copy, Debug)]
pub struct Tail {
    pub length: f32,
    /// Meters from the joint to the section's axle.
    pub axle: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Of the whole bus, or of the section ahead of the joint.
    pub length: f32,
    /// Half of the width.
    pub radius: f32,
    pub tail: Option<Tail>,
    /// Relative to a 40-foot bus.
    pub mass: f32,
}

impl Body {
    fn new(spec: &VehicleSpec) -> Self {
        let tail = spec.articulation.map(|joint| Tail {
            length: spec.length - joint,
            axle: spec.axles.last().map_or(5.0, |a| a.offset - joint),
        });
        Self {
            length: spec.articulation.unwrap_or(spec.length),
            radius: spec.width / 2.0,
            tail,
            mass: (spec.curb_mass / USUAL).sqrt(),
        }
    }

    /// Half of the line in the middle, whose ends are round.
    pub fn half(&self) -> f32 {
        self.length / 2.0 - self.radius
    }
}

#[derive(Clone, Debug)]
pub struct Model {
    pub spec: Arc<VehicleSpec>,
    pub body: Body,
}

/// The buses which can race, by id.  Messages name a bus by the place in this
/// list.
#[derive(Clone, Debug)]
pub struct Roster(Arc<[Model]>);

impl Roster {
    pub fn load() -> Result<Self> {
        let rail = |c| matches!(c, VehicleClass::LightRail | VehicleClass::CommuterRail);
        let specs = assets::vehicle_specs()?.into_iter();
        let models = specs.filter(|s| !rail(s.class)).map(|s| Model {
            body: Body::new(&s),
            spec: Arc::new(s),
        });
        Ok(Self(models.collect()))
    }

    pub fn models(&self) -> &[Model] {
        &self.0
    }

    pub fn get(&self, index: u8) -> Option<&Model> {
        self.0.get(usize::from(index))
    }

    pub fn find(&self, id: &str) -> Option<u8> {
        self.0.iter().position(|m| m.spec.id == id).map(|i| i as u8)
    }
}
