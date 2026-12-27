use std::f32::consts::TAU;
use std::sync::Arc;

use glam::{Affine3A, Mat3, Quat, Vec3};
use rtd_render::{Figure, Instance, InstanceId, PoseId, Scene, Transform};
use rustc_hash::FxHashMap;

use crate::actor::Actor;
use crate::bones::{BONES, Bone};
use crate::character::{Character, Tailor};
use crate::chores;
use crate::props::{Joint, Model, Prop};
use crate::stage::Stage;

/// People drawn in a scene, by a number of the caller's choice, e.g.,
/// `RiderId`.
#[derive(Default)]
pub struct Crowd {
    people: FxHashMap<u64, Member>,
    loose: FxHashMap<u64, Thing>,
    /// Above 1, people move at a lower rate from closer on.  Matches
    /// `Settings::lod_bias`.
    pub thrift: f32,
}

struct Member {
    actor: Actor,
    pose: PoseId,
    body: InstanceId,
    /// Seconds since the last update, for those far away.
    waited: f32,
    things: Vec<Thing>,
}

/// A prop in the scene.
struct Thing {
    prop: Prop,
    model: Arc<Model>,
    pieces: Vec<InstanceId>,
    /// Of the people among the pieces.
    poses: Vec<PoseId>,
}

impl Thing {
    fn new(scene: &mut Scene, prop: Prop, model: Arc<Model>, at: Transform) -> Self {
        let mut poses = Vec::new();
        let add = |p: &crate::props::Piece| {
            let mut i = Instance::new(p.mesh, at);
            if let Some(colors) = p.colors {
                let pose = scene.add_pose(&[Affine3A::IDENTITY]);
                poses.push(pose);
                i.figure = Some(Figure {
                    colors,
                    ..Figure::new(pose)
                });
            }
            scene.add(i)
        };
        let pieces = model.pieces.iter().map(add).collect();
        Self {
            prop,
            model,
            pieces,
            poses,
        }
    }

    fn leave(&self, scene: &mut Scene) {
        self.pieces.iter().for_each(|&p| scene.remove(p));
        self.poses.iter().for_each(|&p| scene.remove_pose(p));
    }
}

/// Where a bag's prop goes on the ground.  `at` turns x to the direction
/// which whoever set the bag down faced.
pub fn on_ground(prop: Prop, at: Transform) -> Transform {
    chain(at, chores::lying(prop).transform())
}

/// Where a bag's prop goes in a bay.  `at` is the middle of the opening's
/// lower edge, with x into the bay; `nth` counts from the bag loaded last, and
/// `mixed` says that the bay holds both cases and long bags.
pub fn in_bay(prop: Prop, at: Transform, nth: usize, mixed: bool) -> Transform {
    chain(at, chores::stowed(prop, nth, mixed).transform())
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
        let pose = scene.add_pose(&bones(&actor));
        let c = &actor.character;
        let mut i = Instance::new(c.mesh, actor.transform());
        i.visible = false;
        i.seed = (id % 1024) as f32 / 1024.0;
        i.figure = Some(Figure {
            pose,
            sky: 1.0,
            morphs: [0.0; 8],
            colors: c.colors,
        });
        let member = Member {
            body: scene.add(i),
            actor,
            pose,
            waited: f32::INFINITY,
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

    /// Shows the props which nobody holds, each by a number of the caller's
    /// choice, and removes all others.
    pub fn lay_out(
        &mut self,
        scene: &mut Scene,
        tailor: &Tailor,
        props: &[(u64, Prop, Transform)],
    ) {
        self.loose.retain(|id, t| {
            let stays = props.iter().any(|p| p.0 == *id && p.1 == t.prop);
            if !stays {
                t.leave(scene);
            }
            stays
        });
        for &(id, prop, at) in props {
            let thing = self
                .loose
                .entry(id)
                .or_insert_with(|| Thing::new(scene, prop, tailor.prop(prop), at));
            for (piece, &id) in thing.model.pieces.iter().zip(&thing.pieces) {
                scene.set_transform(id, chain(at, Transform::at(piece.pivot.as_dvec3())));
            }
        }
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
            let away = (c.stage.frame.position + c.stage.position.as_dvec3()).distance(eye) as f32;
            // In seconds, since frames may be long already.
            let every = match away * self.thrift.max(1.0) {
                d if d < 45.0 => 0.0,
                d if d < 110.0 => 1.0 / 30.0,
                _ => 1.0 / 15.0,
            };
            if first || m.waited + dt * 0.5 >= every {
                m.actor.update(&c.stage, c.floor, m.waited);
                // Not everybody in the same frame.
                m.waited = if first {
                    every * (c.id % 4) as f32 / 4.0
                } else {
                    0.0
                };
                scene.set_pose(m.pose, &bones(&m.actor));
            }
            let transform = m.actor.place(&c.stage);
            scene.set_transform(m.body, transform);
            let i = scene.instance_mut(m.body);
            i.visible = true;
            if let Some(f) = &mut i.figure {
                f.morphs = m.actor.morphs();
                f.sky = c.stage.sky;
            }
            m.draw_things(scene, transform, c.stage.sky);
        }
    }
}

impl Member {
    fn draw_things(&mut self, scene: &mut Scene, body: Transform, sky: f32) {
        let mut old = std::mem::take(&mut self.things);
        let (rolled, phase, going) = self.actor.motion();
        for (prop, local) in self.actor.props() {
            let thing = match old.iter().position(|t| t.prop == prop) {
                Some(i) => old.swap_remove(i),
                None => {
                    let model = self.actor.character.shop.model(prop);
                    Thing::new(scene, prop, model, body)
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
                let figure = &mut scene.instance_mut(id).figure;
                if piece.colors.is_none() {
                    // Only figures can have less light than the open air.
                    let pose = self.pose;
                    *figure = (sky < 1.0).then(|| Figure::new(pose));
                }
                if let Some(f) = figure {
                    f.sky = sky;
                }
            }
            self.things.push(thing);
        }
        for t in old {
            t.leave(scene);
        }
    }

    fn leave(&self, scene: &mut Scene) {
        self.things.iter().for_each(|t| t.leave(scene));
        scene.remove(self.body);
        scene.remove_pose(self.pose);
    }
}

/// The pose, and the joint of the backpack, which shrinks to a point when the
/// pack is off.
fn bones(actor: &Actor) -> [Affine3A; BONES + 1] {
    let palette = actor.palette();
    std::array::from_fn(|i| match i {
        BONES if actor.wears_pack() => palette[Bone::Chest as usize],
        BONES => Affine3A::from_mat3(Mat3::ZERO),
        _ => palette[i],
    })
}

fn chain(a: Transform, b: Transform) -> Transform {
    let shift = a.rotation * (b.position.as_vec3() * a.scale);
    Transform {
        position: a.position + shift.as_dvec3(),
        rotation: a.rotation * b.rotation,
        scale: a.scale * b.scale,
    }
}
