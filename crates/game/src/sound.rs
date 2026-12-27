//! Feeds the audio engine from the simulation.

use std::collections::HashSet;

use glam::{DQuat, DVec3, Vec3};
use rtd_audio::{
    Ambience, AudioEngine, CarInput, CarKind, Details, Enclosure, Event, Fixture, FixtureKind,
    Foley, Listener, Manner, Pavement, Place, Radio, Scene, Spot, Tone, VehicleId, VehicleInput,
    Volumes, Weather,
};
use rtd_core::vehicle::{VehicleClass, VehicleSpec, VehicleState};
use rtd_core::voice::announced_stop;
use rtd_ops::output::{Notice, NoticeKind};
use rtd_passengers::{self as people, EventKind, Gender};
use rtd_physics::RoadCondition;
use rtd_race::RATE;
use rtd_race::client::Run;
use rtd_race::race::{GO, Pickup};
use rtd_render::Camera;
use rtd_traffic::Traffic;
use serde::Deserialize;

use crate::config;
use crate::race::arena::Arena;
use crate::sim::{PLAYER, Player, Sim};
use crate::view::camera::Mode;
use crate::view::outdoors::Outdoors;
use crate::view::racers::Heard;

const TERMINAL: Spot = Spot::Aboard(VehicleId(0), DVec3::new(-0.8, 0.3, 1.4));
const FAREBOX: Spot = Spot::Aboard(VehicleId(0), DVec3::new(-0.6, 0.2, 1.4));
const LATCH: Spot = Spot::Aboard(VehicleId(0), DVec3::new(-0.75, 0.2, 1.24));
/// Scheduled vehicles farther away are silent.
const EARSHOT: f64 = 220.0;
/// Bells of crossings farther from the drone are silent.
const BELLS: f64 = 900.0;

/// The 16th Street FreeRide, whose doors speak.
const MALL: &str = "FreeRide";

pub struct Sounds {
    engine: AudioEngine,
    /// Stops where riders cross a bike lane to the sidewalk.
    islands: HashSet<String>,
    /// The stop announced last, by trip.
    called: Option<(usize, usize)>,
    doors_open: bool,
    /// The operator's barrier was off its latch.
    unlatched: bool,
    race: Ear,
}

/// What a race sounded like in the last frame.
#[derive(Default)]
struct Ear {
    seed: u64,
    step: u32,
    /// Of each bus, in meters per second.
    blows: Vec<f32>,
    laps: usize,
    pickup: Option<Pickup>,
    boost: f32,
}

pub fn volumes(s: &config::Sound) -> Volumes {
    Volumes {
        master: s.master,
        vehicle: s.vehicle,
        traffic: s.world,
        ambience: s.world,
        announcements: s.voices,
        voices: s.voices,
        radio: s.voices,
    }
}

fn car(i: usize) -> VehicleId {
    VehicleId(i as u64)
}

/// The car whose middle is closest to a place on board.
fn around(sim: &Sim, p: DVec3) -> usize {
    let half = f64::from(sim.spec.length) / 2.0;
    let far = |s: &VehicleState| (s.position - s.orientation * DVec3::X * half).distance(p);
    let cars = sim.player.states().iter().enumerate();
    cars.min_by(|a, b| far(a.1).total_cmp(&far(b.1)))
        .map_or(0, |c| c.0)
}

fn still(spec: &VehicleSpec, position: DVec3, heading: f64, speed: f64) -> VehicleState {
    VehicleState {
        position,
        orientation: DQuat::from_rotation_z(heading),
        velocity: glam::DVec2::from_angle(heading).extend(0.0) * speed,
        speed: speed as f32,
        acceleration: 0.0,
        lateral_acceleration: 0.0,
        articulation: 0.0,
        steer_angle: 0.0,
        wheel_rotation: vec![0.0; spec.axles.len()],
        suspension: vec![0.0; spec.axles.len()],
        doors: vec![0.0; spec.doors.len()],
        luggage_doors: vec![0.0; spec.luggage_doors.len()],
        kneel: 0.0,
        ramp: 0.0,
        engine_rpm: 700.0 + speed as f32 * 60.0,
        gear_number: 1,
        air_pressure: [115.0; 2],
        interlock: false,
        wheel_slip: false,
        load_mass: 1000.0,
    }
}

/// A scheduled vehicle within earshot.
struct Passing<'a> {
    id: VehicleId,
    spec: &'a VehicleSpec,
    state: VehicleState,
}

impl Passing<'_> {
    fn input(&self) -> VehicleInput<'_> {
        VehicleInput {
            id: self.id,
            spec: self.spec,
            state: &self.state,
            controls: None,
            details: Details::default(),
        }
    }
}

fn scheduled<'a>(
    specs: &'a [VehicleSpec],
    traffic: Option<&Traffic>,
    ear: DVec3,
) -> Vec<Passing<'a>> {
    let all = traffic.into_iter().flat_map(Traffic::vehicles);
    all.filter_map(|v| {
        let pose = &v.sections[0].pose;
        if pose.position.distance(ear) > EARSHOT {
            return None;
        }
        let spec = &specs[v.service.as_ref()?.spec?.0 as usize];
        let mut state = still(spec, pose.position, pose.heading, v.speed);
        state.doors.fill(v.doors as f32);
        Some(Passing {
            id: VehicleId(1000 + u64::from(v.id.0)),
            spec,
            state,
        })
    })
    .collect()
}

/// The bells of the grade crossings which ring.
fn bells(traffic: &Traffic) -> impl Iterator<Item = Fixture> {
    let ringing = traffic.crossings().iter().filter(|c| c.bell);
    ringing.map(|c| Fixture {
        id: 1000 + u64::from(c.id),
        position: c.position + DVec3::Z * 3.0,
        kind: FixtureKind::CrossingBell { ringing: true },
    })
}

fn cars_near(traffic: &Traffic, ear: DVec3, pavement: Pavement) -> impl Iterator<Item = CarInput> {
    let all = traffic.vehicles().iter();
    let near = all.filter(move |v| v.service.is_none() && v.front().distance(ear) < EARSHOT);
    near.filter_map(move |v| car_input(v, pavement))
}

#[derive(Deserialize)]
struct Islands {
    stops: Vec<Island>,
}

#[derive(Deserialize)]
struct Island {
    id: String,
}

impl Sounds {
    pub fn new(dir: &std::path::Path, sound: &config::Sound) -> Self {
        let islands: Islands = rtd_core::assets::load("service/island_stops.toml")
            .expect("shipped island stops are valid");
        Self {
            islands: islands.stops.into_iter().map(|s| s.id).collect(),
            engine: AudioEngine::new(dir, volumes(sound)),
            called: None,
            doors_open: false,
            unlatched: false,
            race: Ear::default(),
        }
    }

    pub fn set_volumes(&mut self, sound: &config::Sound) {
        self.engine.set_volumes(volumes(sound));
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.engine.set_paused(paused);
    }

    pub fn update(&mut self, sim: &Sim, camera: &Camera, mode: Mode, dt: f32) {
        let states = sim.player.states();
        let aboard = sim.riders.cabin(PLAYER).map_or(0, |c| c.load) as u16;
        let details = Details {
            engine_off: !sim.engine_on,
            passengers: aboard / states.len().max(1) as u16,
            ..Details::default()
        };
        let traffic = sim.street.as_ref().map(|s| &s.traffic);
        let near = scheduled(&sim.schedule.curated.specs, traffic, camera.position);
        let mut vehicles: Vec<VehicleInput> = states
            .iter()
            .enumerate()
            .map(|(i, state)| VehicleInput {
                id: car(i),
                spec: &sim.spec,
                state,
                controls: Some(&sim.controls),
                details: match &sim.player {
                    Player::Bus(b) => {
                        let t = b.telemetry();
                        Details {
                            retarder: Some(t.retarder as f32),
                            abs_active: t.abs_active,
                            ..details
                        }
                    }
                    Player::Train(_) => details,
                },
            })
            .collect();
        vehicles.extend(near.iter().map(Passing::input));
        let sky = sim.weather.sky(sim.time);
        let mut fixtures: Vec<Fixture> = crowd(sim, camera.position).into_iter().collect();
        let mut cars = Vec::new();
        if let Some(traffic) = traffic {
            fixtures.extend(bells(traffic));
            cars.extend(cars_near(traffic, camera.position, pavement(sim.road())));
        }
        self.engine.update(&Scene {
            dt,
            listener: Listener {
                position: camera.position,
                orientation: camera.rotation.as_dquat(),
                place: match mode {
                    Mode::Seat => Place::Cab(car(0)),
                    Mode::Passenger => Place::Cabin(car(around(sim, camera.position))),
                    _ => Place::Exterior,
                },
            },
            weather: Weather {
                rain: sky.rain,
                snow_cover: sky.snow_cover,
                wind: sky.wind.length(),
                celsius: sim.weather.temperature(sim.time),
                wetness: wetness(sim.road()),
            },
            ambience: Ambience {
                hour: (sim.time / 3600.0) as f32,
                day_of_year: sim.job.date.day_of_year() as u16,
                traffic: 0.35,
                urban: 0.5,
                greenery: 0.3,
                enclosure: Enclosure::Open,
            },
            vehicles: &vehicles,
            cars: &cars,
            fixtures: &fixtures,
        });
    }

    /// Plays the street around a camera, without a vehicle of the player's.
    pub fn around(&mut self, out: &Outdoors<'_>, camera: &Camera, dt: f32) {
        let ear = camera.position;
        let near = scheduled(&out.schedule.curated.specs, out.traffic, ear);
        let vehicles: Vec<VehicleInput> = near.iter().map(Passing::input).collect();
        let road = out.weather.road(out.time);
        let mut fixtures = Vec::new();
        let mut cars = Vec::new();
        if let Some(traffic) = out.traffic {
            let near = |b: &Fixture| b.position.distance(ear) < BELLS;
            fixtures.extend(bells(traffic).filter(near));
            cars.extend(cars_near(traffic, ear, pavement(road)));
        }
        let sky = out.weather.sky(out.time);
        self.engine.update(&Scene {
            dt,
            listener: Listener {
                position: ear,
                orientation: camera.rotation.as_dquat(),
                place: Place::Exterior,
            },
            weather: Weather {
                rain: sky.rain,
                snow_cover: sky.snow_cover,
                wind: sky.wind.length(),
                celsius: out.weather.temperature(out.time),
                wetness: wetness(road),
            },
            ambience: Ambience {
                hour: (out.time / 3600.0) as f32,
                day_of_year: out.date.day_of_year() as u16,
                traffic: 0.35,
                urban: 0.5,
                greenery: 0.3,
                enclosure: Enclosure::Open,
            },
            vehicles: &vehicles,
            cars: &cars,
            fixtures: &fixtures,
        });
    }

    pub fn race(&mut self, arena: &Arena, run: &Run, dt: f32) {
        let Some(camera) = &arena.camera else { return };
        let (date, weather, time) = arena.sky();
        let sky = weather.sky(time);
        let heard: Vec<Heard> = arena.heard().collect();
        let vehicles: Vec<VehicleInput> = heard
            .iter()
            .enumerate()
            .map(|(i, h)| VehicleInput {
                id: car(i),
                spec: h.spec,
                state: h.state,
                controls: Some(h.controls),
                details: Details::default(),
            })
            .collect();
        self.engine.update(&Scene {
            dt,
            listener: Listener {
                position: camera.position,
                orientation: camera.rotation.as_dquat(),
                place: Place::Exterior,
            },
            weather: Weather {
                rain: sky.rain,
                snow_cover: sky.snow_cover,
                wind: sky.wind.length(),
                celsius: weather.temperature(time),
                wetness: if sky.rain > 0.0 { 0.7 } else { 0.0 },
            },
            ambience: Ambience {
                hour: (time / 3600.0) as f32,
                day_of_year: date.day_of_year() as u16,
                traffic: 0.1,
                urban: 0.5,
                greenery: 0.3,
                enclosure: Enclosure::Open,
            },
            vehicles: &vehicles,
            cars: &[],
            fixtures: &[],
        });
        let spots: Vec<DVec3> = heard.iter().map(|h| h.state.position).collect();
        let near = camera.position + camera.forward().as_dvec3();
        self.race_events(run, &spots, near);
    }

    /// Plays what happened in the race since the last frame.  `near` is a spot
    /// in front of the player's ears.
    fn race_events(&mut self, run: &Run, spots: &[DVec3], near: DVec3) {
        /// Meters per second of a blow worth a sound.
        const BLOW: f32 = 1.5;
        let now = &run.now;
        if self.race.seed != run.load.seed || self.race.blows.len() != now.racers.len() {
            self.race = Ear {
                seed: run.load.seed,
                step: now.step,
                blows: vec![0.0; now.racers.len()],
                ..Ear::default()
            };
        }
        let ear = &mut self.race;
        let mut tones = Vec::new();
        for (left, tone) in [
            (3, Tone::Attention),
            (2, Tone::Attention),
            (1, Tone::Attention),
            (0, Tone::StopRequested),
        ] {
            let at = GO - left * RATE;
            if ear.step < at && now.step >= at {
                tones.push(tone);
            }
        }
        ear.step = now.step;
        for ((r, was), &spot) in now.racers.iter().zip(&mut ear.blows).zip(spots) {
            if r.bus.blow > *was + BLOW {
                self.engine.play(Event::Impact {
                    spot: Spot::World(spot + DVec3::Z),
                    strength: (r.bus.blow / 14.0).min(1.0),
                    metal: true,
                });
            }
            *was = r.bus.blow;
        }
        if let Some(r) = run.me.map(|me| &now.racers[me]) {
            if r.laps.len() > ear.laps {
                tones.push(Tone::StopRequested);
            }
            match (ear.pickup, r.pickup) {
                (None, Some(_)) => tones.push(Tone::ValidatorAccepted),
                (Some(Pickup::Transfer), None) => tones.push(Tone::TicketPrinter),
                _ => {}
            }
            if r.bus.boost > ear.boost + 0.3 {
                tones.push(Tone::FareboxAccepted);
            }
            (ear.laps, ear.pickup, ear.boost) = (r.laps.len(), r.pickup, r.bus.boost);
        }
        for tone in tones {
            self.engine.play(Event::Tone {
                spot: Spot::World(near),
                tone,
            });
        }
    }

    /// Plays what happened since the last frame.
    pub fn events(&mut self, sim: &Sim, heard: &[people::Event], notices: &[Notice]) {
        for e in heard {
            if e.kind == EventKind::AssistanceNeeded(people::Assistance::Plate) {
                self.engine.play(Event::Tone {
                    spot: TERMINAL,
                    tone: Tone::Attention,
                });
                continue;
            }
            // The player may ring, who is no rider.
            if e.kind == EventKind::StopRequest {
                self.announce(sim, "bus-stop-requested", &[]);
                continue;
            }
            let spot = match sim.riders.rider(e.rider).map(|r| r.place) {
                Some(people::Place::Aboard { car: c, pos, .. }) => {
                    Spot::Aboard(car(usize::from(c)), (pos + Vec3::Z * 1.4).as_dvec3())
                }
                Some(people::Place::Ground { pos, .. }) => Spot::World(pos + DVec3::Z * 1.5),
                None => continue,
            };
            match &e.kind {
                EventKind::Spoke(s) => {
                    let manner = match s.manner {
                        people::Manner::Murmur => Manner::Murmur,
                        people::Manner::Normal => Manner::Normal,
                        people::Manner::Raised => Manner::Raised,
                        people::Manner::Shout => Manner::Shout,
                        people::Manner::Silent => continue,
                    };
                    let voice = self.voice(sim, e.rider);
                    self.engine.play(Event::Speak {
                        spot,
                        voice,
                        text: &s.text,
                        manner,
                    });
                }
                EventKind::BagStowed { .. } | EventKind::BagSetOut { .. } => {
                    let skis = sim.riders.rider(e.rider).is_some_and(|r| {
                        r.person
                            .has(|i| matches!(i, people::Item::Skis | people::Item::Snowboard))
                    });
                    let foley = match e.kind {
                        EventKind::BagSetOut { .. } => Foley::BagOnFloor,
                        _ if skis => Foley::SkisInBay,
                        _ => Foley::BagInBay,
                    };
                    self.engine.play(Event::Foley {
                        spot,
                        foley,
                        strength: 0.7,
                    });
                }
                EventKind::Boarded { .. } => {
                    let boots = sim.riders.rider(e.rider).is_some_and(|r| {
                        matches!(
                            r.person.look.footwear,
                            people::Footwear::SkiBoots | people::Footwear::SnowboardBoots
                        )
                    });
                    if boots {
                        self.engine.play(Event::Foley {
                            spot,
                            foley: Foley::BootOnStep,
                            strength: 0.8,
                        });
                    }
                }
                EventKind::CashInserted { .. } => self.engine.play(Event::Tone {
                    spot: FAREBOX,
                    tone: Tone::Coin,
                }),
                _ => {}
            }
        }
        for n in notices {
            if matches!(n.kind, NoticeKind::Received(_)) {
                self.engine.play(Event::Radio {
                    from: Radio::Dispatch,
                    text: &n.text,
                    variables: &[],
                });
            }
        }
        self.call_stops(sim);
    }

    /// Clicks when the latch of the operator's barrier opens or catches.
    pub fn barrier(&mut self, open: f32) {
        let unlatched = open > 0.03;
        if unlatched != self.unlatched {
            self.unlatched = unlatched;
            self.engine.play(Event::Tone {
                spot: LATCH,
                tone: if unlatched {
                    Tone::Unlatch
                } else {
                    Tone::Latch
                },
            });
        }
    }

    /// Tones of the screens in the cab.
    pub fn devices(&mut self, sounds: &[rtd_cabui::Sound]) {
        use rtd_cabui::Sound as S;
        for s in sounds {
            let (spot, tone) = match s {
                S::TerminalTouch | S::SignKey => (TERMINAL, Tone::Key),
                S::TerminalPrinter => (TERMINAL, Tone::TicketPrinter),
                S::TerminalRequestReceived => (TERMINAL, Tone::RequestReceived),
                S::TerminalSingleCall => (TERMINAL, Tone::SingleCall),
                S::TerminalPriorityMessage => (TERMINAL, Tone::PriorityMessage),
                S::TerminalReminder => (TERMINAL, Tone::Reminder),
                S::TerminalMessage | S::TrainAlert | S::TrainPenalty => (TERMINAL, Tone::Attention),
                S::ValidatorValid => (FAREBOX, Tone::ValidatorAccepted),
                S::ValidatorAttention => (FAREBOX, Tone::ValidatorCheck),
                S::ValidatorInvalid => (FAREBOX, Tone::ValidatorRejected),
                S::FareboxKey | S::FareboxSegment => (FAREBOX, Tone::Key),
                S::FareboxFullFare | S::FareboxDayPass => (FAREBOX, Tone::FareboxAccepted),
                S::FareboxExcess => (FAREBOX, Tone::FareboxExcess),
            };
            self.engine.play(Event::Tone { spot, tone });
        }
    }

    pub fn operator(&mut self, text: &str) {
        self.engine.play(Event::Operator {
            vehicle: car(0),
            text,
            variables: &[],
            outside: false,
        });
    }

    fn voice(&self, sim: &Sim, rider: people::RiderId) -> u16 {
        let voices = self.engine.rider_voices();
        let high = sim
            .riders
            .rider(rider)
            .is_some_and(|r| r.person.gender == Gender::Woman || r.person.age < 13);
        let fits: Vec<usize> = (0..voices.len())
            .filter(|&i| voices[i].high == high)
            .collect();
        fits.get(rider.0 as usize % fits.len().max(1))
            .map_or(rider.0 as u16, |&i| i as u16)
    }

    fn announce(&mut self, sim: &Sim, id: &str, variables: &[(&str, &str)]) {
        for i in 0..sim.player.states().len() {
            self.engine.play(Event::Announce {
                vehicle: car(i),
                id,
                variables,
            });
        }
    }

    /// The automatic voice names stops, and calls the route at open doors.
    fn call_stops(&mut self, sim: &Sim) {
        let Some(t) = sim.ops.tracker() else { return };
        if !sim.ops.announcements_work() {
            return;
        }
        let (Some(next), Some(trip)) = (t.next_stop(), sim.trip()) else {
            return;
        };
        let stops = &t.trip.stops;
        let class = sim.spec.class;
        let route = t.trip.route.clone();
        let sign = t.trip.headsign.clone();
        let name = announced_stop(&stops[next].name);
        if sim.called == Some((trip, next)) && self.called != sim.called {
            self.called = sim.called;
            match class {
                VehicleClass::LightRail => {
                    for id in [
                        "lrt-station",
                        "lrt-fare",
                        "lrt-make-room",
                        "lrt-transfer",
                        "lrt-belongings",
                        "lrt-thanks",
                    ] {
                        self.announce(sim, id, &[("station", &name)]);
                    }
                    if let Some(after) = stops.get(next + 1) {
                        let after = announced_stop(&after.name);
                        self.announce(sim, "lrt-next-stop", &[("next", &after)]);
                    }
                }
                VehicleClass::CommuterRail => {
                    self.announce(sim, "crt-next-station", &[("station", &name)]);
                }
                _ if self.islands.contains(&stops[next].id) => {
                    self.engine.play(Event::Announcements {
                        vehicle: car(0),
                        ids: &["bus-stop", "bus-cross-bike-lane"],
                        variables: &[("stop", &name)],
                    });
                }
                _ => self.announce(sim, "bus-stop", &[("stop", &name)]),
            }
        }
        let open = sim.controls.doors_open.iter().any(|&d| d);
        if open != self.doors_open {
            self.doors_open = open;
            match (class, open) {
                (VehicleClass::LightRail, true) => {}
                (VehicleClass::LightRail, false) => self.announce(sim, "lrt-doors-closing", &[]),
                (VehicleClass::CommuterRail, true) => {
                    let line = format!("{route} Line");
                    self.announce(
                        sim,
                        "crt-at-station",
                        &[("station", &name), ("line", &line), ("destination", &sign)],
                    );
                }
                (VehicleClass::CommuterRail, false) => {
                    self.announce(sim, "crt-doors-closing", &[]);
                }
                (_, true) if route == MALL => self.announce(sim, "mall-door-open", &[]),
                (_, true) => self.announce(
                    sim,
                    "bus-door-open",
                    &[("route", &route), ("destination", &sign)],
                ),
                (_, false) if route == MALL => self.announce(sim, "mall-doors-closing", &[]),
                (_, false) => {}
            }
        }
    }
}

fn wetness(road: RoadCondition) -> f32 {
    match road {
        RoadCondition::Dry => 0.0,
        RoadCondition::Wet => 0.7,
        _ => 0.3,
    }
}

fn pavement(road: RoadCondition) -> Pavement {
    match road {
        RoadCondition::Snow => Pavement::PackedSnow,
        RoadCondition::Ice => Pavement::Ice,
        _ => Pavement::Asphalt,
    }
}

/// `None` for vehicles without an engine.
fn car_input(v: &rtd_traffic::Vehicle, pavement: Pavement) -> Option<CarInput> {
    use rtd_traffic::{Activity, Kind};
    if matches!(v.activity, Activity::Parked) {
        return None;
    }
    let kind = match v.kind {
        Kind::Bicycle | Kind::Scooter => return None,
        Kind::Pickup | Kind::CargoVan | Kind::Ambulance => CarKind::Pickup,
        Kind::DeliveryTruck
        | Kind::GarbageTruck
        | Kind::DumpTruck
        | Kind::Semi
        | Kind::SchoolBus
        | Kind::FireEngine
        | Kind::Snowplow
        | Kind::Bus
        | Kind::OtherBus => CarKind::Truck,
        _ => CarKind::Car,
    };
    Some(CarInput {
        id: u64::from(v.id.0),
        position: v.front(),
        speed: v.speed as f32,
        throttle: (0.15 + v.acceleration * 0.4).clamp(0.0, 1.0) as f32,
        kind,
        pavement,
        horn: v.horn,
        siren: v.activity == Activity::Responding,
    })
}

/// People waiting at the nearest stop.
fn crowd(sim: &Sim, ear: DVec3) -> Option<Fixture> {
    let mut sum = DVec3::ZERO;
    let mut people = 0u16;
    for r in sim.riders.riders() {
        if let people::Place::Ground { pos, .. } = r.place
            && pos.distance(ear) < 60.0
        {
            sum += pos;
            people += 1;
        }
    }
    (people > 2).then(|| Fixture {
        id: 1,
        position: sum / f64::from(people),
        kind: FixtureKind::Crowd { people },
    })
}
