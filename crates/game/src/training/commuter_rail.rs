//! Lessons for the Silverliner V: first on empty track along the A Line, and
//! then a trip.

use rtd_core::vehicle::Gear;

use super::Seen;
use super::cues::{hold, look, tap};
use super::lessons::{
    Craft, Lesson, PARKED, Place, ROLLING, STEP, Site, Step, Task, boarding, next_stop, parked,
    ready, stopped, unparked, waits,
};
use super::light_rail::{holds, open, over, shut};
use super::lot::Pose;
use crate::input::Command;

/// 79 mph from 7.4 km to 11.5 km beyond the station.
const PLAINS: Site = Site {
    route: "A",
    headsign: "Airport",
    station: "61st",
    until: 11_550.0,
};

/// A limit of 35 mph begins 1846 m before this station.
const GATEWAY: Site = Site {
    route: "A",
    headsign: "Airport",
    station: "40th Ave",
    until: 0.0,
};

/// Havana Street crosses 2178 m beyond the station, in a quiet zone.
const HAVANA: Site = Site {
    route: "A",
    headsign: "Airport",
    station: "Central Park",
    until: 3300.0,
};

const AIRPORT: Site = Site {
    route: "A",
    headsign: "Union Station",
    station: "Denver Airport",
    until: 0.0,
};

fn warned(s: &Seen<'_>) -> bool {
    s.sim.enforcer.warning().is_some()
}

fn free(s: &Seen<'_>) -> bool {
    !warned(s) && !s.sim.enforcer.penalty
}

fn quiet(s: &Seen<'_>) -> Option<&'static str> {
    let horn = s.sim.controls.horn;
    horn.then_some("This is a quiet zone.  The horn stays silent, except in danger.")
}

pub const LOOK: Lesson = Lesson {
    craft: Craft::CommuterRail,
    id: "cr-look",
    title: "Look around the cab",
    about: "Find the handle, the reverser, the horn, and the cab signal.",
    minutes: 2,
    learned: "You know where everything is.  Next, the train moves.",
    cap: None,
    place: Place::Track(&PLAINS),
    map: false,
    steps: &[
        Step {
            text: "Welcome!  This is your train, and the track is empty.  Look to both sides.",
            cues: &[look()],
            praise: "That is how you look around.",
            hint: "Hold the right mouse button while you move the mouse, or use the arrow keys.",
            start: Some((Pose(7550.0, 0.0, 0.0), PARKED)),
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
            text: "Find the cab signal.  This screen shows how fast you may go, so that you need \
                   not search for signals beside the track.",
            cues: &[look()],
            task: Task::See("cab_signal"),
            praise: "The signals ride along with you.",
            hint: "Follow the arrow at the edge of the picture.",
            ..STEP
        },
        Step {
            text: "Find the horn.",
            cues: &[look()],
            task: Task::See("horn"),
            praise: "That is the horn, and it is loud.",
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
    craft: Craft::CommuterRail,
    id: "cr-go",
    title: "Go, coast, and stop",
    about: "Start gently, reach 79 mph, and find out how early you have to brake.",
    minutes: 6,
    learned: "You drove 79 mph, and you stopped where you wanted to.",
    cap: None,
    place: Place::Track(&PLAINS),
    map: false,
    steps: &[
        Step {
            text: "First, make sure that the train stays here.  Pull the handle back to brake.",
            cues: &[hold(Command::Brake, "Toward brake")],
            task: Task::Until(holds),
            praise: "The handle stays where you leave it, unlike a pedal.",
            hint: "Keep the key down for a second.",
            spot: Some("master"),
            start: Some((Pose(7550.0, 0.0, 0.0), PARKED)),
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
            task: Task::Halt(7900.0, 5.0),
            praise: "Right between the posts.",
            hint: "Coast early.  Then brake a little, and wait.",
            ..STEP
        },
        Step {
            text: "Now the fun part.  The limit here is 79 mph.  Push the handle all the way \
                   forward, and speed up to 75.",
            cues: &[hold(Command::Accelerate, "Toward power")],
            task: Task::Until(|s| s.sim.speed() > 33.5),
            praise: "Nearly as fast as RTD's trains go.",
            hint: "Keep the handle all the way forward.  This takes a minute or so.",
            start: Some((Pose(7900.0, 0.0, 0.0), ROLLING)),
            slip: Some(over),
            ..STEP
        },
        Step {
            text: "Coast, and stop between the green posts.  From this speed, begin to brake half a \
                   mile before them.",
            cues: &[
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(11_350.0, 5.0),
            praise: "Half a mile, and right on the mark.",
            hint: "The panel shows how far the posts are.  Pull the handle to brake at 0.5 miles, \
                   and ease off when the train slows too early.",
            slip: Some(over),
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

pub const CONTROL: Lesson = Lesson {
    craft: Craft::CommuterRail,
    id: "cr-control",
    title: "Train control",
    about: "Meet the system which watches your speed, and stops the train if you do not.",
    minutes: 5,
    learned: "You have 8 seconds after a warning, and you know how to go on after a stop.",
    cap: None,
    place: Place::Track(&GATEWAY),
    map: false,
    steps: &[
        Step {
            text: "Train control watches your speed.  A 35 mph curve is ahead.  Speed up toward the \
                   curve, and wait for the warning.",
            cues: &[hold(Command::Accelerate, "Toward power")],
            task: Task::Until(warned),
            praise: "That is the warning.",
            hint: "Keep the handle all the way forward.",
            start: Some((Pose(-2900.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Brake!  You have 8 seconds, and the warning ends once the train is slow enough.",
            cues: &[hold(Command::Brake, "Toward brake")],
            task: Task::Until(free),
            praise: "Train control is satisfied again.",
            hint: "If train control stopped the train, hold the handle in brake until the train \
                   may go on.",
            spot: Some("cab_signal"),
            ..STEP
        },
        Step {
            text: "Now see what happens without an answer.  Speed up again, and ignore the warning.",
            cues: &[hold(Command::Accelerate, "Toward power")],
            task: Task::Until(|s| s.sim.enforcer.penalty),
            praise: "Eight seconds are over, and train control brakes.",
            hint: "Keep the handle all the way forward.",
            start: Some((Pose(-2900.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "Your handle does not help now.  Wait until the train stands.",
            task: Task::Until(stopped),
            praise: "A stop like this makes everybody late.",
            ..STEP
        },
        Step {
            text: "To go on, pull the handle to brake.  That tells train control that you are there.",
            cues: &[hold(Command::Brake, "Toward brake")],
            task: Task::Until(free),
            praise: "The train is yours again.",
            hint: "The handle has to pass the middle.  Keep the key down.",
            spot: Some("master"),
            ..STEP
        },
    ],
};

pub const HORN: Lesson = Lesson {
    craft: Craft::CommuterRail,
    id: "cr-horn",
    title: "Horn and crossings",
    about: "Learn the horn signal for crossings, and when to stay silent.",
    minutes: 5,
    learned: "Long, long, short, long, and silence in a quiet zone.",
    cap: None,
    place: Place::Track(&HAVANA),
    map: false,
    steps: &[
        Step {
            text: "The horn tells people at a crossing that a train comes: long, long, short, \
                   long.  Try the signal while the train stands.",
            cues: &[hold(Command::Horn, "Horn")],
            task: Task::Blasts(&[true, true, false, true]),
            praise: "Everybody knows that sound.",
            hint: "Hold the horn a second for a long blast, and tap for the short one.",
            spot: Some("horn"),
            start: Some((Pose(1000.0, 0.0, 0.0), ROLLING)),
            ..STEP
        },
        Step {
            text: "On the road, begin 15 to 20 seconds before the crossing, and let the last blast \
                   sound until you are in the crossing.  Once more.",
            cues: &[hold(Command::Horn, "Horn")],
            task: Task::Blasts(&[true, true, false, true]),
            praise: "That is the signal.",
            hint: "Hold the horn a second for a long blast, and tap for the short one.",
            ..STEP
        },
        Step {
            text: "People live near Havana Street, so the crossing is in a quiet zone.  Drive \
                   across without the horn.  Use the horn there only in danger.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
            ],
            task: Task::Pass(2230.0),
            praise: "The neighbors thank you.",
            hint: "Push the handle to power, and coast at about 50 mph.",
            slip: Some(quiet),
            ..STEP
        },
        Step {
            text: "Stop the front of the train between the green posts.",
            cues: &[
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(3150.0, 5.0),
            praise: "Well done.",
            hint: "Begin to brake half a mile before the posts at 79 mph, and a quarter mile \
                   before them at 50.",
            ..STEP
        },
    ],
};

pub const STATION: Lesson = Lesson {
    craft: Craft::CommuterRail,
    id: "cr-station",
    title: "Serve a station",
    about: "Stop at the platform, open the right doors, and leave on time.",
    minutes: 4,
    learned: "You can serve a station from your seat.",
    cap: None,
    place: Place::Track(&PLAINS),
    map: false,
    steps: &[
        Step {
            text: "61st & Peña Station is ahead.  Stop with the front of the train between the \
                   green posts, at the far end of the platform.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Halt(0.0, 3.0),
            praise: "All doors are at the platform.",
            hint: "Coast early, and brake a little.  Then creep up to the posts.",
            start: Some((Pose(-700.0, 0.0, 0.0), ROLLING)),
            slip: Some(over),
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
            text: "The platform is on the right, so open the right doors.",
            cues: &[tap(Command::FrontDoor, "Right doors")],
            task: Task::Until(|s| open(s, true)),
            praise: "The floor is level with the platform, so wheelchairs roll right in.",
            spot: Some("console.open_right"),
            ..STEP
        },
        Step {
            text: "You stay in the cab here.  Give everyone at least 35 seconds to get off and on.",
            cues: &[hold(Command::Hurry, "Make time pass quickly")],
            task: Task::Wait(35.0),
            praise: "Everyone is aboard.",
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
    craft: Craft::CommuterRail,
    id: "cr-trip",
    title: "Your first trip",
    about: "Drive the A Line from the airport to the next station, with customers and with hints.",
    minutes: 12,
    learned: "That is the whole job.  Pick a line from the menu, and enjoy the ride.",
    cap: None,
    place: Place::Line(&AIRPORT),
    map: false,
    steps: &[
        Step {
            text: "This is Denver Airport.  At the end of the line, the game moves you to the cab \
                   at the other end.  The platform is on the left, so open the left doors.",
            cues: &[tap(Command::RearDoor, "Left doors")],
            task: Task::Until(|s| open(s, false)),
            praise: "Welcome to Denver, everyone.",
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
            text: "When the cab signal is not red, pull out gently.",
            cues: &[hold(Command::Accelerate, "Toward power")],
            task: Task::Until(|s| s.sim.speed() > 4.0),
            praise: "Off you go.  Stay near the speed limit at the bottom left.",
            hint: "Wait at a red signal: another train is on the single track.",
            ..STEP
        },
        Step {
            text: "Drive to 61st & Peña.  When train control warns you, brake.  A green disc marks \
                   where the front belongs.",
            cues: &[
                hold(Command::Accelerate, "Toward power"),
                hold(Command::Coast, "Coast"),
                hold(Command::Brake, "Toward brake"),
            ],
            task: Task::Until(|s| stopped(s) && next_stop(s).is_some_and(|d| d.abs() < 4.0)),
            praise: "You made the stop.",
            hint: "Begin to brake half a mile before the station.",
            slip: Some(over),
            ..STEP
        },
        Step {
            text: "Set the parking brake, and open the right doors.",
            cues: &[
                tap(Command::ParkingBrake, "Parking brake"),
                tap(Command::FrontDoor, "Right doors"),
            ],
            task: Task::Until(|s| open(s, true)),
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
            text: "Release the parking brake, and pull out.",
            cues: &[
                tap(Command::ParkingBrake, "Parking brake"),
                hold(Command::Accelerate, "Toward power"),
            ],
            task: Task::Until(|s| s.sim.speed() > 4.0),
            praise: "You are a train engineer now.",
            ..STEP
        },
    ],
};
