//! Everyone else on the road: cars, trucks, school buses, and cycles.
//!
//! A [`Fleet`] holds the meshes of every [`Variant`], built once and shared.
//! [`Placed`] adds one vehicle to a scene, and moves its parts to match a
//! [`State`].

mod art;
mod car;
mod cars;
mod cycle;
mod figure;
mod heavy;
mod mesh;
mod parked;
mod placed;
mod solid;
mod styles;
mod truck;
mod wheel;

use std::collections::BTreeMap;

use glam::{Affine3A, Vec3};
use rtd_render::{MeshData, MeshHandle};

use crate::build::Builder;
use crate::canvas::Uv;
use crate::palette::Mat;

pub use placed::{Fleet, Placed, State};
pub use styles::{VARIANTS, Variant, pick, pick_parked};
pub use wheel::Rim;

/// Smooth plastic, lens, or glass in the tint's color.
const SHINY: Mat = Mat::Dash;
/// Reflective tape in the tint's color.
const TAPE: Mat = Mat::Floor;

/// Kinds of road vehicles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Sedan,
    Hatchback,
    Suv,
    Pickup,
    Minivan,
    CargoVan,
    DeliveryTruck,
    GarbageTruck,
    DumpTruck,
    Semi,
    SchoolBus,
    Motorcycle,
    Scooter,
    Bicycle,
    PoliceCar,
    FireEngine,
    Ambulance,
    Snowplow,
    /// Bus of another operator.
    Shuttle,
}

/// Lamps that switch as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lamp {
    Head,
    /// Dim while running, and bright while braking.
    Tail,
    /// Lit only while braking.
    Brake,
    Left,
    Right,
    Reverse,
    /// Clearance lamps, lit with the headlamps.
    Marker,
    /// Two halves of a flashing pattern.
    BeaconA,
    BeaconB,
}

/// Levels of detail, and the share of the viewport height at which each
/// starts.
const SIZES: [f32; 4] = [0.2, 0.065, 0.02, 0.0025];
const DETAIL: [f32; 4] = [0.8, 0.45, 0.25, 0.12];
/// How far each level may stray from the finest surface, in meters.
const TOLERANCE: [f32; 4] = [0.002, 0.006, 0.02, 0.05];

#[derive(Clone, Copy, Debug)]
struct Spot {
    at: Vec3,
    steers: bool,
    left: bool,
}

/// One rigid section under construction at one level of detail.
struct Kit<'a> {
    level: usize,
    b: Builder,
    lamps: BTreeMap<Lamp, MeshData>,
    wheels: Vec<Spot>,
    /// Center of each plate, and whether the plate faces forward.
    plates: Vec<(Vec3, bool)>,
    /// Hip of the driver, and the distance to the steering wheel.
    seat: Option<Vec3>,
    reach: f32,
    /// Left headlamp.
    beam: Option<Vec3>,
    /// Between the tail lamps.
    glow: Option<Vec3>,
    signs: &'a [Uv],
    /// The rider's legs through one turn of the pedals.
    phases: Vec<MeshData>,
}

impl<'a> Kit<'a> {
    fn new(level: usize, signs: &'a [Uv]) -> Self {
        Self {
            level,
            b: Builder::new(DETAIL[level]),
            lamps: BTreeMap::new(),
            wheels: Vec::new(),
            plates: Vec::new(),
            seat: None,
            reach: 0.45,
            beam: None,
            glow: None,
            signs,
            phases: Vec::new(),
        }
    }

    fn pick<T: Copy>(&self, by_level: [T; 4]) -> T {
        by_level[self.level]
    }

    /// Adds to the lit parts of a lamp.
    fn lamp(&mut self, lamp: Lamp, f: impl FnOnce(&mut Builder)) {
        let mut b = Builder::new(self.b.detail);
        f(&mut b);
        if !b.mesh.is_empty() {
            self.lamps
                .entry(lamp)
                .or_default()
                .append(&b.mesh, Affine3A::IDENTITY);
        }
    }

    fn plate(&mut self, at: Vec3, front: bool) {
        let x = if front { 0.012 } else { -0.012 };
        let p = at + Vec3::X * x;
        self.plates.push((p + Vec3::X * x * 0.2, front));
        if self.level < 2 {
            let h = Vec3::new(
                0.008,
                art::PLATE.x * 0.5 + 0.006,
                art::PLATE.y * 0.5 + 0.006,
            );
            self.b.set(
                Mat::Satin,
                if self.level == 0 { 0x1b1c1e } else { 0xa9b3aa },
            );
            self.b
                .block(p - h - Vec3::X * x * 0.6, p + h - Vec3::X * x * 0.6, 0.0);
        }
    }
}

/// A finished section, before upload.
struct Shape {
    /// Finest first.
    body: Vec<MeshData>,
    lamps: BTreeMap<Lamp, Vec<MeshData>>,
    wheels: Vec<Spot>,
    plates: Vec<(Vec3, bool)>,
    seat: Option<Vec3>,
    reach: f32,
    beam: Option<Vec3>,
    glow: Option<Vec3>,
    phases: Vec<Vec<MeshData>>,
}

impl Shape {
    fn build(v: &Variant, section: usize, signs: &[Uv]) -> Self {
        let mut kits: Vec<Kit> = (0..4)
            .map(|level| {
                let mut kit = Kit::new(level, signs);
                (v.make)(&mut kit, section);
                if level > 1 && !v.cycle() {
                    let sides = kit.pick([0, 0, 14, 8]);
                    for w in kit.wheels.clone() {
                        wheel::dark(&mut kit.b, w.at, w.at.z, v.tire(&w), w.left, sides);
                    }
                }
                kit
            })
            .collect();
        let body = kits
            .iter_mut()
            .enumerate()
            .map(|(i, k)| mesh::reduce(std::mem::take(&mut k.b.mesh), TOLERANCE[i]))
            .collect();
        let mut lamps: BTreeMap<Lamp, Vec<MeshData>> = BTreeMap::new();
        for (level, k) in kits.iter_mut().enumerate() {
            for (l, m) in std::mem::take(&mut k.lamps) {
                lamps
                    .entry(l)
                    .or_default()
                    .push(mesh::reduce(m, TOLERANCE[level] * 0.6));
            }
        }
        let count = kits[0].phases.len();
        let phases = (0..count)
            .map(|p| {
                let level = |(i, k): (usize, &mut Kit)| {
                    mesh::reduce(std::mem::take(&mut k.phases[p]), TOLERANCE[i] * 0.6)
                };
                kits.iter_mut().enumerate().map(level).collect()
            })
            .collect();
        let first = kits.swap_remove(0);
        Self {
            body,
            lamps,
            wheels: first.wheels,
            plates: first.plates,
            seat: first.seat,
            reach: first.reach,
            beam: first.beam,
            glow: first.glow,
            phases,
        }
    }
}

/// GPU copies of a section.
struct Section {
    body: MeshHandle,
    lamps: Vec<(Lamp, MeshHandle)>,
    wheels: Vec<(Spot, MeshHandle)>,
    plates: Vec<(Vec3, bool)>,
    seat: Option<Vec3>,
    beam: Option<Vec3>,
    glow: Option<Vec3>,
    phases: Vec<MeshHandle>,
    /// The mesh for each driver.
    drivers: Vec<MeshHandle>,
    /// The whole car in one mesh, for variants that park.
    parked: Option<MeshHandle>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Length and width that `rtd-traffic` gives each kind for collisions.
    fn footprint(kind: Kind) -> [f32; 2] {
        match kind {
            Kind::Sedan => [4.8, 1.84],
            Kind::Hatchback => [4.3, 1.80],
            Kind::Suv => [4.8, 1.92],
            Kind::Pickup => [5.9, 2.03],
            Kind::Minivan => [5.2, 2.0],
            Kind::CargoVan => [6.0, 2.03],
            Kind::DeliveryTruck => [7.6, 2.4],
            Kind::GarbageTruck => [9.8, 2.5],
            Kind::DumpTruck => [8.5, 2.5],
            Kind::Semi => [20.5, 2.59],
            Kind::SchoolBus => [11.6, 2.44],
            Kind::Motorcycle => [2.2, 0.8],
            Kind::Scooter => [1.2, 0.55],
            Kind::Bicycle => [1.8, 0.6],
            Kind::PoliceCar => [5.1, 2.0],
            Kind::FireEngine => [10.0, 2.5],
            Kind::Ambulance => [6.8, 2.3],
            Kind::Snowplow => [9.0, 3.2],
            Kind::Shuttle => [10.7, 2.59],
        }
    }

    #[test]
    fn models_fill_their_footprints() {
        let (_, signs) = art::signs();
        let mut wrong = Vec::new();
        for v in &VARIANTS {
            let [length, width] = match v.name {
                "minibus" => [v.length, 2.4],
                _ => footprint(v.kind),
            };
            let (mut rear, mut front, mut half) = (0.0f32, f32::MIN, 0.0f32);
            for s in 0..v.sections {
                let mut kit = Kit::new(2, &signs);
                (v.make)(&mut kit, s);
                let back = if s == 0 { 0.0 } else { v.first() };
                let tires = kit
                    .wheels
                    .iter()
                    .flat_map(|w| [w.at + Vec3::X * w.at.z, w.at - Vec3::X * w.at.z]);
                for p in kit.b.mesh.positions.iter().copied().chain(tires) {
                    // Mirrors reach past the footprint.
                    if p.y.abs() < width * 0.5 {
                        rear = rear.max(back - p.x);
                        front = front.max(p.x - back);
                    }
                    if back - p.x > length * 0.5 || p.z < 0.9 {
                        half = half.max(p.y.abs());
                    }
                }
            }
            let off = [front, rear - length, half * 2.0 - width];
            if off[0].abs() > 0.08 || off[1].abs() > 0.08 || off[2].abs() > 0.12 && !v.cycle() {
                wrong.push(format!("{}: {off:.2?}", v.name));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
