//! A first trip, one step at a time.

use rtd_core::vehicle::Gear;
use rtd_ops::output::Phase;

use crate::input::{Bindings, Command};
use crate::sim::{PLAYER, Sim};

pub struct Tutorial {
    step: usize,
    since: f64,
}

struct Step {
    text: &'static str,
    /// Shown after the text.
    keys: &'static [Command],
    done: fn(&Sim, f64) -> bool,
}

fn open(sim: &Sim) -> bool {
    sim.player.lead().doors.iter().any(|&d| d > 0.9)
}

const STEPS: &[Step] = &[
    Step {
        text: "You sit in a 40-foot bus at the first stop of route 24.  Hold the right mouse \
               button to look around, and check the mirrors with these keys.",
        keys: &[
            Command::GlanceLeft,
            Command::GlanceRight,
            Command::GlanceInterior,
        ],
        done: |_, waited| waited > 12.0,
    },
    Step {
        text: "Open the front door for the people at the stop.",
        keys: &[Command::FrontDoor],
        done: |s, _| open(s),
    },
    Step {
        text: "Everyone pays or taps a card at the farebox.  Wait until they settle, and until \
               the clock at the top right reaches the time of departure.",
        keys: &[],
        done: |s, waited| {
            waited > 4.0
                && s.riders.unsettled(PLAYER) == 0
                && !matches!(s.ops.phase(), Phase::Layover { trip } if
                    f64::from(s.ops.trip_plan(trip).start().0) - s.time > 3.0)
        },
    },
    Step {
        text: "Close the door.  The bus stays interlocked until you press the brake: the wheels \
               cannot turn while somebody steps on or off.",
        keys: &[Command::FrontDoor],
        done: |s, _| !open(s) && !s.controls.doors_open.iter().any(|&d| d),
    },
    Step {
        text: "Hold the brake, and select Drive.",
        keys: &[Command::Brake, Command::GearDrive],
        done: |s, _| s.controls.gear == Gear::Drive && !s.player.lead().interlock,
    },
    Step {
        text: "Release the parking brake while your foot stays on the brake.",
        keys: &[Command::ParkingBrake],
        done: |s, _| !s.controls.parking_brake,
    },
    Step {
        text: "Signal left, check the left mirror, and pull away gently.  Riders feel every \
               jolt.",
        keys: &[
            Command::SignalLeft,
            Command::GlanceLeft,
            Command::Accelerate,
        ],
        done: |s, _| s.speed() > 6.0,
    },
    Step {
        text: "Steer along the lane.  The panel at the top names the next stop, and a green disc \
               on the road marks where your front door belongs.  Brake early.  A held key brakes \
               smoothly, and two quick taps brake hard.",
        keys: &[Command::SteerLeft, Command::SteerRight, Command::Brake],
        done: |s, _| {
            let near = s
                .ops
                .tracker()
                .and_then(|t| Some((t.trip.stops[t.next_stop()?].dist - s.dist).abs() < 8.0));
            s.speed().abs() < 0.1 && near == Some(true)
        },
    },
    Step {
        text: "Open the doors.  A rider with a wheelchair or a walker may ask for the kneeler or \
               the ramp.",
        keys: &[Command::FrontDoor, Command::Kneel, Command::Ramp],
        done: |s, _| open(s),
    },
    Step {
        text: "That is the whole job, a hundred times a day.  Your duties, the terminal, and a \
               few words for riders are one key away, and the computer drives when you ask.  \
               Drive on as long as you like, and end the shift from the pause menu.",
        keys: &[
            Command::Duties,
            Command::Terminal,
            Command::Riders,
            Command::Autopilot,
        ],
        done: |_, waited| waited > 25.0,
    },
];

impl Tutorial {
    pub fn new(now: f64) -> Self {
        Self {
            step: 0,
            since: now,
        }
    }

    /// Moves on when the player has done the step.  Returns false at the end.
    pub fn update(&mut self, sim: &Sim) -> bool {
        let Some(s) = STEPS.get(self.step) else {
            return false;
        };
        if (s.done)(sim, sim.time - self.since) {
            self.step += 1;
            self.since = sim.time;
        }
        self.step < STEPS.len()
    }

    pub fn show(&self, ctx: &egui::Context, bindings: &Bindings) {
        let Some(s) = STEPS.get(self.step) else {
            return;
        };
        let keys = s.keys.iter().map(|&c| {
            let key = bindings.hint(c).unwrap_or_else(|| "not set".into());
            (key, c.label())
        });
        let count = (self.step + 1, STEPS.len());
        crate::ui::hud::lesson(ctx, count, s.text, keys.collect());
    }
}
