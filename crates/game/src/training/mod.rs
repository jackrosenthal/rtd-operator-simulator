//! Training: lessons in an empty lot or on an empty track, and then a first
//! trip.  Shows one instruction at a time, and waits until the player has
//! followed it.

pub mod commuter_rail;
pub mod cues;
pub mod lessons;
pub mod light_rail;
pub mod lot;
pub mod menu;
pub mod panel;
pub mod rehearsal;

use glam::{DVec2, Vec3};
use rtd_core::vehicle::Gear;
use rtd_ops::output::Status;

use crate::devices::Devices;
use crate::input::Command;
use crate::sim::Sim;
use crate::ui::hud::Panel;
use crate::view::camera::Look;
use cues::{Cap, Cue, What};
use lessons::{Craft, Gate, LESSONS, Lesson, Place, Site, Step, Task};
use lot::{Footprint, Ground, Piece, Pose};

/// Seconds which a remark stays.
const REMARK: f64 = 5.0;
/// Seconds without progress until the hint appears.
const PATIENCE: f64 = 12.0;
/// How close to the middle of the view something has to be, in radians.
const GAZE: f32 = 0.14;
/// How far a cone stands from the bus which touches the cone.
const CONE: f64 = 0.15;
/// Meters between points of the trail.
const TRAIL: f64 = 0.4;

/// Where the player looks, in vehicle coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Eyes {
    pub forward: Vec3,
    /// Direction from the eye to what [`Training::sought`] names.
    pub sought: Option<Vec3>,
    pub mirror: Option<Look>,
}

/// What a step can see.
pub struct Seen<'a> {
    pub sim: &'a Sim,
    pub status: &'a Status,
    pub devices: &'a Devices,
    pub panel: Panel,
    pub pressed: &'a [Command],
    pub eyes: Eyes,
    pub dt: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// The player did what the step asked for.
    Praise,
    /// The bus stands somewhere else now.
    Moved,
    /// The lesson is over; the step after the last one does not exist.
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Gentle,
}

struct Remark {
    text: String,
    tone: Tone,
    /// Seconds left.
    left: f64,
}

/// How far the player has come in a step.
#[derive(Clone, Debug, Default)]
struct Memo {
    /// Seconds in the step.
    waited: f64,
    /// Seconds for which the condition has held.
    held: f64,
    /// Presses so far, or gates passed or missed.
    count: usize,
    misses: usize,
    /// Meters before the gate, or beyond the gate when negative.
    ahead: Option<f64>,
    /// Extremes of the look to the side, in radians.
    looked: (f32, f32),
    /// Hardest braking in m/s².
    braking: f64,
    /// The bus went past the place to stop.
    missed: bool,
    horn: Horn,
    /// Time of day when the step began.
    since: Option<f64>,
}

/// The blasts of the horn so far.
#[derive(Clone, Copy, Debug, Default)]
struct Horn {
    /// Seconds for which the horn has sounded.
    on: f64,
    /// Seconds since the last blast.
    off: f64,
    done: usize,
}

impl Horn {
    /// Follows a pattern of long (`true`) and short blasts.  Returns whether a
    /// blast which just ended was right, and starts over after a wrong one.
    fn step(&mut self, pattern: &[bool], sounds: bool, dt: f64) -> Option<bool> {
        /// Seconds of a long blast, as the rules judge the horn at a crossing.
        const LONG: f64 = 0.8;
        /// Seconds of silence after which the signal starts over.
        const PAUSE: f64 = 4.0;
        if sounds {
            self.on += dt;
            self.off = 0.0;
            return None;
        }
        self.off += dt;
        if self.on == 0.0 {
            if self.off > PAUSE {
                self.done = 0;
            }
            return None;
        }
        let long = std::mem::take(&mut self.on) >= LONG;
        let right = pattern.get(self.done) == Some(&long);
        self.done = if right { self.done + 1 } else { 0 };
        Some(right)
    }
}

#[derive(Clone, Debug, Default)]
struct Trail {
    /// Middle of the front wheels, and both rear wheels.
    points: Vec<(DVec2, [DVec2; 2])>,
}

pub struct Training {
    pub lesson: usize,
    pub ground: Ground,
    step: usize,
    memo: Memo,
    remark: Option<Remark>,
    stage: Vec<Piece>,
    /// Cones which the bus knocked over in this step.
    fallen: usize,
    trail: Trail,
    bus: Option<Footprint>,
    pub caps: Vec<Cap>,
    /// The bus waits for the player's foot.
    waiting: bool,
    /// The bus belongs in Drive once the bus has landed.
    rolling: bool,
    /// What keeps the bus from moving.
    blocked: Option<String>,
}

/// Whether the front of the bus went through a gate, around it, or neither.
fn cross(memo: &mut Memo, gate: &Gate, front: DVec2) -> Option<bool> {
    let to = gate.at - front;
    let along = DVec2::from_angle(gate.heading.to_radians());
    let now = to.dot(along);
    let before = memo.ahead.replace(now);
    let crossed = before.is_some_and(|b| b > 0.0) && now <= 0.0;
    // Room for half of the bus, less what a beginner may take.
    crossed.then(|| along.perp_dot(to).abs() < gate.half - 0.7)
}

/// Where a station of the trip lies, in meters along the line.
fn station(sim: &Sim, site: &Site) -> f64 {
    let stops = sim.trip_plan().map_or(&[][..], |t| &t.stops);
    let stop = stops.iter().find(|s| s.name.contains(site.station));
    stop.map_or(0.0, |s| s.dist)
}

impl Training {
    /// Begins a lesson, and moves the bus to where the lesson starts.
    pub fn new(lesson: usize, sim: &mut Sim) -> Self {
        let lesson = lesson.min(LESSONS.len() - 1);
        let mut t = Self {
            lesson,
            ground: match LESSONS[lesson].place {
                Place::Track(site) => Ground::Track(station(sim, site)),
                _ => Ground::Lot,
            },
            step: 0,
            memo: Memo::default(),
            remark: None,
            stage: Vec::new(),
            fallen: 0,
            trail: Trail::default(),
            bus: None,
            caps: Vec::new(),
            waiting: false,
            rolling: false,
            blocked: None,
        };
        t.enter(sim);
        t
    }

    pub fn lesson(&self) -> &'static Lesson {
        &LESSONS[self.lesson]
    }

    pub fn step(&self) -> Option<&'static Step> {
        self.lesson().steps.get(self.step)
    }

    pub fn finished(&self) -> bool {
        self.step().is_none()
    }

    /// The lesson after this one, for the same vehicle.
    pub fn next(&self) -> Option<usize> {
        Craft::after(self.lesson)
    }

    /// Whether the lesson happens in the lot or on a practice track, away from
    /// riders and the schedule.
    pub fn practices(&self) -> bool {
        !self.lesson().trip()
    }

    /// The control or mirror which the step is about.
    pub fn sought(&self) -> Option<&'static str> {
        let s = self.step()?;
        match s.task {
            Task::See(name) => Some(name),
            _ => s.spot,
        }
    }

    /// What stands in the lot now.
    pub fn stage(&self) -> &[Piece] {
        &self.stage
    }

    /// Top speed in m/s while a lesson runs.
    pub fn cap(&self) -> Option<f64> {
        self.lesson().cap
    }

    /// Whether the brake stays on: until the player presses the accelerator,
    /// and after the lesson.
    pub fn holds_brake(&mut self, pedal: bool) -> bool {
        self.waiting &= !pedal;
        self.waiting || self.practices() && self.finished()
    }

    fn enter(&mut self, sim: &mut Sim) -> bool {
        self.memo = Memo::default();
        self.fallen = 0;
        self.trail.points.clear();
        self.stage.clear();
        let Some(s) = self.step() else { return false };
        self.stage = (s.scenery)();
        self.stage.extend(s.task.pieces());
        let moved = s.start.is_some_and(|(pose, rolling)| {
            self.place(sim, pose, rolling);
            true
        });
        if let Some(f) = s.begin {
            f(sim);
        }
        moved
    }

    fn place(&mut self, sim: &mut Sim, Pose(u, v, degrees): Pose, rolling: bool) {
        match self.ground {
            Ground::Lot => {
                let heading = lot::world_heading(degrees.to_radians());
                sim.put(lot::world(glam::dvec2(u, v)), heading);
            }
            Ground::Track(from) => sim.jump(from + u),
        }
        self.rolling = rolling;
        self.waiting = rolling;
        self.bus = None;
    }

    fn say(&mut self, tone: Tone, text: impl Into<String>) {
        self.remark = Some(Remark {
            text: text.into(),
            tone,
            left: REMARK,
        });
    }

    fn advance(&mut self, sim: &mut Sim, news: &mut Vec<News>) {
        self.step += 1;
        if self.enter(sim) {
            news.push(News::Moved);
        }
        if self.finished() {
            news.push(News::Finished);
        }
    }

    /// Goes back to the last step with a place to start.
    pub fn retry(&mut self, sim: &mut Sim) -> Vec<News> {
        let steps = self.lesson().steps;
        let last = self.step.min(steps.len() - 1);
        let from = (0..=last).rev().find(|&i| steps[i].start.is_some());
        self.step = from.unwrap_or(0);
        self.remark = None;
        self.enter(sim);
        vec![News::Moved]
    }

    pub fn skip(&mut self, sim: &mut Sim) -> Vec<News> {
        let mut news = Vec::new();
        let Some(s) = self.step() else {
            return news;
        };
        if let Some(pose) = s.task.end().filter(|_| self.practices()) {
            self.place(sim, pose, true);
            news.push(News::Moved);
        }
        self.remark = None;
        self.advance(sim, &mut news);
        news
    }

    /// Call before the first look at a frame.
    pub fn prepare(&mut self, sim: &mut Sim) {
        if sim.settled() && std::mem::take(&mut self.rolling) {
            sim.controls.gear = Gear::Drive;
            sim.controls.parking_brake = false;
        }
    }

    /// Moves on when `praise` says that the step is done.
    pub fn proceed(&mut self, sim: &mut Sim, praise: Option<String>) -> Vec<News> {
        let mut news = Vec::new();
        if self.finished() {
            return news;
        }
        if let Some(praise) = praise {
            self.say(Tone::Good, praise);
            news.push(News::Praise);
            self.advance(sim, &mut news);
        } else if self.bus.is_some_and(|b| self.beyond(&b)) {
            news = self.retry(sim);
            self.say(
                Tone::Gentle,
                match self.ground {
                    Ground::Lot => "The bus left the lot, so here is a fresh start.",
                    Ground::Track(_) => "The practice track ends here, so here is a fresh start.",
                },
            );
        }
        news
    }

    /// Whether the bus left the place of the lesson.
    fn beyond(&self, bus: &Footprint) -> bool {
        match self.lesson().place {
            Place::Lot => !bus.inside_lot(),
            Place::Track(site) => bus.front.x > site.until,
            Place::Street | Place::Line(_) => false,
        }
    }

    /// Returns praise once the step is done.
    pub fn watch(&mut self, seen: &Seen<'_>) -> Option<String> {
        if let Some(r) = &mut self.remark {
            r.left -= seen.dt;
        }
        self.remark.take_if(|r| r.left <= 0.0);
        let s = self.step()?;
        let sim = seen.sim;
        if !sim.settled() {
            return None;
        }
        self.memo.waited += seen.dt;
        if let Some(slip) = s.slip.and_then(|f| f(seen)) {
            self.say(Tone::Gentle, slip);
        }
        self.memo.braking = self
            .memo
            .braking
            .max(-sim.comfort().longitudinal * sim.speed().signum());
        match self.ground {
            _ if !self.practices() => {}
            Ground::Lot => {
                let bus = Footprint::new(&sim.spec, sim.player.lead());
                self.follow(&bus);
                self.bus = Some(bus);
            }
            Ground::Track(from) => {
                self.bus = Some(Footprint::on_track(&sim.spec, sim.dist - from));
            }
        }
        let stopped = sim.speed().abs() < 0.1;
        let done = match s.task {
            Task::LookAround => {
                let side = seen.eyes.forward.y.atan2(seen.eyes.forward.x);
                let l = &mut self.memo.looked;
                *l = (l.0.min(side), l.1.max(side));
                l.1 - l.0 > 1.1
            }
            Task::See(_) => {
                let near = |to: Vec3| to.angle_between(seen.eyes.forward) < GAZE;
                // The next control may already be in view.  Leaves time to read.
                let read = self.memo.waited > 1.5;
                self.held(seen, 0.35, read && seen.eyes.sought.is_some_and(near))
            }
            Task::Mirror(m) => self.held(seen, 0.7, seen.eyes.mirror == Some(m)),
            Task::Until(f) => self.held(seen, 0.25, f(seen)),
            Task::Press(c, times) => {
                self.memo.count += seen.pressed.iter().filter(|&&p| p == c).count();
                self.memo.count >= times
            }
            Task::Gates(gates) => return self.gates(gates),
            Task::Stop(gate) => return self.stop(&gate, stopped),
            Task::Curb => return self.curb(stopped),
            Task::Halt(at, off) => return self.halt(at, off, stopped),
            Task::Pass(at) => self.bus.is_some_and(|b| b.front.x > at),
            Task::Blasts(pattern) => return self.blasts(pattern, sim.controls.horn, seen.dt),
            Task::Wait(seconds) => sim.time - *self.memo.since.get_or_insert(sim.time) >= seconds,
        };
        done.then(|| s.praise.into())
    }

    fn held(&mut self, seen: &Seen<'_>, seconds: f64, now: bool) -> bool {
        self.memo.held = if now { self.memo.held + seen.dt } else { 0.0 };
        self.memo.held >= seconds
    }

    fn follow(&mut self, bus: &Footprint) {
        let [a, b] = bus.front_wheels();
        let front = (a + b) / 2.0;
        let points = &mut self.trail.points;
        if points.last().is_none_or(|p| p.0.distance(front) > TRAIL) {
            points.push((front, bus.rear_wheels()));
        }
        let mut hit = false;
        for p in &mut self.stage {
            if let Piece::Cone { at, fallen } = p
                && fallen.is_none()
                && bus.touches(*at, CONE)
            {
                let away = *at - bus.at(bus.length / 2.0, 0.0);
                *fallen = Some(away.to_angle());
                self.fallen += 1;
                hit = true;
            }
        }
        if hit {
            self.say(Tone::Gentle, "That was a cone.  No harm done: keep going.");
        }
    }

    fn gates(&mut self, gates: &'static [Gate]) -> Option<String> {
        let (bus, s) = (self.bus?, self.step()?);
        let gate = gates.get(self.memo.count)?;
        let through = cross(&mut self.memo, gate, bus.front)?;
        self.memo.count += 1;
        self.memo.ahead = None;
        if !through {
            self.memo.misses += 1;
        }
        if self.memo.count < gates.len() {
            if through {
                self.say(Tone::Good, "Good.  On to the next one.");
            } else {
                self.say(Tone::Gentle, "You missed that one.  On to the next one.");
            }
            return None;
        }
        if self.memo.misses == gates.len() {
            self.memo.missed = true;
            self.memo.count = 0;
            self.memo.misses = 0;
            return None;
        }
        Some(match (self.memo.misses, self.fallen) {
            (0, 0) => s.praise.into(),
            (0, 1) => "You made it, and only one cone fell.".into(),
            (0, n) => format!("You made it, and only {n} cones fell."),
            (n, _) => format!("{} of {}.  A good start.", gates.len() - n, gates.len()),
        })
    }

    fn stop(&mut self, gate: &Gate, stopped: bool) -> Option<String> {
        /// Meters which the front may be before or beyond the line.
        const REACH: f64 = 2.5;
        let (bus, s) = (self.bus?, self.step()?);
        let to = gate.at - bus.front;
        let along = DVec2::from_angle(gate.heading.to_radians());
        // Reverse gear arrives from the other side.
        let way = if s.backward { -1.0 } else { 1.0 };
        let (ahead, aside) = (to.dot(along) * way, along.perp_dot(to).abs());
        self.memo.missed = ahead < -REACH || aside > gate.half + 1.0 && ahead < REACH;
        if !stopped || ahead.abs() > REACH || self.memo.missed {
            return None;
        }
        Some(self.softly(s))
    }

    /// Praise for a stop in the right place.
    fn softly(&self, s: &Step) -> String {
        /// Deceleration in m/s² which standing riders notice.
        const FIRM: f64 = 1.9;
        if self.memo.braking > FIRM {
            "You stopped in the right place.  Next time, brake a little earlier.".into()
        } else {
            s.praise.into()
        }
    }

    fn halt(&mut self, at: f64, off: f64, stopped: bool) -> Option<String> {
        let (bus, s) = (self.bus?, self.step()?);
        let ahead = at - bus.front.x;
        self.memo.missed = ahead < -off;
        (stopped && ahead.abs() <= off).then(|| self.softly(s))
    }

    fn blasts(&mut self, pattern: &[bool], sounds: bool, dt: f64) -> Option<String> {
        let s = self.step()?;
        let right = self.memo.horn.step(pattern, sounds, dt)?;
        if !right {
            self.say(Tone::Gentle, "Not quite.  Begin again, and take your time.");
            return None;
        }
        (self.memo.horn.done == pattern.len()).then(|| s.praise.into())
    }

    fn curb(&mut self, stopped: bool) -> Option<String> {
        let bus = self.bus?;
        let [front, rear] = bus.curb_gaps();
        let far = front.max(rear);
        let ahead = lessons::BERTH.0 - bus.front.x;
        self.memo.missed = ahead < -3.0;
        if !stopped || ahead.abs() > 3.0 || far > 0.75 || front.min(rear) < -0.1 {
            return None;
        }
        let inches = (far.max(0.0) / 0.0254).round();
        Some(if inches <= 6.0 {
            format!("Perfect: {inches:.0} inches from the curb, just like RTD asks.")
        } else {
            format!("Well done: {inches:.0} inches from the curb.  RTD asks for 6 or less.")
        })
    }

    /// What helps a player who is stuck.
    fn hint(&self, sim: &Sim, blocked: Option<String>) -> Option<String> {
        let s = self.step()?;
        if self.memo.missed {
            return Some(s.missed.into());
        }
        let go = |c: &Cue| match c.what {
            What::Do(Command::Accelerate) => true,
            What::Do(Command::Brake) => !self.practices(),
            _ => false,
        };
        let drives = s.task.end().is_some() || s.cues.iter().any(go);
        if drives && sim.speed().abs() < 0.1 && self.memo.waited > 3.0 && blocked.is_some() {
            return blocked;
        }
        (self.memo.waited > PATIENCE && !s.hint.is_empty()).then(|| s.hint.into())
    }

    /// Where to go, on the ground of the lesson.
    fn target(&self) -> Option<DVec2> {
        match self.step()?.task {
            Task::Gates(g) => g.get(self.memo.count).map(|g| g.at),
            Task::Stop(g) => Some(g.at),
            Task::Halt(at, _) => Some(glam::dvec2(at, 0.0)),
            Task::Curb => Some(glam::dvec2(lessons::BERTH.0, lessons::BERTH.1)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::dvec2;

    use super::*;

    #[test]
    fn a_gate_counts_once_the_front_crosses_between_the_cones() {
        let gate = Gate {
            at: dvec2(10.0, 0.0),
            heading: 0.0,
            half: 2.7,
        };
        let drive = |v: f64| {
            let mut memo = Memo::default();
            (0..20).find_map(|i| cross(&mut memo, &gate, dvec2(f64::from(i), v)))
        };
        assert_eq!(drive(1.0), Some(true));
        assert_eq!(drive(4.0), Some(false));
        // Starting beyond the gate is no crossing.
        let mut memo = Memo::default();
        assert_eq!(cross(&mut memo, &gate, dvec2(12.0, 0.0)), None);
        assert_eq!(cross(&mut memo, &gate, dvec2(14.0, 0.0)), None);
    }

    #[test]
    fn the_horn_starts_over_after_a_wrong_blast_or_a_long_pause() {
        let mut horn = Horn::default();
        let mut blast = |on: f64, off: f64| {
            let run = |seconds: f64| 0..(seconds / 0.1).round() as usize;
            for _ in run(on) {
                horn.step(&[true, true, false, true], true, 0.1);
            }
            let mut right = None;
            for _ in run(off) {
                right = right.or(horn.step(&[true, true, false, true], false, 0.1));
            }
            (right, horn.done)
        };
        assert_eq!(blast(1.2, 0.5), (Some(true), 1));
        assert_eq!(blast(0.3, 0.5), (Some(false), 0));
        assert_eq!(blast(1.2, 5.0), (Some(true), 0));
        for (long, done) in [(1.2, 1), (1.0, 2), (0.3, 3), (1.5, 4)] {
            assert_eq!(blast(long, 0.5), (Some(true), done));
        }
    }
}
