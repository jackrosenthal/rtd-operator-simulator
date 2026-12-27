use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Affine3A, DVec2, DVec3, Mat3, Quat, Vec2, Vec3};

use crate::environment::Environment;
use crate::light::{Light, LightId};
use crate::material::MaterialId;
use crate::mesh::MAX_MORPHS;
use crate::renderer::MeshHandle;
use crate::view::SecondaryView;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InstanceId(pub(crate) u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModelId(pub(crate) u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PoseId(pub(crate) u32);

#[derive(Clone, Copy, Debug)]
pub struct Transform {
    pub position: DVec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::at(DVec3::ZERO)
    }
}

impl Transform {
    pub fn at(position: DVec3) -> Self {
        Self {
            position,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }

    pub fn new(position: DVec3, rotation: Quat) -> Self {
        Self {
            rotation,
            ..Self::at(position)
        }
    }

    /// `heading` in radians counterclockwise from east.
    pub fn heading(position: DVec3, heading: f32) -> Self {
        Self::new(position, Quat::from_rotation_z(heading))
    }
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub mesh: MeshHandle,
    pub transform: Transform,
    /// Linear color for materials with `tint_slot` 0.
    pub tint: [f32; 3],
    /// 0..1; varies window lighting, grime, and wind phase.
    pub seed: f32,
    /// Multiplies the materials' emissive luminance; 0 turns lamps off.
    pub emissive: f32,
    /// 0..1; adds to the materials' grime.
    pub dirt: f32,
    pub cast_shadows: bool,
    pub visible: bool,
    /// Replaces every material of the mesh.
    pub material: Option<MaterialId>,
    /// Pose and colors for a mesh with a [`Skin`](crate::Skin).
    pub figure: Option<Figure>,
}

impl Instance {
    pub fn new(mesh: MeshHandle, transform: Transform) -> Self {
        Self {
            mesh,
            transform,
            tint: [1.0; 3],
            seed: 0.0,
            emissive: 1.0,
            dirt: 0.0,
            cast_shadows: true,
            visible: true,
            material: None,
            figure: None,
        }
    }
}

/// Per-person parameters.  Several figures may share one pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figure {
    pub pose: PoseId,
    /// Share of the sky's light which reaches the figure: 1 outdoors, and
    /// less indoors.
    pub sky: f32,
    /// 0..1 weights for `Skin::morphs`.
    pub morphs: [f32; MAX_MORPHS],
    /// Linear colors for tint slots 1 to 7, e.g., skin, hair, and clothing.
    pub colors: [[f32; 3]; 7],
}

impl Figure {
    pub fn new(pose: PoseId) -> Self {
        Self {
            pose,
            sky: 1.0,
            morphs: [0.0; MAX_MORPHS],
            colors: [[1.0; 3]; 7],
        }
    }
}

/// Hierarchy of rigid parts, e.g., a vehicle body with doors and wheels.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub nodes: Vec<ModelNode>,
}

#[derive(Clone, Debug)]
pub struct ModelNode {
    pub name: String,
    /// Index of an earlier node.
    pub parent: Option<usize>,
    /// Rest transform relative to the parent.
    pub local: Affine3A,
    pub mesh: Option<MeshHandle>,
}

impl Model {
    /// Adds a node and returns the index.
    pub fn node(
        &mut self,
        name: impl Into<String>,
        parent: Option<usize>,
        local: Affine3A,
        mesh: Option<MeshHandle>,
    ) -> usize {
        let ix = self.nodes.len();
        assert!(parent.is_none_or(|p| p < ix), "parents precede children");
        self.nodes.push(ModelNode {
            name: name.into(),
            parent,
            local,
            mesh,
        });
        ix
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }
}

/// The windshield that wipers clear.  Lengths in meters from the glass's
/// lower-left corner as UVs run; angles counterclockwise from the +u axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Windshield {
    pub size: Vec2,
    pub wipers: [Option<Wiper>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wiper {
    pub pivot: Vec2,
    /// Distances from the pivot where the blade starts and ends.
    pub blade: [f32; 2],
    pub angle: f32,
}

impl Default for Windshield {
    fn default() -> Self {
        Self {
            size: Vec2::new(2.3, 1.4),
            wipers: [None; 2],
        }
    }
}

/// Mist behind a vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spray {
    /// Where the tires leave the mist, near the road.
    pub position: DVec3,
    /// From there to where the mist has thinned out, in meters.
    pub trail: Vec3,
    pub radius: f32,
    /// Share of light lost per meter at the thickest.
    pub density: f32,
}

/// Everything to draw.  Retained: add instances once, then update what
/// changes.  Motion between two rendered frames drives motion vectors.
#[derive(Default)]
pub struct Scene {
    pub environment: Environment,
    pub windshield: Windshield,
    /// Rendered before the main view, e.g., mirrors.
    pub views: Vec<SecondaryView>,
    /// Water thrown up from wet roads.  Set anew every frame.
    pub spray: Vec<Spray>,
    /// Meters from the ground to a flying camera, which sees shadows and the light
    /// of lamps farther away.  0 suits every camera at a street.
    pub aloft: f32,
    pub(crate) slots: Vec<Slot>,
    free: Vec<u32>,
    pub(crate) dirty: Vec<u32>,
    /// Where something moved for the first time since the last frame.
    pub(crate) stirred: Vec<DVec3>,
    models: Vec<Option<ModelInstance>>,
    free_models: Vec<u32>,
    dirty_models: Vec<u32>,
    pub(crate) lights: Vec<Option<Light>>,
    /// Positions and ranges of fixed lamps that came or went.
    pub(crate) relit: Vec<(DVec2, f32)>,
    free_lights: Vec<u32>,
    pub(crate) poses: Vec<Pose>,
    free_poses: Vec<u32>,
    pub(crate) lines: Vec<DebugLine>,
    /// Set by [`Scene::cut`].
    pub(crate) cut: bool,
    pub(crate) id: SceneId,
    /// Names what is added from now on in [`Renderer::costs`](crate::Renderer::costs).
    pub label: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SceneId(u64);

impl Default for SceneId {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

pub(crate) struct Slot {
    pub alive: bool,
    pub label: &'static str,
    pub inst: Instance,
    pub position: DVec3,
    pub matrix: Mat3,
    pub prev_position: DVec3,
    pub prev_matrix: Mat3,
    /// Has moved since the scene got it, or belongs to a person.
    pub moves: bool,
    queued: bool,
}

pub(crate) struct Pose {
    pub bones: Vec<Affine3A>,
    pub alive: bool,
    /// Changed since the last render.
    pub changed: bool,
}

struct ModelInstance {
    transform: Transform,
    nodes: Vec<NodeState>,
    queued: bool,
}

struct NodeState {
    parent: Option<usize>,
    local: Affine3A,
    /// Relative to the model's transform.
    world: Affine3A,
    visible: bool,
    instance: Option<InstanceId>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DebugLine {
    pub a: DVec3,
    pub b: DVec3,
    pub color: [f32; 4],
}

fn claim<T>(items: &mut Vec<T>, free: &mut Vec<u32>, value: T) -> u32 {
    match free.pop() {
        Some(i) => {
            items[i as usize] = value;
            i
        }
        None => {
            items.push(value);
            items.len() as u32 - 1
        }
    }
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, inst: Instance) -> InstanceId {
        let position = inst.transform.position;
        let matrix = matrix(&inst.transform);
        let moves = inst.figure.is_some();
        let i = claim(
            &mut self.slots,
            &mut self.free,
            Slot {
                alive: true,
                label: self.label,
                inst,
                position,
                matrix,
                prev_position: position,
                prev_matrix: matrix,
                moves,
                queued: false,
            },
        );
        self.touch(i);
        InstanceId(i)
    }

    pub fn remove(&mut self, id: InstanceId) {
        let slot = &mut self.slots[id.0 as usize];
        if slot.alive {
            slot.alive = false;
            self.free.push(id.0);
            self.touch(id.0);
        }
    }

    pub fn instance(&self, id: InstanceId) -> &Instance {
        &self.slots[id.0 as usize].inst
    }

    /// Edits an instance; use [`Scene::set_transform`] to move one.
    pub fn instance_mut(&mut self, id: InstanceId) -> &mut Instance {
        self.touch(id.0);
        &mut self.slots[id.0 as usize].inst
    }

    pub fn set_transform(&mut self, id: InstanceId, transform: Transform) {
        let slot = &mut self.slots[id.0 as usize];
        slot.inst.transform = transform;
        slot.position = transform.position;
        slot.matrix = matrix(&transform);
        self.touch(id.0);
    }

    fn touch(&mut self, i: u32) {
        let slot = &mut self.slots[i as usize];
        if !slot.queued {
            slot.queued = true;
            self.dirty.push(i);
        }
    }

    pub fn add_model(&mut self, model: &Model, transform: Transform) -> ModelId {
        let nodes = model
            .nodes
            .iter()
            .map(|n| NodeState {
                parent: n.parent,
                local: n.local,
                world: Affine3A::IDENTITY,
                visible: true,
                instance: n.mesh.map(|m| self.add(Instance::new(m, transform))),
            })
            .collect();
        let i = claim(
            &mut self.models,
            &mut self.free_models,
            Some(ModelInstance {
                transform,
                nodes,
                queued: false,
            }),
        );
        self.update_model(i, true);
        ModelId(i)
    }

    pub fn remove_model(&mut self, id: ModelId) {
        if let Some(m) = self.models[id.0 as usize].take() {
            for n in m.nodes {
                if let Some(i) = n.instance {
                    self.remove(i);
                }
            }
            self.free_models.push(id.0);
        }
    }

    pub fn set_model_transform(&mut self, id: ModelId, transform: Transform) {
        self.model_mut(id).transform = transform;
    }

    /// Replaces a node's transform relative to the parent node.
    pub fn set_node(&mut self, id: ModelId, node: usize, local: Affine3A) {
        self.model_mut(id).nodes[node].local = local;
    }

    /// Shows or hides a node, and the node's children.
    pub fn set_node_visible(&mut self, id: ModelId, node: usize, visible: bool) {
        self.model_mut(id).nodes[node].visible = visible;
    }

    /// The instance that draws `node`, for tints and lamps.
    pub fn node_instance(&self, id: ModelId, node: usize) -> Option<InstanceId> {
        self.models[id.0 as usize].as_ref()?.nodes[node].instance
    }

    /// World position and rotation-scale of a node.
    pub fn node_world(&self, id: ModelId, node: usize) -> (DVec3, Mat3) {
        let m = self.models[id.0 as usize]
            .as_ref()
            .expect("model was removed");
        let mut world = m.nodes[node].local;
        let mut parent = m.nodes[node].parent;
        while let Some(p) = parent {
            world = m.nodes[p].local * world;
            parent = m.nodes[p].parent;
        }
        place(&m.transform, world)
    }

    fn model_mut(&mut self, id: ModelId) -> &mut ModelInstance {
        let m = self.models[id.0 as usize]
            .as_mut()
            .expect("model was removed");
        if !m.queued {
            m.queued = true;
            self.dirty_models.push(id.0);
        }
        m
    }

    fn update_model(&mut self, i: u32, teleport: bool) {
        let Some(mut m) = self.models[i as usize].take() else {
            return;
        };
        m.queued = false;
        let mut shown = vec![true; m.nodes.len()];
        for n in 0..m.nodes.len() {
            let (parent, on) = match m.nodes[n].parent {
                Some(p) => (m.nodes[p].world, shown[p]),
                None => (Affine3A::IDENTITY, true),
            };
            shown[n] = on && m.nodes[n].visible;
            m.nodes[n].world = parent * m.nodes[n].local;
            if let Some(id) = m.nodes[n].instance {
                let (position, matrix) = place(&m.transform, m.nodes[n].world);
                let slot = &mut self.slots[id.0 as usize];
                if slot.position != position
                    || slot.matrix != matrix
                    || slot.inst.visible != shown[n]
                {
                    slot.position = position;
                    slot.matrix = matrix;
                    slot.inst.visible = shown[n];
                    slot.inst.transform.position = position;
                    if teleport {
                        slot.prev_position = position;
                        slot.prev_matrix = matrix;
                    }
                    self.touch(id.0);
                }
            }
        }
        self.models[i as usize] = Some(m);
    }

    pub fn add_light(&mut self, light: Light) -> LightId {
        self.relight(&light);
        LightId(claim(&mut self.lights, &mut self.free_lights, Some(light)))
    }

    fn relight(&mut self, light: &Light) {
        if light.fixed.is_some() {
            self.relit.push((light.position.truncate(), light.range));
        }
    }

    pub fn light_mut(&mut self, id: LightId) -> &mut Light {
        self.lights[id.0 as usize]
            .as_mut()
            .expect("light was removed")
    }

    pub fn remove_light(&mut self, id: LightId) {
        if let Some(light) = self.lights[id.0 as usize].take() {
            self.relight(&light);
            self.free_lights.push(id.0);
        }
    }

    /// Adds a pose.  Each bone maps the mesh's rest space to the posed mesh
    /// space, i.e., the joint's transform times the inverse bind transform.
    pub fn add_pose(&mut self, bones: &[Affine3A]) -> PoseId {
        PoseId(claim(
            &mut self.poses,
            &mut self.free_poses,
            Pose {
                bones: bones.to_vec(),
                alive: true,
                changed: true,
            },
        ))
    }

    /// Updates a pose; keep the bone count constant.
    pub fn set_pose(&mut self, id: PoseId, bones: &[Affine3A]) {
        let pose = &mut self.poses[id.0 as usize];
        pose.bones.clear();
        pose.bones.extend_from_slice(bones);
        pose.changed = true;
    }

    pub fn remove_pose(&mut self, id: PoseId) {
        let pose = &mut self.poses[id.0 as usize];
        if pose.alive {
            pose.alive = false;
            self.free_poses.push(id.0);
        }
    }

    /// Draws a line for one frame, on top of the scene.  `color` is linear
    /// RGBA.
    pub fn debug_line(&mut self, a: DVec3, b: DVec3, color: [f32; 4]) {
        self.lines.push(DebugLine { a, b, color });
    }

    /// Call when the camera jumps, to discard temporal history.
    pub fn cut(&mut self) {
        self.cut = true;
    }

    /// Marks everything as changed, for a renderer which drew another scene.
    pub(crate) fn touch_all(&mut self) {
        for i in 0..self.slots.len() as u32 {
            self.touch(i);
        }
        for p in &mut self.poses {
            p.changed = true;
        }
    }

    /// Applies model changes and takes the list of changed instances.
    pub(crate) fn flush(&mut self) -> Vec<u32> {
        for i in std::mem::take(&mut self.dirty_models) {
            self.update_model(i, false);
        }
        let dirty = std::mem::take(&mut self.dirty);
        self.stirred.clear();
        for &i in &dirty {
            let slot = &mut self.slots[i as usize];
            slot.queued = false;
            let moved = slot.position != slot.prev_position || slot.matrix != slot.prev_matrix;
            if moved && !slot.moves {
                slot.moves = true;
                self.stirred.push(slot.prev_position);
            }
            if slot.position.distance_squared(slot.prev_position) > 400.0 {
                slot.prev_position = slot.position;
                slot.prev_matrix = slot.matrix;
            }
        }
        dirty
    }

    /// After uploading: instances that moved need one more upload, with the
    /// previous transform caught up.
    pub(crate) fn settle(&mut self, uploaded: &[u32]) {
        for &i in uploaded {
            let slot = &mut self.slots[i as usize];
            if slot.position != slot.prev_position || slot.matrix != slot.prev_matrix {
                slot.prev_position = slot.position;
                slot.prev_matrix = slot.matrix;
                self.touch(i);
            }
        }
    }

    pub(crate) fn light_world(&self, light: &Light) -> (DVec3, Option<Mat3>) {
        match light.attached {
            Some((model, node)) if self.models[model.0 as usize].is_some() => {
                let (p, m) = self.node_world(model, node);
                (p + (m * light.position.as_vec3()).as_dvec3(), Some(m))
            }
            _ => (light.position, None),
        }
    }
}

fn matrix(t: &Transform) -> Mat3 {
    let r = Mat3::from_quat(t.rotation);
    Mat3::from_cols(
        r.x_axis * t.scale.x,
        r.y_axis * t.scale.y,
        r.z_axis * t.scale.z,
    )
}

fn place(root: &Transform, node: Affine3A) -> (DVec3, Mat3) {
    let m = matrix(root);
    let offset = m * Vec3::from(node.translation);
    (
        root.position + offset.as_dvec3(),
        m * Mat3::from(node.matrix3),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn children_follow_and_hide_with_parents() {
        let mut model = Model::default();
        let mesh = Some(MeshHandle(0));
        let hinge = model.node(
            "door",
            None,
            Affine3A::from_translation(Vec3::new(1.0, 0.0, 0.0)),
            mesh,
        );
        let handle = model.node(
            "handle",
            Some(hinge),
            Affine3A::from_translation(Vec3::new(0.5, 0.0, 0.0)),
            mesh,
        );
        let mut scene = Scene::new();
        let id = scene.add_model(&model, Transform::at(DVec3::new(1e5, 0.0, 0.0)));
        scene.set_node(
            id,
            hinge,
            Affine3A::from_rotation_translation(
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                Vec3::X,
            ),
        );
        scene.set_node_visible(id, hinge, false);
        scene.flush();
        let i = scene.node_instance(id, handle).unwrap();
        let slot = &scene.slots[i.0 as usize];
        assert!(slot.position.distance(DVec3::new(100_001.0, 0.5, 0.0)) < 1e-4);
        assert!(!slot.inst.visible);
    }

    #[test]
    fn instances_count_as_moving_from_the_first_move_on() {
        let mut scene = Scene::new();
        let id = scene.add(Instance::new(MeshHandle(0), Transform::default()));
        let frame = |scene: &mut Scene| {
            let dirty = scene.flush();
            scene.settle(&dirty);
            (scene.slots[id.0 as usize].moves, scene.stirred.len())
        };
        assert_eq!(frame(&mut scene), (false, 0));
        scene.set_transform(id, Transform::at(DVec3::X));
        assert_eq!(frame(&mut scene), (true, 1));
        assert_eq!(frame(&mut scene), (true, 0));
    }

    #[test]
    fn moved_instances_settle_after_one_extra_frame() {
        let mut scene = Scene::new();
        let id = scene.add(Instance::new(MeshHandle(0), Transform::default()));
        let d = scene.flush();
        scene.settle(&d);
        scene.set_transform(id, Transform::at(DVec3::X));
        let d = scene.flush();
        assert_eq!(scene.slots[0].prev_position, DVec3::ZERO);
        scene.settle(&d);
        let d = scene.flush();
        assert_eq!((d.len(), scene.slots[0].prev_position), (1, DVec3::X));
        scene.settle(&d);
        assert!(scene.flush().is_empty());
    }
}
