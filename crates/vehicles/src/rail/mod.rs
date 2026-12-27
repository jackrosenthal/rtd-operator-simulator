//! RTD's trains.
//!
//! Light rail cars have a cab at each end.  Parts of the rear cab's half
//! carry the front half's names plus `.b`.  A few readings which
//! `VehicleState` lacks move the model, by name in `Signals::readings`:
//!
//! - `pantograph`: height of the contact wire above the rail in meters, or 0
//!   to fold the arm.
//! - `coupler` and `coupler.b`: angle of the coupler from the body's center
//!   line in radians, positive to the left of that end.

mod art;
pub mod controls;
mod coupler;
pub mod emu;
mod emu_cab;
mod emu_cabin;
pub mod hull;
pub mod lrv;
mod lrv_cab;
mod lrv_cabin;
mod lrv_door;
mod panels;
mod pantograph;
mod truck;

use glam::{Affine3A, Vec3};
use rtd_core::vehicle::{VehicleClass, VehicleSpec};
use rtd_render::Pattern;

pub use controls::{end_lamps, turned};

use crate::animate::Input;
use crate::build::Builder;
use crate::bus::Detail;
use crate::model::{Beam, Level, VehicleModel};
use crate::palette::Mat;

/// Builds one car.  `number` is painted nowhere, but selects the seats and
/// equipment of the car's order, and whether a commuter car has a pantograph.
pub fn build(spec: &VehicleSpec, number: u32, detail: Detail) -> VehicleModel {
    let mut m = match spec.class {
        VehicleClass::CommuterRail => emu::build(spec, number, detail),
        _ => lrv::build(spec, number, detail),
    };
    crate::fuse::fuse(&mut m);
    if detail == Detail::Player {
        crate::bake::bake(&mut m);
    }
    crate::leaves::join(&mut m, |i| matches!(i, Input::Door(_)));
    m
}

/// Meters from the front of a car's model back to the hinge of the pantograph.
pub fn collector(class: VehicleClass) -> f32 {
    match class {
        VehicleClass::CommuterRail => emu::PANTOGRAPH_AT,
        _ => -lrv::PANTOGRAPH.base.x,
    }
}

/// Cars of a type with equal variants have equal models.
pub fn variant(spec: &VehicleSpec, number: u32) -> u32 {
    match spec.class {
        VehicleClass::CommuterRail => u32::from(emu::collects(number)),
        _ => lrv::variant(number),
    }
}

/// Lowers the detail of the near level for parts which are small, or show
/// only through windows.
fn plain(b: &mut Builder) {
    if b.detail < 0.6 {
        b.detail = b.detail.min(0.34);
    }
}

/// Keeps the last light added out of the operator's cab.
fn shade(m: &mut VehicleModel, end: End) {
    if end.lead && end.detail == Detail::Player {
        let beam = m.beams.pop().map(Beam::shadowed);
        m.beams.extend(beam);
    }
}

fn bounce(lamp: String, node: usize, position: Vec3) -> Beam {
    Beam {
        lamp,
        range: 5.0,
        ..Beam::bounce(node, position)
    }
}

/// Sealed lamp of a train, which throws one narrow beam.
fn headlight(node: usize, name: &str, position: Vec3, down: f32, toe: f32, intensity: f32) -> Beam {
    Beam {
        direction: Some(Vec3::new(1.0, toe, down).normalize()),
        pattern: Pattern::HighBeam,
        ..crate::bus::common::headlight(node, name, position, down, toe, intensity)
    }
}

/// Draws a floor.  Floors face the sky, but see little more than walls.
fn floor(b: &mut Builder, color: u32, f: impl Fn(&mut Builder)) {
    let sky = std::mem::replace(&mut b.sky, 34);
    b.set(Mat::Floor, color);
    f(b);
    if b.detail > 0.9 {
        b.set(Mat::Scuffs, 0xffffff);
        b.within(Affine3A::from_translation(Vec3::Z * 0.002), f);
    }
    b.sky = sky;
}

/// Part of a car around one cab, in coordinates that run back from the cab.
#[derive(Clone, Copy, Debug)]
pub struct End {
    pub root: usize,
    /// The end that leads, with the player's cab.
    pub lead: bool,
    pub detail: Detail,
}

impl End {
    pub fn name(&self, base: &str) -> String {
        if self.lead {
            base.into()
        } else {
            format!("{base}.b")
        }
    }

    pub fn node(&self, m: &mut VehicleModel, name: &str, local: Affine3A) -> usize {
        m.node(&self.name(name), Some(self.root), local)
    }

    /// Adds a part with one mesh per level, up to `last`.
    pub fn part(
        &self,
        m: &mut VehicleModel,
        name: &str,
        last: Level,
        local: Affine3A,
        f: impl Fn(&mut Builder),
    ) -> usize {
        let node = self.node(m, name, local);
        for &level in self.detail.levels() {
            if level <= last {
                m.mesh(node, level, &f);
            }
        }
        node
    }

    pub fn lamp(
        &self,
        m: &mut VehicleModel,
        name: &str,
        mat: Mat,
        color: u32,
        f: impl Fn(&mut Builder),
    ) -> usize {
        self.lamp_named(m, &self.name(name), mat, color, f)
    }

    /// Lamp whose name does not depend on the end.
    pub fn lamp_named(
        &self,
        m: &mut VehicleModel,
        name: &str,
        mat: Mat,
        color: u32,
        f: impl Fn(&mut Builder),
    ) -> usize {
        let node = m.node(name, Some(self.root), Affine3A::IDENTITY);
        for &level in self.detail.levels() {
            if level != Level::Far {
                m.mesh(node, level, |b| {
                    b.set(mat, color);
                    f(b);
                });
            }
        }
        node
    }
}
