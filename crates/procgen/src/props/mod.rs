//! Street furniture: shared meshes, and where each tile puts them.

mod crossings;
mod items;
mod lines;
pub(crate) mod signals;
mod signs;
mod transit;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use glam::{DVec2, DVec3, Quat, UVec2, Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{EdgeIx, PropKind, RoadClass, TERRAIN_CELLS};
use rtd_render::{Instance, InstanceId, Light, Lod, MeshHandle, Scene, Transform};
use rtd_world::surface::Ground;

use crate::buildings::district::{District, district};
use crate::facades::Detail;
use crate::kit::{Builder, Rng, contains, ring};
use crate::palette::Palette;
use crate::stations::Service;
use crate::streets::{Streets, Track};
use crate::trees::{Species, Trees};
use crate::{Placed, TileInput};
pub use items::Item;
pub(crate) use items::galvanized;

/// A tile's furniture.  Indices in the other fields point into `instances`.
#[derive(Default)]
pub struct Furniture {
    /// Meshes only this tile has, e.g., wires and street names.
    pub meshes: Vec<Placed>,
    pub instances: Vec<Instance>,
    /// Lit after dark, along with `lamps`.
    pub lights: Vec<Light>,
    /// Lit all day, e.g., underground.
    pub always: Vec<Light>,
    /// Instances whose `emissive` is 0 by day and 1 at night.
    pub lamps: Vec<usize>,
    pub signals: Vec<SignalHead>,
    pub gates: Vec<CrossingGate>,
    pub trees: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Through,
    /// Protected left turn: red, yellow, and green arrows, and then a
    /// flashing yellow arrow.
    Left,
    /// Walking hand and person, and then the countdown.
    Walk,
    /// Transit bars: horizontal, triangle, and vertical.
    Transit,
}

/// One signal head.  Show a lamp by setting the instance's `visible`.
#[derive(Clone, Debug)]
pub struct SignalHead {
    /// Approach that the head stands for.  A walk signal stands for the
    /// crosswalk in the direction opposite to `facing`.
    pub edge: EdgeIx,
    pub movement: Movement,
    /// Radians counterclockwise from east, toward the viewer.
    pub facing: f32,
    /// Red, yellow, and green, or as `Movement` lists.
    pub lamps: Vec<usize>,
}

/// Gate arm with flashing lights.
#[derive(Clone, Debug)]
pub struct CrossingGate {
    pub edge: Option<EdgeIx>,
    /// Swings between the rotations in `down` and `up`.
    pub arm: usize,
    pub down: Quat,
    pub up: Quat,
    /// Alternate between the two groups at 45 flashes per minute.  Show a
    /// lamp by setting `visible`.
    pub flashers: [Vec<usize>; 2],
}

/// Shared meshes for one day of the year.
pub struct Library {
    pub palette: Arc<Palette>,
    pub trees: Trees,
    items: RwLock<HashMap<Item, MeshHandle>>,
}

impl Library {
    /// `day` of the year, 1 to 366.
    pub fn new(palette: impl Into<Arc<Palette>>, day: u32) -> Self {
        let palette = palette.into();
        Self {
            trees: Trees::new(palette.uploader(), day),
            palette,
            items: RwLock::default(),
        }
    }

    pub fn mesh(&self, item: Item) -> MeshHandle {
        if let Some(&m) = self.items.read().unwrap().get(&item) {
            return m;
        }
        let mut items = self.items.write().unwrap();
        *items.entry(item).or_insert_with(|| {
            let detail = item.detail();
            let lods: Vec<Lod> = detail
                .iter()
                .enumerate()
                .map(|(i, &screen_size)| {
                    let mut b = Builder::new();
                    items::model(&mut b, &self.palette, item, i == 0);
                    Lod {
                        mesh: b.finish(),
                        screen_size,
                    }
                })
                .collect();
            self.palette.uploader().upload_lods(&lods)
        })
    }

    /// Mesh for a walk signal's countdown, 0 to 99.
    pub fn countdown(&self, seconds: u8) -> MeshHandle {
        self.mesh(Item::Countdown(seconds.min(99)))
    }
}

/// Collects a tile's furniture.
pub(crate) struct Site<'a> {
    pub lib: &'a Library,
    pub input: &'a TileInput<'a>,
    pub streets: &'a Streets,
    pub service: &'a Service,
    pub origin: DVec3,
    /// Merged geometry, relative to `origin`.
    pub near: Builder,
    pub far: Builder,
    pub out: Furniture,
    pub fine: bool,
    /// Canopies that several gates share.
    pub canopies: Vec<Vec3>,
}

impl<'a> Site<'a> {
    pub fn new(
        lib: &'a Library,
        streets: &'a Streets,
        service: &'a Service,
        input: &'a TileInput<'a>,
    ) -> Self {
        Self {
            origin: crate::buildings::origin(input.tile),
            lib,
            input,
            streets,
            service,
            near: Builder::new(),
            far: Builder::new(),
            out: Furniture::default(),
            fine: true,
            canopies: Vec::new(),
        }
    }

    pub fn local(&self, p: Vec3) -> Vec3 {
        (p.as_dvec3() - self.origin).as_vec3()
    }

    /// Height of the ground, close to `near`.
    pub fn ground(&self, p: Vec2, near: f32) -> f32 {
        self.input
            .surface
            .at(p.as_dvec2(), near as f64, 2.5)
            .map_or(near, |h| h.z as f32)
    }

    pub fn stand(&self, p: [f32; 3]) -> Vec3 {
        let q = Vec2::new(p[0], p[1]);
        q.extend(self.ground(q, p[2]))
    }

    /// Nearest place beside the street, for a post that would stand on the
    /// pavement.
    fn beside(&self, p: [f32; 3]) -> Option<Vec3> {
        const REACH: f32 = 6.0;
        let clear = |q: Vec2| {
            let hit = self.input.surface.at(q.as_dvec2(), p[2].into(), 2.5)?;
            let road = matches!(
                hit.ground,
                Ground::Road(_) | Ground::Gutter | Ground::CurbFace | Ground::TrackSlab
            );
            (!road).then(|| q.extend(hit.z as f32))
        };
        let c = Vec2::new(p[0], p[1]);
        let rings = (1..=8).flat_map(|r| {
            (0..16).map(move |k| {
                let a = k as f32 * std::f32::consts::TAU / 16.0;
                c + Vec2::from_angle(a) * (r as f32 / 8.0 * REACH)
            })
        });
        std::iter::once(c).chain(rings).find_map(clear)
    }

    pub fn add(&mut self, item: Item, at: Vec3, heading: f32) -> usize {
        self.add_turned(item, at, Quat::from_rotation_z(heading))
    }

    pub fn add_turned(&mut self, item: Item, at: Vec3, turn: Quat) -> usize {
        let mut i = Instance::new(self.lib.mesh(item), Transform::new(at.as_dvec3(), turn));
        i.seed = Rng::at(at.x, at.y).unit();
        i.cast_shadows = item.casts_shadow();
        self.out.instances.push(i);
        self.out.instances.len() - 1
    }

    pub fn light(&mut self, light: Light) {
        self.out.lights.push(light);
    }

    pub fn finish(mut self) -> Furniture {
        if !self.near.is_empty() {
            let mut lods = vec![Lod {
                mesh: self.far.finish(),
                screen_size: 0.12,
            }];
            if self.fine {
                let fine = Lod {
                    mesh: self.near.finish(),
                    screen_size: 0.95,
                };
                lods.insert(0, fine);
            }
            self.out.meshes.push(Placed {
                lods,
                origin: self.origin,
                cast_shadows: true,
            });
        }
        self.out
    }
}

impl Furniture {
    /// Adds the instances to a scene, and returns ids in the same order.
    pub fn populate(&self, scene: &mut Scene) -> Vec<InstanceId> {
        self.instances
            .iter()
            .enumerate()
            .map(|(i, inst)| {
                let tree = self.trees.binary_search(&i).is_ok();
                scene.label = if tree { "trees" } else { "props" };
                scene.add(inst.clone())
            })
            .collect()
    }
}

/// Trees, stops, signs, signals, lights, fences, and wires of a tile.  `finest` works
/// as in [`crate::buildings::build`].
pub fn build(
    lib: &Library,
    streets: &Streets,
    service: &Service,
    input: &TileInput,
    finest: Detail,
) -> Furniture {
    let mut s = Site::new(lib, streets, service, input);
    s.fine = finest == Detail::Near;
    let water: Vec<Vec<Vec2>> = input
        .tile
        .areas
        .iter()
        .filter(|a| a.kind == rtd_core::world::AreaKind::Water)
        .map(|a| ring(&a.shape.outer))
        .collect();
    for p in &input.tile.props {
        let at = Vec2::new(p.pos[0], p.pos[1]);
        if let PropKind::Tree { height, conifer } = p.kind {
            if !water.iter().any(|w| contains(w, at)) {
                tree(&mut s, p.pos, height, conifer);
            }
            continue;
        }
        let sign = matches!(
            p.kind,
            PropKind::StopSign
                | PropKind::YieldSign
                | PropKind::SpeedLimit { .. }
                | PropKind::OneWaySign
                | PropKind::StreetNameSign { .. }
        );
        let ground = if sign {
            let Some(q) = s.beside(p.pos) else {
                continue;
            };
            q
        } else {
            s.stand(p.pos)
        };
        match &p.kind {
            PropKind::StreetLight => street_light(&mut s, ground, p.heading),
            PropKind::TrafficSignal => signals::signal(&mut s, ground, p.heading),
            PropKind::CrossingGate => crossings::gate(&mut s, ground, p.heading),
            PropKind::CatenaryPole => {}
            PropKind::StreetNameSign { names } => signs::names(&mut s, ground, names),
            PropKind::GuideSign { text, exit } => {
                signs::guide(&mut s, ground, p.heading, text, exit.as_deref())
            }
            // Surveys also list the masts of the catenary.
            PropKind::PowerPole if !s.streets.tracks(at, 6.0).is_empty() => {}
            PropKind::PowerPole => {
                s.add(Item::PowerPole { transformer: false }, ground, p.heading);
            }
            kind => {
                if let Some(item) = simple(kind) {
                    s.add(item, ground, p.heading);
                }
            }
        }
    }
    crate::stations::build(&mut s);
    crate::tunnels::light(&mut s);
    lines::build(&mut s);
    lines::alleys(&mut s);
    lines::mall(&mut s);
    lines::curbs(&mut s);
    crossings::catenary(&mut s);
    s.finish()
}

fn simple(kind: &PropKind) -> Option<Item> {
    Some(match kind {
        PropKind::StopSign => Item::StopSign,
        PropKind::YieldSign => Item::YieldSign,
        PropKind::SpeedLimit { mph } => Item::SpeedLimit(*mph),
        PropKind::OneWaySign => Item::OneWay,
        PropKind::Bench => Item::Bench,
        PropKind::TrashCan => Item::TrashCan,
        PropKind::Hydrant => Item::Hydrant,
        PropKind::Bollard => Item::Bollard,
        PropKind::BikeRack => Item::BikeRack,
        PropKind::Flagpole => Item::Flagpole,
        _ => return None,
    })
}

/// Douglas fir keeps to the shade, and ponderosa pine to the sun.  Spruce joins
/// the two near Nederland.  `k` is random, 0 to 9.
fn mountain(input: &TileInput, pos: [f32; 3], k: usize) -> Species {
    const CELLS: usize = TERRAIN_CELLS + 1;
    let origin = input.tile.id.origin();
    let q = (DVec2::new(pos[0] as f64, pos[1] as f64) - origin) / TILE_SIZE;
    let q = (q * TERRAIN_CELLS as f64)
        .as_uvec2()
        .min(UVec2::splat(TERRAIN_CELLS as u32 - 2));
    let at = |dy: u32| input.tile.terrain[(q.y + dy) as usize * CELLS + q.x as usize];
    // Slopes that face north fall toward the north.
    let north = (at(0) - at(2)) / (2.0 * TILE_SIZE as f32 / TERRAIN_CELLS as f32);
    let shade = 4.5 + 14.0 * north + (pos[2] - 2200.0) / 250.0;
    if (k as f32) > shade {
        Species::Ponderosa
    } else if pos[2] > 2350.0 && k.is_multiple_of(3) {
        Species::Spruce
    } else {
        Species::DouglasFir
    }
}

fn tree(s: &mut Site, pos: [f32; 3], height: f32, conifer: bool) {
    let at = Vec2::new(pos[0], pos[1]);
    // Branches would reach through the walls of a tunnel's shallow end.
    let ground = s.stand(pos);
    let rails = &s.input.rails.edges;
    let blocked = |t: &Track| rails[t.edge.ix()].tunnel && ground.z < t.point.z + 5.5;
    if s.streets
        .tracks(at, 2.5 + 0.35 * height)
        .iter()
        .any(blocked)
    {
        return;
    }
    let mut r = Rng::at(at.x, at.y);
    let street = s.streets.front(at, 16.0);
    let species = if conifer {
        match r.below(10) {
            k if district(at) == District::Foothills => mountain(s.input, pos, k),
            0..5 => Species::Spruce,
            5..8 => Species::AustrianPine,
            _ => Species::Ponderosa,
        }
    } else if district(at) == District::Foothills {
        Species::Cottonwood
    } else if height < 5.5 {
        r.pick(&[
            Species::Crabapple,
            Species::Crabapple,
            Species::Crabapple,
            Species::Honeylocust,
            Species::Maple,
        ])
    } else if height > 21.0 {
        r.pick(&[Species::Cottonwood, Species::Cottonwood, Species::Elm])
    } else {
        let mix = match district(at) {
            District::Downtown | District::LoDo | District::UnionStation => {
                [Species::Honeylocust; 5]
            }
            _ => [
                Species::Honeylocust,
                Species::Ash,
                Species::Elm,
                Species::Maple,
                Species::Ash,
            ],
        };
        // A block was often planted at once.
        match street {
            Some(h) if r.chance(0.6) => Rng::new(h.edge.0 as u64).pick(&mix),
            _ => r.pick(&mix),
        }
    };
    let shape = r.below(crate::trees::SHAPES);
    let (mesh, natural) = s.lib.trees.mesh(species, shape);
    let k = height.clamp(2.5, 32.0) / natural;
    // Tall trees spread less than their height suggests.
    let wide = k * r.range(0.9, 1.1);
    let mut t = Transform::heading(
        (ground - Vec3::Z * 0.05).as_dvec3(),
        r.range(0.0, std::f32::consts::TAU),
    );
    t.scale = Vec3::new(wide, wide, k);
    let mut i = Instance::new(mesh, t);
    i.seed = r.unit();
    let v = r.range(0.84, 1.08);
    i.tint = [v * r.range(0.95, 1.06), v, v * r.range(0.9, 1.04)];
    s.out.trees.push(s.out.instances.len());
    s.out.instances.push(i);
}

fn street_light(s: &mut Site, at: Vec3, heading: f32) {
    let q = at.truncate();
    let road = s.streets.nearest(q, 30.0, |_| true);
    let class = road.map_or(RoadClass::Service, |r| r.class);
    let item = match (district(q), class) {
        (_, RoadClass::Motorway | RoadClass::Trunk) => Item::HighwayLight,
        (District::LoDo | District::UnionStation, _) => Item::Pendant,
        (District::Downtown, RoadClass::Pedestrian | RoadClass::Busway) => Item::Acorn,
        (District::BoulderCore, _) => Item::Globe,
        (_, RoadClass::Pedestrian | RoadClass::Footway | RoadClass::Cycleway) => Item::PostTop,
        (_, RoadClass::Service | RoadClass::ParkingAisle) => Item::Shoebox,
        (_, RoadClass::Residential | RoadClass::Alley) => Item::Cobra { tall: false },
        _ => Item::Cobra { tall: true },
    };
    lamp_post(s, item, at, heading);
}

/// A light and the light that shines from the lamp.
pub(crate) fn lamp_post(s: &mut Site, item: Item, at: Vec3, heading: f32) {
    let i = s.add(item, at, heading);
    s.out.lamps.push(i);
    let (sin, cos) = heading.sin_cos();
    let Some([out, up]) = item.lamp() else { return };
    let p = at + Vec3::new(cos * out, sin * out, up);
    let light = Light::street_light(p.as_dvec3());
    s.light(match item {
        Item::Acorn | Item::Mall | Item::Globe | Item::PostTop => Light {
            intensity: 260.0,
            range: 18.0,
            ..Light::point(p.as_dvec3(), rtd_render::kelvin(3000.0), 260.0, 18.0)
        },
        Item::HighwayLight => Light {
            intensity: 6500.0,
            range: 60.0,
            ..light
        },
        _ => light,
    });
}
