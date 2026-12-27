//! Renders test scenes to WAV files, with the vehicle's state beside each as
//! CSV.  Build the voice pack first to hear speech.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::Parser;
use glam::{DQuat, DVec3};
use rtd_audio::*;
use rtd_core::pack::DataArgs;
use rtd_core::vehicle::{Blinker, Controls, Gear, VehicleSpec, Wipers};
use rtd_physics::{Bus, ConstantTrack, DT, Plane, RoadCondition, Train};

#[derive(Parser)]
struct Args {
    /// Folder for the files.
    out: PathBuf,
    /// All by default.
    scenes: Vec<String>,
    #[command(flatten)]
    data: DataArgs,
}

const RATE: u32 = 48_000;
const FPS: u32 = 60;

/// One moving vehicle or train.
enum Ride {
    Bus(Box<Bus>, Plane),
    Train(Box<Train>, ConstantTrack),
}

impl Ride {
    fn bus(id: &str) -> Self {
        let mut bus = Bus::new(&spec(id));
        let ground = Plane::default();
        bus.place(DVec3::ZERO, 0.0, 0.0, Gear::Neutral, &ground);
        let mut ride = Self::Bus(Box::new(bus), ground);
        let parked = Controls {
            parking_brake: true,
            ..Default::default()
        };
        (0..600).for_each(|_| ride.step(&parked));
        ride
    }

    fn on(mut self, grade: f64, condition: RoadCondition) -> Self {
        if let Self::Bus(_, ground) = &mut self {
            ground.grade = grade;
            ground.condition = condition;
        }
        // Settle on the new grade.
        let rolling = Controls {
            gear: Gear::Drive,
            ..Default::default()
        };
        (0..300).for_each(|_| self.step(&rolling));
        self
    }

    fn train(id: &str, cars: usize, speed: f64, curvature: f64) -> Self {
        let track = ConstantTrack {
            curvature,
            ..Default::default()
        };
        let mut train = Train::new(&spec(id), cars, 0.0);
        train.place(0.0, speed, &track);
        Self::Train(Box::new(train), track)
    }

    fn at(mut self, x: f64, speed: f64) -> Self {
        match &mut self {
            Self::Bus(bus, ground) => {
                let z = bus.state().position.z;
                bus.place(DVec3::new(x, 0.0, z), 0.0, speed, Gear::Drive, ground);
            }
            Self::Train(train, track) => train.place(x, speed, track),
        }
        self
    }

    fn step(&mut self, controls: &Controls) {
        for _ in 0..(1.0 / FPS as f64 / DT).round() as usize {
            match self {
                Self::Bus(bus, ground) => bus.step(controls, ground),
                Self::Train(train, track) => train.step(controls, track),
            }
        }
    }

    fn spec(&self) -> &VehicleSpec {
        match self {
            Self::Bus(b, _) => b.spec(),
            Self::Train(t, _) => t.spec(),
        }
    }

    fn inputs<'a>(&'a self, controls: &'a Controls, details: Details) -> Vec<VehicleInput<'a>> {
        let (states, details) = match self {
            Self::Bus(b, _) => {
                let t = b.telemetry();
                let details = Details {
                    retarder: Some(t.retarder as f32),
                    tire_scrub: Some(t.tire_scrub as f32),
                    abs_active: t.abs_active,
                    compressor: b.air().map(|a| a.compressor_loaded),
                    ..details
                };
                (std::slice::from_ref(b.state()), details)
            }
            Self::Train(t, track) => {
                let details = Details {
                    curvature: Some(track.curvature as f32),
                    track_brakes: t.telemetry().track_brakes,
                    ..details
                };
                (t.states(), details)
            }
        };
        states
            .iter()
            .enumerate()
            .map(|(i, state)| VehicleInput {
                id: VehicleId(1 + i as u64),
                spec: self.spec(),
                state,
                controls: Some(controls),
                details: Details {
                    trailing: i > 0,
                    ..details
                },
            })
            .collect()
    }
}

fn spec(id: &str) -> VehicleSpec {
    rtd_core::assets::load(&format!("vehicles/{id}.toml")).expect("a vehicle id")
}

/// What one frame of a scene sets.
struct Shot {
    controls: Controls,
    details: Details,
    weather: Weather,
    ambience: Ambience,
    ears: Ears,
    cars: Vec<CarInput>,
    fixtures: Vec<Fixture>,
    /// The vehicles sound as traffic, whose controls are unknown.
    traffic: bool,
}

enum Ears {
    /// Seated at the controls of the first car.
    Cab,
    /// Body axes of the first car.
    Cabin(DVec3),
    World(DVec3),
}

type Direct = fn(f32, &mut Shot, &mut AudioEngine);

struct Take {
    name: &'static str,
    seconds: f32,
    rides: fn() -> Vec<Ride>,
    direct: Direct,
}

/// True during the one frame which reaches `at`.
fn cue(t: f32, at: f32) -> bool {
    (at..at + 1.0 / FPS as f32 - 1e-5).contains(&t)
}

/// Sets off, holds a speed, and stops for the doors.
fn drive(c: &mut Controls, t: f32, go: f32, stop: f32) {
    c.parking_brake = t < go - 1.0;
    c.gear = if t < go - 1.5 {
        Gear::Neutral
    } else {
        Gear::Drive
    };
    c.throttle = if (go..stop - 1.0).contains(&t) {
        0.8
    } else {
        0.0
    };
    c.brake = if t < go || t > stop { 0.45 } else { 0.0 };
    c.master = match t {
        _ if t < go || t > stop => -0.7,
        _ if t < stop - 1.0 => 0.9,
        _ => 0.0,
    };
}

/// Rings twice, leaves, and rings on for people near the track.
fn leave_ringing(c: &mut Controls, t: f32) {
    drive(c, t, 3.0, 11.0);
    c.bell = [(1.0, 1.2), (1.6, 1.8), (6.0, 8.5)]
        .iter()
        .any(|b| (b.0..b.1).contains(&t));
}

/// Runs at a steady speed, and blows for a crossing: long, long, short, long.
fn blow_horn(s: &mut Shot, t: f32) {
    s.controls.master = 0.2;
    s.controls.horn = [(1.0, 3.0), (4.0, 6.0), (7.0, 7.6), (8.6, 11.2)]
        .iter()
        .any(|b| (b.0..b.1).contains(&t));
}

const HOME: VehicleId = VehicleId(1);

/// What the outside speaker says when the front door opens.
fn doors_speak(audio: &mut AudioEngine, route: &str, destination: &str) {
    for id in ["bus-door-open", "bus-strollers"] {
        audio.play(Event::Announce {
            vehicle: HOME,
            id,
            variables: &[("route", route), ("destination", destination)],
        });
    }
}

/// Coming to a stop: the bus names the stop, a rider pulls the cord, and the
/// door opens.
fn serve(t: f32, s: &mut Shot, audio: &mut AudioEngine, [stop, route, sign]: [&str; 3]) {
    s.controls.gear = Gear::Drive;
    s.controls.throttle = if t < 5.0 { 0.35 } else { 0.0 };
    s.controls.brake = if t > 11.0 { 0.35 } else { 0.0 };
    s.controls.doors_open = vec![(20.0..32.0).contains(&t), false];
    s.details.passengers = 8;
    s.ears = Ears::Cab;
    if cue(t, 1.0) {
        audio.play(Event::Announce {
            vehicle: HOME,
            id: "bus-stop",
            variables: &[("stop", stop)],
        });
    }
    if cue(t, 7.0) {
        audio.play(Event::Announce {
            vehicle: HOME,
            id: "bus-stop-requested",
            variables: &[],
        });
    }
    if cue(t, 20.0) {
        doors_speak(audio, route, sign);
    }
}

/// From the curb: a bus stands at the stop, and opens the front door.
fn board(t: f32, s: &mut Shot, audio: &mut AudioEngine, route: &str, sign: &str) {
    s.controls.gear = Gear::Drive;
    s.controls.brake = 0.45;
    s.controls.doors_open = vec![(2.0..14.0).contains(&t), false];
    s.ears = Ears::World(DVec3::new(-1.5, -3.6, 1.6));
    if cue(t, 2.0) {
        doors_speak(audio, route, sign);
    }
}

const TAKES: &[Take] = &[
    Take {
        name: "bus-cab",
        seconds: 38.0,
        rides: || vec![Ride::bus("gillig-lf40-6500")],
        direct: |t, s, _| {
            drive(&mut s.controls, t, 5.0, 19.0);
            s.controls.blinker = if (2.0..7.0).contains(&t) {
                Blinker::Left
            } else {
                Blinker::Off
            };
            s.controls.doors_open = vec![(26.0..31.0).contains(&t); 2];
            s.controls.kneel = (27.0..30.0).contains(&t);
            s.controls.horn = (33.0..33.6).contains(&t);
            s.controls.parking_brake |= t > 35.0;
            s.details.passengers = 12;
        },
    },
    Take {
        name: "bus-curb",
        seconds: 34.0,
        rides: || vec![Ride::bus("gillig-lf40-6500")],
        direct: |t, s, audio| {
            drive(&mut s.controls, t, 16.0, 60.0);
            s.controls.doors_open = vec![(3.0..9.0).contains(&t), false];
            s.controls.kneel = (2.0..9.0).contains(&t);
            s.controls.ramp = (5.0..7.0).contains(&t);
            // Another brake application releases the interlock.
            s.controls.brake = if (14.5..15.0).contains(&t) {
                0.0
            } else {
                s.controls.brake
            };
            s.ears = Ears::World(DVec3::new(-1.5, -4.0, 1.6));
            if cue(t, 4.0) {
                doors_speak(audio, "15", "Union Station");
            }
        },
    },
    Take {
        name: "15-inside",
        seconds: 34.0,
        rides: || vec![Ride::bus("newflyer-xd60-9300").at(0.0, 9.0)],
        direct: |t, s, audio| {
            let stop = "Colfax Ave & Quebec St";
            serve(t, s, audio, [stop, "15", "Union Station Downtown"]);
        },
    },
    Take {
        name: "15-outside",
        seconds: 16.0,
        rides: || vec![Ride::bus("newflyer-xd60-9300")],
        direct: |t, s, audio| board(t, s, audio, "15", "Union Station Downtown"),
    },
    Take {
        name: "jump-inside",
        seconds: 34.0,
        rides: || vec![Ride::bus("gillig-lf40-6500").at(0.0, 9.0)],
        direct: |t, s, audio| {
            let stop = "Arapahoe Ave & Folsom St";
            serve(t, s, audio, [stop, "JUMP", "Erie Community Center"]);
        },
    },
    Take {
        name: "jump-outside",
        seconds: 16.0,
        rides: || vec![Ride::bus("gillig-lf40-6500")],
        direct: |t, s, audio| board(t, s, audio, "JUMP", "Erie Community Center"),
    },
    Take {
        name: "bus-pass",
        seconds: 12.0,
        rides: || vec![Ride::bus("gillig-lf40-6500").at(-80.0, 15.0)],
        direct: |_, s, _| {
            s.controls.gear = Gear::Drive;
            s.controls.throttle = 0.5;
            s.ears = Ears::World(DVec3::new(0.0, -5.0, 1.6));
        },
    },
    Take {
        name: "hybrid",
        seconds: 24.0,
        rides: || vec![Ride::bus("newflyer-xd60-9300")],
        direct: |t, s, _| {
            drive(&mut s.controls, t, 3.0, 15.0);
            s.ears = Ears::Cabin(DVec3::new(-12.0, 0.0, 1.9));
        },
    },
    Take {
        name: "electric",
        seconds: 24.0,
        rides: || vec![Ride::bus("byd-k10mr-1650")],
        direct: |t, s, _| {
            drive(&mut s.controls, t, 3.0, 15.0);
            s.ears = Ears::Cabin(DVec3::new(-5.0, 0.0, 1.9));
        },
    },
    Take {
        name: "coach",
        seconds: 24.0,
        rides: || vec![Ride::bus("mci-d4500ct-3600")],
        direct: |t, s, _| {
            drive(&mut s.controls, t, 3.0, 16.0);
            s.ears = Ears::Cabin(DVec3::new(-9.0, 0.5, 2.6));
        },
    },
    Take {
        name: "light-rail",
        seconds: 32.0,
        rides: || vec![Ride::train("siemens-sd160", 2, 0.0, 1.0 / 60.0)],
        direct: |t, s, audio| {
            drive(&mut s.controls, t, 4.0, 16.0);
            s.controls.emergency_brake = t > 21.0 && t < 25.0;
            s.controls.bell = (2.0..3.2).contains(&t) || (14.0..15.0).contains(&t);
            s.ears = Ears::Cabin(DVec3::new(-9.0, 0.3, 2.4));
            s.details.embedded_track = true;
            s.details.passengers = 30;
            if cue(t, 8.0) {
                let variables = &[
                    ("station", "Alameda Station"),
                    ("next", "I-25 & Broadway Station"),
                ];
                for id in ["lrt-station", "lrt-fare", "lrt-next-stop"] {
                    audio.play(Event::Announce {
                        vehicle: HOME,
                        id,
                        variables,
                    });
                }
            }
        },
    },
    Take {
        name: "light-rail-outside",
        seconds: 24.0,
        rides: || vec![Ride::train("siemens-sd100", 2, 0.0, 0.0)],
        direct: |t, s, _| {
            drive(&mut s.controls, t, 2.0, 60.0);
            s.controls.horn = (6.0..7.0).contains(&t);
            s.ears = Ears::World(DVec3::new(25.0, -4.0, 1.6));
            s.details.joints = 11.9;
            s.details.switches = (t > 8.0) as u32;
        },
    },
    Take {
        name: "light-rail-bell-cab",
        seconds: 14.0,
        rides: || vec![Ride::train("siemens-sd160", 2, 0.0, 0.0)],
        direct: |t, s, _| {
            leave_ringing(&mut s.controls, t);
            s.ears = Ears::Cab;
        },
    },
    Take {
        name: "light-rail-bell-cabin",
        seconds: 14.0,
        rides: || vec![Ride::train("siemens-sd160", 2, 0.0, 0.0)],
        direct: |t, s, _| {
            leave_ringing(&mut s.controls, t);
            s.ears = Ears::Cabin(DVec3::new(-6.0, 0.6, 2.3));
            s.details.passengers = 20;
        },
    },
    Take {
        name: "light-rail-bell-platform",
        seconds: 14.0,
        rides: || vec![Ride::train("siemens-sd160", 2, 0.0, 0.0)],
        direct: |t, s, _| {
            leave_ringing(&mut s.controls, t);
            s.ears = Ears::World(DVec3::new(8.0, -3.6, 1.8));
        },
    },
    Take {
        name: "light-rail-traffic-departs",
        seconds: 20.0,
        rides: || {
            vec![
                Ride::train("siemens-sd160", 1, 0.0, 0.0),
                Ride::train("siemens-sd100", 1, 0.0, 0.0).at(20.0, 0.0),
            ]
        },
        direct: |t, s, _| {
            drive(&mut s.controls, t, 10.0, 18.0);
            s.controls.doors_open = vec![(1.0..5.0).contains(&t); 8];
            s.ears = Ears::World(DVec3::new(8.0, -3.6, 1.8));
            s.traffic = true;
        },
    },
    Take {
        name: "light-rail-bell-taps",
        seconds: 14.0,
        rides: || vec![Ride::train("siemens-sd160", 2, 0.0, 0.0)],
        direct: |t, s, _| {
            // As the operator of car 241 rang on leaving Union Station.
            drive(&mut s.controls, t, 2.5, 13.0);
            s.controls.bell = [
                (0.164, 0.222),
                (0.292, 0.334),
                (0.376, 0.426),
                (0.488, 0.524),
                (0.588, 0.614),
                (1.465, 2.003),
                (9.13, 9.85),
            ]
            .iter()
            .any(|b| (b.0..b.1).contains(&t));
            s.ears = Ears::World(DVec3::new(8.0, -3.6, 1.8));
        },
    },
    Take {
        name: "light-rail-bell-held",
        seconds: 13.0,
        rides: || vec![Ride::train("siemens-sd100", 2, 0.0, 0.0)],
        direct: |t, s, _| {
            drive(&mut s.controls, t, 2.0, 12.0);
            s.controls.bell = (0.43..9.41).contains(&t);
            s.ears = Ears::World(DVec3::new(8.0, -3.6, 1.8));
        },
    },
    Take {
        name: "light-rail-horn-cab",
        seconds: 14.0,
        rides: || vec![Ride::train("siemens-sd160", 2, 11.0, 0.0)],
        direct: |t, s, _| {
            blow_horn(s, t);
            s.ears = Ears::Cab;
        },
    },
    Take {
        name: "light-rail-horn-cabin",
        seconds: 14.0,
        rides: || vec![Ride::train("siemens-sd160", 2, 11.0, 0.0)],
        direct: |t, s, _| {
            blow_horn(s, t);
            s.ears = Ears::Cabin(DVec3::new(-9.0, 0.6, 2.3));
        },
    },
    Take {
        name: "light-rail-horn-outside",
        seconds: 16.0,
        rides: || vec![Ride::train("siemens-sd160", 2, 11.0, 0.0)],
        direct: |t, s, _| {
            blow_horn(s, t);
            s.ears = Ears::World(DVec3::new(130.0, -12.0, 1.6));
        },
    },
    Take {
        name: "commuter-horn-cab",
        seconds: 14.0,
        rides: || vec![Ride::train("rotem-silverliner-v", 2, 22.0, 0.0)],
        direct: |t, s, _| {
            blow_horn(s, t);
            s.ears = Ears::Cab;
        },
    },
    Take {
        name: "commuter-horn-cabin",
        seconds: 14.0,
        rides: || vec![Ride::train("rotem-silverliner-v", 2, 22.0, 0.0)],
        direct: |t, s, _| {
            blow_horn(s, t);
            s.ears = Ears::Cabin(DVec3::new(-9.0, 0.6, 2.3));
        },
    },
    Take {
        name: "commuter-horn-outside",
        seconds: 16.0,
        rides: || vec![Ride::train("rotem-silverliner-v", 2, 22.0, 0.0)],
        direct: |t, s, _| {
            blow_horn(s, t);
            s.ears = Ears::World(DVec3::new(260.0, -12.0, 1.6));
        },
    },
    Take {
        name: "crossing",
        seconds: 30.0,
        rides: || vec![Ride::train("rotem-silverliner-v", 2, 24.0, 0.0)],
        direct: |t, s, _| {
            s.controls.master = 0.2;
            s.controls.bell = true;
            s.details.crossing_signal = t < 16.0;
            s.ears = Ears::World(DVec3::new(400.0, -9.0, 1.6));
            s.ambience = Ambience {
                traffic: 0.2,
                urban: 0.2,
                ..s.ambience
            };
            s.fixtures.push(Fixture {
                id: 1,
                position: DVec3::new(405.0, -6.0, 2.0),
                kind: FixtureKind::CrossingBell { ringing: t < 24.0 },
            });
        },
    },
    Take {
        name: "storm",
        seconds: 30.0,
        rides: || vec![Ride::bus("gillig-lf40-6500")],
        direct: |t, s, audio| {
            drive(&mut s.controls, t, 4.0, 22.0);
            s.controls.wipers = if t < 12.0 { Wipers::Low } else { Wipers::High };
            s.weather = Weather {
                rain: (t / 12.0).min(1.0),
                wetness: 0.8,
                wind: 9.0,
                ..s.weather
            };
            if cue(t, 1.0) {
                audio.play(Event::Thunder { distance: 700.0 });
                audio.play(Event::Thunder { distance: 3500.0 });
            }
        },
    },
    Take {
        name: "dawn",
        seconds: 45.0,
        rides: Vec::new,
        direct: |_, s, _| {
            s.ears = Ears::World(DVec3::new(0.0, 0.0, 1.6));
            s.ambience = Ambience {
                hour: 6.0,
                day_of_year: 130,
                traffic: 0.15,
                urban: 0.2,
                greenery: 1.0,
                enclosure: Enclosure::Open,
            };
        },
    },
    Take {
        name: "summer-night",
        seconds: 12.0,
        rides: Vec::new,
        direct: |_, s, _| {
            s.ears = Ears::World(DVec3::new(0.0, 0.0, 1.6));
            s.ambience = Ambience {
                hour: 22.0,
                day_of_year: 215,
                greenery: 0.8,
                ..s.ambience
            };
            s.weather.celsius = 22.0;
        },
    },
    Take {
        name: "concourse",
        seconds: 20.0,
        rides: || vec![Ride::bus("gillig-lf40-6500")],
        direct: |t, s, _| {
            drive(&mut s.controls, t, 5.0, 11.0);
            s.controls.horn = (3.0..3.4).contains(&t);
            s.ears = Ears::World(DVec3::new(10.0, -6.0, 1.6));
            s.ambience.enclosure = Enclosure::Concourse;
            for (id, x, kind) in [
                (1, 4.0, FixtureKind::Crowd { people: 25 }),
                (2, 25.0, FixtureKind::Machinery { level: 0.7 }),
            ] {
                s.fixtures.push(Fixture {
                    id,
                    position: DVec3::new(x, -9.0, 1.0),
                    kind,
                });
            }
        },
    },
    Take {
        name: "speech",
        seconds: 62.0,
        rides: || vec![Ride::bus("gillig-lf40-6500")],
        direct: |t, s, audio| {
            s.controls.parking_brake = true;
            s.details.passengers = 6;
            if cue(t, 1.0) {
                audio.play(Event::Announce {
                    vehicle: HOME,
                    id: "bus-stop",
                    variables: &[("stop", "Kalamath St & W Colfax Ave")],
                });
            }
            if cue(t, 12.0) {
                audio.play(Event::Announce {
                    vehicle: HOME,
                    id: "bus-stop-requested",
                    variables: &[],
                });
            }
            if cue(t, 16.0) {
                let variables = &[("vehicle", "6507")];
                let text = "Bus {vehicle}.  You're running hot.  Hold at the next timepoint.";
                let from = rtd_audio::Radio::Dispatch;
                audio.play(Event::Tone {
                    spot: Spot::Aboard(HOME, DVec3::new(-0.7, 0.4, 1.4)),
                    tone: Tone::SingleCall,
                });
                audio.play(Event::Radio {
                    from,
                    text,
                    variables,
                });
            }
            if cue(t, 28.0) {
                let text = "We need to go around a blockage ahead.  Please hold on.";
                audio.play(Event::Operator {
                    vehicle: HOME,
                    text,
                    variables: &[],
                    outside: false,
                });
            }
            for (i, text) in [
                "Good morning.",
                "Does this go to Union Station?",
                "Thank you, driver.",
                "Back door, please.",
                "The Tattered Cover used to be right there.",
            ]
            .into_iter()
            .enumerate()
            {
                if cue(t, 36.0 + i as f32 * 4.0) {
                    let spot = Spot::Aboard(HOME, DVec3::new(-1.5 - i as f64, -0.3, 1.9));
                    let manner = if i == 3 {
                        Manner::Shout
                    } else {
                        Manner::Normal
                    };
                    audio.play(Event::Speak {
                        spot,
                        voice: i as u16,
                        text,
                        manner,
                    });
                }
            }
        },
    },
    Take {
        name: "tones",
        seconds: 26.0,
        rides: || vec![Ride::bus("byd-k10mr-1650")],
        direct: |t, s, audio| {
            s.controls.parking_brake = true;
            s.details.hvac = 0.0;
            s.ambience = Ambience {
                traffic: 0.0,
                urban: 0.0,
                greenery: 0.0,
                ..s.ambience
            };
            let spot = Spot::Aboard(HOME, DVec3::new(-1.5, 0.0, 1.8));
            for (i, tone) in [
                Tone::StopRequested,
                Tone::Attention,
                Tone::TrainChime,
                Tone::RequestReceived,
                Tone::SingleCall,
                Tone::PriorityMessage,
                Tone::Reminder,
                Tone::FareboxWarble,
                Tone::FareboxAccepted,
                Tone::FareboxExcess,
                Tone::ValidatorAccepted,
                Tone::ValidatorCheck,
                Tone::ValidatorRejected,
                Tone::Key,
                Tone::Coin,
                Tone::TicketPrinter,
            ]
            .into_iter()
            .enumerate()
            {
                if cue(t, 0.5 + i as f32 * 1.6) {
                    audio.play(Event::Tone { spot, tone });
                }
            }
            if cue(t, 20.0) {
                audio.play(Event::Impact {
                    spot,
                    strength: 0.4,
                    metal: false,
                });
            }
            if cue(t, 22.0) {
                audio.play(Event::Impact {
                    spot,
                    strength: 0.9,
                    metal: true,
                });
            }
        },
    },
    Take {
        name: "winter-grade",
        seconds: 32.0,
        // Downhill, and then flat, on each winter surface in turn.
        rides: || {
            vec![
                Ride::bus("mci-d4500cl-1500")
                    .at(0.0, 9.0)
                    .on(-0.06, RoadCondition::Snow),
            ]
        },
        direct: |t, s, _| {
            s.controls.gear = Gear::Drive;
            s.controls.brake = if (6.0..12.0).contains(&t) { 1.0 } else { 0.0 };
            s.controls.throttle = if t > 14.0 { 1.0 } else { 0.0 };
            s.details.pavement = [
                Pavement::PackedSnow,
                Pavement::PackedSnow,
                Pavement::Slush,
                Pavement::Ice,
                Pavement::Sanded,
            ][(t / 6.5) as usize];
            s.weather = Weather {
                celsius: -8.0,
                snow_cover: 1.0,
                ..s.weather
            };
        },
    },
    Take {
        name: "ski-bus",
        seconds: 24.0,
        rides: || vec![Ride::bus("mci-d4500cl-1500")],
        direct: |t, s, audio| {
            s.controls.parking_brake = true;
            s.controls.doors_open = vec![true];
            s.controls.luggage_doors_open = vec![(1.0..8.0).contains(&t)];
            s.ears = Ears::World(DVec3::new(-3.0, -4.0, 1.6));
            s.weather = Weather {
                celsius: -8.0,
                snow_cover: 1.0,
                ..s.weather
            };
            let bay = Spot::Aboard(HOME, DVec3::new(-6.0, -1.3, 0.8));
            let door = |i: f64| Spot::Aboard(HOME, DVec3::new(-0.9, -1.2 + 0.3 * i, 0.5 + 0.2 * i));
            let mut play = |at: f32, spot, foley| {
                if cue(t, at) {
                    audio.play(Event::Foley {
                        spot,
                        foley,
                        strength: 0.8,
                    });
                }
            };
            play(4.0, bay, Foley::SkisInBay);
            play(6.0, bay, Foley::BagInBay);
            for i in 0..5 {
                play(10.0 + 0.7 * i as f32, door(i as f64), Foley::BootOnStep);
                let aisle = Spot::Aboard(HOME, DVec3::new(-2.0 - 0.6 * i as f64, 0.0, 1.5));
                play(14.0 + 0.6 * i as f32, aisle, Foley::BootInAisle);
            }
            if t > 17.0 {
                let x = -2.0 - 1.3 * (t as f64 - 17.0);
                s.fixtures.push(Fixture {
                    id: 9,
                    position: DVec3::new(x, -2.5, 0.1),
                    kind: FixtureKind::Suitcase { speed: 1.3 },
                });
            }
        },
    },
    Take {
        name: "rush-hour",
        seconds: 15.0,
        rides: || {
            (0..10)
                .map(|i| Ride::bus("newflyer-xd60-1800").at(-20.0 * i as f64, 6.0))
                .collect()
        },
        direct: |t, s, _| {
            s.controls.gear = Gear::Drive;
            s.controls.throttle = 0.6;
            s.ears = Ears::Cab;
            s.weather.rain = 0.4;
            s.weather.wetness = 0.5;
            s.ambience = Ambience {
                traffic: 1.0,
                urban: 1.0,
                enclosure: Enclosure::Street,
                ..s.ambience
            };
            for i in 0..30u64 {
                let way = if i % 2 == 0 { 1.0 } else { -1.0 };
                let x = (i as f64 * 11.0 + way * 11.0 * t as f64).rem_euclid(200.0) - 80.0;
                s.cars.push(CarInput {
                    id: 100 + i,
                    position: DVec3::new(x, 3.5 * way, 0.0),
                    speed: 11.0,
                    throttle: 0.4,
                    kind: [
                        CarKind::Car,
                        CarKind::Pickup,
                        CarKind::Truck,
                        CarKind::Electric,
                    ][i as usize % 4],
                    pavement: Pavement::Concrete,
                    horn: i == 3 && (5.0..5.6).contains(&t),
                    siren: i == 5,
                });
            }
        },
    },
];

fn record(take: &Take, dir: &Path, data: &Path) -> Result<()> {
    let mut audio = AudioEngine::offline(data, Volumes::default(), RATE)?;
    let mut rides = (take.rides)();
    let mut samples = Vec::new();
    let mut log = std::fs::File::create(dir.join(format!("{}.csv", take.name)))?;
    writeln!(log, "time,speed,rpm,gear,psi,throttle,brake,suspension")?;
    let mut spent = std::time::Duration::ZERO;
    for frame in 0..(take.seconds * FPS as f32) as u32 {
        let t = frame as f32 / FPS as f32;
        let doors = rides.first().map_or(0, |r| r.spec().doors.len());
        let mut shot = Shot {
            controls: Controls {
                deadman_held: true,
                doors_open: vec![false; doors],
                ..Default::default()
            },
            details: Details::default(),
            weather: Weather::default(),
            ambience: Ambience::default(),
            ears: Ears::Cab,
            cars: Vec::new(),
            fixtures: Vec::new(),
            traffic: false,
        };
        (take.direct)(t, &mut shot, &mut audio);
        shot.controls.doors_open.resize(doors, false);
        rides.iter_mut().for_each(|r| r.step(&shot.controls));

        let mut vehicles: Vec<VehicleInput> = Vec::new();
        for (i, r) in rides.iter().enumerate() {
            let mut inputs = r.inputs(&shot.controls, shot.details);
            for v in &mut inputs {
                v.id.0 += 10 * i as u64;
                v.controls = v.controls.filter(|_| !shot.traffic);
            }
            vehicles.extend(inputs);
        }
        let aboard = |local: DVec3| {
            let s = vehicles[0].state;
            (s.position + s.orientation * local, s.orientation)
        };
        let ((position, orientation), place) = match shot.ears {
            Ears::Cab => {
                let floor = vehicles[0].spec.floor_height as f64;
                (aboard(DVec3::new(-1.4, 0.6, floor + 1.2)), Place::Cab(HOME))
            }
            Ears::Cabin(local) => (aboard(local), Place::Cabin(HOME)),
            Ears::World(p) => {
                // Face the road.
                let turn = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
                ((p, turn), Place::Exterior)
            }
        };
        let start = std::time::Instant::now();
        audio.update(&Scene {
            dt: 1.0 / FPS as f32,
            listener: Listener {
                position,
                orientation,
                place,
            },
            weather: shot.weather,
            ambience: shot.ambience,
            vehicles: &vehicles,
            cars: &shot.cars,
            fixtures: &shot.fixtures,
        });
        audio.render((RATE / FPS) as usize, &mut samples);
        spent += start.elapsed();
        if let Some(v) = vehicles.first() {
            let (s, c) = (v.state, &shot.controls);
            writeln!(
                log,
                "{t:.3},{:.3},{:.1},{},{:.1},{},{},{:.4}",
                s.speed,
                s.engine_rpm,
                s.gear_number,
                s.air_pressure[0],
                c.throttle,
                c.brake,
                s.suspension.first().copied().unwrap_or(0.0)
            )?;
        }
    }
    let format = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(dir.join(format!("{}.wav", take.name)), format)?;
    for x in &samples {
        wav.write_sample((x * 32767.0) as i16)?;
    }
    wav.finalize()?;
    println!(
        "{:<20} {:4.1}% of one core",
        take.name,
        spent.as_secs_f32() / take.seconds * 100.0
    );
    Ok(())
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::WARN)
        .init();
    let Args { out, scenes, data } = Args::parse();
    std::fs::create_dir_all(&out)?;
    let chosen: Vec<&Take> = TAKES
        .iter()
        .filter(|t| scenes.is_empty() || scenes.iter().any(|n| n == t.name))
        .collect();
    std::thread::scope(|scope| {
        let takes: Vec<_> = chosen
            .iter()
            .map(|take| scope.spawn(|| record(take, &out, &data.dir)))
            .collect();
        takes
            .into_iter()
            .try_for_each(|t| t.join().expect("the scene finishes"))
    })
}
