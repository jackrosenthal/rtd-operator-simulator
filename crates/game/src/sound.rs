//! Feeds the audio engine from the simulation.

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
use rtd_render::Camera;

use crate::config;
use crate::sim::{PLAYER, Player, Sim};
use crate::view::camera::Mode;

const TERMINAL: Spot = Spot::Aboard(VehicleId(0), DVec3::new(-0.8, 0.3, 1.4));
const FAREBOX: Spot = Spot::Aboard(VehicleId(0), DVec3::new(-0.6, 0.2, 1.4));
const LATCH: Spot = Spot::Aboard(VehicleId(0), DVec3::new(-0.75, 0.2, 1.24));
/// Scheduled vehicles farther away are silent.
const EARSHOT: f64 = 220.0;
/// Meters, and seconds at the current speed, before a stop at which the bus
/// names the stop.
const STOP_CALL: f64 = 300.0;
const STOP_CALL_SECONDS: f64 = 20.0;
/// Meters before a light rail station, about where the platform begins.
const STATION_CALL: f64 = 120.0;

/// The 16th Street FreeRide, whose doors speak.
const MALL: &str = "FreeRide";

pub struct Sounds {
    engine: AudioEngine,
    /// The stop announced last, by trip.
    called: Option<(usize, usize)>,
    doors_open: bool,
    /// The operator's barrier was off its latch.
    unlatched: bool,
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

impl Sounds {
    pub fn new(dir: &std::path::Path, sound: &config::Sound) -> Self {
        Self {
            engine: AudioEngine::new(dir, volumes(sound)),
            called: None,
            doors_open: false,
            unlatched: false,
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
        let mut near: Vec<(VehicleId, &VehicleSpec, VehicleState)> = Vec::new();
        let traffic = sim.street.iter().flat_map(|s| s.traffic.vehicles());
        for v in traffic {
            let pose = &v.sections[0].pose;
            if pose.position.distance(camera.position) > EARSHOT {
                continue;
            }
            if let Some(s) = v.service.as_ref().and_then(|s| s.spec) {
                let spec = &sim.schedule.curated.specs[s.0 as usize];
                let mut state = still(spec, pose.position, pose.heading, v.speed);
                state.doors.fill(v.doors as f32);
                near.push((VehicleId(1000 + u64::from(v.id.0)), spec, state));
            }
        }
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
        vehicles.extend(near.iter().map(|(id, spec, state)| VehicleInput {
            id: *id,
            spec,
            state,
            controls: None,
            details: Details::default(),
        }));
        let sky = sim.weather.sky(sim.time);
        let mut fixtures: Vec<Fixture> = crowd(sim, camera.position).into_iter().collect();
        let mut cars = Vec::new();
        if let Some(street) = &sim.street {
            let crossings = street.traffic.crossings().iter();
            fixtures.extend(crossings.filter(|c| c.bell).map(|c| Fixture {
                id: 1000 + u64::from(c.id),
                position: c.position + DVec3::Z * 3.0,
                kind: FixtureKind::CrossingBell { ringing: true },
            }));
            let pavement = pavement(sim.road());
            let near =
                street.traffic.vehicles().iter().filter(|v| {
                    v.service.is_none() && v.front().distance(camera.position) < EARSHOT
                });
            cars.extend(near.filter_map(|v| car_input(v, pavement)));
        }
        self.engine.update(&Scene {
            dt,
            listener: Listener {
                position: camera.position,
                orientation: camera.rotation.as_dquat(),
                place: match mode {
                    Mode::Seat => Place::Cab(car(0)),
                    Mode::Passenger => Place::Cabin(car(0)),
                    _ => Place::Exterior,
                },
            },
            weather: Weather {
                rain: sky.rain,
                snow_cover: sky.snow_cover,
                wind: sky.wind.length(),
                celsius: sim.weather.temperature(sim.time),
                wetness: match sim.road() {
                    RoadCondition::Dry => 0.0,
                    RoadCondition::Wet => 0.7,
                    _ => 0.3,
                },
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

    /// Plays what happened since the last frame.
    pub fn events(&mut self, sim: &Sim, heard: &[people::Event], notices: &[Notice]) {
        for e in heard {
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
                EventKind::StopRequest if sim.rail() => self.engine.play(Event::Tone {
                    spot: Spot::Aboard(car(0), DVec3::new(-3.0, 0.0, 2.6)),
                    tone: Tone::StopRequested,
                }),
                EventKind::StopRequest => self.announce(sim, "bus-stop-requested", &[]),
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
                S::TerminalMessage | S::TrainAlert | S::TrainPenalty => (TERMINAL, Tone::Attention),
                S::ValidatorValid => (FAREBOX, Tone::ValidatorAccepted),
                S::ValidatorAttention | S::ValidatorInvalid => (FAREBOX, Tone::ValidatorRejected),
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
        let left = stops[next].dist - sim.dist;
        let near = match class {
            VehicleClass::LightRail => left < STATION_CALL,
            VehicleClass::CommuterRail => true,
            _ => left < STOP_CALL.max(sim.player.speed() * STOP_CALL_SECONDS),
        };
        let clear = next == 0 || sim.dist > stops[next - 1].dist + 35.0;
        if clear && near && next > 0 && self.called != Some((trip, next)) && left > 20.0 {
            self.called = Some((trip, next));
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
                (_, true) => {
                    self.announce(
                        sim,
                        "bus-door-open",
                        &[("route", &route), ("destination", &sign)],
                    );
                    self.announce(sim, "bus-strollers", &[]);
                }
                (_, false) if route == MALL => self.announce(sim, "mall-doors-closing", &[]),
                (_, false) => {}
            }
        }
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
