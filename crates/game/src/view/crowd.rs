//! Riders on board and at stops, and people who pass by.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use glam::{DQuat, DVec3, Quat, Vec3};
use rtd_passengers::{
    ActivityKind, Attendant, BagKind, BagPlace, BikeStorage, FixtureKind, Gaze, LuggageBay,
    Mobility, Place, RACK_TRAYS, Rider, RiderId, at_work,
};
use rtd_people::{
    ABOARD, Appearance, Cast, Character, Child, Crowd, Grip, Kind, Prop, SeatShape, Stage, Tailor,
    Task, in_bay, on_ground, sky_aboard,
};
use rtd_procgen::bystanders::{Bystander, Role};
use rtd_render::{Camera, Mark, Scene, Transform, Uploader};
use rtd_schedule::DayType;
use rtd_traffic::{Doing, Walker, WalkerKind, With};
use rtd_vehicles::bus::common::RAMP_PITCH;
use rustc_hash::{FxHashMap, FxHashSet};

use super::fleet::{Driver, Post};
use super::outdoors::Outdoors;
use crate::sim::{PLAYER, Sim};

const REACH: f64 = 250.0;
/// Usual meters within which passersby show.
const PASSING: f64 = 160.0;
const PASSERSBY: usize = 90;
/// Passersby of one kind share this many bodies.
const VARIETY: u64 = 24;
/// Sets passersby apart from riders.
const WALKER: u64 = 1 << 40;
/// Sets operators apart from riders and passersby.
const OPERATOR: u64 = 1 << 41;
/// The player's operator on the ground.
const AFOOT: u64 = OPERATOR + (1 << 34);
/// Added for riders behind the joint of an articulated vehicle.
const REAR: u64 = 1 << 40;
/// Added for operators of other coaches on the ground.
const COAT: u64 = 1 << 35;
/// Meters from the road to the wheels of a bike on the front rack.
const RACK_HEIGHT: f64 = 0.60;
/// Sets bystanders apart from everybody else.
const BYSTANDER: u64 = 1 << 42;
/// Bystanders show within this distance on the same floor.
const NEARBY: f64 = 80.0;
/// Nobody comes or goes while the camera is this close to a bystander.
const SEEN: f64 = 50.0;
/// Feet land at most this far above or below the body's place on the ground.
const STEP: f64 = 0.6;
/// Nobody walks farther than this between two ticks of the simulation.
const LEAP: f64 = 1.0;
/// Half the width of a bus's ramp, and the length on the ground, in meters.
const RAMP: [f32; 2] = [0.45, 1.17];
/// Characters made at once.
const MAKERS: usize = 3;

/// Whom, the body, and the moment when the graphics card has every part.
type Made = (u64, Arc<Character>, Mark);

/// Whom to make.
struct Order {
    id: u64,
    looks: Looks,
    /// What takes long to make as well.
    props: Vec<Prop>,
}

enum Looks {
    Rider(Box<Appearance>),
    /// Kind, seed, and warmth of the clothes.
    Shared(Kind, u64, f32),
}

impl Order {
    fn shared(id: u64, kind: Kind, seed: u64, warmth: f32) -> Self {
        Self {
            id,
            looks: Looks::Shared(kind, seed, warmth),
            props: Vec::new(),
        }
    }
}

struct Known {
    /// Steps on the ground are relative to this point.
    ground: DVec3,
}

pub struct People {
    tailor: Option<Arc<Tailor>>,
    crowd: Crowd,
    /// Above 1 with cheaper graphics, which show fewer passersby.
    pub thrift: f32,
    /// Meters within which passersby show, the nearest ones first.
    pub passing: f64,
    /// Whoever is closer to the eyes than this many meters disappears.
    pub elbow: f64,
    known: FxHashMap<RiderId, Known>,
    /// Passersby, and the frame which each walks in.
    walkers: FxHashMap<u64, DVec3>,
    /// Who is at the places near the camera, and the minute when they came.
    guests: Vec<Bystander>,
    visit: Option<i64>,
    waiting: Vec<Order>,
    busy: usize,
    out: Sender<Made>,
    finished: Receiver<Made>,
    /// Made, with parts on the way to the graphics card.
    held: Option<Made>,
    up: Uploader,
}

impl People {
    pub fn new(up: &Uploader, data: &Path) -> Self {
        let (out, finished) = unbounded();
        let tailor = Tailor::new(up, data)
            .inspect_err(|e| tracing::error!("people cannot be drawn: {e:#}"))
            .ok();
        Self {
            tailor: tailor.map(Arc::new),
            crowd: Crowd::new(),
            thrift: 1.0,
            passing: PASSING,
            elbow: 0.55,
            known: FxHashMap::default(),
            walkers: FxHashMap::default(),
            guests: Vec::new(),
            visit: None,
            waiting: Vec::new(),
            busy: 0,
            out,
            finished,
            held: None,
            up: up.clone(),
        }
    }

    /// Nobody yet, dressed by the same tailor.
    pub fn beside(&self) -> Self {
        let (out, finished) = unbounded();
        Self {
            tailor: self.tailor.clone(),
            crowd: Crowd::new(),
            thrift: self.thrift,
            passing: PASSING,
            elbow: self.elbow,
            known: FxHashMap::default(),
            walkers: FxHashMap::default(),
            guests: Vec::new(),
            visit: None,
            waiting: Vec::new(),
            busy: 0,
            out,
            finished,
            held: None,
            up: self.up.clone(),
        }
    }

    /// Whether everybody has a body.
    pub fn dressed(&self) -> bool {
        self.busy == 0 && self.waiting.is_empty()
    }

    pub fn clear(&mut self, scene: &mut Scene) {
        self.crowd.retain(scene, |_| false);
        self.known.clear();
        self.walkers.clear();
        self.guests.clear();
        self.visit = None;
        self.waiting.clear();
    }

    /// The next body, once every part shows.
    fn arrived(&mut self) -> Option<(u64, Arc<Character>)> {
        let made = self.held.take().or_else(|| self.finished.try_recv().ok())?;
        if !self.up.reached(made.2) {
            self.held = Some(made);
            return None;
        }
        Some((made.0, made.1))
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
            let wanted = match &order.looks {
                Looks::Rider(_) => self.known.contains_key(&RiderId(order.id)),
                Looks::Shared(..) => self.walkers.contains_key(&order.id),
            };
            if !wanted {
                continue;
            }
            let (tailor, out, up) = (tailor.clone(), self.out.clone(), self.up.clone());
            rayon::spawn_fifo(move || {
                order.props.into_iter().for_each(|p| tailor.prepare(p));
                let made = match order.looks {
                    Looks::Rider(looks) => Arc::new(tailor.make(&looks)),
                    Looks::Shared(kind, seed, warmth) => tailor.pick(kind, seed, VARIETY, warmth),
                };
                let _ = out.send((order.id, made, up.mark()));
            });
            self.busy += 1;
        }
    }

    /// Waits until everybody has a body.
    pub fn finish(&mut self, scene: &mut Scene) {
        self.order();
        while self.busy > 0
            && let Some((id, c, _)) = self.held.take().or_else(|| self.finished.recv().ok())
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
        while let Some((id, c)) = self.arrived() {
            self.take(scene, id, c);
        }
        let poses = sim.poses(f);
        let speaking = |id: RiderId| {
            sim.said.iter().any(|s| {
                s.rider == id && sim.time - s.time < 1.0 + s.speech.text.len() as f64 / 14.0
            })
        };
        let blend = sim.tick_fraction(f);
        let cabin = sim.riders.cabin(PLAYER);
        let edge = Edge {
            half: sim.spec.width / 2.0,
            car: poses[0],
            ramp: cabin.and_then(|c| c.ramp_sill()),
            plate: cabin.and_then(|c| c.plate()),
            riders: Some(&sim.riders),
        };
        let mut near = Vec::new();
        for r in sim.riders.riders() {
            let (car, x) = match (r.place, r.before.0) {
                (Place::Aboard { car, pos, .. }, _) | (_, Place::Aboard { car, pos, .. }) => {
                    (usize::from(car).min(poses.len() - 1), pos.x)
                }
                _ => (0, 0.0),
            };
            let section = sim.section_at(poses[car], car, x);
            let (spot, facing) = between(r, section, blend);
            let at = match r.place {
                Place::Ground { .. } => spot,
                Place::Aboard { .. } => section.0 + section.1 * spot,
            };
            // The camera takes the place of whoever is there.
            let inside =
                (eye - at).truncate().length() < self.elbow && (-1.0..3.5).contains(&(eye - at).z);
            if at.distance(eye) > REACH || inside {
                continue;
            }
            let k = self.known.entry(r.id).or_insert_with(|| {
                let looks = Box::new(Appearance::of(&r.person));
                self.waiting.push(Order {
                    id: r.id.0,
                    looks: Looks::Rider(looks),
                    props: Prop::of(r),
                });
                Known { ground: at }
            });
            let mut floor = 0.0;
            let frame = match r.place {
                Place::Ground { .. } => {
                    let world = sim.world.as_ref();
                    // On the floor of a hall, not on the road below.
                    let near = at.z + 0.3;
                    let hit = world.and_then(|w| w.ground_within(at.truncate(), near, 2.0));
                    let ground = edge.high(at).or(hit.map(|h| h.z));
                    floor = (ground.unwrap_or(at.z) - k.ground.z) as f32;
                    Transform::at(k.ground)
                }
                Place::Aboard { .. } => Transform::new(section.0, section.1.as_quat()),
            };
            let mut stage = Stage::of(r, frame);
            stage.facing = facing;
            if let Place::Aboard { .. } = r.place {
                if sim.spec.articulation.is_some_and(|joint| x < -joint) {
                    stage.anchor |= REAR;
                }
                stage.position = spot.as_vec3();
                floor = stage.position.z;
                let c = sim.comfort();
                stage.acceleration = Vec3::new(c.longitudinal as f32, c.lateral as f32, 0.0);
            } else {
                stage.position = (spot - k.ground).as_vec3().with_z(floor);
            }
            stage.speaking = speaking(r.id);
            attend(&mut stage, r, sim);
            near.push((r.id.0, stage, floor));
        }
        let out = Outdoors::of(sim, f);
        if let Some(a) = sim.riders.attendant(PLAYER)
            && (eye - a.pos).truncate().length() > 1.0
        {
            self.work(sim, a, blend, warmth(&out), &mut near);
        }
        self.lay_out_bags(scene, sim, &poses);
        self.join(scene, &out, eye, DVec3::ZERO, drivers, edge, dt, near);
    }

    /// Chooses who of `all` is there.
    pub fn invite<'a>(
        &mut self,
        all: impl Iterator<Item = &'a Bystander>,
        out: &Outdoors<'_>,
        eye: DVec3,
    ) {
        let near = all.filter(|b| b.pos.distance(eye) < NEARBY && (b.pos.z - eye.z).abs() < 5.0);
        let near: Vec<&Bystander> = near.collect();
        let day = i64::from(rtd_schedule::calendar::ymd(out.date));
        let now = day * 1440 + (out.time / 60.0) as i64;
        // At a faster pace, whoever watches expects people to come and go.
        if out.pace > 1.0 || !near.iter().any(|b| b.pos.distance(eye) < SEEN) {
            self.visit = None;
        }
        let minute = *self.visit.get_or_insert(now);
        let workday = !out.day.holiday && out.day.day_type == Some(DayType::Weekday);
        self.guests.clear();
        let here = near.into_iter().filter(|b| b.here(workday, minute));
        self.guests.extend(here);
    }

    /// Shows only `drivers` and the passersby in front of `camera`.
    pub fn stroll(
        &mut self,
        scene: &mut Scene,
        out: &Outdoors<'_>,
        camera: &Camera,
        drivers: &[Driver],
        dt: f32,
        limit: Duration,
    ) {
        let began = Instant::now();
        while began.elapsed() < limit
            && let Some((id, c)) = self.arrived()
        {
            self.take(scene, id, c);
        }
        let ahead = (camera.rotation * Vec3::X).as_dvec3();
        let eye = camera.position;
        let edge = Edge::default();
        self.join(scene, out, eye, ahead, drivers, edge, dt, Vec::new());
    }

    /// Adds passersby and `drivers` to the riders `near`, and poses everybody.
    /// Passersby on the far side of `eye` from `ahead` stay away.
    #[allow(clippy::too_many_arguments)]
    fn join(
        &mut self,
        scene: &mut Scene,
        out: &Outdoors<'_>,
        eye: DVec3,
        ahead: DVec3,
        drivers: &[Driver],
        edge: Edge<'_>,
        dt: f32,
        mut near: Vec<(u64, Stage, f32)>,
    ) {
        self.pass_by(out, eye, ahead, &mut near);
        for d in drivers {
            self.drive(d, warmth(out), &mut near);
        }
        self.attend_places(warmth(out), &mut near);
        let ids: FxHashSet<u64> = near.iter().map(|n| n.0).collect();
        self.known.retain(|id, _| ids.contains(&id.0));
        self.walkers
            .retain(|id, _| *id < OPERATOR || ids.contains(id));
        self.crowd.retain(scene, |id| ids.contains(&id));
        self.order();
        let floors: Vec<_> = near
            .iter()
            .map(|(id, stage, flat)| {
                let outside = stage.anchor == 0 || *id == AFOOT;
                let boards = !outside && *id < WALKER && !stage.wheeled();
                let world = out.world.filter(|_| outside || boards);
                // Doorsills are higher than curbs.
                let drop = if boards { 2.0 * STEP } else { STEP };
                let frame = stage.frame;
                move |p: Vec3| {
                    if boards && p.y.abs() < edge.half {
                        return *flat;
                    }
                    let p = frame.position + (frame.rotation * p).as_dvec3();
                    let hit = world
                        .and_then(|w| w.ground_within(p.truncate(), p.z, STEP))
                        .filter(|h| h.z > p.z - drop)
                        .map(|h| h.z);
                    let ramp = if *id < WALKER { edge.ramp(p) } else { None };
                    hit.into_iter()
                        .chain(ramp)
                        .reduce(f64::max)
                        .map_or(*flat, |z| {
                            let hit = p.with_z(z) - frame.position;
                            (frame.rotation.inverse() * hit.as_vec3()).z
                        })
                }
            })
            .collect();
        let cast: Vec<Cast<'_>> = near
            .iter()
            .zip(&floors)
            .map(|((id, stage, _), floor)| Cast {
                id: *id,
                stage: stage.clone(),
                floor,
            })
            .collect();
        self.crowd.thrift = self.thrift;
        self.crowd.update(scene, &cast, eye, dt);
    }

    /// Adds the people on the sidewalks near `eye`.
    fn pass_by(
        &mut self,
        out: &Outdoors<'_>,
        eye: DVec3,
        ahead: DVec3,
        near: &mut Vec<(u64, Stage, f32)>,
    ) {
        let Some(traffic) = out.traffic else { return };
        let mut walkers: Vec<(f64, &Walker)> = traffic
            .walkers()
            .iter()
            .chain(out.patrons)
            .filter(|w| w.presence > 0.3 && (w.position - eye).dot(ahead) >= 0.0)
            .map(|w| (w.position.distance(eye), w))
            .filter(|w| w.0 < self.passing)
            .collect();
        walkers.sort_by(|a, b| a.0.total_cmp(&b.0));
        walkers.truncate((PASSERSBY as f32 / self.thrift.max(1.0)) as usize);
        let warmth = warmth(out);
        let rains = out.weather.sky(out.time).rain > 0.02;
        let known = &mut self.walkers;
        for (_, w) in &walkers {
            let id = WALKER + u64::from(w.id.0);
            known.entry(id).or_insert_with(|| {
                let order = Order::shared(id, kind(w.kind), u64::from(w.look), warmth);
                self.waiting.push(Order {
                    props: carried(w, warmth, rains),
                    ..order
                });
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
            let (p, heading) = w.at(out.tick);
            let mut stage = Stage::standing(Transform::at(ground));
            stage.position = (p - ground).as_vec3();
            stage.facing = heading as f32;
            stage.speed = w.speed as f32;
            stage.activity = match w.with {
                With::ManualWheelchair | With::PowerWheelchair if w.speed >= 0.1 => {
                    ActivityKind::Roll
                }
                _ if w.doing == Doing::Phone => ActivityKind::UsePhone,
                _ if w.doing == Doing::Talk => ActivityKind::Converse { with: RiderId(0) },
                _ if w.speed < 0.1 => ActivityKind::Stand,
                _ if w.kind == WalkerKind::Jogger => ActivityKind::Run,
                _ => ActivityKind::Walk,
            };
            stage.mobility = match w.with {
                With::ManualWheelchair => Mobility::ManualWheelchair,
                With::PowerWheelchair => Mobility::PowerWheelchair,
                With::Cane => Mobility::Cane,
                _ => Mobility::Unaided,
            };
            stage.task = (w.doing == Doing::Smoke).then_some(Task::Smoke);
            stage.props = carried(w, warmth, rains);
            // Those who walk side by side take turns.
            let turn = (out.time / 4.0) as u64 + u64::from(w.id.0);
            stage.speaking = w.doing == Doing::Talk && turn.is_multiple_of(2);
            let floor = stage.position.z;
            near.push((id, stage, floor));
        }
    }

    /// Shows the operator beside the vehicle.
    fn work(
        &mut self,
        sim: &Sim,
        a: &Attendant,
        blend: f64,
        warmth: f32,
        near: &mut Vec<(u64, Stage, f32)>,
    ) {
        let (pos, facing) = ease(a.before, (a.pos, a.facing), blend);
        let ground = sim.on_ground(pos);
        let anchor = *self.walkers.entry(AFOOT).or_insert_with(|| {
            let seat = super::fleet::PLAYER_SEAT;
            let look = Order::shared(AFOOT, Kind::Operator, seat, jacket(warmth));
            self.waiting.push(look);
            ground
        });
        let bus = sim.player.lead();
        let Some(cabin) = sim.cabins.first() else {
            return;
        };
        let local = |p: DVec3| (bus.position + bus.orientation * p - anchor).as_vec3();
        let mut stage = Stage::standing(Transform::at(anchor));
        stage.anchor = AFOOT;
        stage.position = (ground - anchor).as_vec3();
        stage.facing = facing;
        stage.speed = a.speed;
        stage.activity = a.activity.kind;
        stage.elapsed = a.activity.elapsed;
        stage.duration = a.activity.duration;
        let load = a.load.and_then(|(r, k)| {
            let rider = sim.riders.rider(r)?;
            rider.bags.get(usize::from(k))
        });
        stage.props = load.map(Prop::of_bag).into_iter().collect();
        if let Some(b) = a.bay.and_then(|b| cabin.interior.bays.get(usize::from(b))) {
            stage.target = Some(local(b.sill.as_dvec3()));
            if matches!(
                a.activity.kind,
                ActivityKind::StowBag | ActivityKind::RetrieveBag
            ) && let Some(actor) = self.crowd.actor(AFOOT)
            {
                // Short people stand closer.
                let step = at_work(actor.character.skeleton.height) - at_work(1.72);
                stage.position -= Quat::from_rotation_z(facing) * Vec3::X * step;
            }
            let door = &sim.spec.luggage_doors[b.door];
            let open = bus.luggage_doors.get(b.door).copied().unwrap_or(0.0);
            if !a.busy() && open > 0.0 && open < 1.0 {
                let (out, up) = LuggageBay::handle(open);
                let side = b.sill.y.signum();
                let along = b.sill.x + 0.25 * door.width;
                let half = b.sill.y.abs();
                let at = Vec3::new(along, side * (half + out), up);
                stage.task = Some(Task::Raise(local(at.as_dvec3())));
            }
        }
        let floor = stage.position.z;
        near.push((AFOOT, stage, floor));
    }

    /// Shows the bags on the ground, and those in open bays.
    fn lay_out_bags(&mut self, scene: &mut Scene, sim: &Sim, poses: &[(DVec3, DQuat)]) {
        let Some(tailor) = &self.tailor else { return };
        let mut all = Vec::new();
        let number = |r: RiderId, k: usize| r.0 * 16 + k as u64;
        for r in sim.riders.riders() {
            for (k, b) in r.bags.iter().enumerate() {
                if let BagPlace::Ground { pos, facing } = b.place {
                    let at = Transform::new(sim.on_ground(pos), Quat::from_rotation_z(facing));
                    let prop = Prop::of_bag(b);
                    all.push((number(r.id, k), prop, on_ground(prop, at)));
                }
            }
        }
        let bus = sim.player.lead();
        let bays = sim.cabins.first().map_or(&[][..], |c| &c.interior.bays);
        for (i, bay) in bays.iter().enumerate() {
            if bus.luggage_doors.get(bay.door).is_none_or(|d| *d <= 0.0) {
                continue;
            }
            let bags = sim.riders.stowed(PLAYER, i).iter().rev();
            let bags: Vec<_> = bags
                .filter_map(|&(r, k)| {
                    let b = sim.riders.rider(r)?.bags.get(usize::from(k))?;
                    let long = b.ski_gear() && b.kind != BagKind::SkiPoles;
                    Some((number(r, k.into()), Prop::of_bag(b), long))
                })
                .collect();
            let mixed = bags.iter().any(|b| b.2) && bags.iter().any(|b| !b.2);
            let inward = Quat::from_rotation_z(-bay.sill.y.signum() * FRAC_PI_2);
            let at = Transform::new(
                bus.position + bus.orientation * bay.sill.as_dvec3(),
                bus.orientation.as_quat() * inward,
            );
            let (mut cases, mut skis) = (0, 0);
            for (id, prop, long) in bags {
                let nth = if long { &mut skis } else { &mut cases };
                all.push((id, prop, in_bay(prop, at, *nth, mixed)));
                *nth += 1;
            }
            let below = |r: &&Rider| r.journey.vehicle == Some(PLAYER) && r.bike_below() == Some(i);
            for (n, r) in sim.riders.riders().iter().filter(below).enumerate() {
                let Some(prop) = bicycle(r) else { continue };
                // On the side, wheels toward the rear, resting on a pedal and
                // an end of the handlebar.
                let lies = Vec3::new(1.0, 0.5, 0.05 + 0.2 * n as f32);
                let lies = Transform::new(
                    at.position + (at.rotation * lies).as_dvec3(),
                    at.rotation * Quat::from_rotation_x(FRAC_PI_2 - 0.3),
                );
                all.push((number(r.id, 15), prop, lies));
            }
        }
        let rack = sim.cabins.first().map(|c| c.interior.bikes);
        for r in sim.riders.riders() {
            let Some(tray) = r.racked().filter(|_| r.journey.vehicle == Some(PLAYER)) else {
                continue;
            };
            let Some(prop) = bicycle(r) else { continue };
            let (at, turn) = match rack {
                Some(BikeStorage::FrontRack { .. }) => {
                    let at = DVec3::new(f64::from(RACK_TRAYS[tray]), 0.0, RACK_HEIGHT);
                    (at, Quat::from_rotation_z(-FRAC_PI_2))
                }
                Some(rack) => {
                    let Some((at, turn)) = rack.stand(tray) else {
                        continue;
                    };
                    (at.as_dvec3(), turn)
                }
                None => continue,
            };
            let (p, q) = sim.section_at(poses[0], 0, at.x as f32);
            let at = Transform::new(p + q * at, q.as_quat() * turn);
            all.push((number(r.id, 15), prop, at));
        }
        self.crowd.lay_out(scene, tailor, &all);
    }

    /// Shows the bystanders whom [`People::invite`] chose.
    fn attend_places(&mut self, weather: f32, near: &mut Vec<(u64, Stage, f32)>) {
        for b in &self.guests {
            let [x, y] = [b.pos.x, b.pos.y].map(|v| (v * 10.0).round() as i64 as u16);
            let place = u64::from(x) << 16 | u64::from(y);
            let id = BYSTANDER + place;
            let look = place.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40;
            self.walkers.entry(id).or_insert_with(|| {
                let (kind, warmth) = match b.role {
                    Role::Clerk => (Kind::OfficeWorker, 0.0),
                    Role::Officer => (Kind::Security, 0.2),
                    Role::Sitter | Role::Queue(_) => {
                        let kinds = [
                            Kind::Pedestrian,
                            Kind::Pedestrian,
                            Kind::Student,
                            Kind::OfficeWorker,
                            Kind::Traveler,
                        ];
                        (kinds[look as usize % kinds.len()], weather)
                    }
                };
                self.waiting.push(Order::shared(id, kind, look, warmth));
                b.pos
            });
            let mut stage = Stage::standing(Transform::at(b.pos));
            stage.anchor = id;
            stage.facing = b.heading as f32;
            stage.sky = ABOARD;
            let phone = look.is_multiple_of(3);
            match b.role {
                Role::Sitter => {
                    stage.seat = Some(SeatShape::default());
                    stage.activity = if phone {
                        ActivityKind::UsePhone
                    } else {
                        ActivityKind::SitOnBench
                    };
                }
                Role::Queue(ahead) if ahead > 0 && phone => {
                    stage.activity = ActivityKind::UsePhone;
                }
                _ => {}
            }
            near.push((id, stage, 0.0));
        }
    }

    /// Shows an operator at work.
    fn drive(&mut self, driver: &Driver, weather: f32, near: &mut Vec<(u64, Stage, f32)>) {
        let (coat, warmth) = match driver.post {
            Post::Bay(_) => (COAT, jacket(weather)),
            _ => (0, 0.3),
        };
        let id = OPERATOR + driver.id + coat;
        self.walkers.entry(id).or_insert_with(|| {
            self.waiting
                .push(Order::shared(id, Kind::Operator, driver.id, warmth));
            DVec3::ZERO
        });
        let mut stage = Stage::standing(driver.frame);
        stage.anchor = id;
        stage.sky = ABOARD;
        match &driver.post {
            Post::Bay(work) => {
                stage = Stage {
                    frame: driver.frame,
                    anchor: id,
                    ..Stage::clone(work)
                };
            }
            &Post::Wheel(wheel) => {
                stage.position = wheel.center - Vec3::new(0.44, 0.0, 0.86);
                stage.activity = ActivityKind::Sit;
                stage.seat = Some(SeatShape {
                    height: 0.48,
                    ..SeatShape::default()
                });
                stage.task = Some(Task::Drive(wheel));
            }
            &Post::Door { at, facing } => {
                stage.position = at;
                stage.facing = facing;
            }
            &Post::Chair { at, facing } => {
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

fn bicycle(r: &Rider) -> Option<Prop> {
    let mut all = Prop::of(r).into_iter();
    all.find(|p| matches!(p, Prop::Bicycle { .. }))
}

fn carried(w: &Walker, warmth: f32, rains: bool) -> Vec<Prop> {
    let pick = |of: &[[u8; 3]]| of[w.look as usize / 7 % of.len()];
    let color = pick(&[
        [38, 40, 46],
        [110, 74, 48],
        [150, 44, 46],
        [52, 78, 118],
        [92, 104, 78],
        [196, 184, 160],
    ]);
    let hand = matches!(w.with, With::Alone | With::Tote | With::Groceries);
    if rains && hand && w.kind != WalkerKind::Jogger && w.look % 5 < 3 {
        return vec![Prop::Umbrella { color, open: true }];
    }
    match w.with {
        With::Stroller => {
            let seed = u64::from(w.look) % VARIETY;
            let adult = Appearance::seeded(seed, kind(w.kind), warmth);
            vec![Prop::Stroller {
                color: [[44, 62, 92], [120, 40, 44], [70, 72, 78]][w.look as usize % 3],
                child: Some(Child {
                    look: seed as u8,
                    tone: adult.look.skin_tone,
                    warm: warmth > 0.5,
                }),
                folded: false,
            }]
        }
        With::WhiteCane => vec![Prop::WhiteCane],
        With::Dog => vec![Prop::Dog {
            coat: pick(&[
                [206, 170, 118],
                [52, 46, 42],
                [124, 86, 58],
                [214, 208, 198],
                [150, 146, 142],
            ]),
        }],
        With::Cup => vec![Prop::Cup],
        With::Tote => vec![Prop::Tote { color }],
        With::Groceries => vec![Prop::Groceries; 1 + w.look as usize % 2],
        With::Cart => vec![Prop::FoldingCart],
        _ => Vec::new(),
    }
}

/// Freezing weather calls for all layers.
fn warmth(out: &Outdoors<'_>) -> f32 {
    ((15.0 - out.weather.temperature(out.time)) / 25.0).clamp(0.0, 1.0)
}

/// Warmth of the clothes of an operator who works outside, and who puts the
/// uniform's jacket on below 10 °C.
fn jacket(weather: f32) -> f32 {
    if weather > 0.2 {
        weather.max(0.7)
    } else {
        weather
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

/// Where the floor of the player's vehicle ends.
#[derive(Clone, Copy, Default)]
struct Edge<'a> {
    /// Half of the vehicle's width.
    half: f32,
    /// Pose of the first car.
    car: (DVec3, DQuat),
    /// The sill where the ramp is out, in the car's axes.
    ramp: Option<Vec3>,
    /// The ends of a plate to a high block, in the car's axes.
    plate: Option<[Vec3; 2]>,
    /// Who knows the ramps up to high blocks.
    riders: Option<&'a rtd_passengers::World>,
}

impl Edge<'_> {
    /// Height of a high block under a point, or of the ramp or plate there.
    fn high(&self, p: DVec3) -> Option<f64> {
        let plate = || {
            let ((at, turn), [a, b]) = (self.car, self.plate?);
            let q = (turn.inverse() * (p - at)).as_vec3();
            let t = (q.y - a.y) / (b.y - a.y);
            let on = (q.x - a.x).abs() < RAMP[0] && (0.0..1.0).contains(&t);
            on.then(|| (at + turn * q.with_z(a.lerp(b, t).z).as_dvec3()).z)
        };
        plate().or_else(|| self.riders?.ramp_under(p))
    }

    /// Height of the vehicle's ramp, or of a high block, under a point.
    fn ramp(&self, p: DVec3) -> Option<f64> {
        if let Some(z) = self.high(p) {
            return Some(z);
        }
        let ((at, turn), sill) = (self.car, self.ramp?);
        let q = (turn.inverse() * (p - at)).as_vec3();
        let out = (q.y - sill.y) * sill.y.signum();
        let [wide, long] = RAMP;
        if (q.x - sill.x).abs() > wide || !(0.0..long).contains(&out) {
            return None;
        }
        let z = sill.z + 0.01 - out * RAMP_PITCH.tan();
        Some((at + turn * q.with_z(z).as_dvec3()).z)
    }
}

/// Position and facing between two ticks.
fn ease(before: (DVec3, f32), now: (DVec3, f32), blend: f64) -> (DVec3, f32) {
    if before.0.distance(now.0) > LEAP {
        return now;
    }
    let turn = (now.1 - before.1 + PI).rem_euclid(TAU) - PI;
    (before.0.lerp(now.0, blend), before.1 + turn * blend as f32)
}

/// Where a rider is between two ticks, in the axes of `Rider::place`.  `car` is
/// the pose of the rider's section, or of the one which the rider left.
fn between(r: &Rider, car: (DVec3, DQuat), blend: f64) -> (DVec3, f32) {
    let ahead = car.1 * DVec3::X;
    let heading = ahead.y.atan2(ahead.x) as f32;
    let (place, facing) = r.before;
    match (place, r.place) {
        (Place::Ground { pos: a, .. }, Place::Ground { pos: b, .. }) => {
            ease((a, facing), (b, r.facing), blend)
        }
        (Place::Aboard { pos: a, .. }, Place::Aboard { pos: b, .. }) => {
            ease((a.as_dvec3(), facing), (b.as_dvec3(), r.facing), blend)
        }
        (Place::Ground { pos: a, .. }, Place::Aboard { pos: b, .. }) => {
            let (a, b) = (car.1.inverse() * (a - car.0), b.as_dvec3());
            ease((a.with_z(b.z), facing - heading), (b, r.facing), blend)
        }
        (Place::Aboard { pos: a, .. }, Place::Ground { pos: b, .. }) => {
            let a = car.0 + car.1 * a.as_dvec3();
            ease((a.with_z(b.z), facing + heading), (b, r.facing), blend)
        }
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
    let aboard = r.journey.vehicle == Some(PLAYER) && r.journey.boarded.is_some();
    if r.racked().is_some() || r.bike_below().is_some() || aboard && sim.rail() {
        stage.props.retain(|p| !matches!(p, Prop::Bicycle { .. }));
    }
    let frame = stage.frame;
    let local = |p: DVec3| frame.rotation.inverse() * (p - frame.position).as_vec3();
    let head = Vec3::Z * 1.55;
    if let Gaze::Rider(id) = r.cues.gaze {
        let other = sim.riders.riders().iter().find(|o| o.id == id);
        stage.gaze = other.map(|o| local(sim.rider_position(o)) + head);
    }
    if let Some(f) = r.rests()
        && f.kind == FixtureKind::Seat
    {
        stage.seat = Some(SeatShape::default());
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
    let inside = sky_aboard(stage.position, cabin.interior.farebox);
    let out = stage.position.y.abs() - 0.5 * sim.spec.width;
    stage.sky = inside + (1.0 - inside) * (0.2 + out / 0.6).clamp(0.0, 1.0);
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
        let taste = (r.id.0 as f32 * 0.618).fract();
        let height = r.person.body.height;
        let rails = &cabin.interior.rails;
        stage.hold = Grip::near(rails, stage.position, stage.facing, height, taste);
    }
    stage.target = match r.activity.kind {
        ActivityKind::Tap { .. } => cabin.validator,
        ActivityKind::PayCash => cabin.farebox,
        // Above the slot, where the fingers meet the paper.
        ActivityKind::TakeTicket => cabin.printer.map(|p| p + Vec3::Z * 0.05),
        ActivityKind::LoadBike | ActivityKind::UnloadBike => {
            let slot = r.tray().and_then(|t| cabin.interior.bikes.stand(t));
            slot.map(|(at, _)| at)
        }
        _ => None,
    };
    if r.cues.gaze == Gaze::Operator {
        let takes = r.activity.kind == ActivityKind::TakeTicket;
        stage.gaze = stage.target.filter(|_| takes).or(Some(cabin.operator));
    }
}
