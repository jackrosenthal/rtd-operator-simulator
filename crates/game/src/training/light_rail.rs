//! Lessons for the SD-160: first on empty track along the W Line and on Welton
//! Street, and then a trip.

use rtd_core::vehicle::Gear;
use rtd_ops::input::RailAspect;

use super::Seen;
use super::cues::{hold, look, tap};
use super::lessons::{
    Craft, Lesson, PARKED, Place, ROLLING, STEP, Site, Step, Task, boarding, next_stop, parked,
    ready, stopped, unparked, waits,
};
use super::lot::Pose;
use crate::input::Command;

/// Single track west of Red Rocks, among grass: 45 mph, 30 mph from 881 m, and
/// 45 mph again from 1493 m.
const FOOTHILLS: Site = Site {
    route: "W",
    headsign: "Jeffco",
    station: "Red Rocks",
    until: 2090.0,
};

/// Two side platforms, and the gates of Quail Street 297 m beyond.
const OAK: Site = Site {
    route: "W",
    headsign: "Jeffco",
    station: "Oak",
    until: 700.0,
};

const WELTON: Site = Site {
    route: "L",
    headsign: "30th",
    station: "20th",
    until: 850.0,
};

const JEFFCO: Site = Site {
    route: "W",
    headsign: "Union Station",
    station: "Jeffco",
    until: 0.0,
};

/// 30 mph.
const EASY: Option<f64> = Some(13.5);

/// Whether every door of the first car on one side is open.
pub fn open(s: &Seen<'_>, right: bool) -> bool {
    let doors = s.sim.spec.doors.iter().zip(&s.sim.player.lead().doors);
    doors
        .filter(|(d, _)| d.right_side == right)
        .all(|(_, &open)| open > 0.9)
}

pub fn shut(s: &Seen<'_>) -> bool {
    s.sim.player.lead().doors.iter().all(|&d| d < 0.03)
}

/// Whether the handle holds the train.
pub fn holds(s: &Seen<'_>) -> bool {
    s.sim.controls.master < -0.3
}

pub fn over(s: &Seen<'_>) -> Option<&'static str> {
    let limit = f64::from(s.sim.leg.line.limit(s.sim.dist)?);
    (s.sim.speed() > limit + 1.3).then_some("You are over the limit.  Brake a little.")
}

/// A crossing which the train enters before the gates are down.
fn gates(s: &Seen<'_>) -> Option<&'static str> {
    let c = s.sim.around.crossing?;
    let early = c.distance < 10.0 && !c.warning_active && s.sim.speed() > 1.0;
    early.then_some("The gates are still up.  Stop, and wait until they are down.")
}

/// A signal which the train passes against the rule, or a high speed.
fn bars(s: &Seen<'_>) -> Option<&'static str> {
    let signal = s.sim.around.rail.as_ref().and_then(|r| r.signal);
    let ran = signal.is_some_and(|x| x.aspect == RailAspect::Stop && x.distance < 2.0);
    if ran && s.sim.speed() > 0.5 {
        return Some("That signal says stop.  Wait in front until the bar stands up.");
    }
    over(s)
}

pub const LOOK: Lesson = Lesson {
    craft: Craft::LightRail,
    id: "lr-look",
    title: "Look around the cab",
    about: "Find the handle, the reverser, the bell, and the door buttons.",
    minutes: 2,
    learned: "You know where everything is.  Next, the train moves.",
    cap: None,
    place: Place::Track(&FOOTHILLS),
    map: false,
    steps: &[
        Step {
            text: "Welcome!  This is your train, and the track is empty.  Look to both sides.",
            cues: &[look()],
            praise: "That is how you look around.",
            hint: "Hold the right mouse button while you move the mouse, or use the arrow keys.",
            start: Some((Pose(60.0, 0.0, 0.0), PARKED)),
            ..STEP
        },
        Step {
            text: "A train has no steering wheel and no pedals.  One handle does both jobs: power \
                   and brake.  Find the handle.",
            cues: &[look()],
            task: Task::See("master"),
            praise: "That is the handle.",
            hint: "Follow the arrow at the edge of the picture.",
            ..STEP
        },
        Step {
            text: "Find the reverser.  It chooses between forward and reverse.",
            cues: &[look()],
            task: Task::See("reverser"),
            praise: "That is the reverser.",
            hint: "Follow the arrow at the edge of the picture.",
            ..STEP
        },
        Step {
            text: "Find the bell.  You will ring it often.",
            cues: &[look()],
            task: Task::See("console.bell"),
            praise: "That is the bell.",
            hint: "Follow the arrow at the edge of the picture.",
            ..STEP
        },
        Step {
            text: "Find the button which opens the doors on the right side.  The left side has \
                   another button.",
            cues: &[look()],
            task: Task::See("console.open_right"),
            praise: "Two buttons, because platforms are on either side.",
            hint: "Follow the arrow at the edge of the picture.",
            ..STEP
        },
        Step {
            text: "Last, find the emergency brake.  It stops the train as hard as possible.",
            cues: &[look()],
            task: Task::See("emergency_stop"),
            praise: "Good to know, and rarely needed.",
            hint: "Follow the arrow at the edge of the picture.",
            ..STEP
        },
    ],
};

pub const GO: Lesson = Lesson {
    craft: Craft::LightRail,
    id: "lr-go",
    title: "Go, coast, and stop",
    about: "Move the handle, let the train roll, and stop between two posts.",
    minutes: 4,
    learned: "You can start a train, and stop one gently.",
    cap: EASY,
    place: Place::Track(&FOOTHILLS),
    map: false,
    steps: &[
        Step {
            text: "First, make sure that the train stays here.  Pull the handle back to brake.",
            cues: &[hold(Command::Brake, "Toward brake")],
            task: Task::Until(holds),
            praise: "The handle stays where you leave it, unlike a pedal.",
            hint: "Keep the key down for a second.",
            spot: Some("master"),
            start: Some((Pose(60.0, 0.0, 0.0), PARKED)),
            ..STEP
        },
        Step {
            text: "Set the reverser to forward.",
            cues: &[tap(Command::GearDrive, "Forward")],
            task: Task::Until(|s| s.sim.controls.gear == Gear::Drive),
            praise: "The train is set to go forward.",
            spot: Some("reverser"),
            ..STEP
        },
        Step {
            text: "Release the parking brake.",
            cues: &[tap(Command::ParkingBrake, "Parking brake")],
            task: Task::Until(unparked),
            praise: "Only the handle holds the train now.",
            ..STEP
        },
        Step {
            text: "Push the handle forward to power, and keep the key down until the train moves.",
            cues: &[hold(Command::Accelerate, "Toward power")],
            task: Task::Until(|s| s.sim.speed() > 3.0),
            praise: "You are driving a train!",
            hint: "The handle goes from brake through the middle to power.  Keep the key down.",
            spot: Some("master"),
            ..STEP
        },
        Step {
            text: "Put the handle in the middle.  That is called coasting: no power, and no brake.",
            cues: &[hold(Command::Coast, "Coast")],
            task: Task::Until(|s| s.sim.controls.master.abs() < 0.02),
            praise: "Steel wheels roll easily, so a train hardly slows down by itself.",
            hint: "Keep the key down until the green bar at the bottom left is gone.",
            ..STEP
        },
        Step {
            text: "Drive to the green posts, and stop the front of the train between them.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(400.0, 4.0),
            praise: "Right between the posts.",
            hint: "Coast early.  Then brake a little, and wait: a train needs far more room than a \
                   car.",
            ..STEP
        },
        Step {
            text: "Once more.  Speed up, coast, and ease the handle back as the train slows, so \
                   that nobody feels the stop.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(780.0, 4.0),
            praise: "Smooth.  Everyone stays on their feet.",
            hint: "Coast early.  Then brake a little, and wait.",
            start: Some((Pose(400.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Set the parking brake.",
            cues: &[tap(Command::ParkingBrake, "Parking brake")],
            task: Task::Until(parked),
            praise: "The train is parked.",
            ..STEP
        },
    ],
};

pub const BELL: Lesson = Lesson {
    craft: Craft::LightRail,
    id: "lr-bell",
    title: "Bell, horn, and crossings",
    about: "Say hello, warn people, and cross a street behind closed gates.",
    minutes: 3,
    learned: "People can hear you, and you know when a crossing is safe.",
    cap: EASY,
    place: Place::Track(&OAK),
    map: false,
    steps: &[
        Step {
            text: "Two rings of the bell mean “I am about to move”.  Ring twice.",
            cues: &[tap(Command::Bell, "Bell, two times")],
            task: Task::Press(Command::Bell, 2),
            praise: "Do this every time before the train moves.",
            spot: Some("console.bell"),
            start: Some((Pose(60.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Many quick rings warn people near the track, or on a platform.  Ring five times.",
            cues: &[tap(Command::Bell, "Bell, five times")],
            task: Task::Press(Command::Bell, 5),
            praise: "Now everybody looks up.",
            ..STEP
        },
        Step {
            text: "The horn is the stronger warning, for real danger.  Sound two long blasts.",
            cues: &[hold(Command::Horn, "Horn, two times")],
            task: Task::Blasts(&[true, true]),
            praise: "Use the bell whenever the bell is enough.",
            hint: "Hold the horn for a second, let go, and hold again.",
            ..STEP
        },
        Step {
            text: "Quail Street crosses the track ahead.  The gates come down by themselves.  Look \
                   that they are down before you enter, and drive across.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Pass(330.0),
            praise: "The cars waited, and you had a clear way.",
            hint: "Push the handle to power, and coast at about 25 mph.",
            slip: Some(gates),
            ..STEP
        },
        Step {
            text: "Stop the front of the train between the green posts.",
            cues: &[
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(560.0, 4.0),
            praise: "Well done.",
            hint: "Coast early.  Then brake a little, and wait.",
            ..STEP
        },
        Step {
            text: "Set the parking brake.",
            cues: &[tap(Command::ParkingBrake, "Parking brake")],
            task: Task::Until(parked),
            praise: "The train is parked.",
            ..STEP
        },
    ],
};

pub const SPEED: Lesson = Lesson {
    craft: Craft::LightRail,
    id: "lr-speed",
    title: "Speed limits and signals",
    about: "Slow down before a lower limit, and speed up at the right moment.",
    minutes: 4,
    learned: "Slow before the sign, and speed up at the sign: that is the whole rule.",
    cap: None,
    place: Place::Track(&FOOTHILLS),
    map: false,
    steps: &[
        Step {
            text: "Signals beside the track say whether the way is free.  Green: go.  Yellow: slow \
                   down, and be ready to stop at the next signal.  Red: stop.  Now go.",
            cues: &[hold(Command::Accelerate, "Toward power")],
            task: Task::Until(|s| s.sim.speed() > 5.0),
            praise: "Look for the next signal as you drive.",
            hint: "Push the handle to power, and keep the key down.",
            start: Some((Pose(60.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "The limit is at the bottom left, beside your speed.  Go up to 40 mph.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
            ],
            task: Task::Until(|s| s.sim.speed() > 17.4),
            praise: "Coast here.  The train holds the speed almost by itself.",
            hint: "Keep the handle at power until the speed shows 40.",
            slip: Some(over),
            ..STEP
        },
        Step {
            text: "A curve with a limit of 30 mph comes up.  Slow down to 30 before the front of \
                   the train gets there.",
            cues: &[
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Pass(885.0),
            praise: "Now you are in the 30 mph zone.",
            hint: "Brake a little now, and coast once the speed shows 30.",
            slip: Some(over),
            ..STEP
        },
        Step {
            text: "Stay at 30.  You may speed up only once your cab reaches the next limit, which \
                   is 45.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Pass(1500.0),
            praise: "Here is the higher limit.",
            hint: "Coast, and use a little power or brake to stay near 30.",
            slip: Some(over),
            ..STEP
        },
        Step {
            text: "Drive on to the green posts, and stop between them.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(1950.0, 4.0),
            praise: "You read the line like an operator.",
            hint: "Coast early.  From 40 mph, a train needs about two blocks to stop.",
            slip: Some(over),
            ..STEP
        },
    ],
};

pub const STREET: Lesson = Lesson {
    craft: Craft::LightRail,
    id: "lr-street",
    title: "Drive in the street",
    about: "Follow the bar signals on Welton Street, in the middle of the city.",
    minutes: 4,
    learned: "Bars for trains, and lights for cars.  You can drive downtown.",
    cap: Some(8.9),
    place: Place::Track(&WELTON),
    map: false,
    steps: &[
        Step {
            text: "This is Welton Street.  Trains, cars, and people share the street here, without \
                   gates, so trains go slowly.  Ring the bell twice before you go.",
            cues: &[tap(Command::Bell, "Bell, two times")],
            task: Task::Press(Command::Bell, 2),
            praise: "People know that the train will move.",
            start: Some((Pose(0.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Trains have signals with white bars.  A standing bar means go.  A triangle \
                   means be ready to stop.  A lying bar means stop.  Drive to the green posts.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(300.0, 4.0),
            praise: "You followed the bars.",
            hint: "Wait in front of a lying bar.  The signal knows that you are there, and the bar \
                   will stand up.",
            slip: Some(bars),
            ..STEP
        },
        Step {
            text: "A few more blocks.  Look for people at every corner, and ring for anyone near \
                   the track.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                tap(Command::Bell, "Bell"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(640.0, 4.0),
            praise: "Calm and careful, all the way.",
            hint: "Wait in front of a lying bar.  The signal knows that you are there, and the bar \
                   will stand up.",
            slip: Some(bars),
            ..STEP
        },
        Step {
            text: "Set the parking brake.",
            cues: &[tap(Command::ParkingBrake, "Parking brake")],
            task: Task::Until(parked),
            praise: "The train is parked.",
            ..STEP
        },
    ],
};

pub const STATION: Lesson = Lesson {
    craft: Craft::LightRail,
    id: "lr-station",
    title: "Serve a station",
    about: "Stop at the high block, open the right doors, and help a customer aboard.",
    minutes: 5,
    learned: "You can serve a station, and everyone can board.",
    cap: EASY,
    place: Place::Track(&OAK),
    map: false,
    steps: &[
        Step {
            text: "Oak Station is ahead.  The green posts stand at the high block, the raised end \
                   of the platform.  Stop with the front of the train between them.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(0.0, 1.0),
            praise: "Your front door is right at the high block.",
            hint: "Stop a little short, and then creep up with a touch of power.",
            missed: "You went past the high block.  That is fine: start again, and brake earlier.",
            start: Some((Pose(-200.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Set the parking brake.",
            cues: &[tap(Command::ParkingBrake, "Parking brake")],
            task: Task::Until(parked),
            praise: "The train stays here until you say so.",
            ..STEP
        },
        Step {
            text: "The platform is on the right, so open the right doors.  The left doors have \
                   another key, for platforms on the left.",
            cues: &[tap(Command::FrontDoor, "Right doors")],
            task: Task::Until(|s| open(s, true)),
            praise: "Always look first where the platform is.",
            spot: Some("console.open_right"),
            ..STEP
        },
        Step {
            text: "Someone with a wheelchair waits on the high block, and needs your help.  Leave \
                   your seat.",
            cues: &[tap(Command::Walk, "Leave the seat")],
            task: Task::Until(|s| s.sim.foot.is_some()),
            praise: "You are at the front door.",
            hint: "The parking brake must be on, and the right doors open.",
            begin: Some(|sim| sim.plate_lesson = true),
            ..STEP
        },
        Step {
            text: "Fold out the bridge plate.  It covers the steps and the gap.",
            cues: &[tap(Command::FrontDoor, "Fold out the plate")],
            task: Task::Until(|s| s.sim.player.lead().ramp > 0.95),
            praise: "The way is level now.",
            hint: "The plate takes a few seconds.",
            ..STEP
        },
        Step {
            text: "The customer is aboard.  Fold the plate away.",
            cues: &[tap(Command::FrontDoor, "Fold the plate away")],
            task: Task::Until(|s| !s.sim.controls.ramp && s.sim.player.lead().ramp < 0.03),
            praise: "The plate is stowed.",
            hint: "The plate takes a few seconds.",
            begin: Some(|sim| sim.plate_lesson = false),
            ..STEP
        },
        Step {
            text: "Go back to your seat.",
            cues: &[tap(Command::Walk, "Sit down")],
            task: Task::Until(|s| s.sim.foot.is_none()),
            praise: "Back in the cab.",
            ..STEP
        },
        Step {
            text: "It is time to go.  Close the doors.",
            cues: &[tap(Command::FrontDoor, "Close the doors")],
            task: Task::Until(shut),
            praise: "Either door key closes the doors on both sides.",
            hint: "The doors take a few seconds.",
            spot: Some("console.close"),
            ..STEP
        },
        Step {
            text: "Ring the bell twice.",
            cues: &[tap(Command::Bell, "Bell, two times")],
            task: Task::Press(Command::Bell, 2),
            praise: "People step back from the train.",
            ..STEP
        },
        Step {
            text: "Release the parking brake, and pull out of the station.",
            cues: &[
                tap(Command::ParkingBrake, "Parking brake"),
                hold(Command::Accelerate, "Toward power"),
            ],
            task: Task::Until(|s| s.sim.speed() > 4.0),
            praise: "That is a complete station stop, from start to finish.",
            ..STEP
        },
    ],
};

pub const TRIP: Lesson = Lesson {
    craft: Craft::LightRail,
    id: "lr-trip",
    title: "Your first trip",
    about: "Drive the W Line from Golden to the next station, with customers and with hints.",
    minutes: 10,
    learned: "That is the whole job.  Pick a line from the menu, and enjoy the ride.",
    cap: None,
    place: Place::Line(&JEFFCO),
    map: false,
    steps: &[
        Step {
            text: "This is the end of the W Line, in Golden.  The platform is on the left, so open \
                   the left doors.",
            cues: &[tap(Command::RearDoor, "Left doors")],
            task: Task::Until(|s| open(s, false)),
            praise: "Good morning, everyone.",
            ..STEP
        },
        Step {
            text: "Wait until everyone is aboard, and until your departure time.  The clock is at \
                   the right.",
            cues: &[hold(Command::Hurry, "Make time pass quickly")],
            task: Task::Until(|s| !boarding(s) && !waits(s)),
            praise: "Trains may leave a little late, but never early.",
            ..STEP
        },
        Step {
            text: "Close the doors.",
            cues: &[tap(Command::FrontDoor, "Close the doors")],
            task: Task::Until(shut),
            ..STEP
        },
        Step {
            text: "Pull the handle to brake, set the reverser to forward, and release the parking \
                   brake.",
            cues: &[
                hold(Command::Brake, "Toward brake"),
                tap(Command::GearDrive, "Forward"),
                tap(Command::ParkingBrake, "Parking brake"),
            ],
            task: Task::Until(ready),
            praise: "Ready to roll.",
            ..STEP
        },
        Step {
            text: "Ring the bell twice.  When the signal is not red, pull out gently.",
            cues: &[
                tap(Command::Bell, "Bell, two times"),
                hold(Command::Accelerate, "Toward power"),
            ],
            task: Task::Until(|s| s.sim.speed() > 4.0),
            praise: "Off you go.  Stay near the speed limit at the bottom left.",
            hint: "Wait at a red signal: another train is on the single track.",
            ..STEP
        },
        Step {
            text: "Drive to Red Rocks.  A green disc marks where the front belongs.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Until(|s| stopped(s) && next_stop(s).is_some_and(|d| d.abs() < 3.0)),
            praise: "You made the stop.",
            hint: "Slow down before each lower limit, and coast early for the station.",
            slip: Some(over),
            ..STEP
        },
        Step {
            text: "The platform is on the left again.  Set the parking brake, and open the left \
                   doors.",
            cues: &[
                tap(Command::ParkingBrake, "Parking brake"),
                tap(Command::RearDoor, "Left doors"),
            ],
            task: Task::Until(|s| open(s, false)),
            praise: "The doors opened where the people are.",
            ..STEP
        },
        Step {
            text: "Let everyone off and on, and wait for your time.  Then close the doors.",
            cues: &[tap(Command::FrontDoor, "Close the doors")],
            task: Task::Until(|s| !boarding(s) && shut(s)),
            ..STEP
        },
        Step {
            text: "Release the parking brake, ring twice, and pull out.",
            cues: &[
                tap(Command::ParkingBrake, "Parking brake"),
                tap(Command::Bell, "Bell, two times"),
                hold(Command::Accelerate, "Toward power"),
            ],
            task: Task::Until(|s| s.sim.speed() > 4.0),
            praise: "You are a train operator now.",
            ..STEP
        },
    ],
};
