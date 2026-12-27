//! Street furniture: shared meshes, and where each tile puts them.

pub(crate) mod billboards;
mod campus;
pub(crate) mod canyon;
mod crossings;
mod gantries;
pub(crate) mod grounds;
mod growth;
mod items;
pub(crate) mod lines;
pub(crate) mod lots;
pub(crate) mod mountain;
mod pearl;
mod plaza;
mod posts;
mod rail_limits;
pub(crate) mod regulatory;
mod screen;
pub(crate) mod signals;
mod signs;
mod transit;
mod turns;
mod walks;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use glam::{DVec2, DVec3, IVec2, Quat, UVec2, Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{AreaKind, EdgeIx, PropKind, RoadClass, TERRAIN_CELLS};
use rtd_render::{
    Fixed, Instance, InstanceId, Light, Lod, MaterialId, MeshData, MeshHandle, Scene, Settings,
    Transform,
};
use rtd_world::surface::{Ground, TileSurface};

use crate::boards::{Boards, Sheet};
use crate::buildings::district::{District, district, in_boulder};
use crate::bystanders::Bystander;
use crate::clocks::{Clock, Style};
use crate::facades::Detail;
use crate::kit::{Builder, Frame, Rng, contains, ring};
use crate::markings;
use crate::palette::Palette;
use crate::stations::Service;
use crate::streets::{Streets, Track};
use crate::trees::mass::{Form, Spire};
use crate::trees::undergrowth::Undergrowth;
use crate::trees::{Species, Trees};
use crate::{Placed, TileInput};
pub use items::{Item, Mount, PlatformHead};
pub(crate) use items::{face, galvanized, rounded};
pub use screen::Screen;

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
    /// Instances whose `emissive` follows [`daylight`].
    pub daylight: Vec<usize>,
    pub signals: Vec<SignalHead>,
    pub gates: Vec<CrossingGate>,
    pub trees: Vec<usize>,
    /// Crowns, and the poles of lamps.
    pub screens: Vec<Screen>,
    /// Where people sit, lean, or have to walk around.
    pub rests: Vec<Rest>,
    pub clocks: Vec<Clock>,
    pub boards: Vec<Boards>,
    pub bystanders: Vec<Bystander>,
    pub doors: Vec<Door>,
}

impl Furniture {
    /// Lists the places to rest on an item.
    pub(crate) fn offer(&mut self, item: Item, at: Vec3, turn: Quat) {
        let (forward, up) = (turn * Vec3::X, turn * Vec3::Z);
        if up.z <= 0.9 {
            return;
        }
        let heading = f64::from(forward.y.atan2(forward.x));
        self.rests.extend(item.rests().into_iter().map(|r| Rest {
            pos: (at + turn * r.pos.as_vec3()).as_dvec3(),
            heading: heading + r.heading,
            ..r
        }));
    }
}

/// From 0, night, to 1, for the height of the sun as the sine of the angle.
pub fn daylight(sun: f32) -> f32 {
    ((sun + 0.1) / 0.3).clamp(0.0, 1.0)
}

/// Leaf which people push open.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    /// Hinged at the instance's origin, and shut.
    pub leaf: usize,
    /// Middle of the way through.
    pub sill: DVec3,
    /// 1 to open counterclockwise from above, or -1.
    pub turn: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Rest {
    pub kind: RestKind,
    pub pos: DVec3,
    /// Direction which a person there faces, in radians counterclockwise from
    /// east.
    pub heading: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestKind {
    /// Room for one on a bench; the position is on the ground below the hips.
    Seat,
    /// Room for one with the back to a wall.
    Wall,
    Can,
    /// Way through the wall between a hall and the curb, which the heading faces.
    Door,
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
    /// Bus priority signal: horizontal bar, and vertical bar.
    Bus,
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

/// Shared meshes for one day of the year.  Dropping frees the meshes, so remove
/// the instances first.
pub struct Library {
    pub palette: Arc<Palette>,
    pub trees: Trees,
    /// Day of the year, 1 to 366.
    pub day: u32,
    /// Share of the trees away from streets to draw, 0 to 1.
    yard_trees: f32,
    growth: Undergrowth,
    /// Density of the grass and shrubs, 0 to 1.
    undergrowth: f32,
    items: RwLock<HashMap<Item, MeshHandle>>,
    /// Sheets of ads for billboards.
    ads: OnceLock<[MaterialId; 2]>,
}

impl Library {
    pub fn new(palette: impl Into<Arc<Palette>>, day: u32) -> Self {
        let palette = palette.into();
        Self {
            trees: Trees::new(palette.uploader(), day),
            yard_trees: 1.0,
            growth: Undergrowth::new(palette.uploader(), day),
            undergrowth: 0.0,
            palette,
            day,
            items: RwLock::default(),
            ads: OnceLock::new(),
        }
    }

    fn ads(&self) -> [MaterialId; 2] {
        *self.ads.get_or_init(|| billboards::sheets(&self.palette))
    }

    /// Thins out the trees away from streets, and plants grass and shrubs, as
    /// the settings ask.
    #[must_use]
    pub fn thinned(mut self, settings: &Settings) -> Self {
        self.yard_trees = settings.lod_bias.max(1.0).powf(-1.5);
        self.undergrowth = settings.undergrowth;
        self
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

    /// Name and nearest model of the furniture which `mesh` draws.
    pub fn model(&self, mesh: MeshHandle) -> Option<(String, MeshData)> {
        let items = self.items.read().unwrap();
        let (&item, _) = items.iter().find(|(_, m)| **m == mesh)?;
        let mut b = Builder::new();
        items::model(&mut b, &self.palette, item, true);
        Some((format!("{item:?}"), b.finish()))
    }

    /// Mesh for a walk signal's countdown, 0 to 99.
    pub fn countdown(&self, seconds: u8) -> MeshHandle {
        self.mesh(Item::Countdown(seconds.min(99)))
    }
}

/// Remove instances of the meshes first.
impl Drop for Library {
    fn drop(&mut self) {
        let up = self.palette.uploader();
        self.trees.free(up);
        self.growth.free(up);
        for &m in self.items.get_mut().unwrap().values() {
            up.free_mesh(m);
        }
    }
}

/// Height of the ground, close to `near`.
pub(crate) fn ground(surface: &TileSurface, p: Vec2, near: f32) -> f32 {
    surface
        .at(p.as_dvec2(), near as f64, 2.5)
        .map(|h| h.z as f32)
        // An opening shows the floor of a tunnel.
        .filter(|z| near - z < 4.5)
        .unwrap_or(near)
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
    /// The whole tile lies far away.
    distant: bool,
    /// How many conifers stand in each square of [`STAND`].
    crowds: HashMap<IVec2, u32>,
    /// Conifers in the mountains without a model.
    spires: Vec<Spire>,
    /// Solid crowns inside the leaves of models, which cast the shadows.
    cores: Vec<Spire>,
    /// Canopies that several gates share.
    pub canopies: Vec<Vec3>,
    /// Screens of the station under construction.
    pub sheets: Vec<(Frame, Sheet)>,
    pub ramps: Vec<Ramp>,
    /// Roofs over platforms.
    pub roofs: Vec<Footprint>,
    /// Trees with an opening in the walk.
    beds: Vec<Vec2>,
}

/// What lies below a roof.
pub(crate) struct Footprint {
    pub middle: Vec2,
    pub along: Vec2,
    pub half: Vec2,
}

impl Footprint {
    pub fn covers(&self, p: Vec2, room: f32) -> bool {
        let d = p - self.middle;
        let d = Vec2::new(d.dot(self.along), d.dot(self.along.perp())).abs();
        d.cmplt(self.half + room).all()
    }

    /// Where a pole for the wires stands: past the end of the roof.
    pub fn clear(&self, p: Vec2) -> Vec2 {
        const ROOM: f32 = 0.6;
        if !self.covers(p, ROOM) {
            return p;
        }
        let u = (p - self.middle).dot(self.along);
        p + self.along * ((self.half.x + ROOM).copysign(u) - u)
    }
}

/// Footprint of a ramp up to a car's floor.
pub(crate) struct Ramp {
    /// Corner beside the track.
    pub corner: Vec2,
    pub along: Vec2,
    pub to_track: Vec2,
    pub size: Vec2,
}

impl Ramp {
    /// Where a pole for the wires stands, clear of the ramp.
    pub fn clear(&self, p: Vec2) -> Vec2 {
        const ROOM: f32 = 0.35;
        let d = p - self.corner;
        let (u, back) = (d.dot(self.along), -d.dot(self.to_track));
        let far = self.size.y + ROOM;
        if u > -ROOM && u < self.size.x + ROOM && back > -ROOM && back < far {
            p - self.to_track * (far - back)
        } else {
            p
        }
    }
}

impl<'a> Site<'a> {
    pub fn new(
        lib: &'a Library,
        streets: &'a Streets,
        service: &'a Service,
        input: &'a TileInput<'a>,
    ) -> Self {
        let walls = || {
            let mut b = Builder::new();
            lib.palette.tile_images(&mut b);
            b
        };
        Self {
            origin: crate::buildings::origin(input.tile),
            lib,
            input,
            streets,
            service,
            near: walls(),
            far: walls(),
            out: Furniture::default(),
            fine: true,
            distant: false,
            crowds: HashMap::new(),
            spires: Vec::new(),
            cores: Vec::new(),
            canopies: Vec::new(),
            sheets: Vec::new(),
            ramps: Vec::new(),
            roofs: Vec::new(),
            beds: Vec::new(),
        }
    }

    /// Whether open ground borders the [`STAND`] at `p`, as far as the tile
    /// shows.
    fn edge(&self, p: Vec2) -> bool {
        let origin = self.input.tile.id.origin().as_vec2();
        [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y]
            .into_iter()
            .map(|d| p + d * STAND)
            .filter(|q| {
                let q = q - origin;
                q.cmpge(Vec2::ZERO).all() && q.cmplt(Vec2::splat(TILE_SIZE as f32)).all()
            })
            .any(|q| !self.crowds.contains_key(&square(q)))
    }

    pub fn local(&self, p: Vec3) -> Vec3 {
        (p.as_dvec3() - self.origin).as_vec3()
    }

    /// Height of the ground, close to `near`.
    pub fn ground(&self, p: Vec2, near: f32) -> f32 {
        ground(self.input.surface, p, near)
    }

    pub fn stand(&self, p: [f32; 3]) -> Vec3 {
        let q = Vec2::new(p[0], p[1]);
        q.extend(self.ground(q, p[2]))
    }

    /// Height of the ground, and whether traffic uses the pavement there.
    fn street(&self, q: Vec2, near: f32) -> Option<(f32, bool)> {
        let hit = self.input.surface.at(q.as_dvec2(), near.into(), 2.5)?;
        let road = matches!(
            hit.ground,
            Ground::Road(_) | Ground::Gutter | Ground::CurbFace | Ground::TrackSlab
        );
        Some((hit.z as f32, road))
    }

    /// Nearest place beside the street with `room` meters on every side, for
    /// furniture that would stand on the pavement.
    pub fn beside(&self, p: [f32; 3], room: f32) -> Option<Vec3> {
        self.open(p, room, 6.0)
    }

    fn open(&self, p: [f32; 3], room: f32, reach: f32) -> Option<Vec3> {
        const STEP: f32 = 0.75;
        let open = |q: Vec2| self.street(q, p[2]).filter(|h| !h.1).map(|h| h.0);
        let clear = |q: Vec2| {
            let around = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y];
            let free = room == 0.0 || around.iter().all(|d| open(q + d * room).is_some());
            open(q).filter(|_| free).map(|z| q.extend(z))
        };
        let c = Vec2::new(p[0], p[1]);
        let rings = (1..=(reach / STEP) as usize).flat_map(|r| {
            (0..16).map(move |k| {
                let a = k as f32 * std::f32::consts::TAU / 16.0;
                c + Vec2::from_angle(a) * (r as f32 * STEP)
            })
        });
        std::iter::once(c).chain(rings).find_map(clear)
    }

    /// Place for the pole of a signal, clear of curbs, ramps, and tracks.
    /// `right` leads away from the lanes which the pole serves.
    fn corner(&self, p: [f32; 3], right: Vec2) -> Vec3 {
        const STEP: f32 = 0.5;
        let c = Vec2::new(p[0], p[1]);
        let find = |room: f32, reach: f32| {
            let rings = (1..=(reach / STEP) as usize).flat_map(|r| {
                (0..16).map(move |k| {
                    let a = k as f32 * std::f32::consts::TAU / 16.0;
                    c + Vec2::from_angle(a) * (r as f32 * STEP)
                })
            });
            rings
                .filter(|q| (q - c).dot(right) > -1.0)
                .find_map(|q| self.footing(q, p[2], room))
        };
        self.footing(c, p[2], 0.5)
            .or_else(|| find(1.0, 8.0))
            .or_else(|| find(0.5, 8.0))
            .unwrap_or_else(|| self.clear(p, 0.0))
    }

    /// The ground at `q`, where people or lawns have `room` meters on every
    /// side.
    fn footing(&self, q: Vec2, near: f32, room: f32) -> Option<Vec3> {
        let z = |q: Vec2| {
            let hit = self.input.surface.at(q.as_dvec2(), near.into(), 2.5)?;
            let free = !hit.ground.street()
                && !matches!(
                    hit.ground,
                    Ground::CurbRamp
                        | Ground::Tactile
                        | Ground::BusPad
                        | Ground::TrackSlab
                        | Ground::Ballast
                        | Ground::Wall
                );
            free.then_some(hit.z as f32)
        };
        let around = (0..8).map(|k| Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4));
        around
            .map(|d| z(q + d * room))
            .all(|z| z.is_some())
            .then(|| z(q))
            .flatten()
            .map(|z| q.extend(z))
    }

    /// Like `beside`, but searches farther, or keeps the place itself where
    /// pavement lies all around.
    pub fn clear(&self, p: [f32; 3], room: f32) -> Vec3 {
        self.open(p, room, 12.0).unwrap_or_else(|| self.stand(p))
    }

    pub fn add(&mut self, item: Item, at: Vec3, heading: f32) -> usize {
        self.add_turned(item, at, Quat::from_rotation_z(heading))
    }

    pub fn add_turned(&mut self, item: Item, at: Vec3, turn: Quat) -> usize {
        let mut i = Instance::new(self.lib.mesh(item), Transform::new(at.as_dvec3(), turn));
        i.seed = Rng::at(at.x, at.y).unit();
        i.cast_shadows = item.casts_shadow();
        self.out.instances.push(i);
        self.out.offer(item, at, turn);
        self.out.instances.len() - 1
    }

    pub fn light(&mut self, light: Light) {
        self.out.lights.push(light);
    }

    /// Adds a clock with faces relative to the origin.
    pub fn clock(&mut self, faces: Vec<Frame>, style: Style) {
        self.out.clocks.push(Clock::new(self.origin, faces, style));
    }

    pub fn finish(mut self) -> Furniture {
        let mut mass = |mesh: Vec<Lod>, cast_shadows| {
            self.out.meshes.push(Placed {
                lods: mesh,
                origin: self.origin,
                cast_shadows,
            });
        };
        let lod = |trees: &[Spire], screen_size| Lod {
            mesh: self.lib.trees.mass(trees),
            screen_size,
        };
        if !self.spires.is_empty() {
            // Fewer, wider groups cover the same ground from afar and in mirrors.
            let few: Vec<Spire> = self
                .spires
                .iter()
                .enumerate()
                .filter(|(i, t)| t.form == Form::Single || i % 3 != 0)
                .map(|(_, t)| match t.form {
                    Form::Group => Spire {
                        wide: 1.15 * t.wide,
                        ..*t
                    },
                    _ => *t,
                })
                .collect();
            // Shadows end before the farthest tiles.
            let cast_shadows = !self.distant;
            mass(vec![lod(&self.spires, 0.45), lod(&few, 0.0)], cast_shadows);
        }
        if !self.cores.is_empty() {
            mass(vec![lod(&self.cores, 0.0)], true);
        }
        if !self.near.is_empty() {
            let mut lods = vec![Lod {
                mesh: self.far.finish(),
                screen_size: 0.12,
            }];
            if self.fine {
                // Low quality halves the size, which peaks near 1.7 inside
                // of the mesh, and still has to show street names.
                let fine = Lod {
                    mesh: self.near.finish(),
                    screen_size: 0.8,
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
    s.distant = finest == Detail::Far;
    for p in &input.tile.props {
        if matches!(p.kind, PropKind::Tree { conifer: true, .. }) {
            *s.crowds
                .entry(square(Vec2::new(p.pos[0], p.pos[1])))
                .or_default() += 1;
        }
    }
    let water: Vec<Vec<Vec2>> = input
        .tile
        .areas
        .iter()
        .filter(|a| a.kind == rtd_core::world::AreaKind::Water)
        .map(|a| ring(&a.shape.outer))
        .collect();
    let platforms: Vec<Vec<Vec2>> = input
        .tile
        .areas
        .iter()
        .filter(|a| a.kind == rtd_core::world::AreaKind::Platform)
        .map(|a| ring(&a.shape.outer))
        .collect();
    let lit: Vec<Vec2> = input
        .tile
        .props
        .iter()
        .filter(|p| matches!(p.kind, PropKind::TrafficSignal))
        .map(|p| (Vec2::new(p.pos[0], p.pos[1]), p.heading))
        .filter(|&(q, heading)| signals::lit(streets, q, heading))
        .map(|(q, _)| q)
        .collect();
    let mall = crate::mall::Street::new(input.roads, &input.tile.roads);
    for p in &input.tile.props {
        let at = Vec2::new(p.pos[0], p.pos[1]);
        let planted = matches!(p.kind, PropKind::Tree { .. } | PropKind::StreetLight)
            && mall.as_ref().is_some_and(|m| m.replants(at.as_dvec2()));
        if planted
            || crate::stations::plaza::replaces(p)
            || crate::stations::boulder::replaces(p)
            || crate::stations::freeride::clears(p)
            || crate::stations::table_mesa::replaces(p)
            || crate::stations::mccaslin::replaces(p)
            || crate::stations::mccaslin_lots::replaces(p)
            || crate::stations::junction::replaces(p)
            || crate::stations::roofed(p)
            || crate::buildings::fells(p)
            || grounds::replaces(p)
        {
            continue;
        }
        if let PropKind::Tree {
            height,
            conifer,
            crown,
        } = p.kind
        {
            let wet = water.iter().any(|r| contains(r, at));
            let paved = platforms
                .iter()
                .any(|r| contains(r, at) || crate::kit::edge_distance(r, at) < 1.5);
            let paved = paved || s.street(at, p.pos[2]).is_some_and(|h| h.1);
            if !wet && !paved {
                tree(&mut s, p.pos, height, conifer, crown);
            }
            continue;
        }
        let ground = match p.kind {
            // Masts and gantries reach over the street.
            PropKind::GuideSign { .. }
            | PropKind::SignBridge(_)
            | PropKind::CrossingGate
            | PropKind::CatenaryPole => s.stand(p.pos),
            PropKind::TrafficSignal => s.corner(p.pos, Vec2::from_angle(p.heading).perp()),
            _ if s.street(at, p.pos[2]).is_none_or(|h| h.1) => {
                let Some(q) = s.beside(p.pos, 0.0) else {
                    continue;
                };
                q
            }
            _ => s.stand(p.pos),
        };
        let ground = crate::stations::street(ground);
        match &p.kind {
            // Platforms come with lamps.
            PropKind::StreetLight
                if platforms
                    .iter()
                    .any(|r| contains(r, at) || crate::kit::edge_distance(r, at) < 9.0)
                    && s.streets
                        .nearest(at, 6.0, |c| c <= RoadClass::Residential)
                        .is_none() => {}
            PropKind::StreetLight => {
                let item = street_light(&s, at);
                // Maps show the lamp on the pole of a signal as a lamp, too.
                let tall = matches!(
                    item,
                    Item::Cobra { .. } | Item::Slim | Item::HighwayLight { .. }
                );
                if !tall || lit.iter().all(|q| q.distance(at) > 8.0) {
                    lamp_post(&mut s, item, ground, p.heading);
                }
            }
            PropKind::TrafficSignal => signals::signal(&mut s, ground, p.heading),
            PropKind::CrossingGate => crossings::gate(&mut s, ground, p.heading),
            PropKind::CatenaryPole => {}
            PropKind::StreetNameSign { names } => signs::names(&mut s, ground, names),
            PropKind::GuideSign { text, exit } => {
                signs::guide(&mut s, ground, p.heading, text, exit.as_deref())
            }
            PropKind::SignBridge(g) => gantries::bridge(&mut s, ground, p.heading, g),
            // Surveys also list the masts of the catenary.
            PropKind::StopSign | PropKind::YieldSign => {
                let link = s.streets.nearest(at, 8.0, |c| c <= RoadClass::Residential);
                let turn = link.is_some_and(|l| markings::turn_lane(input.roads, l.edge));
                let item = if turn || matches!(p.kind, PropKind::YieldSign) {
                    let path = |c| c == RoadClass::Cycleway;
                    let path =
                        turn && in_boulder(at) && s.streets.nearest(at, 20.0, path).is_some();
                    Item::YieldSign { path }
                } else {
                    let all_way = s.streets.all_way(at);
                    Item::StopSign { all_way }
                };
                s.add(item, ground, p.heading);
            }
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
    let plan = lots::build(&mut s);
    crate::stations::build(&mut s);
    turns::build(&mut s);
    posts::build(&mut s);
    crate::tunnels::light(&mut s);
    lines::build(&mut s);
    mountain::build(&mut s);
    lines::alleys(&mut s);
    if let Some(mall) = &mall {
        lines::mall(&mut s, mall);
    }
    lines::curbs(&mut s);
    lines::lanterns(&mut s);
    walks::build(&mut s, &plan);
    let poles = crossings::catenary(&mut s);
    rail_limits::build(&mut s, &poles);
    delineators(&mut s);
    billboards::build(&mut s);
    grounds::build(&mut s);
    growth::build(&mut s);
    s.finish()
}

fn simple(kind: &PropKind) -> Option<Item> {
    Some(match kind {
        PropKind::SpeedLimit { mph } => Item::SpeedLimit(*mph),
        PropKind::OneWaySign => Item::OneWay,
        PropKind::BusShoulderSign => Item::BusShoulder,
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
    // Slopes that face north fall toward the north.
    let north = -slope(input, pos).y;
    let shade = 4.5 + 14.0 * north + (pos[2] - 2200.0) / 250.0;
    if (k as f32) > shade {
        Species::Ponderosa
    } else if pos[2] > 2350.0 && k.is_multiple_of(3) {
        Species::Spruce
    } else {
        Species::DouglasFir
    }
}

/// Rise of the coarse ground toward the east and north.
fn slope(input: &TileInput, pos: [f32; 3]) -> Vec2 {
    const CELLS: usize = TERRAIN_CELLS + 1;
    let origin = input.tile.id.origin();
    let q = (DVec2::new(pos[0] as f64, pos[1] as f64) - origin) / TILE_SIZE;
    let q = (q * TERRAIN_CELLS as f64)
        .as_uvec2()
        .min(UVec2::splat(TERRAIN_CELLS as u32 - 2));
    let at = |x: u32, y: u32| input.tile.terrain[(q.y + y) as usize * CELLS + (q.x + x) as usize];
    let across = 2.0 * TILE_SIZE as f32 / TERRAIN_CELLS as f32;
    Vec2::new(at(2, 0) - at(0, 0), at(0, 2) - at(0, 0)) / across
}

/// Meters of a square whose conifers count as neighbors.
const STAND: f32 = 16.0;

fn square(p: Vec2) -> IVec2 {
    (p / STAND).floor().as_ivec2()
}

fn tree(s: &mut Site, pos: [f32; 3], height: f32, conifer: bool, crown: f32) {
    let at = Vec2::new(pos[0], pos[1]);
    // Branches would reach through the walls of a tunnel's shallow end.
    let ground = s.stand(pos);
    let rails = &s.input.rails.edges;
    let blocked = |t: &Track| rails[t.edge.ix()].tunnel && ground.z < t.point.z + 5.5;
    if s.streets.tracks(at, 2.5 + crown).iter().any(blocked) {
        return;
    }
    let mut r = Rng::at(at.x, at.y);
    let street = s.streets.front(at, 16.0);
    let thin = street.is_none() && r.unit() > s.lib.yard_trees;
    // Forest stays whole at every quality.  Only the trees beside the road have
    // models, and the rest of a tile joins one mesh.
    let forest = conifer && district(at) == District::Foothills;
    // Crews cut the branches that reach over the pavement.
    let room = street.map_or(f32::MAX, |h| h.curb().max(1.2));
    let near = |s: &Site, d: f32| s.streets.nearest(at, d, |_| true).is_some();
    // Leaves cost several times more to draw than pictures, which only pass for
    // trees in a crowd.
    let crowd = s.crowds.get(&square(at)).copied().unwrap_or(0);
    let alone = crowd <= 3;
    let modeled = match (s.lib.yard_trees, s.fine) {
        (..0.5, true) if thin => 60.0,
        (..0.5, true) => 95.0,
        (0.5.., true) if alone => 300.0,
        (0.5..1.0, true) => 95.0,
        (1.0.., true) => 130.0,
        (0.5.., false) if alone && !s.distant => 130.0,
        _ => 0.0,
    };
    if forest && !near(s, modeled) {
        let species = mountain(s.input, pos, r.below(10));
        // Dry slopes with pines stay open, and the straight foot of a group would
        // show at the edge of a forest.
        let form = match (crowd, species) {
            (0..=2, _) | (3, Species::Ponderosa) => Form::Single,
            _ if s.edge(at) => Form::Single,
            _ => Form::Group,
        };
        // Fewer, wider groups fill a hillside far away.
        let (left_out, wide): (_, f32) = match (form, s.distant) {
            (Form::Group, true) => (0.5, 1.3),
            (Form::Group, _) if s.lib.yard_trees < 1.0 => (0.35, 1.15),
            _ => (0.0, 1.0),
        };
        if r.unit() < left_out {
            return;
        }
        let height = height.clamp(2.5, 32.0);
        s.spires.push(Spire {
            foot: s.local(ground),
            height,
            species,
            // The widest cards reach 0.75 of the height to each side.
            wide: wide.min(room / (0.75 * height)),
            slope: slope(s.input, pos),
            form,
        });
        return;
    }
    if thin && !forest {
        return;
    }
    let species = if conifer {
        match r.below(10) {
            k if district(at) == District::Foothills => mountain(s.input, pos, k),
            // Spruces grow narrow, and pines wide.
            0..8 if crown < 0.27 * height => Species::Spruce,
            0..8 => Species::AustrianPine,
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
    // Firs of a closed forest fill the gaps between them.
    let full = match species {
        _ if !forest => 0.65,
        Species::Ponderosa => 1.1,
        _ => 1.3,
    };
    let natural = height * species.spread();
    let mut spread = (crown / natural).clamp(full, 1.5);
    if forest {
        spread = spread.min(room / natural);
    }
    plant(s, ground, height, spread, species, &mut r);
    if forest {
        // Leaves are slow to draw into shadow maps, so a solid crown inside of
        // them casts the shadow.
        if let Some(leaves) = s.out.instances.last_mut() {
            leaves.cast_shadows = false;
        }
        let foot = s.local(ground);
        s.cores.push(Spire {
            foot,
            height: height.clamp(2.5, 32.0) * 0.94,
            species,
            wide: 0.75 * spread,
            slope: Vec2::ZERO,
            form: Form::Core,
        });
    }
    if let Some(h) = street
        && !conifer
    {
        bed(s, ground, &h);
    }
}

/// Opens the pavement around a tree by the curb.
fn bed(s: &mut Site, at: Vec3, street: &crate::streets::Hit) {
    /// From the curb to the trunk.
    const REACH: f32 = 4.0;
    /// Between the trunks of trees with separate beds.
    const APART: f32 = 3.6;
    /// Unevenness of the walk which the rim hides.
    const UNEVEN: f32 = 0.02;
    let p = at.truncate();
    if street.curb() > REACH || matches!(street.class, RoadClass::Pedestrian | RoadClass::Busway) {
        return;
    }
    let long = matches!(
        district(p),
        District::Downtown | District::LoDo | District::UnionStation
    );
    let item = Item::TreeBed { long };
    let half = item.opening().unwrap();
    let paved = |q: Vec2| {
        let hit = s.input.surface.at(q.as_dvec2(), at.z.into(), 1.0)?;
        let inside = (q.as_dvec2() - s.input.tile.id.origin()).as_vec2();
        let open = match hit.ground {
            Ground::Sidewalk | Ground::Paving => true,
            Ground::Land(kind) => {
                !matches!(
                    kind,
                    Some(
                        AreaKind::Parking
                            | AreaKind::GravelLot
                            | AreaKind::Driveway
                            | AreaKind::Roadway
                    )
                ) && s.input.tile.cover_at(inside.x, inside.y) == Some(0.0)
            }
            _ => false,
        };
        open.then_some(hit)
    };
    let Some(middle) = paved(p) else { return };
    let turn = Quat::from_rotation_arc(Vec3::Z, middle.normal)
        * Quat::from_rotation_z(street.dir.to_angle());
    let at = p.extend(middle.z as f32);
    let level = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .iter()
        .all(|&(x, y)| {
            let q = at + turn * (half * Vec2::new(x, y)).extend(0.0);
            paved(q.truncate()).is_some_and(|h| (h.z as f32 - q.z).abs() < UNEVEN)
        });
    if level && s.beds.iter().all(|b| b.distance(p) > APART) {
        s.beds.push(p);
        s.add_turned(item, at, turn);
    }
}

/// Plants a tree with a crown `spread` times as wide as the species has.  The
/// branches keep clear of passing buses and trains.
pub(crate) fn plant(
    s: &mut Site,
    ground: Vec3,
    height: f32,
    spread: f32,
    species: Species,
    r: &mut Rng,
) {
    /// From the middle of a bus or a train to the sides of the lane, with the
    /// mirrors.
    const LANE: f32 = 2.0;
    /// Meters above the ground.
    const TOP: f32 = 4.3;
    /// Room for the trunk itself.
    const TRUNK: f32 = 0.5;
    let shape = r.below(crate::trees::SHAPES);
    let (mut mesh, natural) = s.lib.trees.mesh(species, shape);
    let k = height.clamp(2.5, 32.0) / natural;
    let mut wide = k * spread * r.range(0.95, 1.05);
    // Some twigs reach past the outline.
    let reach = 1.6 * natural * wide * species.spread() + LANE;
    let mut heading = r.range(0.0, std::f32::consts::TAU);
    let mut buses: Vec<Vec2> = s.service.buses(ground, reach).collect();
    let tracks = s.streets.tracks(ground.truncate(), reach).into_iter();
    let level = tracks.filter(|t| (t.point.z - ground.z).abs() < TOP);
    buses.extend(level.map(|t| (t.point - ground).truncate()));
    let closest = |a: &&Vec2, b: &&Vec2| a.length().total_cmp(&b.length());
    if let Some(&bus) = buses.iter().min_by(closest) {
        let room = (bus.length() - LANE).max(TRUNK);
        // Paths which bend around the tree would meet the uncut sides.
        let aside = buses
            .iter()
            .all(|w| w.dot(bus) > 0.8 * bus.length_squared());
        let trees = &s.lib.trees;
        let tree = trees.beside(species, shape, room / wide, TOP / k, aside);
        mesh = tree.mesh;
        wide *= tree.fit;
        if tree.open {
            heading = bus.to_angle();
        }
    }
    let mut t = Transform::heading((ground - Vec3::Z * 0.05).as_dvec3(), heading);
    t.scale = Vec3::new(wide, wide, k);
    let mut i = Instance::new(mesh, t);
    i.seed = r.unit();
    let v = r.range(0.84, 1.08);
    i.tint = [v * r.range(0.95, 1.06), v, v * r.range(0.9, 1.04)];
    s.out.trees.push(s.out.instances.len());
    s.out.instances.push(i);
    let crown = Screen::crown(ground, natural * k, natural * wide, species);
    s.out.screens.push(crown);
}

/// Whether a street near `at` is East Colfax between Broadway and Colorado
/// Boulevard, which got new lamps and signals with the bus lanes.
fn on_colfax(s: &Site, street: EdgeIx, at: Vec2) -> bool {
    const SPAN: [f32; 2] = [1070.0, 5110.0];
    let roads = s.input.roads;
    let name = roads.edges[street.ix()].name;
    (SPAN[0]..SPAN[1]).contains(&at.x)
        && name.is_some_and(|n| roads.names[n as usize] == "East Colfax Avenue")
}

fn street_light(s: &Site, q: Vec2) -> Item {
    let road = s.streets.nearest(q, 30.0, |_| true);
    let class = road.map_or(RoadClass::Service, |r| r.class);
    let name = road.and_then(|r| s.input.roads.edges[r.edge.ix()].name);
    let name = name.map_or("", |n| s.input.roads.names[n as usize].as_str());
    match (district(q), class) {
        (_, RoadClass::Motorway) if s.streets.in_median(q, 8.0, class) => Item::HighMast,
        (_, RoadClass::Motorway | RoadClass::Trunk) => Item::HighwayLight {
            black: in_boulder(q),
        },
        (District::LoDo | District::UnionStation, _) => Item::Pendant,
        (District::Downtown, RoadClass::Pedestrian | RoadClass::Busway) => Item::Acorn,
        (District::BoulderCore, _) if name.contains("Broadway") => Item::Stub,
        (District::BoulderCore, _) if !name.starts_with("Canyon") => Item::Globe,
        (_, RoadClass::Pedestrian | RoadClass::Footway | RoadClass::Cycleway) => Item::PostTop,
        (_, RoadClass::Service | RoadClass::ParkingAisle) => Item::Shoebox,
        (District::Campus, RoadClass::Secondary | RoadClass::Tertiary | RoadClass::Residential) => {
            Item::Shoebox
        }
        (_, RoadClass::Residential | RoadClass::Alley) => Item::Cobra { tall: false },
        _ if road.is_some_and(|r| on_colfax(s, r.edge, q)) => Item::Slim,
        _ if in_boulder(q) => Item::Swept {
            pair: s.streets.in_median(q, 5.0, class),
        },
        _ => Item::Cobra { tall: true },
    }
}

/// Posts with reflectors past the right shoulder of freeways and ramps, where
/// no other pavement lies.
fn delineators(s: &mut Site) {
    const OUT: f32 = 0.9;
    /// From the middle of a track to a post clear of the trains.
    const TRAIN: f32 = 1.9;
    let input = s.input;
    let origin = s.origin.truncate().as_vec2();
    let inside = |p: Vec2| {
        let q = p - origin;
        q.cmpge(Vec2::ZERO).all() && q.cmplt(Vec2::splat(TILE_SIZE as f32)).all()
    };
    for ix in &s.streets.freeways {
        let e = &input.roads.edges[ix.ix()];
        let pitch = if e.link { 40.0 } else { 80.0 };
        let half = e.width() / 2.0;
        let mut next = pitch / 2.0;
        for w in e.points.windows(2) {
            let (a, z) = (Vec3::from(w[0]), Vec3::from(w[1]));
            let len = a.truncate().distance(z.truncate());
            let dir = (z - a).truncate().normalize_or_zero();
            let right = -dir.perp();
            while next < len {
                let p = a.lerp(z, next / len);
                next += pitch;
                let q = p.truncate() + right * (half + OUT);
                if !inside(q) {
                    continue;
                }
                let around = [Vec2::ZERO, right * 0.8, dir * 0.8, dir * -0.8];
                let free = around
                    .iter()
                    .all(|d| s.street(q + d, p.z).is_some_and(|h| !h.1));
                let tracks = s.streets.tracks(q, TRAIN);
                let beside = tracks.iter().any(|t| (t.point.z - p.z).abs() < 3.0);
                if free && !beside {
                    let at = s.stand(q.extend(p.z).into());
                    s.add(Item::Delineator, at, (-dir.y).atan2(-dir.x));
                }
            }
            next -= len;
        }
    }
}

/// A light and the light that shines from the lamp.
pub(crate) fn lamp_post(s: &mut Site, item: Item, at: Vec3, heading: f32) {
    let i = s.add(item, at, heading);
    s.out.lamps.push(i);
    let (sin, cos) = heading.sin_cos();
    let Some([out, up]) = item.lamp() else { return };
    s.out.screens.push(Screen::pole(at, up, 0.1));
    let p = at + Vec3::new(cos * out, sin * out, up);
    let (candela, range) = match item {
        Item::HighwayLight { .. } => (5200.0, 64.0),
        Item::HighMast => (11_000.0, 80.0),
        Item::Cobra { tall: true } | Item::Slim | Item::Stub | Item::Swept { .. } => (3400.0, 50.0),
        Item::Cobra { tall: false } => (1200.0, 38.0),
        Item::Pendant => (2200.0, 40.0),
        Item::Shoebox => (2000.0, 40.0),
        Item::Platform { .. } => (800.0, 26.0),
        Item::Mall => (600.0, 26.0),
        _ => (380.0, 22.0),
    };
    // 16th Street's globes shine all around.
    s.light(if item == Item::Mall {
        Light {
            fixed: Some(Fixed::new(up)),
            ..Light::point(p.as_dvec3(), tone(at.truncate(), item), candela, range)
        }
    } else {
        road_light(p, up, heading, tone(at.truncate(), item), candela, range)
    });
    if item == (Item::Swept { pair: true }) {
        let p = at + Vec3::new(-cos * out, -sin * out, up);
        let color = tone(at.truncate(), item);
        s.light(road_light(
            p,
            up,
            heading + std::f32::consts::PI,
            color,
            candela,
            range,
        ));
    }
}

/// Lamp whose optics spread light along the road.  `toward` is the angle from
/// the pole to the road, and `candela` counts straight down.
pub(crate) fn road_light(
    at: Vec3,
    mount: f32,
    toward: f32,
    color: [f32; 3],
    candela: f32,
    range: f32,
) -> Light {
    Light {
        fixed: Some(Fixed {
            road: Some(toward),
            ..Fixed::new(mount)
        }),
        ..Light::point(at.as_dvec3(), color, candela, range)
    }
}

/// Boulder picked 2700 K after a survey.  Denver mixes warm and neutral white
/// from block to block, and some sodium lamps are left.
pub(crate) fn tone(at: Vec2, item: Item) -> [f32; 3] {
    // Eyes and cameras at night take much of the warmth for white.
    let kelvin = |k: f32| rtd_render::kelvin(k * 1.4);
    if matches!(
        item,
        Item::Acorn
            | Item::Bell { .. }
            | Item::Cone
            | Item::Tulip
            | Item::Lantern { .. }
            | Item::Mall
            | Item::Globe
            | Item::Globes { .. }
            | Item::Column { .. }
            | Item::PostTop
    ) {
        return kelvin(3000.0);
    }
    if crate::buildings::district::in_boulder(at) {
        return kelvin(2700.0);
    }
    let block = (at / 400.0).floor();
    let mut r = Rng::at(block.x, block.y);
    match item {
        Item::HighwayLight { .. } | Item::HighMast => kelvin(4000.0),
        _ if r.chance(0.05) => kelvin(2000.0),
        Item::Slim | Item::Cobra { tall: false } => kelvin(3000.0),
        _ => r.pick(&[kelvin(3000.0), kelvin(3500.0), kelvin(4000.0)]),
    }
}
