//! Drives an RTD bus along a trip by the rules, and notes whoever touches the
//! bus, or holds the bus up.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use glam::DVec2;
use rtd_core::geo;
use rtd_core::network::Mode;
use rtd_core::world::Control;
use rtd_schedule::{Day, VehicleIx};
use rtd_traffic::{
    Aspect, Config, DT, Kind, Player, PlayerKind, Rect, StopLine, Traffic, VehicleId, Weather,
};
use rtd_world::{RoadPath, Turn, World};

const LENGTH: f64 = 12.2;
const WIDTH: f64 = 2.6;

/// Someone who touched the bus.
pub struct Touch {
    pub kind: Kind,
    /// The most in the last second, in m/s.
    pub speed: f64,
    /// Whether the other came from the side, or head on.
    pub across: bool,
    /// Speed of the bus, in m/s.
    #[allow(dead_code, reason = "only the right-of-way test reads the speed")]
    pub bus: f64,
    pub text: String,
}

pub struct Report {
    pub touches: Vec<Touch>,
    /// Where the bus stood for four minutes, and why.
    pub holds: Vec<String>,
    /// Position in the pattern of each stop, with the seconds of the day when
    /// the bus came and was due.
    #[allow(dead_code, reason = "only the trips example prints the stops")]
    pub stops: Vec<(usize, f64, f64)>,
    pub kilometers: f64,
    pub minutes: f64,
    /// Seconds behind the schedule at the end.
    pub late: f64,
}

pub struct Drive<'a> {
    pub world: &'a World,
    pub day: &'a Arc<Day>,
    pub vehicle: VehicleIx,
    pub trip: usize,
    pub seed: u64,
    /// Drives only the stretch this many meters around a place.
    pub near: Option<(DVec2, f64)>,
}

pub struct Trip {
    pub route: String,
    pub direction: u8,
    pub vehicle: VehicleIx,
    /// Counts within the vehicle's day.
    pub trip: usize,
}

/// The first bus trip of every route in each direction after a time.
pub fn first_trips(day: &Day, start: f64) -> Vec<Trip> {
    let net = &day.schedule.net;
    let mut firsts = BTreeMap::<(String, u8), (f64, VehicleIx, usize)>::new();
    for v in day.ids() {
        for (k, t) in day.vehicle(v).trips.iter().enumerate() {
            let p = &net.patterns[net.trips[t.ix()].pattern.ix()];
            let route = &net.routes[p.route.ix()];
            let begins = day.timeline(v, k).start().0 as f64;
            if route.mode != Mode::Bus || begins < start {
                continue;
            }
            let e = firsts
                .entry((route.short_name.clone(), p.direction))
                .or_insert((f64::MAX, v, k));
            if begins < e.0 {
                *e = (begins, v, k);
            }
        }
    }
    let trip = |((route, direction), (_, vehicle, trip))| Trip {
        route,
        direction,
        vehicle,
        trip,
    };
    firsts.into_iter().map(trip).collect()
}

fn at(p: DVec2) -> String {
    let (lat, lon) = geo::unproject(p);
    format!("{lat:.5},{lon:.5}")
}

/// Whether someone is still on the way across ahead of the bus.
fn crossing(traffic: &Traffic, line: &StopLine, world: &World, bus: &Rect) -> bool {
    let c = world.roads.junctions[line.junction.ix()].center;
    let center = DVec2::new(c[0] as f64, c[1] as f64);
    traffic.vehicles().iter().any(|v| {
        let r = v.front().truncate() - bus.center;
        v.speed > 0.3
            && (v.front().truncate() - center).length() < 16.0
            && v.heading().dot(bus.axis).abs() < 0.6
            && r.dot(bus.axis) > 6.0
            && r.dot(bus.axis) < 45.0
            && bus.axis.perp_dot(r) * bus.axis.perp_dot(v.heading()) < 2.0
    })
}

/// Whether someone who has to be let through comes near the intersection.
fn busy(traffic: &Traffic, line: &StopLine, world: &World, bus: &Rect) -> bool {
    let c = world.roads.junctions[line.junction.ix()].center;
    let center = DVec2::new(c[0] as f64, c[1] as f64);
    traffic.vehicles().iter().any(|v| {
        let to = center - v.front().truncate();
        let ahead = (v.front().truncate() - bus.center).dot(bus.axis) > 0.0;
        let comes = to.normalize_or_zero().dot(v.heading()) > 0.7;
        let inside = to.length() < 14.0;
        ahead && v.speed > 0.5 && (inside || comes && to.length() < v.speed * 6.0 + 14.0)
    })
}

impl Drive<'_> {
    /// `None` when the trip does not pass the place.
    pub fn run(&self) -> Option<Report> {
        let (day, net) = (self.day, &self.day.schedule.net);
        let trip = &net.trips[day.vehicle(self.vehicle).trips[self.trip].ix()];
        let pattern = &net.patterns[trip.pattern.ix()];
        let path = RoadPath::from_shape(&self.world.roads, &net.shapes[pattern.shape.ix()]);
        let timeline = day.timeline(self.vehicle, self.trip);
        let last = pattern.stops.last().map_or(f64::MAX, |s| s.dist as f64);
        let (mut x, mut end) = (LENGTH, last.min(path.length() - 5.0));
        if let Some((p, reach)) = self.near {
            let (along, _) = path.project(p, 0.0..path.length());
            if path.at(along).0.truncate().distance(p) > reach {
                return None;
            }
            x = (along - reach).max(LENGTH);
            end = end.min(along + reach);
        }
        let mut time = timeline.scheduled(x);
        let (first, from) = (time, x);
        let config = Config {
            seed: self.seed,
            mistakes: 0.0,
            incidents: 0.0,
            ..Config::default()
        };
        let mut traffic = Traffic::new(self.world, day.clone(), config);
        let mut stops = pattern.stops.iter().map(|s| s.dist as f64).enumerate();
        let mut stop = stops.find(|s| s.1 > x + 5.0);
        let mut served = Vec::new();
        let (mut v, mut dwell, mut still) = (0.0f64, 0.0, 0.0);
        let mut stopped: Option<(StopLine, f64)> = None;
        let mut passed: Option<StopLine> = None;
        let mut last = HashMap::<VehicleId, f64>::new();
        let (mut touches, mut holds) = (Vec::new(), Vec::new());
        let mut fast = HashMap::<VehicleId, f64>::new();
        let mut trace = HashMap::<VehicleId, VecDeque<String>>::new();
        let mut tick = 0;
        while x < end && time < first + 3.0 * 3600.0 {
            let (front, _) = path.at(x);
            let rear = path.at(x - LENGTH).0;
            let axis = (front - rear).truncate().normalize_or(DVec2::X);
            let body = Rect {
                center: front.truncate() - axis * LENGTH / 2.0,
                axis,
                half: DVec2::new(LENGTH, WIDTH) / 2.0,
            };
            let player = Player {
                kind: PlayerKind::Bus,
                sections: vec![body],
                velocity: axis * v,
                speed: v,
                doors_open: dwell > 0.0,
                trip: Some((self.vehicle, self.trip)),
                dist: Some(x),
                ..Player::observer(front)
            };
            traffic.step(self.world, time, &Weather::default(), &player);
            time += DT;

            let leg = path.leg_at(x).and_then(|l| l.edge);
            let limit = leg.map_or(8.0, |e| {
                self.world.roads.edges[e as usize].speed_limit as f64
            });
            let mut accel = (limit - v).clamp(-2.0, 1.0);
            // Curves, and the stop.
            for k in 0..8 {
                let d = k as f64 * 6.0;
                let (a, b) = (path.at(x + d).1, path.at(x + d + 8.0).1);
                let bend = (b - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
                let slow = (1.3 * 8.0 / bend.abs().max(1e-3)).sqrt().max(2.5);
                accel = accel.min((slow * slow - v * v) / (2.0 * d.max(3.0)));
            }
            let halt = |gap: f64| {
                if gap < 0.3 {
                    -3.0
                } else {
                    -v * v / (2.0 * gap)
                }
            };
            let creep = |gap: f64, a: f64| {
                if v * v / (2.0 * gap.max(0.1)) > 0.9 {
                    halt(gap)
                } else {
                    a
                }
            };
            if let Some((k, s)) = stop {
                accel = accel.min(creep(s - x, accel));
                if s - x < 1.0 && v < 0.5 {
                    dwell = 15.0;
                    served.push((k, time, timeline.scheduled(s)));
                    stop = stops.next();
                }
            }
            if let Some(l) = traffic.lead() {
                let gap = l.distance - 2.5;
                let need = (v * v - l.speed.max(0.0).powi(2)).max(0.0) / (2.0 * gap.max(0.1));
                if need > 0.8 || gap < 1.0 + v {
                    accel = accel.min(if gap < 0.3 {
                        -4.0
                    } else {
                        -need.min(7.0) - 0.1
                    });
                }
            }
            if let Some(l) = traffic.stop_line() {
                let gap = l.distance - 0.5;
                let over = passed.as_ref().is_some_and(|p| p.junction == l.junction);
                // A platform can end past the line.
                let stands = v < 0.5 && l.aspect == Some(Aspect::Red);
                if l.distance > 0.0 || l.distance > -4.0 && (!over || stands) {
                    let mut stay = match l.aspect {
                        Some(Aspect::Red | Aspect::Yellow | Aspect::YellowArrow) => {
                            v < 2.0 || v * v / (2.0 * gap.max(0.1)) < 3.0
                        }
                        _ => false,
                    };
                    let sign = matches!(l.control, Control::MinorStop | Control::AllWayStop)
                        || l.aspect == Some(Aspect::FlashingRed);
                    let gives = sign
                        || l.control == Control::Yield
                        || l.turn == Turn::Left
                            && !matches!(l.aspect, Some(Aspect::GreenArrow | Aspect::YellowArrow));
                    if !stay && gives && gap < 60.0 {
                        let since = stopped.filter(|s| s.0.junction == l.junction).map(|s| s.1);
                        let waited = since.map_or(0.0, |s| time - s);
                        let must = sign && waited < 1.0;
                        stay = must
                            || waited < 60.0 && gap < 15.0 && busy(&traffic, &l, self.world, &body);
                        if v < 0.2 && gap < 3.0 && since.is_none() {
                            stopped = Some((l, time));
                        }
                    }
                    stay |= gap < 12.0 && crossing(&traffic, &l, self.world, &body);
                    if stay {
                        accel = accel.min(if gap < 0.0 { -3.0 } else { creep(gap, accel) });
                    }
                    if gap < v * DT + 0.6 && !stay {
                        passed = Some(l);
                    }
                }
            }
            if let Some((gap, false)) = traffic.joining()
                && still < 60.0
            {
                accel = accel.min(creep(gap, accel));
            }
            // Someone in the next lane, when the bus has to move over.
            for s in [0.7, 1.4, 2.1, 2.8] {
                let (nose, tail) = (path.at(x + v * s).0, path.at(x + v * s - LENGTH).0);
                let ahead = (nose - tail).truncate().normalize_or(axis);
                let then = Rect {
                    center: nose.truncate() - ahead * LENGTH / 2.0,
                    axis: ahead,
                    half: DVec2::new(LENGTH, WIDTH) / 2.0 + DVec2::new(2.0, 0.3),
                };
                let beside = traffic.vehicles().iter().any(|o| {
                    let mut r = o.sections[0].rect();
                    let from = (r.center - body.center).dot(axis);
                    r.center += o.heading() * o.speed * s;
                    o.heading().dot(axis) > 0.8
                        && from > -4.0
                        && (o.front().z - front.z).abs() < 3.0
                        && r.overlap(&then) > 0.0
                });
                if beside && v > 1.0 {
                    accel = accel.min(-2.0);
                }
            }
            for c in traffic.crossings().iter().filter(|c| c.active) {
                let gap = (c.position - front).truncate().dot(axis) - 6.0;
                if (c.position - front).truncate().perp_dot(axis).abs() < 9.0
                    && gap > 0.0
                    && gap < 80.0
                {
                    accel = accel.min(creep(gap, accel));
                }
            }
            if dwell > 0.0 {
                dwell -= DT;
                (v, still) = (0.0, 0.0);
                continue;
            }
            let v0 = v;
            v = (v + accel.clamp(-7.0, 1.0) * DT).max(0.0);
            x += (v0 + v) / 2.0 * DT;
            still = if v < 0.1 { still + DT } else { 0.0 };
            if (still - 240.0).abs() < DT / 2.0 {
                let lead = traffic.lead().and_then(|l| l.vehicle);
                let lead = traffic.vehicles().iter().find(|o| Some(o.id) == lead);
                let why = lead.map_or(String::new(), |o| {
                    let why = traffic.explain(o.id).unwrap_or_default();
                    format!(
                        "behind {:?} {} {:?} at {}, {why}",
                        o.kind,
                        o.id.0,
                        o.activity,
                        at(o.front().truncate())
                    )
                });
                holds.push(format!(
                    "{} {:.0} s: {:?} {why}",
                    at(front.truncate()),
                    time,
                    traffic.stop_line()
                ));
            }
            tick += 1;
            if tick % 10 == 0 {
                trace.retain(|id, _| traffic.vehicles().iter().any(|o| o.id == *id));
                for o in traffic.vehicles() {
                    if (o.front() - front).length() > 60.0 {
                        trace.remove(&o.id);
                        continue;
                    }
                    let deep = o.sections.iter().map(|s| s.rect().overlap(&body));
                    let gap = -deep.fold(f64::NEG_INFINITY, f64::max);
                    let r = o.front().truncate() - front.truncate();
                    let t = trace.entry(o.id).or_default();
                    t.push_back(format!(
                        "    {time:.0} s: gap {gap:.1}, nose {:.0} ahead {:.0} left, facing {:.1}, {:.1} m/s; bus {v:.1} m/s, line {:?}; {}\n",
                        r.dot(axis), axis.perp_dot(r), o.heading().dot(axis), o.speed,
                        traffic.stop_line().map(|p| (p.junction.0, p.distance as i32, p.aspect)),
                        traffic.explain(o.id).unwrap_or_default().replace("trapped false None, ", "")
                    ));
                    if t.len() > 9 {
                        t.pop_front();
                    }
                }
            }
            for o in traffic.vehicles() {
                // Loses 10 m/s in a second.
                let most = fast.entry(o.id).or_default();
                *most = o.speed.max(*most - 10.0 * DT);
                let most = *most;
                if o.presence < 1.0 || (o.front().z - front.z).abs() > 3.0 {
                    continue;
                }
                let deep = o.sections.iter().map(|s| s.rect().overlap(&body));
                let deep = deep.fold(f64::NEG_INFINITY, f64::max);
                if deep < 0.0 || last.insert(o.id, time).is_some_and(|t| time - t < 20.0) {
                    continue;
                }
                let mut text = format!(
                    "{:?} {} at {} {:.1} m/s, bus {v:.1} m/s, {:.0} s: passed {:?} next {:?} {}\n",
                    o.kind,
                    o.id.0,
                    at(o.front().truncate()),
                    o.speed,
                    time,
                    passed.map(|p| (p.junction.0, p.control, p.turn, p.aspect)),
                    traffic.stop_line().map(|p| (
                        p.junction.0,
                        p.distance as i32,
                        p.control,
                        p.turn,
                        p.aspect
                    )),
                    traffic.explain(o.id).unwrap_or_default()
                );
                text.extend(trace.remove(&o.id).into_iter().flatten());
                touches.push(Touch {
                    kind: o.kind,
                    speed: most,
                    across: o.heading().dot(axis) < 0.8,
                    bus: v,
                    text,
                });
            }
        }
        Some(Report {
            touches,
            holds,
            stops: served,
            kilometers: (x - from) / 1000.0,
            minutes: (time - first) / 60.0,
            late: time - timeline.scheduled(x),
        })
    }
}
