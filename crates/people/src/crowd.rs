use std::f32::consts::TAU;
use std::sync::Arc;

use glam::{Quat, Vec3};
use rtd_render::{Figure, Instance, InstanceId, PoseId, Scene, Transform};
use rustc_hash::FxHashMap;

use crate::actor::Actor;
use crate::character::Character;
use crate::props::{Joint, Model, Prop};
use crate::stage::Stage;

/// People drawn in a scene, by a number of the caller's choice, e.g.,
/// `RiderId`.
#[derive(Default)]
pub struct Crowd {
    people: FxHashMap<u64, Member>,
}

struct Member {
    actor: Actor,
    pose: PoseId,
    parts: [InstanceId; 2],
    /// Seconds since the last update, for those far away.
    waited: f32,
    phase: u32,
    pack: Option<InstanceId>,
    things: Vec<Thing>,
}

/// A prop in the scene.
struct Thing {
    prop: Prop,
    model: Arc<Model>,
    pieces: Vec<InstanceId>,
}

/// One person this frame.
pub struct Cast<'a> {
    pub id: u64,
    pub stage: Stage,
    /// Height of the floor below a point, both in the frame's axes.
    pub floor: &'a (dyn Fn(Vec3) -> f32 + Sync),
}

impl Crowd {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn contains(&self, id: u64) -> bool {
        self.people.contains_key(&id)
    }

    pub fn actor(&self, id: u64) -> Option<&Actor> {
        self.people.get(&id).map(|m| &m.actor)
    }

    pub fn add(&mut self, scene: &mut Scene, id: u64, character: Arc<Character>) {
        self.remove(scene, id);
        let actor = Actor::new(character, id);
        let pose = scene.add_pose(actor.palette());
        let c = &actor.character;
        let figure = Figure {
            pose,
            sky: 1.0,
            morphs: [0.0; 8],
            colors: c.colors,
        };
        let mut skinned = |mesh| {
            let mut i = Instance::new(mesh, actor.transform());
            i.visible = false;
            i.seed = (id % 1024) as f32 / 1024.0;
            i.figure = Some(figure);
            scene.add(i)
        };
        let parts = [c.head, c.body].map(&mut skinned);
        let pack = c.pack.map(skinned);
        let member = Member {
            actor,
            pose,
            parts,
            waited: f32::INFINITY,
            phase: id as u32,
            pack,
            things: Vec::new(),
        };
        self.people.insert(id, member);
    }

    pub fn remove(&mut self, scene: &mut Scene, id: u64) {
        if let Some(m) = self.people.remove(&id) {
            m.leave(scene);
        }
    }

    /// Removes everybody for whom `keep` is false.
    pub fn retain(&mut self, scene: &mut Scene, keep: impl Fn(u64) -> bool) {
        self.people.retain(|&id, m| {
            let stays = keep(id);
            if !stays {
                m.leave(scene);
            }
            stays
        });
    }

    /// Poses `cast`, and hands the poses to the scene.  `eye` is the
    /// camera's position; people far from the camera move at a lower rate.
    pub fn update(&mut self, scene: &mut Scene, cast: &[Cast], eye: glam::DVec3, dt: f32) {
        for c in cast {
            let Some(m) = self.people.get_mut(&c.id) else {
                continue;
            };
            let first = m.waited.is_infinite();
            m.waited = if first { 0.0 } else { m.waited + dt };
            m.phase = m.phase.wrapping_add(1);
            let away = (c.stage.frame.position + c.stage.position.as_dvec3()).distance(eye) as f32;
            let every = match away {
                d if d < 18.0 => 1,
                d if d < 45.0 => 2,
                d if d < 110.0 => 4,
                _ => 8,
            };
            if first || m.phase.is_multiple_of(every) {
                m.actor.update(&c.stage, c.floor, m.waited);
                m.waited = 0.0;
                scene.set_pose(m.pose, m.actor.palette());
            }
            let transform = m.actor.place(&c.stage);
            for part in m.parts {
                scene.set_transform(part, transform);
                let i = scene.instance_mut(part);
                i.visible = true;
                if let Some(f) = &mut i.figure {
                    f.morphs = m.actor.morphs();
                    f.sky = c.stage.sky;
                }
            }
            if let Some(pack) = m.pack {
                scene.set_transform(pack, transform);
                scene.instance_mut(pack).visible = m.actor.wears_pack();
            }
            m.draw_things(scene, transform);
        }
    }
}

impl Member {
    fn draw_things(&mut self, scene: &mut Scene, body: Transform) {
        let mut old = std::mem::take(&mut self.things);
        let (rolled, phase, going) = self.actor.motion();
        for (prop, local) in self.actor.props() {
            let thing = match old.iter().position(|t| t.prop == prop) {
                Some(i) => old.swap_remove(i),
                None => {
                    let model = self.actor.character.shop.model(prop);
                    let pieces = model
                        .pieces
                        .iter()
                        .map(|p| scene.add(Instance::new(p.mesh, body)))
                        .collect();
                    Thing {
                        prop,
                        model,
                        pieces,
                    }
                }
            };
            for (piece, &id) in thing.model.pieces.iter().zip(&thing.pieces) {
                let swing = (phase * TAU).sin() * going;
                let turn = match piece.joint {
                    Joint::Fixed => Quat::IDENTITY,
                    Joint::Wheel(r) => Quat::from_rotation_y(rolled / r % TAU),
                    // Dogs trot at twice the pace of their owners.
                    Joint::Leg(at) => {
                        Quat::from_rotation_y(-0.42 * going * ((phase * 2.0 + at) * TAU).sin())
                    }
                    Joint::Head => Quat::from_rotation_y(0.05 * swing),
                    Joint::Tail => Quat::from_rotation_z(0.25 * (phase * 2.0 * TAU).sin()),
                };
                let joint = Transform {
                    position: piece.pivot.as_dvec3(),
                    rotation: turn,
                    scale: Vec3::ONE,
                };
                scene.set_transform(id, chain(body, chain(local, joint)));
            }
            self.things.push(thing);
        }
        for t in old {
            for id in t.pieces {
                scene.remove(id);
            }
        }
    }

    fn leave(&self, scene: &mut Scene) {
        let things = self.things.iter().flat_map(|t| &t.pieces);
        for &part in self.parts.iter().chain(&self.pack).chain(things) {
            scene.remove(part);
        }
        scene.remove_pose(self.pose);
    }
}

fn chain(a: Transform, b: Transform) -> Transform {
    let shift = a.rotation * (b.position.as_vec3() * a.scale);
    Transform {
        position: a.position + shift.as_dvec3(),
        rotation: a.rotation * b.rotation,
        scale: a.scale * b.scale,
    }
}
