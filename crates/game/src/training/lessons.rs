//! What each lesson teaches, one instruction at a time.

use glam::{DVec2, dvec2};
use rtd_cabui::LogOn;
use rtd_core::vehicle::{Blinker, Gear};
use rtd_ops::input::{Action, Sign};
use rtd_ops::output::Phase;

use super::Seen;
use super::cues::{Cue, hold, look, tap};
use super::lot::{Piece, Pose, cone, posts};
use super::{commuter_rail, light_rail};
use crate::input::Command;
use crate::sim::printer::Record;
use crate::sim::{PLAYER, Sim};
use crate::ui::hud::Panel;
use crate::view::camera::Look;

/// What a lesson teaches to drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Craft {
    Bus,
    LightRail,
    CommuterRail,
}

impl Craft {
    pub const ALL: [Self; 3] = [Self::Bus, Self::LightRail, Self::CommuterRail];

    pub fn name(self) -> &'static str {
        match self {
            Self::Bus => "Bus",
            Self::LightRail => "Light Rail",
            Self::CommuterRail => "Commuter Rail",
        }
    }

    /// For the choice between the vehicles.
    pub fn about(self) -> &'static str {
        match self {
            Self::Bus => "Steer 40 feet of bus.  A good place to begin.",
            Self::LightRail => "Drive along streets and past gates, with a bell.",
            Self::CommuterRail => "Run at 79 mph, and learn to brake early.",
        }
    }

    /// Ids of the vehicle type, and of the livery in the picture.
    pub fn vehicle(self) -> (&'static str, &'static str) {
        match self {
            Self::Bus => ("gillig-lf40-6300", "legacy-bus"),
            Self::LightRail => ("siemens-sd160", "light-rail"),
            Self::CommuterRail => ("rotem-silverliner-v", "commuter-rail"),
        }
    }

    /// Places in [`LESSONS`], in order.
    pub fn lessons(self) -> impl Iterator<Item = usize> + Clone {
        (0..LESSONS.len()).filter(move |&i| LESSONS[i].craft == self)
    }

    /// The lesson after `lesson`, for the same vehicle.
    pub fn after(lesson: usize) -> Option<usize> {
        LESSONS[lesson].craft.lessons().find(|&i| i > lesson)
    }
}

/// A stretch of a rail line.
#[derive(Debug, PartialEq)]
pub struct Site {
    pub route: &'static str,
    /// Part of the trip's headsign.
    pub headsign: &'static str,
    /// Part of the name of the station from which the steps count meters.
    pub station: &'static str,
    /// Meters beyond the station where the practice track ends.
    pub until: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum Place {
    Lot,
    /// On a street, with riders.
    Street,
    /// On a line without other trains, and without riders.
    Track(&'static Site),
    /// In service, from the station on.
    Line(&'static Site),
}

impl Place {
    /// Whether a lesson at `other` can begin without loading a trip.
    pub fn joins(self, other: Self) -> bool {
        match (self, other) {
            (Self::Lot, Self::Lot) => true,
            (Self::Track(a), Self::Track(b)) => (a.route, a.headsign) == (b.route, b.headsign),
            _ => false,
        }
    }
}

pub struct Lesson {
    pub craft: Craft,
    /// Names the lesson in the settings file.
    pub id: &'static str,
    pub title: &'static str,
    /// For the list of lessons.
    pub about: &'static str,
    pub minutes: u32,
    /// Said at the end.
    pub learned: &'static str,
    /// Top speed in m/s.
    pub cap: Option<f64>,
    pub place: Place,
    /// Draws the lot from above, with the track of the wheels.
    pub map: bool,
    pub steps: &'static [Step],
}

impl Lesson {
    /// Whether riders and a schedule are part of the lesson.
    pub fn trip(&self) -> bool {
        matches!(self.place, Place::Street | Place::Line(_))
    }
}

/// A line to cross, between two cones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub at: DVec2,
    /// Degrees to the left of the direction along the lot.
    pub heading: f64,
    /// Half of the width in meters.
    pub half: f64,
}

pub(super) const fn gate(u: f64, v: f64, heading: f64, half: f64) -> Gate {
    Gate {
        at: dvec2(u, v),
        heading,
        half,
    }
}

#[derive(Clone, Copy)]
pub enum Task {
    /// Turn the head from side to side.
    LookAround,
    /// Look at a control of the cab.
    See(&'static str),
    Mirror(Look),
    Until(fn(&Seen<'_>) -> bool),
    Press(Command, usize),
    /// Drive through each gate in turn.
    Gates(&'static [Gate]),
    /// Stop with the front between two posts.
    Stop(Gate),
    /// Stop beside the practice curb, at the sign.
    Curb,
    /// Stop a train with the front at a place in meters along the practice
    /// track, at most the second number off.
    Halt(f64, f64),
    /// Drive a train past a place.
    Pass(f64),
    /// Sound the horn in long (`true`) and short blasts.
    Blasts(&'static [bool]),
    /// Let seconds pass on the clock.
    Wait(f64),
}

/// Middle of the front at the practice stop: 3 feet before the sign, and
/// 6 inches from the curb.
pub const BERTH: (f64, f64) = (99.1, -18.55);

/// Meters from the middle of a track to a post.
const BESIDE: f64 = 2.3;

impl Task {
    pub fn pieces(&self) -> Vec<Piece> {
        match self {
            Self::Gates(gates) => gates
                .iter()
                .flat_map(|g| {
                    let side = DVec2::from_angle(g.heading.to_radians()).perp() * g.half;
                    [g.at + side, g.at - side].map(|p| cone(p.x, p.y))
                })
                .collect(),
            Self::Stop(g) => {
                let heading = g.heading.to_radians();
                let side = DVec2::from_angle(heading).perp() * (g.half - 0.3);
                let mut out = posts(g.at, heading, g.half).to_vec();
                out.push(Piece::Line(g.at - side, g.at + side));
                out
            }
            Self::Halt(at, _) => posts(dvec2(*at, 0.0), 0.0, BESIDE).to_vec(),
            _ => Vec::new(),
        }
    }

    /// Where the bus stands after a driving step.
    pub fn end(&self) -> Option<Pose> {
        let at = |g: &Gate| Pose(g.at.x, g.at.y, g.heading);
        match self {
            Self::Gates(g) => g.last().map(at),
            Self::Stop(g) => Some(at(g)),
            Self::Curb => Some(Pose(BERTH.0, BERTH.1, 0.0)),
            Self::Halt(at, _) | Self::Pass(at) => Some(Pose(*at, 0.0, 0.0)),
            _ => None,
        }
    }
}

pub struct Step {
    /// One instruction, in short sentences.
    pub text: &'static str,
    pub cues: &'static [Cue],
    pub task: Task,
    pub praise: &'static str,
    /// For a player who gets stuck.
    pub hint: &'static str,
    /// For a player who drove past the target.
    pub missed: &'static str,
    /// A control or a mirror to circle.
    pub spot: Option<&'static str>,
    /// What to say while the player makes a mistake.
    pub slip: Option<fn(&Seen<'_>) -> Option<&'static str>>,
    /// Puts the bus here first, rolling or parked.
    pub start: Option<(Pose, bool)>,
    pub begin: Option<fn(&mut Sim)>,
    pub scenery: fn() -> Vec<Piece>,
    /// The bus drives in reverse.
    pub backward: bool,
}

pub(super) const STEP: Step = Step {
    text: "",
    cues: &[],
    task: Task::LookAround,
    praise: "Good.",
    hint: "",
    missed: "You went past.  That is fine: start this part again, or go on.",
    spot: None,
    slip: None,
    start: None,
    begin: None,
    scenery: Vec::new,
    backward: false,
};

pub(super) const PARKED: bool = false;
pub(super) const ROLLING: bool = true;

pub(super) fn stopped(s: &Seen<'_>) -> bool {
    s.sim.speed().abs() < 0.1
}

fn door(s: &Seen<'_>) -> f32 {
    s.sim.player.lead().doors.first().copied().unwrap_or(0.0)
}

pub(super) fn parked(s: &Seen<'_>) -> bool {
    s.sim.controls.parking_brake && stopped(s)
}

pub(super) fn unparked(s: &Seen<'_>) -> bool {
    !s.sim.controls.parking_brake
}

pub(super) fn ready(s: &Seen<'_>) -> bool {
    unparked(s) && s.sim.controls.gear == Gear::Drive && !s.sim.player.lead().interlock
}

fn signals(s: &Seen<'_>, side: Blinker) -> bool {
    s.sim.controls.blinker == side
}

const LOOK: Lesson = Lesson {
    craft: Craft::Bus,
    id: "look",
    title: "Look around the cab",
    about: "Find the wheel, the pedals, the parking brake, and the mirrors.",
    minutes: 2,
    learned: "You know where everything is.  Next, the bus moves.",
    cap: None,
    place: Place::Lot,
    map: false,
    steps: &[
        Step {
            text: "Welcome!  This is your bus, and the lot is empty.  Look to both sides.",
            cues: &[look()],
            praise: "That is how you look around.",
            hint: "Hold the right mouse button while you move the mouse, or use the arrow keys.",
            start: Some((Pose(30.0, 0.0, 0.0), PARKED)),
            ..STEP
        },
        Step {
            text: "Find the steering wheel.  Move the dot onto the ring.",
            cues: &[look()],
            task: Task::See("steering"),
            praise: "That is the wheel.",
            hint: "Look down, in front of you.",
            ..STEP
        },
        Step {
            text: "Look down at the pedals.  The left one is the brake.",
            cues: &[look()],
            task: Task::See("brake"),
            praise: "That is the brake.",
            hint: "The brake is on the floor, below the wheel.",
            ..STEP
        },
        Step {
            text: "The right pedal is the accelerator.  Look at it.",
            cues: &[look()],
            task: Task::See("throttle"),
            praise: "That is the accelerator.",
            hint: "The accelerator is on the floor, right of the brake.",
            ..STEP
        },
        Step {
            text: "Find the parking brake.  It holds the bus while you are away from the seat.",
            cues: &[look()],
            task: Task::See("parking_brake"),
            praise: "You found the parking brake.",
            hint: "Follow the arrow at the edge of the picture.",
            ..STEP
        },
        Step {
            text: "Check the left mirror.  One key turns your head.",
            cues: &[hold(Command::GlanceLeft, "Left mirror")],
            task: Task::Mirror(Look::LeftMirror),
            praise: "The left mirror shows the side of the bus, and who comes up beside you.",
            hint: "Keep the key down for a moment.",
            ..STEP
        },
        Step {
            text: "Check the right mirror.",
            cues: &[hold(Command::GlanceRight, "Right mirror")],
            task: Task::Mirror(Look::RightMirror),
            praise: "The right mirror shows the curb, the doors, and the rear wheels.",
            hint: "Keep the key down for a moment.",
            ..STEP
        },
        Step {
            text: "Check the inside mirror.",
            cues: &[hold(Command::GlanceInterior, "Inside mirror")],
            task: Task::Mirror(Look::Interior),
            praise: "The inside mirror shows your riders.",
            hint: "Keep the key down for a moment.",
            ..STEP
        },
    ],
};

const GO: Lesson = Lesson {
    craft: Craft::Bus,
    id: "go",
    title: "Go and stop",
    about: "Release the brakes, roll forward, and stop gently.",
    minutes: 3,
    learned: "You can start a bus, and stop one without a jolt.",
    cap: Some(6.0),
    place: Place::Lot,
    map: false,
    steps: &[
        Step {
            text: "Put your foot on the brake.",
            cues: &[hold(Command::Brake, "Brake")],
            task: Task::Until(|s| s.sim.controls.brake > 0.3),
            praise: "The brake holds the bus.",
            hint: "Keep the brake down until the ring disappears.",
            spot: Some("brake"),
            start: Some((Pose(30.0, 0.0, 0.0), PARKED)),
            ..STEP
        },
        Step {
            text: "Stay on the brake, and select Drive.",
            cues: &[
                hold(Command::Brake, "Brake"),
                tap(Command::GearDrive, "Drive"),
            ],
            task: Task::Until(|s| s.sim.controls.gear == Gear::Drive),
            praise: "The bus is in Drive.",
            spot: Some("gear.d"),
            ..STEP
        },
        Step {
            text: "Stay on the brake, and release the parking brake.",
            cues: &[
                hold(Command::Brake, "Brake"),
                tap(Command::ParkingBrake, "Parking brake"),
            ],
            task: Task::Until(unparked),
            praise: "Only your foot holds the bus now.",
            spot: Some("parking_brake"),
            ..STEP
        },
        Step {
            text: "Let go of the brake, and press the accelerator.",
            cues: &[hold(Command::Accelerate, "Accelerator")],
            task: Task::Until(|s| s.sim.speed() > 2.0),
            praise: "You are driving a bus!",
            hint: "Hold the accelerator for a second or two.",
            spot: Some("throttle"),
            ..STEP
        },
        Step {
            text: "Drive to the green posts, and stop the front of the bus between them.",
            cues: &[
                hold(Command::Accelerate, "Accelerator"),
                hold(Command::Brake, "Brake"),
            ],
            task: Task::Stop(gate(75.0, 0.0, 0.0, 2.6)),
            praise: "Right on the line, and nice and smooth.",
            hint: "Let go of the accelerator early.  Then hold the brake until the bus stands.",
            start: None,
            ..STEP
        },
        Step {
            text: "Once more: brake early, and stop so gently that nobody spills a coffee.",
            cues: &[
                hold(Command::Accelerate, "Accelerator"),
                hold(Command::Brake, "Brake"),
            ],
            task: Task::Stop(gate(130.0, 0.0, 0.0, 2.6)),
            praise: "Smooth.  Your riders stay on their feet.",
            hint: "Let go of the accelerator early.  Then hold the brake until the bus stands.",
            start: Some((Pose(75.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Set the parking brake.  Do this every time you leave the seat.",
            cues: &[tap(Command::ParkingBrake, "Parking brake")],
            task: Task::Until(parked),
            praise: "The bus is parked.",
            spot: Some("parking_brake"),
            ..STEP
        },
    ],
};

const WEAVE: [Gate; 4] = [
    gate(45.0, 0.0, 0.0, 2.9),
    gate(74.0, 3.5, 0.0, 2.9),
    gate(103.0, -3.5, 0.0, 2.9),
    gate(132.0, 0.0, 0.0, 2.9),
];

/// Middles of the arcs of the inner corners, and their radius.
const CORNER: (f64, f64, f64) = (76.0, 5.0, 8.0);

/// Cones around the inside of a right turn, or of a left turn with `side` -1,
/// and arrows for the front of the bus.
fn corner(side: f64) -> Vec<Piece> {
    let (u, v, r) = CORNER;
    let mut out: Vec<Piece> = (0..4)
        .map(|i| cone(u - 8.0 * f64::from(i), side * (v + r)))
        .collect();
    out.extend([30.0f64, 60.0].map(|a| {
        let (sin, cos) = a.to_radians().sin_cos();
        cone(u + r * cos, side * (v + r * sin))
    }));
    out.extend((0..3).map(|i| cone(u + r, side * (v - 8.0 * f64::from(i)))));
    // The far side, which the driver sees through the windshield.
    out.extend((0..5).map(|i| cone(102.0, side * (22.0 - 7.0 * f64::from(i)))));
    out.extend(turn(side).into_iter().map(|(at, h)| Piece::Arrow(at, h)));
    out
}

/// The way of the front of the bus around a corner.
pub fn turn(side: f64) -> Vec<(DVec2, f64)> {
    /// From the rear axle to the front.
    const BASE: f64 = 9.3;
    /// Of the way of the rear axle.
    const RADIUS: f64 = 12.0;
    let (middle, from) = (dvec2(CORNER.0 + 2.0, CORNER.1 - 1.0), 46.0);
    let mut out = Vec::new();
    let mut at = |rear: DVec2, heading: f64| {
        let front = rear + DVec2::from_angle(heading) * BASE;
        out.push((dvec2(front.x, side * front.y), side * heading));
    };
    let mut u = from;
    while u < middle.x {
        at(dvec2(u, middle.y + RADIUS), 0.0);
        u += 5.0;
    }
    for i in 0..=4 {
        let turned = -(f64::from(i) * 22.5f64).to_radians();
        let out = DVec2::from_angle(turned + std::f64::consts::FRAC_PI_2);
        at(middle + out * RADIUS, turned);
    }
    at(
        dvec2(middle.x + RADIUS, middle.y - 5.0),
        -std::f64::consts::FRAC_PI_2,
    );
    out
}

const STEER: Lesson = Lesson {
    craft: Craft::Bus,
    id: "steer",
    title: "Steer",
    about: "Weave through cones, then turn right and left.",
    minutes: 5,
    learned: "You can place all 40 feet of the bus.",
    cap: Some(3.0),
    place: Place::Lot,
    map: true,
    steps: &[
        Step {
            text: "Turn the wheel to the left.",
            cues: &[hold(Command::SteerLeft, "Left")],
            task: Task::Until(|s| s.sim.controls.steering < -0.35),
            praise: "The wheel turns as long as you hold on.",
            hint: "Keep the key down for a second.",
            start: Some((Pose(15.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Now turn the wheel to the right.",
            cues: &[hold(Command::SteerRight, "Right")],
            task: Task::Until(|s| s.sim.controls.steering > 0.35),
            praise: "Let go while the bus rolls, and the wheel straightens.",
            hint: "Keep the key down for a second.",
            ..STEP
        },
        Step {
            text: "Drive slowly between the cones.  Short taps steer a little.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                tap(Command::SteerLeft, "Left"),
                tap(Command::SteerRight, "Right"),
            ],
            task: Task::Gates(&WEAVE),
            praise: "Every gate, and not a cone down!",
            hint: "Look far ahead, at the next gate, and steer early.",
            missed: "Those gates are tricky.  Start again, and go as slowly as you like.",
            start: Some((Pose(20.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Turn right.  Follow the arrows past the corner before you steer.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                hold(Command::SteerRight, "Right"),
            ],
            task: Task::Gates(&[gate(91.5, -6.0, -90.0, 6.5)]),
            praise: "See the track on the map: the rear wheels cut inside the front wheels.",
            hint: "Wait until you sit beside the corner cones.  Then hold the wheel to the right.",
            missed: "That was wide.  Start again, and steer a little sooner.",
            start: Some((Pose(45.0, 16.0, 0.0), ROLLING)),
            scenery: || corner(1.0),
            ..STEP
        },
        Step {
            text: "Turn left the same way.  The tail swings out to the right.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                hold(Command::SteerLeft, "Left"),
                hold(Command::GlanceRight, "Right mirror"),
            ],
            task: Task::Gates(&[gate(91.5, 6.0, 90.0, 6.5)]),
            praise: "The rear wheels cut in, and the tail swung out.  Always leave room for both.",
            hint: "Wait until you sit beside the corner cones.  Then hold the wheel to the left.",
            missed: "That was wide.  Start again, and steer a little sooner.",
            start: Some((Pose(45.0, -16.0, 0.0), ROLLING)),
            scenery: || corner(-1.0),
            ..STEP
        },
        Step {
            text: "Stop, and set the parking brake.",
            cues: &[
                hold(Command::Brake, "Brake"),
                tap(Command::ParkingBrake, "Parking brake"),
            ],
            task: Task::Until(parked),
            praise: "Well driven.",
            ..STEP
        },
    ],
};

/// Half of the way between the middles of two lanes.
const LANE: f64 = 1.85;

fn lanes() -> Vec<Piece> {
    let line = |a: f64, b: f64, v: f64| Piece::Line(dvec2(a, v), dvec2(b, v));
    let mut out = vec![line(2.0, 150.0, 2.0 * LANE), line(2.0, 150.0, -2.0 * LANE)];
    out.extend((0..12).map(|i| {
        let u = 4.0 + 12.0 * f64::from(i);
        line(u, u + 3.0, 0.0)
    }));
    out
}

const SIGNAL: Lesson = Lesson {
    craft: Craft::Bus,
    id: "signal",
    title: "Mirrors, signals, and backing",
    about: "Change lanes safely, and back up a short way.",
    minutes: 5,
    learned: "Signal, look, and then move: that is the habit which keeps people safe.",
    cap: Some(4.5),
    place: Place::Lot,
    map: true,
    steps: &[
        Step {
            text: "You will move to the left lane.  First, signal left.",
            cues: &[tap(Command::SignalLeft, "Left signal")],
            task: Task::Until(|s| signals(s, Blinker::Left)),
            praise: "Everyone behind you knows what comes next.",
            start: Some((Pose(20.0, -LANE, 0.0), ROLLING)),
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Check the left mirror.",
            cues: &[hold(Command::GlanceLeft, "Left mirror")],
            task: Task::Mirror(Look::LeftMirror),
            praise: "The lane is clear.",
            hint: "Keep the key down for a moment.",
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Drive over to the left lane, between the cones.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                tap(Command::SteerLeft, "Left"),
            ],
            task: Task::Gates(&[gate(75.0, LANE, 0.0, 2.3)]),
            praise: "The whole bus is in the left lane.",
            hint: "A few short taps to the left are enough.  Then straighten the bus.",
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Now back to the right lane.  Signal right.",
            cues: &[tap(Command::SignalRight, "Right signal")],
            task: Task::Until(|s| signals(s, Blinker::Right)),
            start: Some((Pose(75.0, LANE, 0.0), ROLLING)),
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Check the right mirror.",
            cues: &[hold(Command::GlanceRight, "Right mirror")],
            task: Task::Mirror(Look::RightMirror),
            praise: "The lane is clear.",
            hint: "Keep the key down for a moment.",
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Drive over to the right lane, and stop between the green posts.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                tap(Command::SteerRight, "Right"),
                hold(Command::Brake, "Brake"),
            ],
            task: Task::Stop(gate(130.0, -LANE, 0.0, 2.0)),
            praise: "That was a clean lane change.",
            hint: "A few short taps to the right are enough.  Then straighten the bus.",
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Now, backing.  Operators back up only when there is no other way, with the \
                   hazard lights on.  Turn them on.",
            cues: &[tap(Command::Hazards, "Hazard lights")],
            task: Task::Until(|s| signals(s, Blinker::Hazard)),
            praise: "People can see that something is up.",
            start: Some((Pose(130.0, -LANE, 0.0), PARKED)),
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Tap the horn twice, to warn anyone behind you.",
            cues: &[tap(Command::Horn, "Horn, two times")],
            task: Task::Press(Command::Horn, 2),
            praise: "Out on the road, get out first, and look behind the bus.",
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Hold the brake, and select Reverse.",
            cues: &[
                hold(Command::Brake, "Brake"),
                tap(Command::GearReverse, "Reverse"),
            ],
            task: Task::Until(|s| s.sim.controls.gear == Gear::Reverse),
            praise: "The bus is in Reverse.",
            spot: Some("gear.r"),
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Release the parking brake.",
            cues: &[
                hold(Command::Brake, "Brake"),
                tap(Command::ParkingBrake, "Parking brake"),
            ],
            task: Task::Until(unparked),
            spot: Some("parking_brake"),
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Back up slowly.  Watch both mirrors, and stop with the front at the posts.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                hold(Command::GlanceLeft, "Left mirror"),
                hold(Command::GlanceRight, "Right mirror"),
                hold(Command::Brake, "Brake"),
            ],
            task: Task::Stop(gate(121.0, -LANE, 0.0, 2.2)),
            praise: "Straight back.  That is as far as anyone should back a bus.",
            hint: "A touch of the accelerator is enough.  Then hold the brake.",
            backward: true,
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Set the parking brake.",
            cues: &[tap(Command::ParkingBrake, "Parking brake")],
            task: Task::Until(parked),
            spot: Some("parking_brake"),
            scenery: lanes,
            ..STEP
        },
        Step {
            text: "Turn off the hazard lights.",
            cues: &[tap(Command::Hazards, "Hazard lights")],
            task: Task::Until(|s| signals(s, Blinker::Off)),
            scenery: lanes,
            ..STEP
        },
    ],
};

fn to_curb() -> Vec<Piece> {
    [(45.0, -15.0, 0.0), (57.0, -15.2, -4.0), (69.0, -16.6, -8.0)]
        .map(|(u, v, h): (f64, f64, f64)| Piece::Arrow(dvec2(u, v), h.to_radians()))
        .to_vec()
}

const STOP: Lesson = Lesson {
    craft: Craft::Bus,
    id: "stop",
    title: "Serve a bus stop",
    about: "Pull up to the curb, kneel, open the door, put out the ramp, and pull away.",
    minutes: 5,
    learned: "You can serve a stop, and everyone can board.",
    cap: Some(4.5),
    place: Place::Lot,
    map: true,
    steps: &[
        Step {
            text: "There is a bus stop ahead.  Signal right, about 100 feet before the sign.",
            cues: &[tap(Command::SignalRight, "Right signal")],
            task: Task::Until(|s| signals(s, Blinker::Right)),
            start: Some((Pose(32.0, -15.0, 0.0), ROLLING)),
            scenery: to_curb,
            ..STEP
        },
        Step {
            text: "Pull up along the curb, close but without touching.  Stop just before the sign.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                tap(Command::SteerLeft, "Left"),
                tap(Command::SteerRight, "Right"),
                hold(Command::Brake, "Brake"),
            ],
            task: Task::Curb,
            hint: "The panel shows how far the curb is.  Get within 2 feet, and straighten the bus.",
            missed: "You went past the sign.  That is fine: start again, and brake earlier.",
            scenery: to_curb,
            ..STEP
        },
        Step {
            text: "Set the parking brake.",
            cues: &[tap(Command::ParkingBrake, "Parking brake")],
            task: Task::Until(parked),
            praise: "The bus stays here until you say so.",
            spot: Some("parking_brake"),
            ..STEP
        },
        Step {
            text: "Kneel the bus, so that the step up is lower.",
            cues: &[tap(Command::Kneel, "Kneel")],
            task: Task::Until(|s| s.sim.player.lead().kneel > 0.8),
            praise: "Kneel for anyone who needs help, and always for the ramp.",
            hint: "The bus needs a few seconds to sink.",
            spot: Some("kneel"),
            ..STEP
        },
        Step {
            text: "Open the front door.",
            cues: &[tap(Command::FrontDoor, "Front door")],
            task: Task::Until(|s| door(s) > 0.9),
            praise: "With a door open, the interlock holds the bus.",
            spot: Some("doors"),
            ..STEP
        },
        Step {
            text: "Someone with a wheelchair waits.  Put out the ramp.",
            cues: &[tap(Command::Ramp, "Ramp")],
            task: Task::Until(|s| s.sim.player.lead().ramp > 0.95),
            praise: "The ramp reaches the curb.",
            hint: "The ramp takes a few seconds.",
            spot: Some("ramp"),
            ..STEP
        },
        Step {
            text: "Everyone is aboard.  Bring the ramp back in.",
            cues: &[tap(Command::Ramp, "Ramp")],
            task: Task::Until(|s| s.sim.player.lead().ramp < 0.03),
            praise: "The ramp is stowed.",
            hint: "The ramp takes a few seconds.",
            spot: Some("ramp"),
            ..STEP
        },
        Step {
            text: "Close the door.",
            cues: &[tap(Command::FrontDoor, "Front door")],
            task: Task::Until(|s| door(s) < 0.03),
            spot: Some("doors"),
            ..STEP
        },
        Step {
            text: "Raise the bus again.",
            cues: &[tap(Command::Kneel, "Kneel")],
            task: Task::Until(|s| s.sim.player.lead().kneel < 0.1),
            hint: "The bus needs a few seconds to rise.",
            spot: Some("kneel"),
            ..STEP
        },
        Step {
            text: "Time to go.  Signal left.",
            cues: &[tap(Command::SignalLeft, "Left signal")],
            task: Task::Until(|s| signals(s, Blinker::Left)),
            ..STEP
        },
        Step {
            text: "Check the right mirror for people near the bus.",
            cues: &[hold(Command::GlanceRight, "Right mirror")],
            task: Task::Mirror(Look::RightMirror),
            praise: "Nobody is near the wheels.",
            ..STEP
        },
        Step {
            text: "Check the left mirror for traffic.",
            cues: &[hold(Command::GlanceLeft, "Left mirror")],
            task: Task::Mirror(Look::LeftMirror),
            praise: "The road is clear.",
            ..STEP
        },
        Step {
            text: "And the right mirror once more.  Someone may have run up.",
            cues: &[hold(Command::GlanceRight, "Right mirror")],
            task: Task::Mirror(Look::RightMirror),
            praise: "Right, left, right: RTD's operators do this at every stop.",
            ..STEP
        },
        Step {
            text: "Press the brake, and release the parking brake.",
            cues: &[
                hold(Command::Brake, "Brake"),
                tap(Command::ParkingBrake, "Parking brake"),
            ],
            task: Task::Until(|s| unparked(s) && !s.sim.player.lead().interlock),
            praise: "The brake pedal also frees the interlock.",
            hint: "Hold the brake down for a moment, to free the interlock.",
            spot: Some("parking_brake"),
            ..STEP
        },
        Step {
            text: "Pull away to the left, slowly, so that the tail stays off the curb.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                tap(Command::SteerLeft, "Left"),
            ],
            task: Task::Gates(&[gate(132.0, -14.0, 0.0, 4.5)]),
            praise: "That is a complete stop, from start to finish.",
            hint: "Steer only a little to the left at first.",
            ..STEP
        },
    ],
};

fn sign_off(sim: &mut Sim) {
    sim.act(Action::LogOff);
    sim.act(Action::SetSign(Sign::Blank));
    sim.printer.record = Record::default();
}

const LOG_ON: Lesson = Lesson {
    craft: Craft::Bus,
    id: "log-on",
    title: "Get ready for service",
    about: "Log on, set the sign and the farebox, print a transfer, and announce a stop.",
    minutes: 3,
    learned: "The bus knows who you are, and riders know where the bus goes.",
    cap: Some(6.0),
    place: Place::Lot,
    map: false,
    steps: &[
        Step {
            text: "The screen at your right is the operator terminal.  Open it.",
            cues: &[tap(Command::Terminal, "Terminal")],
            task: Task::Until(|s| s.panel == Panel::Terminal),
            praise: "Use the mouse to touch the screen.",
            spot: Some("terminal"),
            start: Some((Pose(30.0, 0.0, 0.0), PARKED)),
            begin: Some(sign_off),
            ..STEP
        },
        Step {
            text: "Type your employee number, 21070, and touch Login.",
            task: Task::Until(|s| s.devices.log_on() > LogOn::Number),
            hint: "Touch the digits on the screen: 2, 1, 0, 7, 0.  The key < erases one.",
            ..STEP
        },
        Step {
            text: "The number is correct.  Touch Yes.",
            task: Task::Until(|s| s.devices.log_on() > LogOn::ConfirmNumber),
            praise: "The terminal knows you.",
            ..STEP
        },
        Step {
            text: "All of the bus's systems are OK.  Touch OK.",
            task: Task::Until(|s| s.devices.log_on() > LogOn::CheckStatus),
            ..STEP
        },
        Step {
            text: "Your block comes up by itself in a few seconds.  Then touch Accept.",
            task: Task::Until(|s| s.devices.log_on() > LogOn::AcceptBlock),
            praise: "A block is one bus's work for the day.",
            hint: "Touch Accept, at the bottom left of the screen.",
            ..STEP
        },
        Step {
            text: "These are the trips of your block, with the next one marked.  Touch OK.",
            task: Task::Until(|s| s.status.operator.is_some()),
            praise: "You are logged on.",
            hint: "Touch OK, at the bottom left of the screen.",
            ..STEP
        },
        Step {
            text: "Tell riders where you go.  Click Next trip, below the screen.",
            task: Task::Until(|s| matches!(s.status.sign, Sign::Trip { .. })),
            praise: "The sign outside shows your route.",
            ..STEP
        },
        Step {
            text: "Click Set farebox, so that people can pay.",
            task: Task::Until(|s| s.status.farebox_on),
            praise: "Riders pay or tap by themselves.  State the fare once, and never argue.",
            ..STEP
        },
        Step {
            text: "A rider who pays cash may ask for a transfer.  Print a 3-hour pass.",
            cues: &[tap(Command::PrintThreeHour, "3-hour pass")],
            task: Task::Until(|s| s.sim.printer.record.printed > 0),
            praise: "The ticket comes out of the printer, and the customer takes it from there.",
            hint: "Or touch 3 3-hr on the Print screen.",
            ..STEP
        },
        Step {
            text: "Nobody paid for this one.  Touch Cancel Ticket(s).",
            task: Task::Until(|s| s.sim.printer.record.voided > 0),
            praise: "A canceled ticket goes into the farebox.  Print only what somebody paid for.",
            hint: "The button is red, at the bottom of the screen.",
            ..STEP
        },
        Step {
            text: "Close the terminal.",
            cues: &[tap(Command::Terminal, "Terminal")],
            task: Task::Until(|s| s.panel == Panel::None),
            praise: "While you drive, the terminal shows the next stops, and early or late.",
            ..STEP
        },
        Step {
            text: "Announce the next stop.",
            cues: &[tap(Command::Announce, "Announce")],
            task: Task::Press(Command::Announce, 1),
            praise: "Riders who cannot see the street count on this.",
            ..STEP
        },
    ],
};

pub(super) fn boarding(s: &Seen<'_>) -> bool {
    s.sim.riders.unsettled(PLAYER) > 0
}

pub(super) fn waits(s: &Seen<'_>) -> bool {
    matches!(s.sim.ops.phase(), Phase::Layover { trip } if
        f64::from(s.sim.ops.trip_plan(trip).start().0) - s.sim.time > 3.0)
}

/// Meters to the next stop.
pub(super) fn next_stop(s: &Seen<'_>) -> Option<f64> {
    let t = s.sim.ops.tracker()?;
    Some(t.trip.stops[t.next_stop()?].dist - s.sim.dist)
}

const TRIP: Lesson = Lesson {
    craft: Craft::Bus,
    id: "trip",
    title: "Your first trip",
    about: "Drive Route 24 to a stop, with riders and light traffic, and with hints.",
    minutes: 10,
    learned: "That is the whole job.  Pick a route from the menu, and enjoy the drive.",
    cap: None,
    place: Place::Street,
    map: false,
    steps: &[
        Step {
            text: "This is the first stop of route 24.  Open the front door for your riders.",
            cues: &[tap(Command::FrontDoor, "Front door")],
            task: Task::Until(|s| door(s) > 0.9),
            praise: "Good morning, everyone.",
            spot: Some("doors"),
            ..STEP
        },
        Step {
            text: "Wait until everyone has paid and sat down, and until your departure time.  The \
                   clock is at the right.",
            cues: &[hold(Command::Hurry, "Make time pass quickly")],
            task: Task::Until(|s| !boarding(s) && !waits(s)),
            praise: "Buses may leave a little late, but never early.",
            ..STEP
        },
        Step {
            text: "Close the door.",
            cues: &[tap(Command::FrontDoor, "Front door")],
            task: Task::Until(|s| door(s) < 0.03),
            spot: Some("doors"),
            ..STEP
        },
        Step {
            text: "Hold the brake, select Drive, and release the parking brake.",
            cues: &[
                hold(Command::Brake, "Brake"),
                tap(Command::GearDrive, "Drive"),
                tap(Command::ParkingBrake, "Parking brake"),
            ],
            task: Task::Until(ready),
            praise: "Ready to roll.",
            ..STEP
        },
        Step {
            text: "Signal left, check the mirrors, and pull away gently.",
            cues: &[
                tap(Command::SignalLeft, "Left signal"),
                hold(Command::GlanceRight, "Right mirror"),
                hold(Command::GlanceLeft, "Left mirror"),
                hold(Command::Accelerate, "Go"),
            ],
            task: Task::Until(|s| s.sim.speed() > 5.0),
            praise: "Off you go.  Stay near the speed limit at the bottom left.",
            ..STEP
        },
        Step {
            text: "Follow the street to the next stop.  A green disc marks where the front belongs.",
            cues: &[
                hold(Command::Accelerate, "Go"),
                tap(Command::SteerLeft, "Left"),
                tap(Command::SteerRight, "Right"),
                tap(Command::SignalRight, "Right signal"),
                hold(Command::Brake, "Brake"),
            ],
            task: Task::Until(|s| stopped(s) && next_stop(s).is_some_and(|d| d.abs() < 8.0)),
            praise: "You made the stop.",
            hint: "Stop for red lights and people.  Brake early for the stop, as in the lot.",
            ..STEP
        },
        Step {
            text: "Set the parking brake, and open the door.",
            cues: &[
                tap(Command::ParkingBrake, "Parking brake"),
                tap(Command::FrontDoor, "Front door"),
            ],
            task: Task::Until(|s| door(s) > 0.9),
            praise: "Kneel, or put out the ramp, when somebody asks.",
            ..STEP
        },
        Step {
            text: "Let everyone off and on.  Then close the door.",
            cues: &[tap(Command::FrontDoor, "Front door")],
            task: Task::Until(|s| !boarding(s) && door(s) < 0.03),
            ..STEP
        },
        Step {
            text: "Press the brake, and release the parking brake.",
            cues: &[
                hold(Command::Brake, "Brake"),
                tap(Command::ParkingBrake, "Parking brake"),
            ],
            task: Task::Until(ready),
            ..STEP
        },
        Step {
            text: "Signal left, check the mirrors, and pull away.",
            cues: &[
                tap(Command::SignalLeft, "Left signal"),
                hold(Command::GlanceRight, "Right mirror"),
                hold(Command::GlanceLeft, "Left mirror"),
                hold(Command::Accelerate, "Go"),
            ],
            task: Task::Until(|s| s.sim.speed() > 5.0),
            praise: "You are an operator now.",
            ..STEP
        },
    ],
};

pub const LESSONS: &[Lesson] = &[
    LOOK,
    GO,
    STEER,
    SIGNAL,
    STOP,
    LOG_ON,
    TRIP,
    light_rail::LOOK,
    light_rail::GO,
    light_rail::BELL,
    light_rail::SPEED,
    light_rail::STREET,
    light_rail::STATION,
    light_rail::TRIP,
    commuter_rail::LOOK,
    commuter_rail::GO,
    commuter_rail::CONTROL,
    commuter_rail::HORN,
    commuter_rail::STATION,
    commuter_rail::TRIP,
];
