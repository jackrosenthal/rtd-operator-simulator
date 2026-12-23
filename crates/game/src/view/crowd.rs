//! Riders, on board and at stops.

use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use glam::{DVec3, Vec3};
use rtd_passengers::{Place, RiderId};
use rtd_people::{Appearance, Cast, Character, Crowd, Stage, Tailor};
use rtd_render::{Scene, Transform, Uploader};
use rustc_hash::FxHashMap;

use crate::sim::Sim;

const REACH: f64 = 250.0;
/// Characters made at once.
const MAKERS: usize = 3;

struct Known {
    character: Option<Arc<Character>>,
    /// Steps on the ground are relative to this point.
    ground: DVec3,
}

pub struct People {
    tailor: Option<Arc<Tailor>>,
    crowd: Crowd,
    known: FxHashMap<RiderId, Known>,
    waiting: Vec<(RiderId, Appearance)>,
    busy: usize,
    out: Sender<(RiderId, Arc<Character>)>,
    finished: Receiver<(RiderId, Arc<Character>)>,
}

impl People {
    pub fn new(up: &Uploader) -> Self {
        let (out, finished) = unbounded();
        let tailor = Tailor::new(up)
            .inspect_err(|e| tracing::error!("people cannot be drawn: {e:#}"))
            .ok();
        Self {
            tailor: tailor.map(Arc::new),
            crowd: Crowd::new(),
            known: FxHashMap::default(),
            waiting: Vec::new(),
            busy: 0,
            out,
            finished,
        }
    }

    pub fn clear(&mut self, scene: &mut Scene) {
        self.crowd.retain(scene, |_| false);
        self.known.clear();
        self.waiting.clear();
    }

    fn take(&mut self, scene: &mut Scene, id: RiderId, character: Arc<Character>) {
        self.busy -= 1;
        if let Some(k) = self.known.get_mut(&id) {
            k.character = Some(character.clone());
            self.crowd.add(scene, id.0, character);
        }
    }

    fn order(&mut self) {
        let Some(tailor) = &self.tailor else { return };
        while self.busy < MAKERS
            && let Some((id, looks)) = self.waiting.pop()
        {
            if !self.known.contains_key(&id) {
                continue;
            }
            let (tailor, out) = (tailor.clone(), self.out.clone());
            rayon::spawn_fifo(move || {
                let _ = out.send((id, Arc::new(tailor.make(&looks))));
            });
            self.busy += 1;
        }
    }

    /// Waits until everybody has a body.
    pub fn finish(&mut self, scene: &mut Scene) {
        self.order();
        while self.busy > 0
            && let Ok((id, c)) = self.finished.recv()
        {
            self.take(scene, id, c);
            self.order();
        }
    }

    pub fn update(&mut self, scene: &mut Scene, sim: &Sim, f: f64, eye: DVec3, dt: f32) {
        while let Ok((id, c)) = self.finished.try_recv() {
            self.take(scene, id, c);
        }
        let poses = sim.poses(f);
        let speaking = |id: RiderId| {
            sim.said.iter().any(|s| {
                s.rider == id && sim.time - s.time < 1.0 + s.speech.text.len() as f64 / 14.0
            })
        };
        let mut near = Vec::new();
        for r in sim.riders.riders() {
            let at = sim.rider_position(r);
            if at.distance(eye) > REACH {
                continue;
            }
            let k = self.known.entry(r.id).or_insert_with(|| {
                self.waiting.push((r.id, Appearance::of(&r.person)));
                Known {
                    character: None,
                    ground: at,
                }
            });
            let mut floor = 0.0;
            let frame = match r.place {
                Place::Ground { .. } => {
                    let world = sim.world.as_ref();
                    let hit = world.and_then(|w| w.ground_within(at.truncate(), at.z, 2.0));
                    floor = (hit.map_or(at.z, |h| h.z) - k.ground.z) as f32;
                    Transform::at(k.ground)
                }
                Place::Aboard { car, .. } => {
                    let (p, q) = poses[usize::from(car).min(poses.len() - 1)];
                    Transform::new(p, q.as_quat())
                }
            };
            let mut stage = Stage::of(r, frame);
            if let Place::Aboard { pos, .. } = r.place {
                floor = pos.z;
                let c = sim.comfort();
                stage.acceleration = Vec3::new(c.longitudinal as f32, c.lateral as f32, 0.0);
            } else {
                stage.position.z = floor;
            }
            stage.speaking = speaking(r.id);
            near.push((r.id.0, stage, move |_: Vec3| floor));
        }
        self.known.retain(|id, _| near.iter().any(|n| n.0 == id.0));
        self.crowd
            .retain(scene, |id| near.iter().any(|n| n.0 == id));
        self.order();
        let cast: Vec<Cast<'_>> = near
            .iter()
            .map(|(id, stage, floor)| Cast {
                id: *id,
                stage: stage.clone(),
                floor,
            })
            .collect();
        self.crowd.update(scene, &cast, eye, dt);
    }
}
