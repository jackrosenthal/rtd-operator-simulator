//! What goes wrong on the street, who comes to help, and how others make room.

use std::sync::Arc;

use glam::{DVec2, DVec3};
use rand::RngExt;
use rand_pcg::Pcg32;
use rtd_core::world::{LaneKind, RoadClass};
use rtd_world::{Driver as Router, World};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::DT;
use crate::course::{Course, Place, Track};
use crate::curbs;
use crate::drive::Temper;
use crate::fleet::{LONGEST, chain};
use crate::geom::Rect;
use crate::space::{Body, Owner};
use crate::streets::{Road, Street};
use crate::traffic::{Cause, Event, PlayerKind, Role, Traffic, hash};
use crate::vehicle::*;

/// Closing speed in m/s above which drivers do not carry on, unlike after a
/// scrape.
const HARD: f64 = 4.0;

/// Meters which a damaged car drives on to find room at the curb.  Beyond, the
/// drivers settle the matter in some parking lot.
const SEARCH: f64 = 400.0;

/// How a crashed vehicle clears the lane.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Refuge {
    /// When the drivers have looked after each other.
    pub from: f64,
    /// Course meters, except on a shoulder, where any place does, and meters
    /// left of the lane's center.
    pub spot: Option<(Option<f64>, f64)>,
    /// Course meters where the driver gives up the search.
    pub end: f64,
}

/// Something which stands on the pavement around a closed lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropKind {
    Cone,
    Barrel,
    /// A trailer with flashing arrows, toward the open lanes on the left.
    ArrowLeft,
    ArrowRight,
    /// A diamond sign which reads "Road work ahead".
    RoadWorkSign,
    Flare,
    /// A warning triangle.
    Reflector,
}

#[derive(Clone, Copy, Debug)]
pub struct Prop {
    pub kind: PropKind,
    /// On the ground.
    pub position: DVec3,
    /// Direction in which the prop faces: against the traffic which reads the
    /// prop.
    pub heading: f64,
}

/// What kind of trouble closes a lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneKind {
    RoadWork,
    Crash,
    Breakdown,
}

/// A place where a lane is closed or a shoulder is taken.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub kind: SceneKind,
    /// The end which traffic reaches first.
    pub start: DVec3,
    pub end: DVec3,
}

struct Site {
    scene: Scene,
    key: u64,
    until: f64,
    props: Vec<Prop>,
    /// Outlines of the closed pavement.
    closed: Vec<(Rect, f64)>,
    /// The closed lane, and between which meters.
    lane: Option<(Road, u8, f64, f64)>,
}

/// Where a vehicle with lights and siren heads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Call {
    /// Drives through, out of the player's sight.
    Through,
    /// Drives to a crash, and stands there until a time.
    Scene { until: f64 },
}

/// Somebody whom others make way for.
#[derive(Clone, Copy, Debug)]
struct Siren {
    front: DVec2,
    axis: DVec2,
    z: f64,
    owner: usize,
}

/// A school bus with flashing red lights.
#[derive(Clone, Copy, Debug)]
struct Halt {
    front: DVec2,
    axis: DVec2,
    z: f64,
    length: f64,
    /// Oncoming traffic stops too.
    both: bool,
    owner: usize,
}

/// How a driver makes way for a siren.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Way {
    /// Where to steer, in meters left of the course.
    pub aside: f64,
    pub stop: bool,
    /// Stands in the way, and has to move on, even through a red light.
    pub push: bool,
}

#[derive(Default)]
pub(crate) struct Incidents {
    sites: Vec<Site>,
    props: Vec<Prop>,
    lanes: FxHashMap<(Road, u8), (f64, f64)>,
    /// Sites which are over, or have no room.
    done: FxHashSet<u64>,
    sirens: Vec<Siren>,
    halts: Vec<Halt>,
    /// Crashes which wait for help: place, time, and whether someone may be
    /// hurt.
    calls: Vec<(DVec3, f64, bool)>,
    /// Vehicles which met the player's bus hard, and the closing speed in m/s.
    struck: Vec<(VehicleId, f64)>,
    surveyed: Option<(DVec2, i64)>,
}

impl Incidents {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Meters along a lane between which a closure lies ahead.
    pub fn closed(&self, road: Road, lane: usize, at: f64) -> Option<(f64, f64)> {
        let c = self.lanes.get(&(road, lane as u8))?;
        (c.1 > at).then_some(*c)
    }

    pub fn owns(&self, slot: u64) -> bool {
        self.sites.iter().any(|s| s.key == slot)
    }

    fn index(&mut self) {
        self.props.clear();
        self.lanes.clear();
        for s in &self.sites {
            self.props.extend(&s.props);
            if let Some((road, lane, from, to)) = s.lane {
                self.lanes.insert((road, lane), (from, to));
            }
        }
    }
}

/// Seconds for which chance decides once about crashes on a street.
const WINDOW: f64 = 2700.0;
/// Meters over which cones close a lane.
const TAPER: f64 = 24.0;
/// Out of sight, in meters.
const HIDDEN: f64 = 230.0;

impl Traffic {
    /// Cones, signs, and flares around closed lanes.
    pub fn props(&self) -> &[Prop] {
        &self.incidents.props
    }

    /// Road work, crashes, and breakdowns nearby.
    pub fn scenes(&self) -> impl Iterator<Item = Scene> + '_ {
        self.incidents.sites.iter().map(|s| s.scene)
    }

    pub(crate) fn lay_out_incidents(&mut self) {
        for s in &self.incidents.sites {
            for &(rect, z) in &s.closed {
                self.space.add(Body {
                    rect,
                    z,
                    velocity: DVec2::ZERO,
                    owner: Owner::Fixed,
                });
            }
        }
        self.incidents.sirens.clear();
        self.incidents.halts.clear();
        for (i, (v, d)) in self.vehicles.iter().zip(&self.drivers).enumerate() {
            let (front, axis, z) = (v.front().truncate(), v.heading(), v.front().z);
            if v.activity == Activity::Responding {
                self.incidents.sirens.push(Siren {
                    front,
                    axis,
                    z,
                    owner: i,
                });
            }
            if v.kind == Kind::SchoolBus && v.activity == Activity::Boarding {
                let divided = d.course.lane(d.x).is_some_and(|l| l.0.one_way);
                self.incidents.halts.push(Halt {
                    front,
                    axis,
                    z,
                    length: v.length(),
                    both: !divided,
                    owner: i,
                });
            }
        }
    }

    pub(crate) fn manage_incidents(&mut self, world: &World) {
        self.survey();
        self.find_sites(world);
        self.send_help(world);
        self.wrap_up();
        self.stop_school_buses();
    }

    fn find_sites(&mut self, world: &World) {
        let center = self.focus.truncate();
        let window = (self.time / WINDOW).floor() as i64;
        if self
            .incidents
            .surveyed
            .is_some_and(|(p, w)| w == window && p.distance(center) < 40.0)
        {
            return;
        }
        self.incidents.surveyed = Some((center, window));
        let time = self.time;
        let before = self.incidents.sites.len();
        let mut gone = Vec::new();
        self.incidents.sites.retain(|s| {
            let gap = s.scene.start.truncate().distance(center);
            let keep = gap < 1000.0 * self.config.span && (time < s.until || gap < 320.0);
            if !keep {
                gone.push(s.key);
            }
            keep
        });
        for (v, d) in self.vehicles.iter().zip(&mut self.drivers) {
            if let Role::Idle { slot, .. } = d.role
                && gone.contains(&slot)
            {
                debug_assert!(v.speed < 0.1);
                d.leaving = true;
            }
        }
        let mut streets = self.streets_near();
        streets.retain(|s| {
            s.class <= RoadClass::Tertiary
                && !s.link
                && !self
                    .incidents
                    .sites
                    .iter()
                    .any(|o| o.lane.is_some_and(|l| l.0 == s.road))
        });
        for s in streets {
            self.roll_street(world, &s, window);
        }
        if before != self.incidents.sites.len() || !gone.is_empty() {
            self.incidents.index();
        }
    }

    /// Decides what goes on along a street, the same way each time.
    fn roll_street(&mut self, world: &World, s: &Arc<Street>, window: i64) {
        let km = s.lanes[0].line.len() / 1000.0 * self.config.incidents;
        if km < 0.08 {
            return;
        }
        let date = self.day.date.to_string();
        let hour = (self.time / 3600.0).rem_euclid(24.0);
        let w = &self.weather;
        let slick = (w.snow_cover + w.ice + 0.5 * w.rain + w.snow).min(1.0);
        let freeway = s.class <= RoadClass::Trunk && s.speed > 22.0;
        // Lane closures keep clear of rush hours; those on freeways wait for
        // the night.
        let works = if freeway {
            !(5.0..21.0).contains(&hour)
        } else {
            self.weekday() && (8.75..15.5).contains(&hour)
        };
        let works = works && slick < 0.15 && w.temperature > -7.0;
        let busy = if (6.0..20.0).contains(&hour) {
            1.0
        } else {
            0.3
        };
        // Rates per kilometer are assumed, so that most shifts meet no crash.
        // Denver has some 50 crashes a day on about 3000 km of streets.
        let kinds = [
            (SceneKind::RoadWork, if works { 0.02 } else { 0.0 }, 0),
            (
                SceneKind::Crash,
                0.0008 * busy * (1.0 + 4.0 * slick) * if freeway { 2.0 } else { 1.0 },
                window,
            ),
            (
                SceneKind::Breakdown,
                busy * if freeway { 0.015 } else { 0.002 },
                window,
            ),
        ];
        for (kind, rate, when) in kinds {
            let key = hash((self.config.seed, &date, s.road, kind as u8, when));
            let mut rng = self.rng(key);
            let hit = rng.random::<f64>() < rate * km;
            if !hit || self.incidents.done.contains(&key) || self.incidents.owns(key) {
                continue;
            }
            let until = match kind {
                SceneKind::RoadWork => f64::INFINITY,
                _ => (window + 1) as f64 * WINDOW,
            };
            match self.set_scene(world, s, kind, key, until, &mut rng) {
                Some(false) => _ = self.incidents.done.insert(key),
                Some(true) => {
                    let (p, _) = s.lanes[0].line.at(s.lanes[0].line.len() / 2.0);
                    tracing::debug!(
                        "{kind:?} on a street near {:?}",
                        rtd_core::geo::unproject(p.truncate())
                    );
                }
                None => {}
            }
            return;
        }
    }

    /// Lays a site out.  `None` when the place is in the player's sight, and
    /// false when there is no room.
    fn set_scene(
        &mut self,
        world: &World,
        s: &Arc<Street>,
        kind: SceneKind,
        key: u64,
        until: f64,
        rng: &mut Pcg32,
    ) -> Option<bool> {
        let lanes: Vec<usize> = s
            .car_lanes()
            .filter(|&l| s.lanes[l].kind != LaneKind::Express)
            .collect();
        let freeway = s.class <= RoadClass::Trunk && s.speed > 22.0;
        let shoulder = kind == SceneKind::Breakdown && freeway;
        if lanes.len() < 2 && !shoulder {
            return Some(false);
        }
        let right = kind == SceneKind::Breakdown || rng.random_bool(0.7);
        let lane = if right { *lanes.last()? } else { lanes[0] };
        // Beside a bus lane, only the other edge is free.
        if right && lane + 1 != s.lanes.len() && kind != SceneKind::Crash {
            return Some(false);
        }
        let line = &s.lanes[lane].line;
        let span = match kind {
            SceneKind::RoadWork => rng.random_range(35.0..80.0_f64),
            SceneKind::Crash => 34.0,
            SceneKind::Breakdown => 8.0,
        };
        let (first, last) = (32.0, line.len() - span - 30.0);
        if last < first {
            return Some(false);
        }
        let from = rng.random_range(first..=last);
        let to = from + span;
        let gap = [from, (from + to) / 2.0, to]
            .iter()
            .map(|x| line.at(*x).0.distance(self.focus))
            .fold(f64::INFINITY, f64::min);
        if gap < if self.opening() { 45.0 } else { HIDDEN } {
            return None;
        }
        let stops = &self.day.schedule.net.stops;
        let taken = |x: f64| {
            let p = line.at(x).0.truncate();
            stops
                .iter()
                .any(|q| DVec2::new(q.pos[0] as f64, q.pos[1] as f64).distance(p) < 32.0)
        };
        let marks = (0..=((span / 20.0) as usize)).map(|k| from + k as f64 * 20.0);
        if kind != SceneKind::Crash && marks.clone().any(taken) {
            return Some(false);
        }
        let width = s.lanes[lane].width;
        let mut closed = Vec::new();
        let toward = if right { 1.0 } else { -1.0 };
        // A taper leads traffic out of the lane.
        let mut x = from - TAPER;
        while x < to {
            let step = (to - x).min(TAPER / 4.0);
            let (p, t) = line.at(x + step / 2.0);
            let open = ((from - x - step / 2.0) / TAPER).max(0.0);
            let wide = (width - 0.6) * (1.0 - open);
            let aside = -toward * (width - 0.6 - wide) / 2.0;
            closed.push((
                Rect {
                    center: p.truncate() + t.perp() * aside,
                    axis: t,
                    half: DVec2::new(step / 2.0, wide / 2.0),
                },
                p.z,
            ));
            x += step;
        }
        if !shoulder
            && closed
                .iter()
                .any(|(r, z)| self.space.blocked(r, *z, 0.3, None))
        {
            return Some(false);
        }
        let mut props = Vec::new();
        let mut put = |kind, x: f64, left: f64| {
            let (p, t) = line.at(x);
            props.push(Prop {
                kind,
                position: p + (t.perp() * left).extend(0.0),
                heading: (-t).to_angle(),
            });
        };
        let edge = width / 2.0 - 0.25;
        match kind {
            SceneKind::RoadWork => {
                let marker = if freeway || s.speed > 17.0 {
                    PropKind::Barrel
                } else {
                    PropKind::Cone
                };
                for k in 0..5 {
                    let f = k as f64 / 5.0;
                    put(
                        marker,
                        from - TAPER * (1.0 - f),
                        toward * edge * (2.0 * f - 1.0),
                    );
                }
                let mut x = from;
                while x <= to {
                    put(marker, x, toward * edge);
                    x += 7.0;
                }
                let arrow = if right {
                    PropKind::ArrowLeft
                } else {
                    PropKind::ArrowRight
                };
                put(arrow, from + 2.0, 0.0);
                let ahead = (from - if freeway { 150.0 } else { 70.0 }).max(3.0);
                let outer: f64 = s.lanes[lane + 1..].iter().map(|l| l.width).sum();
                put(PropKind::RoadWorkSign, ahead, -(width / 2.0 + outer + 0.9));
            }
            SceneKind::Crash => {
                for k in 0..4 {
                    put(
                        PropKind::Flare,
                        from - 6.0 - 9.0 * k as f64,
                        toward * (edge - 0.6 * k as f64),
                    );
                }
            }
            SceneKind::Breakdown => {}
        }
        let crews: &[(Kind, f64, Activity, bool)] = match kind {
            SceneKind::RoadWork => &[
                (Kind::DumpTruck, 0.45, Activity::Standing, true),
                (Kind::Pickup, 0.85, Activity::Standing, true),
            ],
            SceneKind::Crash => &[
                (Kind::PoliceCar, 0.25, Activity::Standing, true),
                (Kind::Sedan, 0.62, Activity::Disabled, false),
                (Kind::Suv, 0.80, Activity::Disabled, false),
            ],
            SceneKind::Breakdown => &[(Kind::Sedan, 1.0, Activity::Disabled, false)],
        };
        for &(kind, at, activity, beacon) in crews {
            let (p, t) = line.at(from + span * at);
            let kind = match (kind, activity) {
                (_, Activity::Disabled) => common(rng),
                _ => kind,
            };
            let aside = match (shoulder, activity) {
                (true, _) => -(width / 2.0 + 1.4),
                (_, Activity::Disabled) => rng.random_range(-0.4..0.4),
                _ => 0.0,
            };
            let turn = if activity == Activity::Disabled && !shoulder {
                rng.random_range(-0.12..0.12)
            } else {
                0.0
            };
            let axis = DVec2::from_angle(t.to_angle() + turn);
            let wobble = (rng.random::<f64>() - 0.5) * 0.02;
            if self.stand(
                world,
                kind,
                p,
                axis,
                (aside, wobble),
                key,
                f64::INFINITY,
                activity,
                rng,
            ) {
                let v = self.vehicles.last_mut().expect("just added");
                v.lights.beacon = beacon;
                v.lights.hazard = !beacon;
            }
        }
        let ends = (line.at(from).0, line.at(to).0);
        if kind == SceneKind::RoadWork {
            for &(rect, z) in &closed {
                self.space.add(Body {
                    rect,
                    z,
                    velocity: DVec2::ZERO,
                    owner: Owner::Fixed,
                });
            }
        } else {
            closed.clear();
        }
        self.incidents.sites.push(Site {
            scene: Scene {
                kind,
                start: ends.0,
                end: ends.1,
            },
            key,
            until,
            props,
            closed,
            lane: (!shoulder).then_some((s.road, lane as u8, from - TAPER, to)),
        });
        self.incidents.index();
        Some(true)
    }

    /// Sends police, firefighters, and paramedics.
    fn send_help(&mut self, world: &World) {
        let time = self.time;
        if let Some(k) = self.incidents.calls.iter().position(|c| time > c.1) {
            let (to, _, hurt) = self.incidents.calls.swap_remove(k);
            let until = time + if hurt { 900.0 } else { 480.0 };
            self.dispatch(world, Kind::PoliceCar, Some(to), Call::Scene { until });
            if hurt {
                self.dispatch(world, Kind::FireEngine, Some(to), Call::Scene { until });
                self.dispatch(world, Kind::Ambulance, Some(to), Call::Scene { until });
            }
        }
        if !self.ticks.is_multiple_of(10) || self.incidents.sirens.len() > 1 {
            return;
        }
        // Sirens pass every half hour downtown, and less often elsewhere.
        // Assumed.
        let hour = (time / 3600.0).rem_euclid(24.0);
        let every = if crate::signals::downtown(self.focus.truncate()) {
            1800.0
        } else {
            4500.0
        } * if (7.0..23.0).contains(&hour) {
            1.0
        } else {
            2.5
        };
        let mut rng = self.rng(("siren", time.to_bits()));
        if rng.random::<f64>() < DT * 10.0 / every * self.config.incidents {
            let kind = match rng.random::<f64>() {
                r if r < 0.5 => Kind::PoliceCar,
                r if r < 0.8 => Kind::Ambulance,
                _ => Kind::FireEngine,
            };
            self.dispatch(world, kind, None, Call::Through);
        }
    }

    /// Sends a police car, fire engine, or ambulance past the player, with
    /// lights and siren.  Returns whether there is a way.
    pub fn send_siren(&mut self, world: &World, kind: Kind) -> bool {
        self.dispatch(world, kind, None, Call::Through)
    }

    /// Sends an ambulance with lights and siren to a place on a street, where
    /// the crew stays for `stay` seconds.  Returns whether there is a way.
    pub fn send_ambulance(&mut self, world: &World, to: DVec3, stay: f64) -> bool {
        let until = self.time + stay;
        self.dispatch(world, Kind::Ambulance, Some(to), Call::Scene { until })
    }

    /// Starts a vehicle with lights and siren out of sight.  Without a
    /// destination, the vehicle passes the player.
    pub(crate) fn dispatch(
        &mut self,
        world: &World,
        kind: Kind,
        to: Option<DVec3>,
        call: Call,
    ) -> bool {
        let center = self.focus;
        let mut rng = self.rng(("dispatch", kind as u8, self.time.to_bits()));
        let far: Vec<Arc<Street>> = self
            .streets_near()
            .into_iter()
            .filter(|s| {
                let p = s.lanes[0].line.at(s.lanes[0].line.len() / 2.0).0;
                s.class <= RoadClass::Secondary
                    && !s.link
                    && (260.0..700.0 * self.config.span).contains(&p.distance(center))
            })
            .collect();
        for _ in 0..12 {
            if far.is_empty() {
                return false;
            }
            let s = &far[rng.random_range(0..far.len())];
            let line = &s.lanes[*s.car_lanes().collect::<Vec<_>>().first().unwrap_or(&0)].line;
            let (from, t) = line.at(line.len() / 2.0);
            // Those who only pass drive by the player, and well beyond.
            let goal = to.unwrap_or_else(|| {
                let away = (center - from).truncate().normalize_or(t);
                center + (away * 750.0 * self.config.span).extend(0.0)
            });
            if (goal - from).truncate().dot(t) < 0.0 {
                continue;
            }
            let Some(path) = world
                .route_within(from, Some(t.to_angle()), goal, None, LONGEST, Router::Car)
                .map(|r| world.route_path(&r, Router::Car))
                .filter(|p| p.length() > 120.0)
            else {
                continue;
            };
            let track = Arc::new(Track::new(&self.streets.graph, &path));
            if to.is_none() {
                let close = (0..(track.line.len() / 25.0) as usize)
                    .map(|k| track.line.at(k as f64 * 25.0).0.distance(center))
                    .fold(f64::INFINITY, f64::min);
                if close > 130.0 {
                    continue;
                }
            }
            let (p, t) = track.line.at(1.0);
            let traits = kind.traits();
            let spot = Rect {
                center: p.truncate() - t * (traits.length / 2.0),
                axis: t,
                half: DVec2::new(traits.length / 2.0 + 6.0, 1.3),
            };
            if self.space.blocked(&spot, p.z, 0.0, None) {
                continue;
            }
            let mut course = Course::default();
            let whole = track.line.len();
            course.push(Place::Track(track), 1.0, whole);
            let body = chain(
                &[traits.length],
                traits.width,
                traits.height,
                p,
                t.to_angle(),
            );
            let temper = Temper {
                pace: 1.3,
                headway: 0.9,
                standoff: 2.0,
                accel: traits.accel,
                brake: 2.2,
                lateral: traits.lateral * 1.2,
                margin: 1.2,
                careless: false,
                react: 0.2,
                courtesy: 1.0,
            };
            self.add(world, kind, body, course, 9.0, 0.0, temper, &mut rng);
            let (v, d) = (
                self.vehicles.last_mut().expect("just added"),
                self.drivers.last_mut().expect("just added"),
            );
            v.activity = Activity::Responding;
            v.lights.beacon = true;
            d.role = Role::Call(call);
            return true;
        }
        false
    }

    /// What a driver on a call does at the end of the way.
    pub(crate) fn answer(&mut self, i: usize) -> Option<f64> {
        let time = self.time;
        let span = self.config.span;
        let near = self.vehicles[i].front().distance(self.focus);
        let (v, d) = (&mut self.vehicles[i], &mut self.drivers[i]);
        let Role::Call(call) = &d.role else {
            return None;
        };
        let left = d.course.end() - d.x;
        match *call {
            Call::Through => {
                if near > 600.0 * span && left < 60.0 || near > 950.0 * span || left < 4.0 {
                    d.leaving = true;
                }
                None
            }
            Call::Scene { until } => {
                // Close to the scene, traffic may leave no way on.  An
                // intersection before the scene holds the vehicle only for a while.
                let stuck = || {
                    let crossing = d.course.gate(d.x, left).is_some();
                    d.still > if crossing { 120.0 } else { 8.0 }
                };
                let arrives = left < 26.0 || left < 90.0 && stuck();
                if arrives && v.activity == Activity::Responding {
                    if v.speed < 0.3 {
                        v.activity = Activity::Standing;
                    }
                } else if v.activity == Activity::Standing && time > until && near > 120.0 {
                    d.leaving = true;
                }
                (arrives || v.activity == Activity::Standing).then_some(if left > 14.0 {
                    4.0
                } else {
                    0.0
                })
            }
        }
    }

    /// Finds room at the curb for damaged cars, and lets drivers leave the
    /// scene of a minor crash.
    fn wrap_up(&mut self) {
        let time = self.time;
        for i in 0..self.drivers.len() {
            let d = &self.drivers[i];
            let seeks = |r: &Refuge| time > r.from && r.spot.is_none();
            if d.trouble.is_some() && d.refuge.as_ref().is_some_and(seeks) {
                let spot = self.room_at_curb(i);
                if let Some(r) = &mut self.drivers[i].refuge {
                    r.spot = spot.map(|(x, side)| (Some(x), side));
                }
            }
        }
        for (v, d) in self.vehicles.iter_mut().zip(&mut self.drivers) {
            let Some(until) = d.trouble else { continue };
            let refuge = d.refuge.filter(|r| time > r.from);
            if let Some(Refuge {
                spot: None, end, ..
            }) = refuge
            {
                v.activity = Activity::Driving;
                if d.x > end {
                    d.trouble = None;
                    d.refuge = None;
                    v.lights.hazard = false;
                }
            } else if let Some((x, side)) = refuge.and_then(|r| r.spot) {
                if x.is_none_or(|x| x - d.x < 26.0) {
                    d.base = side;
                    d.wanted_aside = side;
                }
                if x.is_some_and(|x| d.x > x + 3.0) && (d.aside - side).abs() > 0.2 {
                    // Someone took the space.
                    (d.base, d.wanted_aside) = (0.0, 0.0);
                    d.refuge = refuge.map(|r| Refuge { spot: None, ..r });
                }
                if v.speed < 0.1 && (d.aside - side).abs() < 0.2 {
                    v.activity = Activity::Disabled;
                }
                // A tow truck comes when nobody looks.
                d.leaving |= time > until && v.front().distance(self.focus) > HIDDEN;
            } else if time > until {
                d.trouble = None;
                v.activity = Activity::Driving;
                v.lights.hazard = false;
            }
        }
    }

    /// Whether a vehicle which cannot stop in time on a slick road hits what
    /// is ahead.  Most drivers steer clear, or bump the curb instead.
    pub(crate) fn slides(&self, i: usize) -> bool {
        let wrecks = self.drivers.iter().filter(|d| d.trouble.is_some()).count();
        wrecks < 5
            && self
                .rng(("slide", self.vehicles[i].id.0, self.time.to_bits()))
                .random_bool(0.15)
    }

    /// A vehicle runs into something at a closing speed in m/s.
    pub(crate) fn crash(&mut self, i: usize, other: Owner, speed: f64) {
        let id = self.vehicles[i].id;
        let involved: Vec<usize> = match other {
            Owner::Vehicle(j) => vec![i, j as usize],
            _ => vec![i],
        };
        let fresh = involved
            .iter()
            .any(|&k| self.vehicles[k].activity != Activity::Disabled);
        if !fresh {
            return;
        }
        self.events.push(Event::Collision {
            vehicle: id,
            other: match other {
                Owner::Vehicle(j) => Some(self.vehicles[j as usize].id),
                _ => None,
            },
            speed,
        });
        let hurt = speed > 7.0;
        let mut rng = self.rng(("crash", id.0));
        let at = self.vehicles[i].front();
        tracing::debug!(
            "crash of {} at {speed:.1} m/s, {}, near {:?}",
            id.0,
            match other {
                Owner::Player => "with the player",
                _ if self.time < self.drivers[i].glance + 1.5 => "looked away",
                _ => "slid",
            },
            rtd_core::geo::unproject(at.truncate()),
        );
        let stay = if hurt {
            rng.random_range(900.0..1500.0)
        } else {
            rng.random_range(150.0..420.0)
        };
        let wait = self.time + rng.random_range(10.0..30.0);
        // Nobody calls for help when all can drive on.
        let mut stuck = false;
        for k in involved {
            if !matches!(self.drivers[k].role, Role::Car) {
                stuck = true;
                continue;
            }
            // Assumed: most cars still roll after a light crash.
            let rolls = !rng.random_bool(if hurt { 0.6 } else { 0.05 });
            let refuge = if let Some(side) = self.shoulder(k) {
                Some((Some((None, side)), 0.0))
            } else if other == Owner::Player {
                // The operator needs the driver's name and insurer.
                let spot = self.room_at_curb(k).filter(|_| rolls);
                spot.map(|(x, side)| (Some((Some(x), side)), 0.0))
            } else {
                rolls.then_some((None, SEARCH))
            };
            let (v, d) = (&mut self.vehicles[k], &mut self.drivers[k]);
            v.activity = Activity::Disabled;
            v.lights.hazard = true;
            d.trouble = Some(self.time + stay);
            d.refuge = refuge.map(|(spot, far)| Refuge {
                from: wait,
                spot,
                end: d.x + far,
            });
            stuck |= !rolls || d.refuge.is_none();
        }
        if self.incidents.calls.len() < 2 && (hurt || rng.random_bool(0.3)) && stuck {
            let wait = rng.random_range(90.0..260.0);
            self.incidents.calls.push((at, self.time + wait, hurt));
        }
    }

    /// Where a car finds an empty space in the parking lane ahead, large enough
    /// to drive in forward: course meters, and meters left of the lane's
    /// center.
    fn room_at_curb(&mut self, i: usize) -> Option<(f64, f64)> {
        const REACH: f64 = 60.0;
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let (street, lane, left) = d.course.lane(d.x)?;
        if lane + 1 != street.lanes.len() || v.length() > 6.0 {
            return None;
        }
        let (street, x, length) = (street.clone(), d.x, v.length());
        let curb = curbs::curb(&street)?;
        let line = &street.lanes[lane].line;
        let here = line.len() - left;
        let stalls = self.stalls(street.road, curb);
        let home = curbs::home(&street);
        let me = Owner::Vehicle(i as u32);
        (1..stalls.len()).find_map(|k| {
            let (p, t) = curb.at(curbs::stall(k));
            let (at, side) = line.project(p.truncate(), 0.0..line.len());
            let ahead = at - here;
            let empty = |k| self.parks(self.slot(street.road, k), home).is_none();
            let stops = &self.day.schedule.net.stops;
            let near = |s: &rtd_core::network::Stop| {
                DVec2::new(s.pos[0].into(), s.pos[1].into()).distance(p.truncate()) < curbs::STOP
            };
            let space = Rect {
                center: p.truncate() - t * length,
                axis: t,
                half: DVec2::new(length, 1.0),
            };
            ((12.0..REACH).contains(&ahead)
                && stalls[k]
                && stalls[k - 1]
                && empty(k)
                && empty(k - 1)
                && !self.space.blocked(&space, p.z, 0.2, Some(me))
                && !stops.iter().any(near))
            .then_some((x + ahead, side))
        })
    }

    /// Meters left of the lane's center to where a vehicle stands on the
    /// shoulder of a freeway.
    fn shoulder(&self, i: usize) -> Option<f64> {
        let d = &self.drivers[i];
        // Where roads join, the lane beyond shows on which side to stand.
        let (s, lane, _) = [0.0, 15.0, 30.0, 45.0]
            .into_iter()
            .find_map(|on| d.course.lane(d.x + on))?;
        if s.class > RoadClass::Trunk || s.speed < 22.0 {
            return None;
        }
        let e = &self.streets.graph.edges[s.road.edge().ix()];
        let paved = |l: &&rtd_core::world::Lane| !crate::streets::travel(l.kind);
        let width = |lanes: &mut dyn Iterator<Item = &rtd_core::world::Lane>| -> f32 {
            lanes.take_while(paved).map(|l| l.width).sum()
        };
        let (mut left, mut right) = (width(&mut e.lanes.iter()), width(&mut e.lanes.iter().rev()));
        if !s.road.forward() {
            (left, right) = (right, left);
        }
        let half = self.vehicles[i].sections[0].rect().half.y;
        let aside = s.lanes[lane].width / 2.0 + half + 0.3;
        match (lane == 0, lane + 1 == s.lanes.len()) {
            (true, true) => Some(if left > right { aside } else { -aside }),
            (true, false) => Some(aside),
            (false, true) => Some(-aside),
            _ => None,
        }
    }

    /// The player's bus took `lost` m/s off one section of a vehicle, after both
    /// met at `closing` m/s.
    pub fn strike(&mut self, id: VehicleId, lost: f64, closing: f64) {
        let Some(v) = self.vehicles.iter_mut().find(|v| v.id == id) else {
            return;
        };
        v.speed = (v.speed - lost / v.sections.len() as f64).max(0.0);
        let struck = &mut self.incidents.struck;
        if closing > HARD && struck.iter().all(|s| s.0 != id) {
            struck.push((id, closing));
        }
    }

    /// Notices when the player's bus hits a vehicle.
    pub(crate) fn feel_player(&mut self) {
        for (id, speed) in std::mem::take(&mut self.incidents.struck) {
            if let Some(i) = self.vehicles.iter().position(|v| v.id == id) {
                self.crash(i, Owner::Player, speed);
            }
        }
        let Some(p) = &self.player else { return };
        if p.sections.is_empty() || p.velocity.length() < 1.0 {
            return;
        }
        let (z, velocity, sections) = (p.position.z, p.velocity, p.sections.clone());
        let reach = p.length() + 25.0;
        let at = p.position.truncate();
        let train = p.kind == PlayerKind::Train;
        for i in 0..self.vehicles.len() {
            let v = &self.vehicles[i];
            if v.front().truncate().distance(at) > reach
                || (v.front().z - z).abs() > 3.0
                || matches!(v.activity, Activity::Disabled)
            {
                continue;
            }
            let speed = (velocity - v.velocity()).length();
            // A train's cars bend, but count as straight boxes, which reach
            // over the next track in a tight curve.
            let least = if train && v.kind == Kind::Train {
                1.5
            } else {
                0.0
            };
            let hit = v
                .sections
                .iter()
                .any(|s| sections.iter().any(|r| r.overlap(&s.rect()) > least));
            if hit && speed > HARD {
                self.crash(i, Owner::Player, speed);
            }
        }
    }

    pub(crate) fn give_way(&self, i: usize) -> Option<Way> {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        if self.incidents.sirens.is_empty() || v.activity != Activity::Driving {
            return None;
        }
        let (front, axis) = (v.front(), v.heading());
        let near = self.incidents.sirens.iter().find(|s| {
            let r = front.truncate() - s.front;
            let (ahead, side) = (r.dot(s.axis), s.axis.perp_dot(r).abs());
            let same = axis.dot(s.axis);
            if s.owner == i || (front.z - s.z).abs() > 4.0 || side > 14.0 {
                return false;
            }
            let divided = d.course.lane(d.x).is_some_and(|l| l.0.one_way);
            same > 0.6 && (-6.0..95.0).contains(&ahead)
                || same < -0.6 && !divided && (-6.0..60.0).contains(&ahead)
        })?;
        // Whoever pulled over in the wrong place moves on, and so does the
        // traffic ahead, or no room ever opens.
        let halted = self.drivers[near.owner].still > 3.0;
        let stuck = halted && near.front.distance(front.truncate()) < 25.0 + v.length();
        // Nobody stops inside an intersection, or on a freeway.
        let rear = d.x - v.length() - 4.0;
        let inside = d
            .course
            .gate(rear, d.x - rear)
            .is_some_and(|g| !g.hub.merge && g.enter - d.x < 1.0);
        let fast = d.course.limit(d.x).0 > 23.0;
        let room = match d.course.lane(d.x) {
            Some((s, l, _)) if l + 1 == s.lanes.len() => 1.0,
            _ => 0.7,
        };
        Some(Way {
            aside: d.base - room,
            stop: !inside && !fast && !halted,
            push: stuck,
        })
    }

    /// Meters to where a driver stops for a school bus.
    pub(crate) fn school_stop(&self, i: usize) -> Option<f64> {
        let v = &self.vehicles[i];
        let (front, axis) = (v.front(), v.heading());
        self.incidents
            .halts
            .iter()
            .filter_map(|h| {
                let r = h.front - front.truncate();
                let same = axis.dot(h.axis);
                let side = axis.perp_dot(r).abs();
                if h.owner == i || (front.z - h.z).abs() > 4.0 || side > 11.0 {
                    return None;
                }
                let gap = if same > 0.7 {
                    r.dot(axis) - h.length
                } else if same < -0.7 && h.both {
                    r.dot(axis)
                } else {
                    return None;
                };
                let gap = gap - 7.0;
                // Too close to stop, or past.
                let can = v.speed * v.speed / (2.0 * gap.max(0.1)) < 3.5;
                (gap > -3.0 && gap < 60.0 && can).then_some(gap.max(0.0))
            })
            .min_by(f64::total_cmp)
    }

    /// School buses pick children up along slow streets.
    fn stop_school_buses(&mut self) {
        let hour = (self.time / 3600.0).rem_euclid(24.0);
        let season =
            self.weekday() && ((6.5..8.75).contains(&hour) || (14.25..16.5).contains(&hour));
        let time = self.time;
        for (v, d) in self.vehicles.iter_mut().zip(&mut self.drivers) {
            if v.kind != Kind::SchoolBus || !matches!(d.role, Role::Car) {
                continue;
            }
            let calm = d.course.lane(d.x).is_some_and(|(s, l, left)| {
                l + 1 == s.lanes.len()
                    && s.class >= RoadClass::Secondary
                    && s.speed < 17.0
                    && left > 70.0
            });
            match d.halt {
                None if season && calm && d.rng.random::<f64>() < DT / 100.0 => {
                    d.halt = Some((d.x + 45.0, f64::INFINITY));
                }
                Some((x, until)) if until.is_infinite() => {
                    // Amber lights warn before the red ones.
                    v.lights.hazard = true;
                    if v.speed < 0.1 && x - d.x < 2.0 {
                        d.halt = Some((x, time + d.rng.random_range(14.0..32.0)));
                        v.activity = Activity::Boarding;
                        v.lights.hazard = false;
                        v.lights.beacon = true;
                    }
                }
                Some((_, until)) if time > until => {
                    d.halt = None;
                    v.activity = Activity::Driving;
                    v.lights.beacon = false;
                }
                _ => {}
            }
            let open = v.activity == Activity::Boarding;
            v.doors = (v.doors + if open { DT } else { -DT } / 2.0).clamp(0.0, 1.0);
        }
    }

    /// Whether a driver honks now.
    pub(crate) fn honks(&self, i: usize) -> bool {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let patient = (hash(v.id.0) % 100) as f64 > 20.0 * self.config.mistakes;
        if v.kind.small() || self.time - d.honked < 25.0 {
            return false;
        }
        match d.cause {
            // Someone cut in.
            Cause::Behind(_) if v.acceleration < -4.5 && v.speed > 4.0 => {
                hash((v.id.0, self.ticks)) % 100 < 8
            }
            Cause::Behind(Owner::Vehicle(j)) if !patient && d.still > 2.0 => {
                self.drivers.get(j as usize).is_some_and(|o| {
                    let odds = hash((v.id.0, self.ticks)) % 100 < 1;
                    odds && o.balk > 3.0 && !matches!(o.cause, Cause::Full(_) | Cause::LetIn)
                })
            }
            Cause::Behind(Owner::Player) if d.still > 2.0 => {
                let green = self
                    .player_line
                    .is_some_and(|l| l.aspect.is_some_and(|a| a.go()) && l.since > 5.0);
                let dawdles = self
                    .player
                    .as_ref()
                    .is_some_and(|p| !p.doors_open && !p.hazard && p.speed < 0.2);
                let odds = (v.id.0 as u64 + self.ticks).is_multiple_of(30);
                green && dawdles && odds && self.player_free()
            }
            _ => false,
        }
    }

    /// Streets where traffic runs, each once.
    pub(crate) fn streets_near(&self) -> Vec<Arc<Street>> {
        let mut seen = FxHashSet::default();
        self.region_streets()
            .filter(|s| seen.insert(s.road))
            .cloned()
            .collect()
    }
}

/// An ordinary car.
fn common(rng: &mut Pcg32) -> Kind {
    match rng.random::<f64>() {
        r if r < 0.34 => Kind::Sedan,
        r if r < 0.46 => Kind::Hatchback,
        r if r < 0.8 => Kind::Suv,
        r if r < 0.95 => Kind::Pickup,
        _ => Kind::Minivan,
    }
}
