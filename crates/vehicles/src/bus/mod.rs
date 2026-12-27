//! RTD's buses, and the HOP's.

pub mod byd;
mod byd_cab;
mod byd_cabin;
pub mod common;
pub mod cutaway;
mod cutaway_cab;
mod cutaway_cabin;
pub mod enc;
pub mod gillig;
mod gillig_cab;
mod gillig_cabin;
mod lamps;
pub mod mci;
mod mci_cab;
mod mci_cabin;
pub mod proterra;
pub mod xcelsior;
mod xcelsior_cabin;

use rtd_core::vehicle::VehicleSpec;

use glam::Affine3A;
use rtd_render::Pattern;

use crate::animate::Input;
use crate::model::{Level, VehicleModel, cut};

/// How much of a vehicle to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// The bus the player drives, with a working cab.
    Player,
    /// Other buses: a simple interior, and fewer parts.
    Traffic,
}

impl Detail {
    pub fn levels(self) -> &'static [Level] {
        match self {
            Detail::Player => &Level::ALL,
            Detail::Traffic => &Level::ALL[1..],
        }
    }
}

/// Builds the model for a spec from `assets/vehicles`.
pub fn build(spec: &VehicleSpec, detail: Detail) -> VehicleModel {
    let mut m = if spec.id.starts_with("mci") {
        mci::build(spec, detail)
    } else if spec.id.starts_with("newflyer") {
        xcelsior::build(spec, detail)
    } else if spec.id.starts_with("byd") {
        byd::build(spec, detail)
    } else if spec.id.starts_with("ford") {
        cutaway::build(spec, detail)
    } else if spec.id.starts_with("proterra") {
        proterra::build(spec, detail)
    } else if spec.id.starts_with("enc") {
        enc::build(spec, detail)
    } else {
        gillig::build(spec, detail)
    };
    crate::fuse::fuse(&mut m);
    if detail == Detail::Player {
        front_light(&mut m);
        crate::bake::bake(&mut m);
    }
    let traffic = detail == Detail::Traffic;
    crate::leaves::join(&mut m, |i| {
        traffic && matches!(i, Input::Door(_) | Input::Wheel(_))
    });
    m
}

/// Gives the ceiling light nearest the operator a switch, which the doors work.
fn front_light(m: &mut VehicleModel) {
    let is_indoor = |b: &&crate::model::Beam| b.pattern == Pattern::Indoor;
    let mut at: Vec<f32> = m
        .beams
        .iter()
        .filter(is_indoor)
        .map(|b| b.position.x)
        .collect();
    at.sort_by(|a, b| b.total_cmp(a));
    let Some(node) = m.find("lamp.interior") else {
        return;
    };
    let [first, second, ..] = at[..] else { return };
    let edge = (first + second) * 0.5;
    let front = m.node(
        "lamp.interior.front",
        m.nodes[node].parent,
        Affine3A::IDENTITY,
    );
    for (level, mesh) in std::mem::take(&mut m.nodes[node].meshes) {
        let [ahead, behind] = cut(&mesh, |p| p.x > edge);
        m.nodes[front].meshes.push((level, ahead));
        m.nodes[node].meshes.push((level, behind));
    }
    for b in &mut m.beams {
        if b.lamp == "lamp.interior" && b.position.x > edge {
            b.lamp = "lamp.interior.front".into();
            b.node = front;
        }
    }
}
