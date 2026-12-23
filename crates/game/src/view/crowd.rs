//! Riders on board and at stops, and people who pass by.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use glam::{DVec3, Quat, Vec3};
use rtd_passengers::{ActivityKind, Gaze, Mobility, Place, Rider, RiderId};
use rtd_people::{
    ABOARD, Appearance, Cast, Character, Crowd, Grip, Kind, Prop, SeatShape, Stage, Tailor, Task,
};
use rtd_render::{Scene, Transform, Uploader};
use rtd_traffic::{Walker, WalkerKind, With};
use rustc_hash::{FxHashMap, FxHashSet};

use super::fleet::{Driver, Post};
use crate::sim::{PLAYER, Sim};

const REACH: f64 = 250.0;
/// Passersby show within this distance, the nearest ones first.
const PASSING: f64 = 160.0;
const PASSERSBY: usize = 90;
/// Passersby of one kind share this many bodies.
const VARIETY: u64 = 24;
/// Sets passersby apart from riders.
const WALKER: u64 = 1 << 40;
/// Sets operators apart from riders and passersby.
const OPERATOR: u64 = 1 << 41;
/// Characters made at once.
const MAKERS: usize = 3;

/// Whom to make.
enum Order {
    Rider(RiderId, Box<Appearance>),
    /// Id, kind, seed, and warmth of the clothes.
    Shared(u64, Kind, u64, f32),
}

struct Known {
    /// Steps on the ground are relative to this point.
    ground: DVec3,
}

pub struct People {
    tailor: Option<Arc<Tailor>>,
    crowd: Crowd,
    known: FxHashMap<RiderId, Known>,
    /// Passersby, and the frame which each walks in.
    walkers: FxHashMap<u64, DVec3>,
    waiting: Vec<Order>,
    busy: usize,
    out: Sender<(u64, Arc<Character>)>,
    finished: Receiver<(u64, Arc<Character>)>,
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
            walkers: FxHashMap::default(),
            waiting: Vec::new(),
            busy: 0,
            out,
            finished,
        }
    }

    pub fn clear(&mut self, scene: &mut Scene) {
        self.crowd.retain(scene, |_| false);
        self.known.clear();
        self.walkers.clear();
        self.waiting.clear();
    }

    fn take(&mut self, scene: &mut Scene, id: u64, character: Arc<Character>) {
        self.busy -= 1;
        if self.walkers.contains_key(&id) || self.known.contains_key(&RiderId(id)) {
            self.crowd.add(scene, id, character);
        }
    }

    fn order(&mut self) {
        let Some(tailor) = &self.tailor else { return };
        while self.busy < MAKERS
            && let Some(order) = self.waiting.pop()
        {
            let wanted = match &order {
                Order::Rider(id, _) => self.known.contains_key(id),
                Order::Shared(id, ..) => self.walkers.contains_key(id),
            };
            if !wanted {
                continue;
            }
            let (tailor, out) = (tailor.clone(), self.out.clone());
            rayon::spawn_fifo(move || {
                let made = match order {
                    Order::Rider(id, looks) => (id.0, Arc::new(tailor.make(&looks))),
                    Order::Shared(id, kind, seed, warmth) => {
                        (id, tailor.pick(kind, seed, VARIETY, warmth))
                    }
                };
                let _ = out.send(made);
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

    pub fn update(
        &mut self,
        scene: &mut Scene,
        sim: &Sim,
        f: f64,
        eye: DVec3,
        drivers: &[Driver],
        dt: f32,
    ) {
        while let Ok((id, c)) = self.finished.try_recv() {
            self.take(scene, id, c);
        }
        let poses = sim.poses(f);
        let speaking = |id: RiderId| {
            sim.said.iter().any(|s| {
                s.rider == id && sim.time - s.time < 1.0 + s.speech.text.len() as f64 / 14.0
            })
        };
        let elbow = if sim.foot.is_some() { 0.85 } else { 0.55 };
        let mut near = Vec::new();
        for r in sim.riders.riders() {
            let at = sim.rider_position(r);
            // The camera takes the place of whoever is there.
            let inside =
                (eye - at).truncate().length() < elbow && (-1.0..3.5).contains(&(eye - at).z);
            if at.distance(eye) > REACH || inside {
                continue;
            }
            let k = self.known.entry(r.id).or_insert_with(|| {
                let looks = Box::new(Appearance::of(&r.person));
                self.waiting.push(Order::Rider(r.id, looks));
                Known { ground: at }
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
            attend(&mut stage, r, sim);
            near.push((r.id.0, stage, floor));
        }
        self.pass_by(sim, f, eye, &mut near);
        for d in drivers {
            self.drive(d, &mut near);
        }
        let ids: FxHashSet<u64> = near.iter().map(|n| n.0).collect();
        self.known.retain(|id, _| ids.contains(&id.0));
        self.walkers
            .retain(|id, _| *id < OPERATOR || ids.contains(id));
        self.crowd.retain(scene, |id| ids.contains(&id));
        self.order();
        let floors: Vec<_> = near.iter().map(|n| (n.2, move |_: Vec3| n.2)).collect();
        let cast: Vec<Cast<'_>> = near
            .iter()
            .zip(&floors)
            .map(|((id, stage, _), (_, floor))| Cast {
                id: *id,
                stage: stage.clone(),
                floor,
            })
            .collect();
        self.crowd.update(scene, &cast, eye, dt);
    }

    /// Adds the people on the sidewalks near `eye`.
    fn pass_by(&mut self, sim: &Sim, f: f64, eye: DVec3, near: &mut Vec<(u64, Stage, f32)>) {
        let Some(street) = &sim.street else { return };
        let mut walkers: Vec<(f64, &Walker)> = street
            .traffic
            .walkers()
            .iter()
            .filter(|w| w.presence > 0.3)
            .map(|w| (w.position.distance(eye), w))
            .filter(|w| w.0 < PASSING)
            .collect();
        walkers.sort_by(|a, b| a.0.total_cmp(&b.0));
        walkers.truncate(PASSERSBY);
        // Freezing weather calls for all layers.
        let warmth = ((15.0 - sim.weather.temperature(sim.time)) / 25.0).clamp(0.0, 1.0);
        let known = &mut self.walkers;
        for (_, w) in &walkers {
            let id = WALKER + u64::from(w.id.0);
            known.entry(id).or_insert_with(|| {
                let kind = kind(w.kind);
                self.waiting
                    .push(Order::Shared(id, kind, u64::from(w.look), warmth));
                w.position
            });
        }
        let ids: FxHashSet<u64> = walkers
            .iter()
            .map(|w| WALKER + u64::from(w.1.id.0))
            .collect();
        known.retain(|id, _| *id >= OPERATOR || ids.contains(id));
        for (_, w) in walkers {
            let id = WALKER + u64::from(w.id.0);
            let ground = known[&id];
            let (p, heading) = w.at(f);
            let mut stage = Stage::standing(Transform::at(ground));
            stage.position = (p - ground).as_vec3();
            stage.facing = heading as f32;
            stage.speed = w.speed as f32;
            stage.activity = match w.with {
                _ if w.speed < 0.1 => ActivityKind::Stand,
                With::ManualWheelchair | With::PowerWheelchair => ActivityKind::Roll,
                _ if w.kind == WalkerKind::Jogger => ActivityKind::Run,
                _ => ActivityKind::Walk,
            };
            stage.mobility = match w.with {
                With::ManualWheelchair => Mobility::ManualWheelchair,
                With::PowerWheelchair => Mobility::PowerWheelchair,
                With::Cane => Mobility::Cane,
                _ => Mobility::Unaided,
            };
            let color = [[44, 62, 92], [120, 40, 44], [70, 72, 78]][w.look as usize % 3];
            stage.props = match w.with {
                With::Stroller => vec![Prop::Stroller { color, baby: true }],
                With::WhiteCane => vec![Prop::WhiteCane],
                With::Dog => vec![Prop::ServiceDog],
                _ => Vec::new(),
            };
            let floor = stage.position.z;
            near.push((id, stage, floor));
        }
    }

    /// Shows an operator at work.
    fn drive(&mut self, driver: &Driver, near: &mut Vec<(u64, Stage, f32)>) {
        let id = OPERATOR + driver.id;
        self.walkers.entry(id).or_insert_with(|| {
            self.waiting
                .push(Order::Shared(id, Kind::Operator, driver.id, 0.3));
            DVec3::ZERO
        });
        let mut stage = Stage::standing(driver.frame);
        stage.anchor = id;
        stage.sky = ABOARD;
        match driver.post {
            Post::Wheel(wheel) => {
                stage.position = wheel.center - Vec3::new(0.44, 0.0, 0.86);
                stage.activity = ActivityKind::Sit;
                stage.seat = Some(SeatShape {
                    height: 0.48,
                    ..SeatShape::default()
                });
                stage.task = Some(Task::Drive(wheel));
            }
            Post::Chair { at, facing } => {
                // From the aisle, which runs down the middle.
                let aisle = -at.y.signum();
                let strap = Quat::from_rotation_z(facing) * Vec3::X * -0.45;
                stage.position = at + strap + Vec3::Y * aisle * 0.75;
                stage.facing = -aisle * FRAC_PI_2;
                stage.target = Some(at + strap + Vec3::new(0.0, aisle * 0.3, 0.12));
                stage.task = Some(Task::Strap);
            }
        }
        let floor = stage.position.z;
        near.push((id, stage, floor));
    }
}

fn kind(k: WalkerKind) -> Kind {
    match k {
        WalkerKind::Adult => Kind::Pedestrian,
        WalkerKind::Child => Kind::Child,
        WalkerKind::Student => Kind::Student,
        WalkerKind::OfficeWorker => Kind::OfficeWorker,
        WalkerKind::ConstructionWorker => Kind::ConstructionWorker,
        WalkerKind::Jogger => Kind::Jogger,
    }
}

/// Points a rider's hands and eyes at things in the world.
fn attend(stage: &mut Stage, r: &Rider, sim: &Sim) {
    let raining = sim.environment().precipitation > 0.2;
    let outside = matches!(r.place, Place::Ground { .. });
    for p in &mut stage.props {
        if let Prop::Umbrella { open, .. } = p {
            *open = raining && outside;
        }
    }
    if let Some(cabin) = sim.riders.cabin(PLAYER)
        && cabin.bikes().contains(&r.id)
    {
        stage.props.retain(|p| !matches!(p, Prop::Bicycle { .. }));
    }
    let frame = stage.frame;
    let local = |p: DVec3| frame.rotation.inverse() * (p - frame.position).as_vec3();
    let head = Vec3::Z * 1.55;
    if let Gaze::Rider(id) = r.cues.gaze {
        let other = sim.riders.riders().iter().find(|o| o.id == id);
        stage.gaze = other.map(|o| local(sim.rider_position(o)) + head);
    }
    let Place::Aboard { car, .. } = r.place else {
        if r.cues.gaze == Gaze::ApproachingVehicle {
            stage.gaze = Some(local(sim.player.lead().position) + head);
        }
        return;
    };
    let Some(cabin) = sim.cabins.get(usize::from(car)) else {
        return;
    };
    if let Some(seat) = r
        .seat
        .and_then(|s| cabin.interior.seats.get(usize::from(s)))
    {
        stage.seat = Some(SeatShape {
            window: seat.pos.y.signum() * seat.facing.cos().signum(),
            ..SeatShape::default()
        });
    }
    if r.seat.is_none() && matches!(r.activity.kind, ActivityKind::HoldOn | ActivityKind::Stand) {
        let hand = stage.position + Vec3::Z * 1.05;
        let spot = r.standing.map(usize::from);
        let spot = spot.and_then(|s| cabin.interior.standing.get(s));
        stage.hold = cabin
            .interior
            .seats
            .iter()
            .map(|s| {
                let back = Quat::from_rotation_z(s.facing) * Vec3::X;
                Grip {
                    at: s.pos - back * 0.24 + Vec3::Z * 1.02,
                    bar: back.cross(Vec3::Z),
                }
            })
            .map(|g| (g.at.distance(hand), g))
            .filter(|g| (0.2..0.8).contains(&g.0))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|g| g.1)
            .or_else(|| Grip::near(spot?));
    }
    stage.target = match r.activity.kind {
        ActivityKind::Tap { .. } => cabin.validator,
        ActivityKind::PayCash => cabin.farebox,
        _ => None,
    };
    if r.cues.gaze == Gaze::Operator {
        stage.gaze = Some(cabin.operator);
    }
}
