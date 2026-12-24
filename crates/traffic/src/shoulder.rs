//! Buses on the shoulder of a freeway, and the drivers who meet them at ramps.
//! The rules for operators are in the Trailblazer, August 2025, page A40.

use glam::DVec2;
use rand::{Rng, RngExt};
use rtd_core::world::{EdgeIx, RoadGraph, Shoulder};
use rustc_hash::FxHashMap;

use crate::course::Place;
use crate::drive::Temper;
use crate::fleet::Phase;
use crate::geom::{Line, Rect, xy};
use crate::space::Owner;
use crate::traffic::{Cause, PlayerKind, Role, Traffic};

const MPH: f64 = 0.447;
/// Neither traffic nor a bus on the shoulder may go faster.
const TOP: f64 = 35.0 * MPH;
/// How much faster than traffic a bus goes.  The rules allow 15 mph.
const LEAD: f64 = 12.0 * MPH;
/// Traffic below this speed makes the shoulder worthwhile.  Assumed.
const SLOW: f64 = 27.0 * MPH;
/// A bus nears a ramp with traffic at this speed or less.  Assumed.
const WARY: f64 = 25.0 * MPH;

/// Meters before the end of a stretch where a bus looks for a gap.
const BACK: f64 = 220.0;
/// Meters of shoulder which are worth the move.
const WORTH: f64 = 350.0;

/// Where the lane of a ramp and a shoulder come together.
struct Conflict {
    /// Meters from the front of the vehicle on the ramp to both ends.
    from: f64,
    to: f64,
    shoulder: usize,
    /// Shoulder meters of both ends.
    start: f64,
    end: f64,
}

/// Part of a bus's track with a shoulder beside the lane.
#[derive(Debug)]
pub struct Strip {
    /// Position in [`RoadGraph::shoulders`].
    shoulder: usize,
    /// Track meters, meters left of the track, and shoulder meters.
    path: Vec<[f64; 3]>,
}

impl Strip {
    fn from(&self) -> f64 {
        self.path[0][0]
    }

    fn to(&self) -> f64 {
        self.path[self.path.len() - 1][0]
    }

    /// Looks up one column by the values of another, which must rise.
    fn look_up(&self, by: usize, value: f64, column: usize) -> f64 {
        let k = self.path.partition_point(|p| p[by] < value);
        let k = k.clamp(1, self.path.len() - 1);
        let (a, b) = (&self.path[k - 1], &self.path[k]);
        let f = ((value - a[by]) / (b[by] - a[by]).max(1e-6)).clamp(0.0, 1.0);
        a[column] + (b[column] - a[column]) * f
    }

    /// Meters left of the track at which a bus drives on the shoulder.
    fn aside(&self, x: f64) -> f64 {
        self.look_up(0, x, 1)
    }

    fn along(&self, x: f64) -> f64 {
        self.look_up(0, x, 2)
    }
}

fn line(s: &Shoulder) -> Line {
    Line::new(s.points.iter().map(|p| glam::Vec3::from(*p).as_dvec3()))
}

/// Finds the shoulders right beside a track.
pub fn strips(graph: &RoadGraph, track: &Line) -> Vec<Strip> {
    let mut out = Vec::new();
    for (k, s) in graph.shoulders.iter().enumerate() {
        let n = s.points.len();
        let first = [0, n / 4, n / 2, 3 * n / 4]
            .into_iter()
            .find(|&i| track.project(xy(s.points[i]), 0.0..track.len()).1.abs() < 40.0);
        if n < 2 || first.is_none() {
            continue;
        }
        let shoulder = line(s);
        let mut run: Vec<[f64; 3]> = Vec::new();
        let mut keep = |run: &mut Vec<[f64; 3]>| {
            let path = std::mem::take(run);
            if path.len() > 1 && path[path.len() - 1][0] - path[0][0] > WORTH {
                out.push(Strip { shoulder: k, path });
            }
        };
        let mut from = 0.0;
        let mut along = 0.0;
        while along < shoulder.len() {
            let (p, t) = shoulder.at(along);
            // Once found, the way goes on nearby.
            let to = if from > 0.0 { from + 60.0 } else { track.len() };
            let (x, left) = track.project(p.truncate(), from..to.min(track.len()));
            let beside = (-5.6..-2.6).contains(&left)
                && track.at(x).1.dot(t) > 0.97
                && run.last().is_none_or(|l| x > l[0] + 0.5);
            if beside {
                run.push([x, left, along]);
                from = x;
            } else if run.last().is_some_and(|l| along - l[2] > 25.0) {
                keep(&mut run);
                from = 0.0;
            }
            along += 8.0;
        }
        keep(&mut run);
    }
    out
}

/// The shoulders of the region, by the ramps which cross them.
pub struct Shoulders {
    lines: Vec<Line>,
    /// Shoulder, start and end of the conflict in shoulder meters.
    ramps: FxHashMap<EdgeIx, Vec<(usize, f64, f64)>>,
    /// Who drives on one now.
    pub used: Vec<Bus>,
}

/// A bus on a shoulder.
#[derive(Clone, Copy, Debug)]
pub struct Bus {
    owner: Owner,
    shoulder: usize,
    /// Shoulder meters of the front bumper.
    along: f64,
    speed: f64,
    length: f64,
}

impl Shoulders {
    pub fn new(graph: &RoadGraph) -> Self {
        let mut ramps: FxHashMap<EdgeIx, Vec<_>> = FxHashMap::default();
        for (k, s) in graph.shoulders.iter().enumerate() {
            for r in s.ramps.iter().filter(|r| r.enters) {
                let conflict = (k, r.start as f64, r.end as f64);
                ramps.entry(r.edge).or_default().push(conflict);
            }
        }
        Self {
            lines: graph.shoulders.iter().map(line).collect(),
            ramps,
            used: vec![],
        }
    }
}

/// What a driver on a ramp does about a bus on the shoulder.  Once chosen, a
/// driver keeps to one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// Sees the bus early, and slows down.
    Yields,
    /// Notices late, and brakes hard.
    Late,
    /// Speeds up to get ahead.
    Races,
    /// Slows down without a decision, so that both slow down.
    Hesitates,
    /// Never looks.
    Blind,
}

/// What a driver sees from the ramp.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Seconds until the bus and this driver reach the conflict.
    pub bus: f64,
    pub me: f64,
    /// Meters from the bus to the conflict, and the speed of the bus.
    pub room: f64,
    pub pace: f64,
    /// Meters per second.
    pub speed: f64,
    /// Night, rain, snow, or fog.
    pub dim: bool,
}

/// Picks a manner.  The shares are assumed: the sign asks drivers to yield, and
/// operators learn to expect that some do not.
pub fn manner(t: &Temper, view: &View, rng: &mut impl Rng) -> Manner {
    let [mut yields, mut late, mut races, hesitates, mut blind] = [0.44, 0.22, 0.13, 0.13, 0.08];
    if t.careless {
        yields *= 0.4;
        races *= 2.0;
        blind *= 3.0;
    }
    if t.courtesy < 0.3 {
        yields *= 1.5;
    } else if t.courtesy > 0.7 {
        yields *= 0.7;
        races *= 1.5;
    }
    if view.speed > 18.0 {
        yields *= 0.8;
        races *= 1.4;
    }
    if view.me + 2.0 < view.bus {
        races *= 2.5;
    } else if view.bus + 2.0 < view.me {
        yields *= 1.6;
        races *= 0.3;
    }
    if view.dim {
        yields *= 0.6;
        late *= 1.5;
        blind *= 1.5;
    }
    let shares = [
        (Manner::Yields, yields),
        (Manner::Late, late),
        (Manner::Races, races),
        (Manner::Hesitates, hesitates),
        (Manner::Blind, blind),
    ];
    let mut x = rng.random::<f64>() * shares.iter().map(|s| s.1).sum::<f64>();
    let pick = shares.iter().find(|s| {
        x -= s.1;
        x < 0.0
    });
    let pick = pick.map_or(Manner::Late, |s| s.0);
    if view.room > attentive(view.pace) || pick == Manner::Yields {
        pick
    } else {
        Manner::Late
    }
}

/// Meters in which an attentive operator reacts and stops without braking
/// hard.
pub fn attentive(speed: f64) -> f64 {
    speed * 1.5 + speed * speed / (2.0 * 2.0) + 6.0
}

/// What a driver on a ramp does now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Answer {
    /// Most acceleration.
    pub hold: Option<f64>,
    pub hurry: bool,
}

/// What a bus on the shoulder heeds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Care {
    pub stop: Option<f64>,
    pub top: Option<f64>,
}

impl Traffic {
    /// Notes who drives on a shoulder.
    pub(crate) fn watch_shoulders(&mut self) {
        let mut used = std::mem::take(&mut self.shoulders.used);
        used.clear();
        for (i, (v, d)) in self.vehicles.iter().zip(&self.drivers).enumerate() {
            let Role::Bus(run) = &d.role else { continue };
            let Some(k) = run.strip else { continue };
            let strip = &run.track.strips[k];
            used.push(Bus {
                owner: Owner::Vehicle(i as u32),
                shoulder: strip.shoulder,
                along: strip.along(d.x),
                speed: v.speed,
                length: v.length(),
            });
        }
        if let Some(p) = &self.player
            && p.kind == PlayerKind::Bus
            && let Some(s) = p.sections.first()
        {
            for (k, line) in self.shoulders.lines.iter().enumerate() {
                let (along, left) = line.project(p.position.truncate(), 0.0..line.len());
                if left.abs() < 1.7 && line.at(along).1.dot(s.axis) > 0.9 {
                    used.push(Bus {
                        owner: Owner::Player,
                        shoulder: k,
                        along,
                        speed: p.speed.max(0.0),
                        length: p.length(),
                    });
                }
            }
        }
        self.shoulders.used = used;
    }

    /// Mean speed of traffic beside and ahead of a bus.
    fn pace_beside(&self, i: usize) -> Option<f64> {
        let d = &self.drivers[i];
        let Role::Bus(run) = &d.role else { return None };
        let line = &run.track.line;
        let front = self.vehicles[i].front().truncate();
        let (mut sum, mut n) = (0.0, 0);
        for (j, v) in self.vehicles.iter().enumerate() {
            let p = v.front().truncate();
            if j == i || p.distance_squared(front) > 130.0 * 130.0 {
                continue;
            }
            let (x, left) = line.project(p, (d.x - 25.0).max(0.0)..(d.x + 130.0).min(line.len()));
            let along = line.at(x).1.dot(v.heading()) > 0.9;
            if along && (-1.6..5.5).contains(&left) && x > d.x - 20.0 {
                sum += v.speed;
                n += 1;
            }
        }
        (n > 1).then(|| sum / n as f64)
    }

    /// Decides whether a bus drives on the shoulder, and returns the meters
    /// left of the course where the bus belongs.
    pub(crate) fn keep_to_shoulder(&mut self, i: usize) -> f64 {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let Role::Bus(run) = &d.role else { return 0.0 };
        let (track, x) = (run.track.clone(), d.x);
        let here = track
            .strips
            .iter()
            .position(|s| (s.from()..s.to()).contains(&x));
        let Some(k) = here.filter(|_| matches!(run.phase, Phase::Toward(_))) else {
            if let Role::Bus(run) = &mut self.drivers[i].role {
                run.strip = None;
            }
            return 0.0;
        };
        let strip = &track.strips[k];
        let on = run.strip == Some(k);
        if (self.ticks + i as u64).is_multiple_of(5) {
            let w = &self.weather;
            let bare = w.snow < 0.02 && w.snow_cover < 0.02 && w.ice < 0.02;
            let pace = self.pace_beside(i);
            // A crash or breakdown stands on the shoulder.
            let blocked = matches!(d.cause, Cause::Behind(o) if d.lead < 40.0 && self.lies(o));
            let mut run_on = on;
            let mut leaves = run.leaves;
            if on {
                let fast = pace.is_none_or(|p| p > TOP);
                leaves = !bare || blocked || fast || strip.to() - x < BACK;
                if leaves && self.lane_free(i, &track.line) {
                    run_on = false;
                }
            } else if bare
                && d.passing.is_none()
                && !d.yields
                && v.speed < TOP
                && pace.is_some_and(|p| p < SLOW)
                && strip.to() - x > BACK + WORTH
            {
                run_on = self.shoulder_free(i, strip, &track.line);
                leaves = false;
            }
            if let Role::Bus(run) = &mut self.drivers[i].role {
                run.strip = run_on.then_some(k);
                run.leaves = run_on && leaves;
                run.beside = pace;
            }
        }
        let Role::Bus(run) = &self.drivers[i].role else {
            return 0.0;
        };
        if run.strip.is_some() {
            strip.aside(x + 0.5 * self.vehicles[i].speed)
        } else {
            0.0
        }
    }

    /// Whether something stands for good.
    fn lies(&self, o: Owner) -> bool {
        match o {
            Owner::Fixed => true,
            Owner::Vehicle(j) => {
                let j = j as usize;
                self.drivers.get(j).is_some_and(|d| {
                    d.trouble.is_some() || matches!(d.role, Role::Idle { .. }) || d.still > 40.0
                })
            }
            _ => false,
        }
    }

    fn shoulder_free(&self, i: usize, strip: &Strip, line: &Line) -> bool {
        let (v, x) = (&self.vehicles[i], self.drivers[i].x);
        (-3..14).all(|k| {
            let at = x + 9.0 * k as f64;
            let (p, t) = line.at(at.clamp(0.0, line.len()));
            let spot = Rect {
                center: p.truncate() + t.perp() * strip.aside(at),
                axis: t,
                half: DVec2::new(4.6, 1.45),
            };
            let me = Some(Owner::Vehicle(i as u32));
            !self.space.blocked(&spot, p.z, 0.0, me)
        }) && v.doors <= 0.0
    }

    /// Whether the lane has a gap for a bus on the shoulder.
    fn lane_free(&self, i: usize, line: &Line) -> bool {
        let v = &self.vehicles[i];
        let (ahead, behind) = self.neighbors(i, line, self.drivers[i].x);
        let room = |gap: f64, faster: f64| gap > 4.0 + 2.5 * faster.max(0.0);
        ahead.is_none_or(|a| room(a.gap, v.speed - a.speed))
            && behind.is_none_or(|b| room(b.gap, b.speed - v.speed))
    }

    /// The speed and the stops which the shoulder asks for.
    pub(crate) fn shoulder_care(&self, i: usize) -> Care {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let mut care = Care::default();
        let Role::Bus(run) = &d.role else { return care };
        let Some(strip) = run.strip.map(|k| &run.track.strips[k]) else {
            return care;
        };
        let pace = run.beside.unwrap_or(TOP);
        let lead = if run.leaves { 1.0 } else { LEAD };
        let mut top = (pace + lead).clamp(if run.leaves { 2.0 } else { LEAD }, TOP);
        if run.leaves {
            care.stop = Some((strip.to() - d.x - 30.0).max(0.0));
        }
        let along = strip.along(d.x);
        for r in self.streets.graph.shoulders[strip.shoulder].ramps.iter() {
            let (start, end) = (r.start as f64 - along, r.end as f64 - along);
            if !r.enters || !(0.0..120.0).contains(&start) {
                continue;
            }
            for (j, o) in self.vehicles.iter().enumerate() {
                if j == i || o.front().distance_squared(v.front()) > 220.0 * 220.0 {
                    continue;
                }
                let meets = self.crossing_ramp(j);
                let here = |c: &Conflict| c.shoulder == strip.shoulder && c.start == r.start as f64;
                let Some(Conflict { from, to, .. }) = meets.filter(here) else {
                    continue;
                };
                // Someone who stands and waits lets the bus go.
                let waits = o.speed < 0.5 && self.drivers[j].still > 1.0 && from > 0.5;
                if waits || from > 130.0 {
                    continue;
                }
                top = top.min(WARY);
                let theirs = o.speed.max(0.5);
                let mine = v.speed.max(3.0);
                let meet = from / theirs < (end + v.length()) / mine + 1.5
                    && (to + o.length()) / theirs > start / mine - 1.0;
                let slows = o.acceleration < -0.7
                    && o.speed * o.speed / (-2.0 * o.acceleration) < from - 1.0;
                let stop = (start - 3.0).max(0.1);
                if meet && !slows && v.speed * v.speed / (2.0 * stop) < 3.5 {
                    care.stop = Some(care.stop.map_or(stop, |s: f64| s.min(stop)));
                }
            }
        }
        care.top = Some(top);
        care
    }

    /// The next shoulder on the way of a vehicle on a ramp.
    fn crossing_ramp(&self, i: usize) -> Option<Conflict> {
        let (d, length) = (&self.drivers[i], self.vehicles[i].length());
        for seg in &d.course.segs {
            if seg.end < d.x - length || seg.start > d.x + 140.0 {
                continue;
            }
            let edge = match &seg.place {
                Place::Lane(s, _) => s.road.edge(),
                _ => continue,
            };
            for &(k, start, end) in self.shoulders.ramps.get(&edge).into_iter().flatten() {
                let (lane, way) = (seg.place.line(), &self.shoulders.lines[k]);
                let at = |along: f64| {
                    let p = way.at(along).0.truncate();
                    let (s, left) = lane.project(p, 0.0..lane.len());
                    (seg.start + s - seg.from - d.x, left)
                };
                // The path of the bus crosses only the outer lane.
                if at((start + end) / 2.0).1.abs() > 2.2 {
                    continue;
                }
                let to = at(end).0;
                if to + length <= 0.0 {
                    continue;
                }
                return Some(Conflict {
                    from: at(start).0,
                    to,
                    shoulder: k,
                    start,
                    end,
                });
            }
        }
        None
    }

    /// What a driver from a ramp does about a bus on the shoulder.
    pub(crate) fn meet_shoulder(&mut self, i: usize) -> Answer {
        let none = Answer::default();
        if self.shoulders.used.is_empty() {
            return none;
        }
        let Some(c) = self.crossing_ramp(i) else {
            self.drivers[i].manner = None;
            return none;
        };
        let (from, to, k, start, end) = (c.from, c.to, c.shoulder, c.start, c.end);
        if from < 0.5 {
            return none;
        }
        let me = &self.vehicles[i];
        // The next bus which has not passed yet.
        let next = self
            .shoulders
            .used
            .iter()
            .filter(|b| b.shoulder == k && b.owner != Owner::Vehicle(i as u32))
            .filter(|b| b.along < end + b.length && b.along > start - 170.0)
            .max_by(|a, b| a.along.total_cmp(&b.along))
            .copied();
        let Some(bus) = next else { return none };
        let room = start - bus.along;
        let view = View {
            bus: room / bus.speed.max(0.5),
            me: from / me.speed.max(0.5),
            room,
            pace: bus.speed,
            speed: me.speed,
            dim: self.weather.dark(),
        };
        let speed = me.speed;
        let passed = (to + me.length()) / speed.max(1.0);
        let ramp = (k, start as u32, bus.owner);
        let d = &self.drivers[i];
        let manner = match d.manner {
            Some((r, m)) if r == ramp => m,
            _ => {
                // Bus operators know what to expect here.
                let m = if matches!(d.role, Role::Car) {
                    let key = (self.vehicles[i].id.0, k, start as u32);
                    manner(&d.temper, &view, &mut self.rng(key))
                } else {
                    Manner::Yields
                };
                self.drivers[i].manner = Some((ramp, m));
                m
            }
        };
        let gone = (end - bus.along + bus.length) / bus.speed.max(2.0) + 1.0;
        let stands = bus.speed < 1.5 && room > 0.0;
        if passed + 1.5 < view.bus && !stands || view.me > gone + 0.5 && !stands {
            return none;
        }
        // Come after the bus, or stop before the place.
        let stop = -speed * speed / (2.0 * (from - 1.0).max(0.3));
        let after = (2.0 * (from - speed * gone) / (gone * gone)).max(stop);
        let hold = |a: f64| Answer {
            hold: Some(a),
            hurry: false,
        };
        let late = || {
            if view.me < 2.6 || after < -3.0 {
                hold(after.max(-6.0))
            } else {
                none
            }
        };
        match manner {
            Manner::Yields if stands => {
                let patient = room < 12.0 && self.drivers[i].still < 8.0;
                if patient { hold(stop.max(-2.5)) } else { none }
            }
            Manner::Blind => none,
            _ if stands => none,
            Manner::Yields => hold(after.max(-2.5)),
            Manner::Late => late(),
            Manner::Hesitates if bus.speed < 4.0 => none,
            Manner::Hesitates => hold(after.clamp(-3.0, -1.0)),
            Manner::Races => {
                let way = to + self.vehicles[i].length();
                let soon = (speed * speed + 4.0 * way).sqrt() - speed;
                if soon / 2.0 + 1.0 < view.bus {
                    Answer {
                        hold: None,
                        hurry: true,
                    }
                } else {
                    late()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_pcg::Pcg32;

    fn temper(careless: bool, courtesy: f64) -> Temper {
        Temper {
            pace: 1.0,
            headway: 1.4,
            standoff: 2.0,
            accel: 1.8,
            brake: 2.0,
            lateral: 2.0,
            margin: 2.0,
            careless,
            react: 1.0,
            courtesy,
        }
    }

    #[test]
    fn drivers_give_way_to_a_bus_which_can_no_longer_stop() {
        let mut rng = Pcg32::seed_from_u64(1);
        for k in 0..2000 {
            let pace = TOP * (k % 20) as f64 / 19.0;
            let view = View {
                bus: 2.0,
                me: 2.0,
                room: attentive(pace) * (k % 7) as f64 / 7.0,
                pace,
                speed: 20.0,
                dim: k % 2 == 0,
            };
            let m = manner(&temper(k % 3 == 0, 0.9), &view, &mut rng);
            assert!(matches!(m, Manner::Yields | Manner::Late), "{m:?} {view:?}");
        }
    }
}
