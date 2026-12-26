//! Hands and feet of the automatic operator: follows a course, and stops at a
//! mark.

use std::ops::Range;

use glam::DVec2;
use rtd_core::vehicle::{Controls, Gear, VehicleSpec};
use rtd_physics::{Bus, DT, Train};

use super::course::{Course, angle_between};

/// Planned braking in m/s², well inside what standing riders tolerate.
const BRAKE: f64 = 0.75;
/// Braking over the last `FINISH` meters.
const GENTLE: f64 = 0.5;
const FINISH: f64 = 1.5;
const POWER: f64 = 0.95;
/// Braking after a collision.
const HALT: f64 = 3.0;
/// Slowest pace in m/s for the sake of the schedule.
const DAWDLE: f64 = 5.0;
/// m/s³
const JERK: f64 = 0.7;
/// The same while the foot leaves the throttle.
const LIFT: f64 = 2.5;
/// Effort in m/s² below which neither pedal moves while slowing down.
const REST: f64 = 0.12;
/// Between the wheels and a curb, in meters.
const CLEARANCE: f64 = 0.3;
/// The same on the way up to the curb at a stop.
const BERTHED: f64 = 0.08;
/// Meters which the rear wheels cut in a corner, rather than along a curb which
/// bends a little.
const CORNER: f64 = 0.5;
/// Meters by which the front corner swings out beyond the front axle's way.
const FRONT: f64 = 0.5;
/// Farthest swing for a corner.
const WIDEST: f64 = 2.8;
/// Extra meters to the left for the nose beside a standing vehicle.
const NOSE: f64 = 1.0;
/// Farthest to the outside of a corner for the sake of a curb on the inside.
const ASTRAY: f64 = 1.5;
/// Highest lateral acceleration in m/s², however far off the course.
const SWERVE: f64 = 2.4;
/// The same while the wheel is still turned behind a bend.
const UNWIND: f64 = 1.3;
/// The same near full lock.
const UNWIND_TIGHT: f64 = 0.5;
/// Meters before a stop over which the front axle rolls straight on.
pub const STRAIGHT: f64 = 3.0;
/// Seconds on the brake after the bus slid back down a hill.
const REGAIN: f64 = 10.0;
/// The front rests this close to a mark, in meters.
pub const CLOSE: f64 = 0.35;

#[derive(Clone, Copy, Debug, Default)]
pub struct Pilot {
    /// Wanted acceleration after jerk limiting.
    wanted: f64,
    /// Corrects for grades, load, and road resistance.
    trim: f64,
    /// Wanted less felt acceleration, smoothed.
    error: f64,
    steering: f64,
    /// Seconds left on the brake after the bus slid back down a hill.
    slid: f64,
    /// Meters left of the course, for corners.
    wide: f64,
    /// A vehicle on the left leaves no room to swing around the coming corner.
    pub crowded: bool,
}

/// What the pilot must respect besides the course.
#[derive(Clone, Copy, Debug, Default)]
pub struct Goal {
    /// Distance along the course where the front must stop.
    pub stop_at: Option<f64>,
    /// Keeps up the speed, to clear an intersection on yellow.
    pub clear: bool,
    /// Speed of slower traffic ahead and the gap to it.
    pub lead: Option<(f64, f64)>,
    /// Seconds to keep behind slower traffic at speed.
    pub headway: f64,
    /// Stay put.
    pub hold: bool,
    /// Brakes to a stop at once, e.g., after a collision.
    pub halt: bool,
    /// Lowers the course's speed, e.g., on snow.
    pub care: f64,
    /// Fraction of the usual speed, to lose time.
    pub pace: Option<f64>,
    /// Highest speed for now.
    pub limit: Option<f64>,
    /// Meters to the curbs at the left and the right.
    pub room: (f64, f64),
    /// Meters from the course to a wall or a pole at the right.
    pub wall: f64,
    /// Meters from the course to a vehicle which stands on the right.
    pub beside: Option<f64>,
    /// Meters from the course to a vehicle which stands or comes up on the left.
    pub passing: Option<f64>,
    /// Stops at the curb beside the course.
    pub bays: [Option<Bay>; 2],
    /// A way around a vehicle which stands in the lane.
    pub around: Option<Bay>,
    /// A way beside the course, e.g., over a shoulder.
    pub shift: Option<Shift>,
}

/// Meters right of the course at `at`, and the change per meter.
#[derive(Clone, Copy, Debug)]
pub struct Shift {
    pub at: f64,
    pub right: f64,
    pub slope: f64,
}

/// A stretch beside the course, e.g., the curb at a stop.
#[derive(Clone, Copy, Debug)]
pub struct Bay {
    /// Where the front stops, or where the stretch ends.
    pub dist: f64,
    /// Meters before `dist` where the stretch begins.
    pub length: f64,
    /// Meters to move over before the stretch, and to return after.
    pub enter: f64,
    pub leave: f64,
    /// Meters right of the course.
    pub right: f64,
}

impl Bay {
    /// Stays at least `right` meters right of the course for `past` meters
    /// after the stretch.
    pub fn keep(&mut self, right: f64, past: f64) {
        // Where the ramp out of the stretch has fallen that far.
        let share = (right / self.right).clamp(0.0, 0.98);
        let f = 0.5 - ((1.0 - 2.0 * share).asin() / 3.0).sin();
        self.leave = self.leave.max(past / (1.0 - f));
    }

    pub fn curb(dist: f64, right: f64) -> Self {
        Self {
            dist,
            length: 9.0,
            enter: 24.0,
            leave: 24.0,
            right,
        }
    }

    /// Meters right of the course, and the change per meter.
    pub fn offset(&self, dist: f64) -> (f64, f64) {
        // The whole bus stands parallel to the curb.
        let past = dist - (self.dist + 0.5);
        let before = (self.dist - self.length) - dist;
        let (outside, ramp, sign) = if before > past {
            (before, self.enter, 1.0)
        } else {
            (past, self.leave, -1.0)
        };
        let f = (1.0 - outside / ramp).clamp(0.0, 1.0);
        let slope = 6.0 * f * (1.0 - f) / ramp * sign;
        (self.right * f * f * (3.0 - 2.0 * f), self.right * slope)
    }
}

/// Offset of the front axle, and the wheelbase.
fn axles(spec: &VehicleSpec) -> Option<(f64, f64)> {
    let front = spec.axles.iter().find(|a| a.steered)?;
    let rear = spec.axles.iter().find(|a| !a.steered)?;
    Some((front.offset.into(), (rear.offset - front.offset).into()))
}

/// A turn at full lock which begins now.
struct Turn {
    /// The front axle.
    front: DVec2,
    heading: f64,
    /// Angles of the front wheels now and at the end, positive to the left.
    steer: f64,
    full: f64,
    /// Radians per meter.
    rate: f64,
    base: f64,
}

impl Turn {
    /// How far the front axle comes to the inside and to the outside of the
    /// next bend of a course, until the bus points the way the bend ends.  A bus
    /// which has to straighten the wheels by now would come infinitely far inside.
    fn swings(mut self, course: &Course, mut at: f64, bend: f64) -> (f64, f64) {
        const STEP: f64 = 0.5;
        let side = self.full.signum();
        // Loops turn by more than half a circle, so that headings alone do not
        // tell how far there is to go.
        let mut left = side * angle_between(course.at(at).1, self.heading);
        let bends = |a: &f64| *a < at + 10.0 || course.curvature(*a) / bend > 0.25;
        let steps = (0..40).map(|i| at + f64::from(i));
        for a in steps.take_while(bends) {
            left += side * angle_between(course.at(a + 1.0).1, course.at(a).1);
        }
        // The bus turns on while the wheels come back.
        let steer = (side * self.steer).max(0.0);
        if left <= (1.0 - steer.cos()) / (self.rate * self.base) {
            return (f64::INFINITY, 0.0);
        }
        let (mut inside, mut outside) = (0.0_f64, 0.0_f64);
        for _ in 0..80 {
            if left <= 0.0 {
                break;
            }
            let change = self.rate * STEP;
            self.steer += (self.full - self.steer).clamp(-change, change);
            let turned = STEP * self.steer.sin() / self.base;
            left -= side * turned;
            self.heading += turned;
            self.front += DVec2::from_angle(self.heading + self.steer) * STEP;
            let (s, aside) = beside(course, self.front, at - 1.0..at + 4.0);
            at = s;
            inside = inside.max(side * aside);
            outside = outside.max(-side * aside);
        }
        (inside, outside)
    }
}

/// Like [`RoadPath::project`](rtd_world::RoadPath::project), with a course which
/// goes straight on before its start.
fn beside(course: &Course, p: DVec2, within: Range<f64>) -> (f64, f64) {
    let (s, left) = course.path.project(p, within);
    if s > 0.0 {
        return (s, left);
    }
    let (start, heading) = course.at(0.0);
    let left = DVec2::from_angle(heading).perp_dot(p - start.truncate());
    (s, left)
}

/// Meters by which the front of a bus at `dist` hangs over to the right of the
/// course in a gentle bend to the left.  In a turn, the bus swings wide anyway.
pub fn overhang(spec: &VehicleSpec, course: &Course, dist: f64) -> f64 {
    const GENTLE: f64 = 0.05;
    axles(spec).map_or(0.0, |(axle, base)| {
        let bend = course.curvature(dist - axle);
        if (0.0..GENTLE).contains(&bend) {
            axle * base * bend
        } else {
            0.0
        }
    })
}

/// Meters by which the course itself swings to the left before the right turn
/// around `s`.
fn swings_out(course: &Course, s: f64) -> f64 {
    const BEFORE: f64 = 30.0;
    let mut ways = (-10..=5).map(|i| s + 2.0 * f64::from(i));
    let Some(corner) = ways.find(|&at| course.curvature(at) < -0.03) else {
        return 0.0;
    };
    let (from, heading) = course.at(corner - BEFORE);
    let to = course.at(corner).0;
    let out = DVec2::from_angle(heading).perp_dot((to - from).truncate());
    out.max(0.0)
}

/// Highest speed which stops in `gap` meters.  The last of the speed goes
/// gently, since standing riders feel the end of a stop most.
fn stopping_speed(gap: f64) -> f64 {
    let gap = gap - CLOSE;
    if gap <= 0.0 {
        0.0
    } else {
        let slow = 2.0 * GENTLE * gap.min(FINISH);
        let fast = 2.0 * BRAKE * (gap - FINISH).max(0.0);
        (slow + fast).sqrt().max(0.45)
    }
}

/// Constant braking which goes over to the gentle finish on time.
fn braking(speed: f64, gap: f64) -> f64 {
    let last = 2.0 * GENTLE * FINISH;
    if gap > FINISH + 0.3 && speed * speed > last {
        (speed * speed - last) / (2.0 * (gap - FINISH))
    } else {
        speed * speed / (2.0 * gap.max(0.1))
    }
}

impl Pilot {
    /// Speed to hold now, and the acceleration to hold it.
    fn plan(&mut self, dist: f64, speed: f64, cruise: f64, goal: &Goal) -> f64 {
        // Whoever runs early dawdles on the street, and not where all are slow.
        let mut target = cruise.min((cruise * goal.pace.unwrap_or(1.0)).max(DAWDLE));
        if let Some(limit) = goal.limit {
            target = target.min(limit);
        }
        if goal.clear {
            target = target.max(speed);
        }
        if let Some(mark) = goal.stop_at {
            // The foot takes time to go from the throttle to the brake.
            let lag = (self.wanted + BRAKE).max(0.0) / (2.0 * JERK);
            let gap = (mark - dist).min((mark - dist - speed * lag).max(CLOSE + FINISH));
            target = target.min(stopping_speed(gap));
        }
        if let Some((lead, gap)) = goal.lead {
            // Keep 4.5 m, and the headway at speed.
            let room = (gap - 4.5).max(0.0);
            let moving = ((lead - 0.5) / 3.0).clamp(0.0, 1.0);
            let seconds = 1.0 + moving * (goal.headway - 1.0).max(0.0);
            // Whoever cuts in this close may still brake.
            let least = if gap < 3.0 { 2.5 } else { 1.5 };
            let follow = (room / seconds).max(lead - least);
            let close = (lead * lead + 2.0 * BRAKE * room).sqrt();
            target = target.min(follow.min(close));
        }
        if goal.hold {
            target = 0.0;
        }
        // Brake harder only when a stop or the vehicle ahead demands more.
        let gaps = [
            goal.stop_at.map(|m| (m - dist, 0.0)),
            goal.lead.map(|(v, gap)| (gap - 3.0, v)),
        ];
        let need = gaps
            .iter()
            .flatten()
            .filter(|g| speed > g.1)
            .map(|&(gap, v)| (speed * speed - v * v) / (2.0 * gap.max(0.3)))
            .fold(0.0, f64::max);
        let urgent = need > 1.3 && speed > 1.0;
        let floor = if urgent { -(need * 1.1).min(5.0) } else { -1.2 };
        let mut raw = (target - speed) / 0.9;
        if let Some(mark) = goal.stop_at {
            let stop = braking(speed, mark - dist - CLOSE / 2.0);
            if stop > 0.85 * GENTLE {
                raw = raw.min(-stop);
            }
        }
        if let Some((lead, gap)) = goal.lead
            && speed > lead
        {
            let (slow, least) = if lead < 0.3 {
                (braking(speed, (gap - 3.9).max(0.6)), GENTLE)
            } else {
                let room = (gap - 3.6).max(0.6);
                ((speed * speed - lead * lead) / (2.0 * room), BRAKE)
            };
            if slow > 0.85 * least {
                raw = raw.min(-slow);
            }
        }
        // Standing riders feel the end of a stop most.
        let past = |mark: Option<f64>, least: f64| mark.is_none_or(|gap| gap > least);
        if speed < 0.9
            && past(goal.stop_at.map(|m| m - dist), -0.5)
            && past(goal.lead.map(|l| l.1), 2.6)
        {
            raw = raw.max(-0.55);
        }
        if goal.stop_at.is_some_and(|m| m - dist <= CLOSE) {
            // An idling engine would creep past the mark.
            raw = raw.min(-0.5);
        }
        let raw = raw.clamp(floor, POWER);
        let step = match need {
            n if urgent && n > 3.0 => 2.5,
            _ if urgent => 1.4,
            // The reason to brake hard is gone.
            _ if raw > 0.0 && self.wanted < -BRAKE => LIFT,
            _ => JERK,
        } * DT;
        let quick = if urgent && need > 2.0 { 2.0 } else { 1.4 };
        // The foot leaves the throttle faster than the brakes take hold.
        let lift = if raw < -0.5 * BRAKE && self.wanted > 0.0 {
            LIFT * DT
        } else {
            0.0
        };
        self.wanted += (raw - self.wanted).clamp(-(quick * step).max(lift), step);
        self.wanted
    }

    /// Seconds until the brakes take hold, from now.
    pub fn delay(&self) -> f64 {
        if self.wanted < -0.5 * BRAKE {
            0.0
        } else {
            0.5 + self.wanted.clamp(0.0, 0.5)
        }
    }

    pub fn drive_bus(
        &mut self,
        bus: &Bus,
        course: &Course,
        dist: f64,
        goal: &Goal,
        controls: &mut Controls,
    ) {
        let state = bus.state();
        let speed = f64::from(state.speed);
        if goal.halt {
            // A bus which was pushed aside must not swing back to the course.
            if speed > 5.0 {
                self.steer_bus(bus, course, dist, speed, goal, controls);
            }
            let full = f64::from(bus.spec().performance.emergency_brake).max(HALT);
            let firm = (HALT / full).sqrt() as f32;
            controls.throttle = 0.0;
            let foot = (controls.brake + 3.0 * DT as f32).min(firm);
            controls.brake = controls.brake.max(foot);
            (self.wanted, self.trim, self.error) = (0.0, 0.0, 0.0);
            return;
        }
        self.steer_bus(bus, course, dist, speed, goal, controls);

        let care = if goal.care > 0.0 { goal.care } else { 1.0 };
        // Anticipate, since the engine and the brakes lag.
        // RTD takes a quarter off the speed on wet roads, half on packed snow,
        // and two thirds on ice.
        let (share, grip) = match care {
            c if c < 0.3 => (0.32, 0.5),
            c if c < 0.5 => (0.48, 0.75),
            c if c < 1.0 => (0.73, 0.9),
            _ => (1.0, 1.0),
        };
        let cruise = course.speed_ahead(dist + speed * 0.6, 220.0, BRAKE * care, share, grip);
        let steer = f64::from(state.steer_angle).abs();
        let turned = axles(bus.spec()).map_or(0.0, |(_, base)| steer.sin() / base);
        // The wheel takes seconds to come back from a tight turn, and the bus
        // would swing past the line meanwhile.
        let tight = ((steer - 0.1) / 0.2).clamp(0.0, 1.0);
        let side = UNWIND + (UNWIND_TIGHT - UNWIND) * tight;
        let cruise = cruise.min((side * grip / turned.max(1e-6)).sqrt());
        let wanted = self.plan(dist, speed, cruise, goal);
        controls.gear = Gear::Drive;
        controls.parking_brake = false;
        let halted = speed.abs() < 0.3;
        let stopping = goal.hold
            || goal.stop_at.is_some_and(|m| m - dist <= CLOSE + 0.1)
            || goal.lead.is_some_and(|(v, gap)| v < 0.3 && gap < 5.2);
        // An idling engine would creep on.
        let creeping =
            !halted && speed < 0.7 && goal.lead.is_some_and(|(v, gap)| speed > v && gap < 4.6);
        self.slid = if speed < -0.1 && state.wheel_slip {
            REGAIN
        } else {
            (self.slid - DT).max(0.0)
        };
        if halted && stopping || creeping || self.slid > 0.0 {
            controls.throttle = 0.0;
            // Eased while the wheels still turn, so that standing riders feel
            // no jerk, and then firm enough to release the interlock on an
            // articulated bus.
            let close = goal.lead.is_some_and(|l| l.1 < 2.2);
            let rolling = creeping || speed > 0.04;
            let gentle = rolling && !close;
            let step = match controls.brake {
                b if gentle && b < 0.4 => 2.0,
                _ if gentle => 0.12,
                _ => 1.0,
            } * DT as f32;
            let firm = 0.6;
            controls.brake += (firm - controls.brake).clamp(-step, step);
            self.trim = 0.0;
            self.error = 0.0;
            self.wanted = 0.0;
            return;
        }
        let performance = &bus.spec().performance;
        // Slowly, so that the foot stays steady while the gears change.
        let error = wanted - bus.comfort().longitudinal;
        self.error += (error - self.error) * (DT / 0.6);
        let error = self.error;
        let (hold, now) = if wanted < -0.2 {
            (0.7, 0.35)
        } else {
            (0.25, 0.15)
        };
        // Power held against a hill must fade on the crest, and riders feel too
        // much power more than too little.
        let hold = if error < 0.0 && (self.trim > 0.0 || wanted > 0.2) {
            0.9
        } else {
            hold
        };
        self.trim = (self.trim + error * hold * DT).clamp(-0.5, 1.3);
        if wanted < -0.2 && speed < 2.0 {
            // What helped to pull away must not hold back the brakes.
            self.trim -= self.trim.max(0.0) * (DT / 0.25);
        }
        let roll = 0.06 + 0.0004 * speed * speed;
        // In drive, an idling engine pushes.
        let idle = if wanted < 0.0 {
            0.5 * (1.0 - speed / 2.5).max(0.0)
        } else {
            0.0
        };
        // The retarder adds to the brakes, so ease off at once.
        let excess = if wanted < -0.2 {
            0.6 * (wanted - bus.comfort().longitudinal).max(0.0)
        } else {
            0.0
        };
        let effort = wanted + roll - idle + self.trim + error * now + excess;
        // The foot rests rather than hop between the pedals, since the
        // retarder comes and goes with them.
        let effort = if wanted < -0.2 {
            effort - effort.clamp(-REST, REST)
        } else {
            effort
        };
        if effort >= 0.0 {
            controls.brake = 0.0;
            // Low gears pull hard, and power falls off with speed.
            let fade = (0.45 + speed / 6.5).clamp(0.6, 3.0);
            let full = f64::from(performance.acceleration).max(0.8);
            controls.throttle = (effort * fade / full).clamp(0.0, 1.0) as f32;
        } else {
            controls.throttle = 0.0;
            // The brakes answer the square of the pedal.
            let full = f64::from(performance.emergency_brake).max(3.0);
            controls.brake = (-effort / full).sqrt().clamp(0.0, 1.0) as f32;
        }
    }

    /// Points the front wheels along the path under the front axle, plus a
    /// correction for the offset.
    fn steer_bus(
        &mut self,
        bus: &Bus,
        course: &Course,
        dist: f64,
        speed: f64,
        goal: &Goal,
        controls: &mut Controls,
    ) {
        let spec = bus.spec();
        let Some((axle, base)) = axles(spec) else {
            return;
        };
        let last = spec.axles.iter().map(|a| f64::from(a.offset));
        let last = last.fold(0.0, f64::max);
        // The wheelbase of a rigid bus which cuts corners as far as this one.
        let trail = spec.articulation.map_or(base, |joint| {
            let (behind, ahead) = (last - f64::from(joint), f64::from(joint) - axle - base);
            (base * base + behind * behind - ahead * ahead).sqrt()
        });
        let (pose, rotation) = bus.section_pose(0);
        let forward = (rotation * glam::DVec3::X)
            .truncate()
            .normalize_or(DVec2::X);
        let heading = forward.y.atan2(forward.x);
        let front = pose.truncate() - forward * axle;

        let reach = 25.0 + speed;
        let within = (dist - axle - reach)..(dist - axle + reach);
        let (s, left) = beside(course, front, within);
        // Where the front axle comes to rest at a stop just ahead.
        let rest = |b: &Bay| Some(b.dist - axle).filter(|r| (s - 1.0..s + 20.0).contains(r));
        let rest = goal.bays.iter().flatten().find_map(rest);
        // Swing wide, since the rear wheels cut the corner, until they are
        // through.  The way out of a stop has to wait until the bus leaves.
        let arriving = rest.filter(|r| goal.stop_at.is_some_and(|m| m - axle < r + 1.0));
        let end = arriving.map_or(f64::INFINITY, |r| r - STRAIGHT);
        // Straight on over the last meters, although the course may bend there.
        let left = if s > end {
            let (p, h) = course.at(end);
            DVec2::from_angle(h).perp_dot(front - p.truncate())
        } else {
            left
        };
        let around =
            [axle - last - 1.0, -6.0, -3.0, 0.0, 3.0, 6.0, 9.0].map(|ahead| (s + ahead).min(end));
        let sharpest = |bends: &[f64]| {
            let sharper = |a: f64, b: &f64| if b.abs() > a.abs() { *b } else { a };
            bends.iter().fold(0.0, sharper)
        };
        let bends = around.map(|at| course.curvature(at));
        // Where the course swings wide by itself, the bus only follows.
        let bend_of = |at: f64| {
            if course.drawn(at) {
                0.0
            } else {
                course.curvature(at)
            }
        };
        let bend = sharpest(&around.map(bend_of));
        // The rear wheels follow a short bend before they cut in all the way.
        let turned = around.map(|at| angle_between(course.at(at).1, course.at(around[0]).1));
        let (low, high) = turned
            .into_iter()
            .fold((0.0, 0.0), |(l, h): (f64, f64), t| (l.min(t), h.max(t)));
        let cut = (0.5 * trail * trail * bend.abs()).min(0.4 * trail * (high - low));
        let clearance = if rest.is_some() && cut < CORNER {
            BERTHED
        } else {
            CLEARANCE
        };
        let half = f64::from(spec.width) / 2.0 + clearance;
        // Offsets to the left which keep the wheels off each curb.
        let (left_cut, right_cut) = if bend > 0.0 { (cut, 0.0) } else { (0.0, cut) };
        // On the way out of a stop, the bus still stands beside the course.
        let out: f64 = match arriving {
            Some(_) => 0.0,
            None => goal.bays.iter().flatten().map(|b| b.offset(s).0).sum(),
        };
        let out = out.max(0.0);
        let most = goal.room.0 - half - left_cut + out;
        let least = half + right_cut - goal.room.1 + out;
        // The front corner hangs over a curb in a left turn, but not over a
        // wall.
        let hang = axle * (base * bend.max(0.0)).min(bus.max_steer().sin());
        let least = least.max(half + hang - goal.wall + out);
        // The way up to a stop swings only as far as the curbs demand.
        let wide = match arriving {
            Some(_) => 0.0,
            // A left turn ends beside parked cars, so the swing to the right
            // ends halfway.
            None if bend > 0.0 => {
                let coming = [3.0, 6.0, 9.0].map(|ahead| course.curvature((s + ahead).min(end)));
                let coming = coming.into_iter().fold(0.0, f64::max);
                -(0.3 * trail * trail * coming).min(1.6)
            }
            None if bend < 0.0 => {
                let swing = (0.3 * trail * trail * -bend).min(1.6);
                (swing - swings_out(course, s)).max(0.0)
            }
            None => 0.0,
        };
        let wide = if least > most {
            ((least - out).min(half) + (most - out).max(-half)) / 2.0 + out
        } else {
            wide.clamp(least, most)
        };
        // Brushing the curb on the left is better than touching a bus.
        let wide = match goal.beside {
            Some(b) if bend > 0.0 => {
                let need = half + hang + 0.2 - b;
                // The way around a standing vehicle leaves out the nose, which
                // swings to the right in a tight turn.
                let extra = match goal.around {
                    Some(a) if a.right < 0.0 => {
                        let inside = goal.passing.map_or(most, |p| most.min(p - half - cut));
                        (need + a.offset(s).0).min(inside).clamp(0.0, NOSE)
                    }
                    _ => 0.0,
                };
                wide.max(need.min(extra))
            }
            _ => wide,
        };
        tracing::trace!(s, least, most, wide, bend, cut, arriving, "swing");
        // The front door has to come up to the curb in the end.
        let wide = match arriving {
            Some(_) => {
                let still = 0.2 * (end - 4.0 - s).max(0.0);
                // Just past a corner, the rear wheels still have to get around.
                let behind = [1.2, 0.8, 0.4, 0.0].map(|f| s - f * trail);
                let sharp = behind.map(|at| -bend_of(at));
                let sharp = sharp.into_iter().fold(0.0, f64::max);
                let turned = -angle_between(course.at(s).1, course.at(behind[0]).1);
                let cut = (0.5 * trail * trail * sharp).min(0.4 * trail * turned);
                let bay: f64 = goal.bays.iter().flatten().map(|b| b.offset(s).0).sum();
                let least = if cut > CORNER {
                    (half + cut - goal.room.1).min(most) + bay
                } else {
                    -still
                };
                wide.clamp(-still, still).max(least)
            }
            None => wide,
        };
        let cap = match goal.passing {
            Some(b) if bend < 0.0 => (b - half - FRONT).max(0.0),
            _ => f64::INFINITY,
        };
        self.crowded = match goal.passing {
            Some(b) if course.drawn(s) => b < half + FRONT,
            _ => least.min(most) > cap,
        };
        let wide = wide.min(cap);
        // Swinging out would spoil the room beside a standing vehicle.
        let wide = match goal.around {
            Some(b) if b.right < 0.0 => wide.max(0.0),
            _ => wide,
        };
        let rate = 1.1 * DT;
        self.wide += (wide.clamp(-WIDEST, WIDEST) - self.wide).clamp(-rate, rate);
        let wide = self.wide;
        let lead = 0.35 * speed.max(1.5);
        let look = s + lead;
        let (mut aside, mut slope) = (0.0, 0.0);
        for bay in goal.bays.iter().chain([&goal.around]).flatten() {
            aside += bay.offset(s).0;
            slope += bay.offset(look).1;
        }
        if let Some(b) = goal.shift {
            aside += b.right + b.slope * (s - b.at);
            slope += b.slope;
        }
        let wide = wide - aside;
        let toward = course.at(look.min(end)).1 - slope.atan();
        // The bus turns on by itself over the distance looked ahead.  At speed,
        // the tires slip and take up that share of the wheel.
        let grips = (1.0 - 0.07 * speed.abs()).max(0.0);
        let turning = grips * lead * f64::from(bus.state().steer_angle).sin() / base;
        let align = angle_between(toward, heading + turning);
        let correct = (-(left - wide) * 0.9 / (speed.abs() + 1.8)).atan();
        // The tires hold only so much of a turn at speed.
        let grip = (base * SWERVE / speed.powi(2).max(1.0)).atan();
        let mut angle = align + correct;
        let lock = bus.max_steer();
        // A turn near full lock has to begin before the course bends, since
        // the wheel takes seconds to come around.
        let bend = sharpest(&bends[1..]);
        if arriving.is_none() && bend.abs() * base > 0.6 * lock.sin() {
            let side = bend.signum();
            let turn = Turn {
                front,
                heading,
                steer: bus.state().steer_angle.into(),
                full: side * lock.min(grip),
                rate: bus.steer_rate() / speed.max(1.5),
                base,
            };
            let room = if side > 0.0 { most } else { -least };
            let (inside, outside) = turn.swings(course, s, bend);
            // No bus follows a loop tighter than this turn, so the way errs as
            // far to the inside as to the outside.  A curb on the inside beats
            // what stands across the street.
            let room = room.max(outside - ASTRAY).max(0.0);
            let floor = if course.drawn(s) { 0.0 } else { 0.3 };
            if inside < outside.max(floor).min(room) {
                angle = side * (side * angle).max(lock);
            }
        }
        let angle = angle.clamp(-grip, grip);
        let command = -angle / bus.max_steer();
        self.steering += (command - self.steering) * (DT / 0.08);
        controls.steering = self.steering.clamp(-1.0, 1.0) as f32;
    }

    pub fn drive_train(
        &mut self,
        train: &Train,
        cruise: f64,
        goal: &Goal,
        controls: &mut Controls,
    ) {
        let speed = train.speed();
        let wanted = self.plan(train.distance(), speed, cruise, goal);
        controls.gear = Gear::Drive;
        controls.parking_brake = false;
        controls.deadman_held = true;
        let stopping = goal.hold
            || goal
                .stop_at
                .is_some_and(|m| m - train.distance() <= CLOSE + 0.1);
        if speed.abs() < 0.12 && stopping {
            controls.master = -0.6;
            self.trim = 0.0;
            self.wanted = 0.0;
            return;
        }
        let performance = &train.spec().performance;
        let error = wanted - train.comfort(0).longitudinal;
        self.trim = (self.trim + error * 0.2 * DT).clamp(-0.4, 0.4);
        let effort = wanted + self.trim + error * 0.2;
        let full = if effort >= 0.0 {
            performance.acceleration
        } else {
            performance.service_brake
        };
        let master = (effort / f64::from(full).max(0.5)).clamp(-1.0, 1.0) as f32;
        controls.master = if speed < 3.0 && master > controls.master {
            // Ease the brakes off, and then draw power.
            master.min(controls.master.max(-0.3) + 0.4 * DT as f32)
        } else {
            master
        };
    }
}
