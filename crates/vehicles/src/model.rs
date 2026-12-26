//! Vehicle models: a hierarchy of named parts, before and after upload.

use std::collections::HashMap;

use glam::{Affine3A, DVec3, Quat, Vec2, Vec3};
use meshopt::{SimplifyOptions, VertexDataAdapter, simplify_with_attributes_and_locks};
use rtd_passengers::Interior;
use rtd_render::{
    Bounds, Image, Lod, Material, MaterialId, MeshData, MeshHandle, Model, Pattern, Room,
    TextureId, Uploader, kelvin,
};

use crate::animate::{Drive, Input, Path};
use crate::build::Builder;
use crate::leaves::Leaves;
use crate::palette::{self, Mat};
use crate::patch::{Backward, Patch, Roof, Shell};
use crate::rail::hull::Hull;
use crate::skin::{Area, Chart, Sheet};

/// Detail of one build pass.  The player's bus gets all four, and traffic
/// skips `Cab`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Cab,
    Near,
    Mid,
    Far,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Cab, Level::Near, Level::Mid, Level::Far];

    /// Share of the viewport height that the whole vehicle must cover.
    fn screen_size(self) -> f32 {
        match self {
            Level::Cab => 1.1,
            Level::Near => 0.32,
            Level::Mid => 0.085,
            Level::Far => 0.006,
        }
    }

    /// How far simplification may move a surface, in meters.
    fn tolerance(self) -> f32 {
        match self {
            Level::Cab => 0.0,
            Level::Near => 0.0025,
            Level::Mid => 0.012,
            Level::Far => 0.05,
        }
    }

    pub fn detail(self) -> f32 {
        match self {
            Level::Cab => 1.0,
            Level::Near => 0.5,
            Level::Mid => 0.3,
            Level::Far => 0.1,
        }
    }
}

/// A part that moves, lights up, or takes a separate material.
#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    /// Rest transform relative to the parent.
    pub local: Affine3A,
    pub meshes: Vec<(Level, MeshData)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ControlKind {
    /// Stays where the operator leaves the control; positions from 0.
    Switch { positions: u8 },
    /// Springs back.
    Button,
    /// Turns or slides over 0..1, or -1..1 for the steering wheel.
    Analog,
}

/// Something the operator can click.
#[derive(Clone, Debug)]
pub struct Control {
    pub name: String,
    pub label: String,
    pub node: usize,
    /// Clickable box in the node's space.
    pub center: Vec3,
    pub half: Vec3,
    pub kind: ControlKind,
    /// How the node moves over the control's travel, from rest.
    pub motion: Motion,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    None,
    /// Radians about an axis of the node, from the first position to the last.
    Turn {
        axis: Vec3,
        from: f32,
        to: f32,
    },
    /// Meters in the node's space.
    Slide(Vec3),
}

/// Flat display whose node takes a `Shading::Screen` material.  UVs span the
/// image.
#[derive(Clone, Debug)]
pub struct Screen {
    pub name: String,
    pub node: usize,
    pub pixels: [u32; 2],
    /// Width and height in meters.
    pub size: Vec2,
    /// LED matrix.  The image draws the dots; others are LCD panels, which
    /// only the cab view shows.
    pub led: bool,
    /// More nodes that show parts of the image, e.g., the caps of buttons.
    pub also: Vec<usize>,
}

/// Mirror glass whose node takes a `Shading::Mirror` material.  Use with
/// `rtd_render::mirror_camera`; the glass faces the node's x axis with z up.
#[derive(Clone, Debug)]
pub struct Mirror {
    pub name: String,
    pub node: usize,
    pub size: Vec2,
    /// See `mirror_camera`.
    pub curvature: f32,
}

/// Lamps switched as one.  `light` instances follow the lamp node.
#[derive(Clone, Debug)]
pub struct Beam {
    pub lamp: String,
    pub node: usize,
    pub position: Vec3,
    /// `None` shines in all directions.
    pub direction: Option<Vec3>,
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    /// Half angles in radians.
    pub cone: [f32; 2],
    /// See `Light::floor`.
    pub floor: f32,
    /// Needs a `direction`.
    pub shadows: bool,
    pub pattern: Pattern,
}

impl Beam {
    pub fn light(&self, model: rtd_render::ModelId) -> rtd_render::Light {
        let p = self.position.as_dvec3();
        let l = match self.direction {
            Some(d) => rtd_render::Light::spot(
                p,
                d,
                self.color,
                self.intensity,
                self.range,
                self.cone[0],
                self.cone[1],
            ),
            None => rtd_render::Light::point(p, self.color, self.intensity, self.range),
        };
        rtd_render::Light {
            attached: Some((model, self.node)),
            floor: self.floor,
            shadows: self.shadows,
            pattern: self.pattern,
            ..l
        }
    }

    pub fn ceiling(node: usize, position: Vec3) -> Self {
        Self {
            lamp: "lamp.interior".into(),
            node,
            position,
            direction: Some(Vec3::NEG_Z),
            color: kelvin(4600.0),
            intensity: 90.0,
            range: 3.8,
            cone: [1.0, 1.5],
            // Keeps the light off the pavement.
            floor: position.z - 0.3,
            shadows: false,
            pattern: Pattern::Indoor,
        }
    }

    /// Keeps the light behind the bulkhead or the barrier next to the
    /// operator.
    pub fn shadowed(self) -> Self {
        Self {
            cone: [0.9, 1.3],
            shadows: true,
            ..self
        }
    }

    /// Cabin light that floors and seats return to the ceiling.
    pub fn bounce(node: usize, position: Vec3) -> Self {
        Self {
            direction: Some(Vec3::Z),
            intensity: 14.0,
            floor: 0.0,
            pattern: Pattern::Spread,
            ..Self::ceiling(node, position)
        }
    }
}

/// Surface of a rigid part of the body.
#[derive(Clone, Debug)]
pub enum Body {
    Bus(Shell),
    Rail(Hull),
}

/// Rigid part of the body, for placing livery art.
#[derive(Clone, Debug)]
pub struct Section {
    pub node: usize,
    pub body: Body,
    pub offset: f32,
}

impl Section {
    /// Runs `f` with the surface of one face.
    pub fn on(&self, chart: Chart, f: impl FnOnce(&dyn Patch)) {
        let shell = match &self.body {
            Body::Bus(shell) => shell,
            Body::Rail(hull) => return hull.on(chart, f),
        };
        match chart {
            Chart::Right | Chart::Left => f(&shell.side_patch(chart == Chart::Right)),
            Chart::Front => f(&shell.front_patch()),
            Chart::Rear => f(&shell.rear_patch()),
            Chart::Roof => f(&Backward(Roof(shell))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CargoKind {
    Suitcase,
    /// A bag of skis, or skis alone, lying on the side.
    Skis,
    /// Snowboard, or another flat and wide item.
    Board,
}

/// Space for one item in a luggage bay.
#[derive(Clone, Copy, Debug)]
pub struct Cargo {
    /// Index into `VehicleSpec::luggage_doors`.
    pub door: usize,
    /// Middle of the bottom face, in body coordinates.
    pub position: Vec3,
    pub size: Vec3,
    pub kind: CargoKind,
}

/// Everything about a vehicle except the GPU copies.
#[derive(Clone, Debug, Default)]
pub struct VehicleModel {
    pub id: String,
    pub nodes: Vec<Node>,
    pub images: Vec<Image>,
    pub controls: Vec<Control>,
    pub screens: Vec<Screen>,
    pub mirrors: Vec<Mirror>,
    pub beams: Vec<Beam>,
    pub drives: Vec<Drive>,
    pub interior: Interior,
    pub cargo: Vec<Cargo>,
    /// Fleet numbers shown inside.
    pub tags: Vec<Tag>,
    /// The operator's eye, in body coordinates.
    pub eye: Vec3,
    /// Width and height of the windshield's UV rectangle, in meters.
    pub windshield: Vec2,
    /// Wiper pivots and blades in windshield coordinates, as
    /// `rtd_render::Wiper` wants them.
    pub wipers: Vec<WiperSpec>,
    pub length: f32,
    /// Set this before building meshes.
    pub sheet: Option<Sheet>,
    pub shells: Vec<Section>,
    pub areas: Vec<Area>,
    /// Nodes whose whole mesh is body paint, and takes the livery's material.
    pub painted: Vec<usize>,
    /// Set when door panels or folds share meshes.
    pub leaves: Option<Leaves>,
    /// What windows reflect while the cabin lights are on.
    pub cabin: Option<Cabin>,
    /// Rails of the finest level which has them.
    pub(crate) rails: Option<(Level, Vec<[Vec3; 2]>)>,
}

/// The lit cabin, as seen from a point near the operator.
#[derive(Clone, Debug)]
pub struct Cabin {
    pub image: Image,
    pub room: Room,
}

impl Cabin {
    /// Luminance of a white pixel: the diffusers of the ceiling lamps, dimmed
    /// as operators dim them to see out.
    pub(crate) const WHITE: f32 = 110.0;
}

/// Fleet number on a wall inside.
#[derive(Clone, Copy, Debug)]
pub struct Tag {
    pub node: usize,
    /// Center, in the node's coordinates.
    pub at: Vec3,
    pub normal: Vec3,
    pub height: f32,
    /// White digits instead of black ones.
    pub white: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct WiperSpec {
    pub node: usize,
    pub pivot: Vec2,
    pub blade: [f32; 2],
    /// Blade angles when parked and at the end of the stroke,
    /// counterclockwise from the glass's x axis.
    pub sweep: [f32; 2],
}

impl VehicleModel {
    pub(crate) fn finish(mut self) -> Self {
        self.interior.rails = self.rails.take().map_or(Vec::new(), |r| r.1);
        self
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    /// Adds a node, or returns the one an earlier pass added.
    pub fn node(&mut self, name: &str, parent: Option<usize>, local: Affine3A) -> usize {
        if let Some(i) = self.find(name) {
            return i;
        }
        assert!(parent.is_none_or(|p| p < self.nodes.len()));
        self.nodes.push(Node {
            name: name.into(),
            parent,
            local,
            meshes: Vec::new(),
        });
        self.nodes.len() - 1
    }

    pub fn drive(&mut self, node: usize, input: Input, path: Path) {
        self.drives.push(Drive { node, input, path });
    }

    /// Gives `node` a mesh at `level`.
    pub fn mesh(&mut self, node: usize, level: Level, f: impl FnOnce(&mut Builder)) {
        let mut b = Builder::new(level.detail());
        b.sheet = self.sheet;
        f(&mut b);
        if !b.rails.is_empty() {
            let rest = self.rest(node);
            let all = b.rails.iter();
            let all = all.map(|r| r.map(|p| rest.transform_point3(p)));
            let (first, rails) = self.rails.get_or_insert((level, Vec::new()));
            if *first == level {
                rails.extend(all);
            }
        }
        let (paint, rest) = split(simplify(tidy(b.mesh), level.tolerance()));
        if !rest.is_empty() {
            self.nodes[node].meshes.push((level, rest));
        }
        if !paint.is_empty() {
            let name = format!("{}.paint", self.nodes[node].name);
            let child = self.node(&name, Some(node), Affine3A::IDENTITY);
            self.nodes[child].meshes.push((level, paint));
            if !self.painted.contains(&child) {
                self.painted.push(child);
            }
        }
    }

    /// Adds to the mesh of `node` at `level`.
    pub fn extend(&mut self, node: usize, level: Level, mesh: MeshData) {
        let meshes = &mut self.nodes[node].meshes;
        match meshes.iter_mut().find(|(l, _)| *l == level) {
            Some((_, m)) => {
                m.append(&mesh, Affine3A::IDENTITY);
                *m = tidy(std::mem::take(m));
            }
            None => meshes.push((level, tidy(mesh))),
        }
    }

    /// Rest transform of a node in body coordinates.
    pub fn rest(&self, node: usize) -> Affine3A {
        let n = &self.nodes[node];
        match n.parent {
            Some(p) => self.rest(p) * n.local,
            None => n.local,
        }
    }

    pub fn bounds(&self) -> Bounds {
        self.nodes
            .iter()
            .enumerate()
            .flat_map(|(i, n)| {
                let xf = self.rest(i);
                n.meshes.first().map(|(_, m)| {
                    let pts: Vec<Vec3> = m
                        .positions
                        .iter()
                        .map(|&p| xf.transform_point3(p))
                        .collect();
                    Bounds::from_points(&pts)
                })
            })
            .fold(Bounds::EMPTY, Bounds::union)
    }

    pub(crate) fn radius(&self) -> f32 {
        self.bounds().radius().max(0.1)
    }

    /// Triangles drawn at `level`.  Parts without that level are not drawn.
    pub fn triangles(&self, level: Level) -> usize {
        self.nodes
            .iter()
            .flat_map(|n| &n.meshes)
            .filter(|(l, _)| *l == level)
            .map(|(_, m)| m.indices.len() / 3)
            .sum()
    }

    /// Uploads meshes, sharing `materials` from [`palette::register`].
    pub fn upload(&self, up: &Uploader, materials: &[MaterialId]) -> Model {
        let radius = self.radius();
        let mut out = Model::default();
        let panorama = self
            .cabin
            .as_ref()
            .map(|c| up.create_image(c.image.clone()));
        for (i, n) in self.nodes.iter().enumerate() {
            let windows = panorama.and_then(|image| self.windows(up, image, i));
            let mesh = (!n.meshes.is_empty()).then(|| {
                upload_levels(&n.meshes, radius, up, |_, m| {
                    let mut mesh = m.clone();
                    for s in &mut mesh.sections {
                        let id = s.material.0 as usize;
                        s.material = match &windows {
                            Some([side, _]) if id == Mat::Glass as usize => *side,
                            Some([_, front]) if id == Mat::Windshield as usize => *front,
                            _ => materials[id],
                        };
                    }
                    mesh
                })
            });
            out.node(n.name.clone(), n.parent, n.local, mesh);
        }
        out
    }

    /// Whether the node has windows.
    pub(crate) fn glazed(&self, node: usize) -> bool {
        self.nodes[node]
            .meshes
            .iter()
            .flat_map(|(_, m)| &m.sections)
            .any(|s| s.material.0 == Mat::Glass as u32 || s.material.0 == Mat::Windshield as u32)
    }

    /// Materials of the side windows and the windshield in one node, which
    /// reflect the cabin.  `None` where the node's axes are not the body's.
    fn windows(&self, up: &Uploader, image: TextureId, node: usize) -> Option<[MaterialId; 2]> {
        let cabin = self.cabin.as_ref()?;
        let rest = self.rest(node);
        let turned = !rest.matrix3.abs_diff_eq(glam::Mat3A::IDENTITY, 1e-3);
        if turned || !self.glazed(node) {
            return None;
        }
        let (at, r) = (Vec3::from(rest.translation), cabin.room);
        let room = Room {
            center: r.center - at,
            back: r.back - at.x,
            floor: r.floor - at.z,
            ceiling: r.ceiling - at.z,
            ..r
        };
        let all = palette::entries();
        Some([Mat::Glass, Mat::Windshield].map(|m| {
            up.add_material(&Material {
                emissive_map: Some(image),
                // Eyes focus on the road, past the reflection.
                emissive: [Cabin::WHITE * 0.2; 3],
                room: Some(room),
                ..all[m as usize].material.clone()
            })
        }))
    }

    /// Uploads the images and materials that only this vehicle type uses.
    pub fn materials(&self, up: &Uploader) -> Vec<MaterialId> {
        palette::register(up, &self.images)
    }

    /// Camera at the operator's eye for a vehicle at `position`.
    pub fn eye_position(&self, position: DVec3, orientation: Quat) -> DVec3 {
        position + (orientation * self.eye).as_dvec3()
    }
}

/// Uploads one part of a vehicle with a bounding sphere of `radius`, after
/// `finish` gives each level's mesh materials of the renderer.
pub(crate) fn upload_levels(
    meshes: &[(Level, MeshData)],
    radius: f32,
    up: &Uploader,
    finish: impl Fn(Level, &MeshData) -> MeshData,
) -> MeshHandle {
    // Parts switch detail together with the whole vehicle, although each is
    // measured by a smaller sphere.
    let all = meshes
        .iter()
        .fold(Bounds::EMPTY, |b, (_, m)| b.union(m.bounds()));
    let share = (all.radius() / radius).max(1e-4);
    let mut lods: Vec<Lod> = meshes
        .iter()
        .map(|(level, m)| Lod {
            mesh: finish(*level, m),
            screen_size: level.screen_size() * share,
        })
        .collect();
    // Stand-ins for distant views vanish up close.
    if meshes.first().is_some_and(|(l, _)| *l > Level::Near) {
        lods.insert(
            0,
            Lod {
                mesh: MeshData::new(),
                screen_size: Level::Near.screen_size() * share,
            },
        );
    }
    // What mirrors and shadows show of a cab fits the next level.
    let close = meshes.iter().filter(|(l, _)| *l == Level::Cab).count();
    up.upload_close_lods(&lods, close as u32)
}

/// Merges sections that share a material.
fn tidy(mut m: MeshData) -> MeshData {
    let mut groups: Vec<(MaterialId, Vec<u32>)> = Vec::new();
    let mut at: HashMap<MaterialId, usize> = HashMap::new();
    for s in &m.sections {
        let i = *at.entry(s.material).or_insert_with(|| {
            groups.push((s.material, Vec::new()));
            groups.len() - 1
        });
        groups[i]
            .1
            .extend_from_slice(&m.indices[s.indices.start as usize..s.indices.end as usize]);
    }
    m.indices.clear();
    m.sections.clear();
    for (id, idx) in groups {
        m.triangles(id, &idx);
    }
    m
}

/// Drops triangles while the surface stays within `tolerance` meters.
fn simplify(m: MeshData, tolerance: f32) -> MeshData {
    let bounds = Bounds::from_points(&m.positions);
    let size = (bounds.max - bounds.min).max_element();
    if tolerance <= 0.0 || m.indices.is_empty() {
        return m;
    }
    let adapter = VertexDataAdapter::new(bytemuck::cast_slice(&m.positions), 12, 0)
        .expect("positions are tightly packed");
    let tint = |c: [u8; 4]| Vec3::from_slice(&c.map(|c| c as f32 / 255.0));
    let attributes: Vec<[f32; 8]> = (0..m.positions.len())
        .map(|i| {
            let (n, uv, c) = (m.normals[i], m.uvs[i], tint(m.colors[i]));
            [n.x, n.y, n.z, uv.x, uv.y, c.x, c.y, c.z]
        })
        .collect();
    // Attribute errors count as a share of the mesh's size.
    let (n, c) = (tolerance / 0.35 / size, tolerance / 0.08 / size);
    let weights = [n, n, n, 0.3 / size, 0.3 / size, c, c, c];
    let free = vec![false; m.positions.len()];
    let mut out = MeshData::new();
    let mut at = HashMap::new();
    for s in &m.sections {
        let part = &m.indices[s.indices.start as usize..s.indices.end as usize];
        let kept = simplify_with_attributes_and_locks(
            part,
            &adapter,
            bytemuck::cast_slice(&attributes),
            &weights,
            32,
            &free,
            0,
            tolerance,
            SimplifyOptions::Prune | SimplifyOptions::ErrorAbsolute | SimplifyOptions::Permissive,
            None,
        );
        take(&mut out, &mut at, &m, s.material, &kept);
    }
    out
}

/// Copies triangles of `m`, and the vertices they need.
pub(crate) fn take(
    out: &mut MeshData,
    at: &mut HashMap<u32, u32>,
    m: &MeshData,
    material: MaterialId,
    indices: &[u32],
) {
    let indices: Vec<u32> = indices
        .iter()
        .map(|&i| {
            *at.entry(i).or_insert_with(|| {
                let i = i as usize;
                let j = out.vertex(m.positions[i], m.normals[i], m.uvs[i]);
                out.colors[j as usize] = m.colors[i];
                out.occlusion[j as usize] = m.occlusion[i];
                out.indoor[j as usize] = m.indoor[i];
                j
            })
        })
        .collect();
    out.triangles(material, &indices);
}

/// Triangles the center of whose bounds meets the condition, and the others.
pub(crate) fn cut(m: &MeshData, first: impl Fn(Vec3) -> bool) -> [MeshData; 2] {
    [true, false].map(|side| {
        let mut out = MeshData::new();
        let mut at = HashMap::new();
        for s in &m.sections {
            let part = &m.indices[s.indices.start as usize..s.indices.end as usize];
            let kept: Vec<u32> = part
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|t| {
                    let corners = t.map(|i| m.positions[i as usize]);
                    first(Bounds::from_points(&corners).center()) == side
                })
                .flatten()
                .copied()
                .collect();
            take(&mut out, &mut at, m, s.material, &kept);
        }
        out
    })
}

/// Separates body paint from the other materials.
fn split(m: MeshData) -> (MeshData, MeshData) {
    let paint = MaterialId(Mat::Paint as u32);
    if m.sections.iter().all(|s| s.material != paint) {
        return (MeshData::new(), m);
    }
    let part = |painted: bool| {
        let mut out = MeshData::new();
        let mut at = HashMap::new();
        for s in m
            .sections
            .iter()
            .filter(|s| (s.material == paint) == painted)
        {
            let part = &m.indices[s.indices.start as usize..s.indices.end as usize];
            take(&mut out, &mut at, &m, s.material, part);
        }
        out
    };
    (part(true), part(false))
}
