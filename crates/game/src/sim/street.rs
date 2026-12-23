//! The street around the player: signals, scheduled buses and trains, and
//! traffic.

use std::sync::Arc;

use glam::{DQuat, DVec2, DVec3};
use rtd_core::world::{Control, JunctionIx};
use rtd_ops::input::{Aspect as Shown, Event, Lead, RailAspect as Block, RailSignal, SignalAhead};
use rtd_passengers as people;
use rtd_physics::collision::{Body, Collider, Contact, Obstacles};
use rtd_physics::{Bus, DT};
use rtd_schedule::{Day, VehicleIx};
use rtd_traffic::{
    Activity, Aspect, Config, Kind, Player, RailAspect, RailSignalAhead, Shape, Traffic, VehicleId,
    Weather,
};
use rtd_world::{ControlPoint, Turn, World};
use rustc_hash::{FxHashMap, FxHashSet};

use super::TICK_DT;
use super::course::Course;
use super::leg::{Leg, Line};
use crate::weather;

/// Half of a bus and half of the space which a driver wants beside the bus.
const LANE: f64 = 1.55;
/// Braking which riders accept when a signal turns yellow.
const COMFORT: f64 = 1.6;
/// Vehicles within this distance can touch the player's.
const TOUCH: f64 = 30.0;

/// A traffic signal ahead.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub junction: JunctionIx,
    /// Stop line and far side, in meters along the leg.
    pub line: f64,
    pub exit: f64,
    pub turn: Turn,
    pub aspect: Aspect,
    /// Seconds since the aspect began.
    pub since: f64,
}

/// Where the player is, and how fast.
#[derive(Clone, Copy, Debug)]
pub struct Here {
    pub time: f64,
    pub dist: f64,
    pub speed: f64,
    pub length: f64,
    pub width: f64,
}

/// A vehicle which the player overtakes, or which overtakes the player.
#[derive(Clone, Copy, Debug)]
struct Near {
    clearance: f64,
    slowest: f64,
}

pub struct Street {
    pub traffic: Traffic,
    pub light: Option<Light>,
    signal: Option<RailSignalAhead>,
    /// The player's last standstill, in meters along the leg.
    halted: f64,
    /// The intersection which the player blocks, and since when.
    blocking: Option<(JunctionIx, f64)>,
    beside: FxHashMap<VehicleId, Near>,
    shapes: Vec<Shape>,
    bodies: Vec<Body>,
    /// Trips and stops of vehicles which opened their doors already.
    met: FxHashSet<(VehicleIx, usize, usize)>,
}

impl Street {
    pub fn new(world: &World, day: Arc<Day>, seed: u64, density: f64) -> Self {
        let config = Config {
            seed,
            density,
            ..Config::default()
        };
        Self {
            traffic: Traffic::new(world, day, config),
            light: None,
            signal: None,
            halted: f64::NEG_INFINITY,
            blocking: None,
            beside: FxHashMap::default(),
            shapes: Vec::new(),
            bodies: Vec::new(),
            met: FxHashSet::default(),
        }
    }

    pub fn step(
        &mut self,
        world: &World,
        sky: &Weather,
        player: &Player,
        leg: &Leg,
        here: Here,
        events: &mut Vec<Event>,
    ) {
        self.traffic.step(world, here.time, sky, player);
        self.shapes.clear();
        let near = self.traffic.shapes_near(player.position.truncate(), TOUCH);
        self.shapes.extend(near);
        if here.speed.abs() < 0.2 {
            self.halted = here.dist;
        }
        match &leg.line {
            Line::Road(course) => {
                self.watch_light(course, here, events);
                self.watch_neighbors(player, here, events);
            }
            Line::Rail(_) => self.watch_block(events),
        }
    }

    fn watch_light(&mut self, course: &Course, here: Here, events: &mut Vec<Event>) {
        let before = self.light.take();
        self.light = self.find_light(course, here.dist);
        let Some(light) = self.light else {
            self.blocking = None;
            return;
        };
        let left = light.line - here.dist;
        let crossed = before.is_some_and(|b| {
            b.junction == light.junction && b.line > here.dist - here.speed * TICK_DT
        });
        if crossed && left <= 0.0 {
            let halted = here.dist - self.halted < 15.0;
            let aspect = match light.aspect {
                Aspect::Red if halted && light.turn == Turn::Right => None,
                Aspect::Red => Some(Shown::Red),
                Aspect::FlashingRed if halted => None,
                Aspect::FlashingRed => Some(Shown::Red),
                Aspect::Yellow | Aspect::YellowArrow => Some(Shown::Yellow),
                _ => Some(Shown::Green),
            };
            if let Some(aspect) = aspect {
                let gap = here.speed * light.since;
                let needed = here.speed * 1.0 + here.speed.powi(2) / (2.0 * COMFORT);
                events.push(Event::SignalEntered {
                    aspect,
                    could_stop: gap > needed,
                });
            }
        }
        let inside = left < -2.0 && here.dist - here.length < light.exit;
        if inside && light.aspect == Aspect::Red && here.speed.abs() < 0.2 {
            let since = match self.blocking {
                Some((j, t)) if j == light.junction => t,
                _ => here.time,
            };
            if (3.0..3.1).contains(&(here.time - since)) {
                events.push(Event::BlockedIntersection);
            }
            self.blocking = Some((light.junction, since));
        } else if !inside {
            self.blocking = None;
        }
    }

    fn find_light(&self, course: &Course, dist: f64) -> Option<Light> {
        let point = course
            .controls_ahead(dist - 60.0, 260.0)
            .iter()
            .filter(|c| c.control == Control::Signal)
            .find(|c| c.exit > dist)?;
        let junction = point.junction?;
        if let Some(l) = self.traffic.stop_line()
            && l.junction == junction
            && let Some(aspect) = l.aspect
        {
            return Some(Light {
                junction,
                line: dist + l.distance,
                exit: point.exit,
                turn: l.turn,
                aspect,
                since: l.since,
            });
        }
        // Off the trip's path, look for the head which faces the approach.
        let (at, heading) = course.at(point.dist - 6.0);
        let head = self
            .traffic
            .heads_near(at.truncate(), 30.0)
            .into_iter()
            .filter(|h| h.id.junction == junction && (h.heading - heading).cos() > 0.7)
            .min_by(|a, b| {
                let d = |p: DVec2| p.distance(at.truncate());
                d(a.position).total_cmp(&d(b.position))
            })?;
        let shown = self.traffic.signal(head.id)?;
        let aspect = match point.turn {
            Turn::Left | Turn::UTurn => shown.left.or(shown.through),
            Turn::Right => shown.right.or(shown.through),
            Turn::Through => shown.through,
        }?;
        let line = course
            .path
            .project(head.position, point.dist - 40.0..point.dist + 5.0)
            .0;
        Some(Light {
            junction,
            line,
            exit: point.exit,
            turn: point.turn,
            aspect,
            since: shown.since,
        })
    }

    /// Stop line of a stop sign, in meters along the leg.
    pub fn sign_line(&self, point: &ControlPoint, dist: f64) -> Option<f64> {
        let l = self.traffic.stop_line()?;
        let line = dist + l.distance;
        (Some(l.junction) == point.junction && (line - point.dist).abs() < 25.0).then_some(line)
    }

    fn watch_block(&mut self, events: &mut Vec<Event>) {
        let next = self.traffic.rail_signal_ahead();
        if let Some(old) = self.signal
            && old.distance < 6.0
            && next.is_none_or(|n| n.signal != old.signal)
        {
            events.push(Event::RailSignal(RailSignal {
                aspect: block(old.aspect),
                street: false,
                authorized: false,
            }));
        }
        self.signal = next;
    }

    pub fn block_signal(&self) -> Option<SignalAhead> {
        self.signal.map(|s| SignalAhead {
            id: s.signal.0,
            distance: s.distance as f32,
            aspect: block(s.aspect),
        })
    }

    /// Bicycles which the player passes, and sirens which pass the player.
    fn watch_neighbors(&mut self, player: &Player, here: Here, events: &mut Vec<Event>) {
        let Some(front) = player.sections.first() else {
            return;
        };
        let nose = player.position.truncate();
        self.beside.retain(|&id, near| {
            let Some(v) = self.traffic.vehicle(id) else {
                return false;
            };
            let gap = v.front().truncate() - nose;
            let behind = gap.dot(front.axis) < -here.length - 3.0;
            let gone = gap.length() > 90.0;
            if v.kind == Kind::Bicycle && behind {
                events.push(Event::PassedBicyclist {
                    clearance: near.clearance as f32,
                });
                return false;
            }
            if v.activity == Activity::Responding && gone {
                events.push(Event::EmergencyVehicle {
                    yielded: near.slowest < 2.5,
                });
                return false;
            }
            !gone
        });
        for v in self.traffic.vehicles() {
            let gap = v.front().truncate() - nose;
            let along = gap.dot(front.axis);
            let aside = gap.perp_dot(front.axis).abs();
            let siren = v.activity == Activity::Responding && gap.length() < 60.0;
            let rider = v.kind == Kind::Bicycle
                && v.heading().dot(front.axis) > 0.7
                && here.speed > v.speed
                && (-here.length..0.0).contains(&along)
                && aside < 4.0;
            if siren || rider {
                let clearance = aside - here.width / 2.0 - v.sections[0].width / 2.0;
                let near = self.beside.entry(v.id).or_insert(Near {
                    clearance,
                    slowest: here.speed,
                });
                near.clearance = near.clearance.min(clearance);
                near.slowest = near.slowest.min(here.speed);
            }
        }
    }

    /// The nearest vehicle in the way within `reach` meters along the leg.
    /// `shift` tells how far left of the course the player drives at a place.
    pub fn lead(
        &self,
        course: &Course,
        dist: f64,
        reach: f64,
        shift: impl Fn(f64) -> f64,
    ) -> Option<Ahead> {
        let (here, _) = course.at(dist);
        let here = here.truncate();
        let mut best: Option<Ahead> = None;
        for v in self.traffic.vehicles() {
            if v.front().truncate().distance(here) > reach + v.length() || v.presence < 0.5 {
                continue;
            }
            for s in &v.sections {
                let r = s.rect();
                for k in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let p = r.center + r.axis * (r.half.x * k);
                    let (at, left) = course.path.project(p, dist - 2.0..dist + reach);
                    let (on, heading) = course.at(at);
                    if (on.z - s.pose.position.z).abs() > 3.5
                        || p.distance(on.truncate()) > left.abs() + 1.0
                    {
                        continue;
                    }
                    let along = r.axis.dot(DVec2::from_angle(heading));
                    let half = r.half.y * along.abs() + 0.3 * (1.0 - along.abs());
                    let end = if k.abs() == 1.0 {
                        0.0
                    } else {
                        r.half.x / 4.0 * along.abs()
                    };
                    let gap = at - dist - end;
                    if (left - shift(at)).abs() - half < LANE
                        && gap > 0.0
                        && best.is_none_or(|b| gap < f64::from(b.lead.gap))
                    {
                        best = Some(Ahead {
                            length: v.length(),
                            edge: left + half,
                            parked: v.activity == Activity::Parked,
                            stands: v.speed < 0.3
                                && !matches!(v.activity, Activity::Driving | Activity::Responding),
                            lead: Lead {
                                id: v.id.0,
                                gap: gap as f32,
                                speed: (v.speed * along).max(0.0) as f32,
                            },
                        });
                    }
                }
            }
        }
        best
    }

    /// Whether the player can move into the lane at the left for `reach`
    /// meters.
    pub fn lane_free(&self, course: &Course, dist: f64, reach: f64) -> bool {
        !self.traffic.vehicles().iter().any(|v| {
            let p = v.front().truncate();
            if p.distance(course.at(dist).0.truncate()) > 2.0 * reach {
                return false;
            }
            let (at, left) = course.path.project(p, dist - 60.0..dist + 2.0 * reach);
            let along = v.heading().dot(DVec2::from_angle(course.at(at).1));
            let beside = (1.6..6.0).contains(&left);
            // Behind and faster, or ahead and coming closer.
            beside
                && if v.speed < 0.5 {
                    left < 4.8 && (dist - 15.0..dist + reach + 5.0).contains(&at)
                } else if at < dist {
                    along > 0.5
                } else {
                    along < 0.5
                }
        })
    }

    /// Whether somebody passes, or is about to pass, the vehicle at the curb.
    pub fn passed(&self, course: &Course, dist: f64, length: f64) -> bool {
        let here = course.at(dist).0.truncate();
        self.traffic.vehicles().iter().any(|v| {
            let p = v.front().truncate();
            if v.speed < 1.0 || p.distance(here) > 70.0 {
                return false;
            }
            let (at, left) = course.path.project(p, dist - 60.0..dist + 20.0);
            let along = v.heading().dot(DVec2::from_angle(course.at(at).1));
            let reach = at + v.speed * 3.0;
            along > 0.7
                && (-1.0..4.0).contains(&left)
                && at - v.length() < dist + 4.0
                && reach > dist - length
        })
    }

    /// Whether other traffic reaches the intersection within `seconds`, so
    /// that the player must wait.  With `oncoming`, only traffic from ahead
    /// counts.
    pub fn conflict(
        &self,
        course: &Course,
        c: &ControlPoint,
        seconds: f64,
        oncoming: bool,
    ) -> bool {
        let (middle, _) = course.at((c.dist + c.exit) / 2.0);
        let (_, heading) = course.at(c.dist - 6.0);
        let ahead = DVec2::from_angle(heading);
        let middle = middle.truncate();
        let size = (c.exit - c.dist) / 2.0 + 4.0;
        self.traffic.vehicles().iter().any(|v| {
            let gap = middle - v.front().truncate();
            let to = gap.dot(v.heading());
            let same = v.heading().dot(ahead);
            let wanted = if oncoming { same < -0.7 } else { same < 0.7 };
            wanted
                && v.speed > 1.0
                && gap.perp_dot(v.heading()).abs() < size + 6.0
                && to > -size - v.length()
                && to - size < v.speed * seconds
        })
    }

    /// Lets riders at the player's stops board other vehicles, and brings
    /// riders who transfer.
    pub fn meet(&mut self, day: &Day, riders: &mut people::World) {
        let net = &day.schedule.net;
        for v in self.traffic.vehicles() {
            let Some(s) = v.service.as_ref().filter(|s| s.on_trip && v.doors > 0.9) else {
                continue;
            };
            if !self.met.insert((s.vehicle, s.trip, s.next_stop)) {
                continue;
            }
            let trip = &net.trips[day.vehicle(s.vehicle).trips[s.trip].ix()];
            let pattern = &net.patterns[trip.pattern.ix()];
            let Some(stop) = pattern.stops.get(s.next_stop).map(|s| s.stop) else {
                continue;
            };
            let out = v.heading().perp() * -(v.sections[0].width / 2.0 + 0.6);
            let door = v.front() + (out - v.heading() * 1.5).extend(0.0);
            riders.serve_other(stop, &net.routes[pattern.route.ix()].short_name, door);
            riders.transfer_in(stop, door, (v.look % 3) as usize);
        }
    }

    pub fn crossing_active(&self, at: DVec3) -> bool {
        self.traffic
            .crossings()
            .iter()
            .filter(|c| c.position.distance(at) < 30.0)
            .any(|c| c.active || c.gates > 0.05)
    }

    /// Pushes the player's bus out of other vehicles.
    pub fn collide(
        &mut self,
        bus: &mut Bus,
        collider: &mut Collider,
        still: &Obstacles,
    ) -> Option<Hit> {
        for s in &mut self.shapes {
            s.rect.center += s.velocity * DT;
        }
        let bodies = &mut self.bodies;
        bodies.clear();
        bus.collision_bodies(0, bodies);
        let own = bodies.len();
        bodies.extend(self.shapes.iter().map(|s| {
            let r = &s.rect;
            let mut b = Body::new(
                1 + s.vehicle.0,
                r.center,
                r.axis.to_angle(),
                r.half * 2.0,
                s.z,
                s.mass,
            );
            b.velocity = s.velocity;
            b
        }));
        let contacts = collider.step(bodies, still);
        let hit = strongest(contacts, own)?;
        bus.apply_collision(&bodies[..own]);
        Some(hit)
    }
}

/// A vehicle in the player's way.
#[derive(Clone, Copy, Debug)]
pub struct Ahead {
    pub lead: Lead,
    pub length: f64,
    /// How far the vehicle reaches to the left of the leg's line, in meters.
    pub edge: f64,
    /// Without a driver.
    pub parked: bool,
    /// Stopped for a while, e.g., at a bus stop or with a breakdown.
    pub stands: bool,
}

/// A contact of the player's vehicle.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub speed: f64,
    pub point: DVec2,
    /// With another vehicle, instead of something fixed.
    pub vehicle: bool,
}

pub fn strongest(contacts: &[Contact], own: usize) -> Option<Hit> {
    contacts
        .iter()
        .filter_map(|c| {
            let vehicle = match c.other {
                rtd_physics::collision::Other::Body(b) => {
                    if c.body >= own && b >= own {
                        return None;
                    }
                    true
                }
                _ if c.body >= own => return None,
                _ => false,
            };
            Some(Hit {
                speed: c.closing_speed,
                point: c.point,
                vehicle,
            })
        })
        .max_by(|a, b| a.speed.total_cmp(&b.speed))
}

fn block(aspect: RailAspect) -> Block {
    match aspect {
        RailAspect::Stop => Block::Stop,
        RailAspect::Approach => Block::Approach,
        RailAspect::Clear => Block::Clear,
    }
}

pub fn sky(day: &weather::Day, time: f64) -> Weather {
    let s = day.sky(time);
    let road = day.road(time);
    let hour = time / 3600.0;
    Weather {
        rain: s.rain.into(),
        snow: s.snow.into(),
        snow_cover: if road == rtd_physics::RoadCondition::Snow {
            1.0
        } else {
            0.0
        },
        ice: if road == rtd_physics::RoadCondition::Ice {
            1.0
        } else {
            0.0
        },
        visibility: s.visibility.into(),
        daylight: ((hour - 6.5).min(17.8 - hour) * 1.5).clamp(0.0, 1.0),
        temperature: day.temperature(time).into(),
    }
}

/// Where the body of a section points, for drawing.
pub fn rotation(pose: &rtd_traffic::Pose) -> DQuat {
    DQuat::from_rotation_z(pose.heading) * DQuat::from_rotation_y(-pose.pitch)
}
