//! Turns a vehicle's simulated state into parameters for its synthesizers.

use std::f32::consts::TAU;

use glam::DVec3;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use rtd_core::vehicle::{
    Axle, Blinker, DoorKind, Gear, MobilityAid, Powertrain, VehicleClass, VehicleSpec, Wipers,
};

use crate::acoustics::{Mount, Shell};
use crate::dsp::*;
use crate::mixer::{Bus, Emitter, EmitterSpec, Mixer, Source, Stem, body_point};
use crate::source::Speaker;
use crate::synth::Synth;
use crate::synth::air::{Air, AirParams};
use crate::synth::ambience::{Rain, RainParams, Shelter, Wind, WindParams};
use crate::synth::body::*;
use crate::synth::engine::*;
use crate::synth::motor::{Drive, Motor, MotorParams};
use crate::synth::rail::{Pantograph, PantographParams, Truck, TruckParams};
use crate::synth::signal::*;
use crate::synth::tires::{TireParams, Tires};
use crate::world::{murmur_loops, set_murmurs};
use crate::{Place, VehicleInput, Weather};

/// Below this speed a vehicle counts as stopped.
const STOPPED: f32 = 0.15;

struct Placed<S: Synth> {
    stem: Stem<S>,
    local: DVec3,
}

struct TruckGroup {
    /// Meters behind the front of the car.
    center: f32,
    wheelbase: f32,
    driven: bool,
}

/// Everything one vehicle sounds.
pub(crate) struct Rig {
    pub id: crate::VehicleId,
    /// The player hears the inside.
    own: bool,
    rail: bool,

    engine: Option<Placed<Engine>>,
    gearbox: Option<Placed<Gearbox>>,
    motors: Vec<Placed<Motor>>,
    tires: Vec<Placed<Tires>>,
    trucks: Vec<(Placed<Truck>, TruckGroup)>,
    pantograph: Option<Placed<Pantograph>>,
    air: Option<Placed<Air>>,
    doors: Vec<Placed<Panel>>,
    ramp: Option<Placed<Panel>>,
    bays: Vec<Placed<Panel>>,
    condenser: Placed<Fan>,
    horn: Placed<Horn>,
    bell: Placed<Bell>,
    /// Kneeling, ramp, and door warnings.
    warning: Placed<Alarm>,
    backup: Option<Placed<Alarm>>,
    cabin: Option<Cabin>,
    pub interior_pa: Option<(Emitter, DVec3)>,
    pub exterior_pa: Option<(Emitter, DVec3)>,
    pub radio: Option<(Emitter, DVec3)>,

    crossing: CrossingSignal,
    departure: DepartureSignal,
    /// Average load, which heats the coolant.
    heat: Smooth,
    compressor: bool,
    purges: u32,
    park: Option<bool>,
    park_set: u32,
    park_released: u32,
    last: Option<Last>,
    door_warning: f32,
}

/// Sounds only heard from inside.
struct Cabin {
    fan: Placed<Fan>,
    rattle: Placed<Rattle>,
    wiper: Placed<Wiper>,
    clicker: Placed<Clicker>,
    buzzer: Placed<Alarm>,
    roof_rain: Placed<Rain>,
    glass_rain: Placed<Rain>,
    wind: Placed<Wind>,
    murmur: Option<Emitter>,
    loops: Vec<StaticSoundHandle>,
}

#[derive(Clone)]
struct Last {
    kneel: f32,
    ramp: f32,
    air: f32,
    lateral: f32,
    suspension: Vec<f32>,
    wheels: Vec<f32>,
    doors_commanded: Vec<bool>,
}

fn seed_of(id: u64) -> u32 {
    (id as u32).wrapping_mul(2_654_435_761) ^ (id >> 32) as u32
}

impl Rig {
    pub fn new(
        mixer: &mut Mixer,
        input: &VehicleInput,
        own: bool,
        murmurs: &[StaticSoundData],
    ) -> Self {
        let spec = input.spec;
        let seed = seed_of(input.id.0);
        let bus = if own { Bus::Vehicle } else { Bus::Traffic };
        let rail = matches!(
            spec.class,
            VehicleClass::LightRail | VehicleClass::CommuterRail
        );
        let length = spec.length as f64;
        let half = spec.width as f64 / 2.0;
        let roof = spec.height as f64;
        let floor = spec.floor_height as f64;

        fn place<S: Synth>(stem: Stem<S>, x: f64, y: f64, z: f64) -> Placed<S> {
            Placed {
                stem,
                local: DVec3::new(x, y, z),
            }
        }
        let frame = || EmitterSpec::point(Mount::Frame).spread(0.6);
        let outside = || EmitterSpec::point(Mount::Exterior);
        let inside = || EmitterSpec::point(Mount::Interior).spread(0.55);

        let piston = matches!(
            spec.powertrain,
            Powertrain::Diesel { .. } | Powertrain::DieselHybrid { .. }
        );
        // Cutaways carry the engine in front.
        let engine_x = if spec.class == VehicleClass::Cutaway {
            -0.8
        } else {
            -length + 0.9
        };
        let engine = piston
            .then(|| mixer.stem(bus, frame(), Engine::new(seed)))
            .map(|s| place(s, engine_x, 0.0, 0.9));
        let gearbox = matches!(spec.powertrain, Powertrain::Diesel { .. })
            .then(|| mixer.stem(bus, frame(), Gearbox::new(seed + 1)))
            .map(|s| {
                let driven = spec
                    .axles
                    .iter()
                    .rfind(|a| a.driven)
                    .map_or(engine_x, |a| -a.offset as f64);
                place(s, driven, 0.0, 0.6)
            });

        let groups = if rail {
            trucks(&spec.axles)
        } else {
            Vec::new()
        };
        let mut motors = Vec::new();
        if rail {
            for (i, g) in groups.iter().enumerate().filter(|(_, g)| g.driven) {
                let stem = mixer.stem(bus, frame(), Motor::new(seed + 10 + i as u32));
                motors.push(place(stem, -g.center as f64, 0.0, 0.5));
            }
        } else if !matches!(spec.powertrain, Powertrain::Diesel { .. }) {
            let stem = mixer.stem(bus, frame(), Motor::new(seed + 10));
            let x = spec
                .axles
                .iter()
                .rfind(|a| a.driven)
                .map_or(-length * 0.75, |a| -a.offset as f64);
            motors.push(place(stem, x, 0.0, 0.5));
        }

        let trucks = groups
            .into_iter()
            .enumerate()
            .map(|(i, g)| {
                let stem = mixer.stem(bus, frame(), Truck::new(seed + 20 + i as u32));
                (place(stem, -g.center as f64, 0.0, 0.3), g)
            })
            .collect();
        // From outside, one source near the rear stands for every axle.
        let heard = match spec.axles.as_slice() {
            _ if rail => &[],
            axles if own => axles,
            axles => &axles[axles.len() - 1..],
        };
        let tires = heard
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let stem = mixer.stem(bus, frame(), Tires::new(seed + 30 + i as u32));
                place(stem, -a.offset as f64, 0.0, 0.2)
            })
            .collect();
        let electric = matches!(spec.powertrain, Powertrain::ElectricRail { .. });
        let pantograph = electric
            .then(|| mixer.stem(bus, outside(), Pantograph::new(seed + 40)))
            .map(|s| place(s, -length * 0.45, 0.0, roof + 1.0));
        // Light rail cars brake without air, and cutaways have hydraulics.
        let has_air = !matches!(spec.class, VehicleClass::LightRail | VehicleClass::Cutaway);
        let air = has_air
            .then(|| mixer.stem(bus, frame(), Air::new(seed + 41)))
            .map(|s| place(s, -length * 0.35, 0.3, 0.5));
        let doors = spec
            .doors
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let stem = mixer.stem(bus, inside(), Panel::new(seed + 50 + i as u32));
                let y = if d.right_side { -half } else { half };
                place(stem, -d.offset as f64, y, floor + 1.2)
            })
            .collect();
        let front_door = spec.doors.first().map_or(1.0, |d| d.offset) as f64;
        let ramp = spec
            .doors
            .iter()
            .any(|d| matches!(d.mobility_aid, Some(MobilityAid::Ramp | MobilityAid::Lift)))
            .then(|| mixer.stem(bus, inside(), Panel::new(seed + 60)))
            .map(|s| place(s, -front_door, -half, floor));
        let bays = spec
            .luggage_doors
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let stem = mixer.stem(bus, frame(), Panel::new(seed + 80 + i as u32));
                let y = if d.right_side { -half } else { half };
                place(stem, -d.offset as f64, y, 0.8)
            })
            .collect();
        let condenser = place(
            mixer.stem(bus, outside(), Fan::new(seed + 61)),
            -length * 0.6,
            0.0,
            roof,
        );
        let horn_at = match spec.class {
            // Low on the front, beside the coupler.
            VehicleClass::LightRail => (-0.8, -0.72, 0.8),
            VehicleClass::CommuterRail => (0.1, 0.0, roof),
            _ => (0.1, 0.0, 0.6),
        };
        let horn = place(
            mixer.stem(bus, outside(), Horn::new(seed + 62)),
            horn_at.0,
            horn_at.1,
            horn_at.2,
        );
        let bell = place(
            mixer.stem(bus, outside(), Bell::new(seed + 63)),
            -0.5,
            0.0,
            if rail { roof } else { 1.0 },
        );
        let warning = place(
            mixer.stem(bus, inside(), Alarm::new(seed + 64)),
            -front_door,
            -half,
            floor + 1.8,
        );
        let backup = (!rail)
            .then(|| mixer.stem(bus, outside(), Alarm::new(seed + 65)))
            .map(|s| place(s, -length, 0.0, 0.8));

        let driver = if spec.right_hand_drive { -1.0 } else { 1.0 };
        let cabin = own.then(|| {
            let wide = |spread| EmitterSpec::point(Mount::Interior).spread(spread);
            let mut murmur = mixer.emitter(Bus::Voices, wide(0.2).sounds(4));
            let loops = murmur
                .as_mut()
                .map(|m| murmur_loops(m, murmurs, input.id.0))
                .unwrap_or_default();
            Cabin {
                fan: place(
                    mixer.stem(bus, wide(0.15), Fan::new(seed + 70)),
                    -length * 0.4,
                    0.0,
                    roof - 0.3,
                ),
                rattle: place(
                    mixer.stem(bus, wide(0.4), Rattle::new(seed + 71)),
                    -length * 0.45,
                    0.0,
                    floor + 1.2,
                ),
                wiper: place(
                    mixer.stem(bus, wide(0.4), Wiper::new(seed + 72)),
                    0.0,
                    0.0,
                    floor + 1.0,
                ),
                clicker: place(
                    mixer.stem(bus, wide(0.5), Clicker::new(seed + 73)),
                    -0.6,
                    0.7 * driver,
                    floor + 0.7,
                ),
                buzzer: place(
                    mixer.stem(bus, wide(0.5), Alarm::new(seed + 74)),
                    -0.6,
                    0.6 * driver,
                    floor + 0.8,
                ),
                roof_rain: place(
                    mixer.stem(bus, wide(0.1), Rain::new(seed + 75)),
                    -length * 0.3,
                    0.0,
                    roof,
                ),
                glass_rain: place(
                    mixer.stem(bus, wide(0.4), Rain::new(seed + 76)),
                    0.0,
                    0.0,
                    floor + 1.4,
                ),
                wind: place(
                    mixer.stem(bus, wide(0.2), Wind::new(seed + 77)),
                    0.0,
                    0.0,
                    floor + 1.4,
                ),
                murmur,
                loops,
            }
        });
        let interior_pa = own
            .then(|| {
                let spec = EmitterSpec::point(Mount::Interior).spread(0.35).sounds(24);
                mixer.emitter_with(Bus::Announcements, spec, |t| t.with_effect(Speaker::PA))
            })
            .flatten()
            .map(|e| (e, DVec3::new(-1.5, 0.0, roof - 0.4)));
        let exterior_pa = mixer
            .emitter_with(
                Bus::Announcements,
                EmitterSpec::point(Mount::Exterior).sounds(24),
                |t| t.with_effect(Speaker::EXTERIOR),
            )
            .map(|e| (e, DVec3::new(-front_door - 0.8, -half, roof - 0.6)));

        let radio = own
            .then(|| {
                let spec = EmitterSpec::point(Mount::Interior).spread(0.5).sounds(24);
                mixer.emitter_with(Bus::Radio, spec, |t| t.with_effect(Speaker::RADIO))
            })
            .flatten()
            .map(|e| (e, DVec3::new(-0.7, 0.2 * driver, floor + 0.9)));

        Self {
            id: input.id,
            own,
            rail,
            engine,
            gearbox,
            motors,
            tires,
            trucks,
            pantograph,
            air,
            doors,
            ramp,
            bays,
            condenser,
            horn,
            bell,
            warning,
            backup,
            cabin,
            interior_pa,
            exterior_pa,
            radio,
            crossing: CrossingSignal::default(),
            departure: DepartureSignal::default(),
            heat: Smooth::at(0.3),
            compressor: false,
            purges: 0,
            park: None,
            park_set: 0,
            park_released: 0,
            last: None,
            door_warning: 0.0,
        }
    }

    pub fn is_own(&self) -> bool {
        self.own
    }

    /// Fades out, ahead of dropping the rig.
    pub fn fade_out(&mut self) {
        self.each_stem(&mut |source, _| source.fade_out());
        let speakers = [
            &mut self.interior_pa,
            &mut self.exterior_pa,
            &mut self.radio,
        ];
        for (speaker, _) in speakers.into_iter().flatten() {
            speaker.fade_out();
        }
        if let Some(m) = self.cabin.as_mut().and_then(|c| c.murmur.as_mut()) {
            m.fade_out();
        }
    }

    pub fn update(
        &mut self,
        mixer: &Mixer,
        input: &VehicleInput,
        weather: &Weather,
        listener_x: f64,
        dt: f32,
    ) {
        let (spec, state, extra) = (input.spec, input.state, &input.details);
        let controls = input.controls;
        let last = self.last.take().unwrap_or(Last {
            kneel: state.kneel,
            ramp: state.ramp,
            air: state.air_pressure[0],
            lateral: state.lateral_acceleration,
            suspension: state.suspension.clone(),
            wheels: state.wheel_rotation.clone(),
            doors_commanded: controls.map(|c| c.doors_open.clone()).unwrap_or_default(),
        });
        let speed = state.speed.abs();
        let gear = controls.map_or(
            if speed > STOPPED {
                Gear::Drive
            } else {
                Gear::Neutral
            },
            |c| c.gear,
        );
        // Without controls, judge the pedals from the motion.
        let throttle = controls.map_or(
            if speed > STOPPED {
                (0.12 + 0.02 * speed + state.acceleration / spec.performance.acceleration.max(0.5))
                    .clamp(0.0, 1.0)
            } else {
                0.0
            },
            |c| {
                if self.rail {
                    c.master.max(0.0)
                } else {
                    c.throttle
                }
            },
        );
        let brake = controls.map_or(
            (-state.acceleration / spec.performance.service_brake.max(0.5)).clamp(0.0, 1.0),
            |c| {
                let full = if c.emergency_brake { 1.0f32 } else { 0.0 };
                full.max(if self.rail { -c.master } else { c.brake })
                    .clamp(0.0, 1.0)
            },
        );

        // Powertrain.
        let driven = spec.axles.iter().rfind(|a| a.driven);
        let wheel_turns = state.speed / (TAU * driven.map_or(0.48, |a| a.wheel_radius));
        let in_gear = gear != Gear::Neutral;
        let load = match (in_gear, state.interlock) {
            // The interlock holds the engine at idle.
            (true, true) => 0.0,
            (true, false) => throttle,
            (false, _) => throttle * 0.35,
        };
        let accessories = 0.07 + 0.05 * extra.hvac + if self.compressor { 0.05 } else { 0.0 };
        let coasting = in_gear && throttle < 0.02 && speed > 3.0;
        let load = if coasting { 0.0 } else { load.max(accessories) };
        let heat = self.heat.next(load, 45.0, 1.0 / dt.max(1e-3));
        let fan = smoothstep(0.35, 0.75, heat + (weather.celsius - 15.0) * 0.008)
            .max(if extra.cooling { 0.35 } else { 0.12 });
        let rpm = if controls.is_none() && state.engine_rpm <= 0.0 && !extra.engine_off {
            guess_rpm(speed)
        } else {
            state.engine_rpm
        };
        if let Some(e) = &mut self.engine {
            let (gasoline, power) = match &spec.powertrain {
                Powertrain::Diesel { engine, power, .. }
                | Powertrain::DieselHybrid { engine, power, .. } => {
                    (engine.contains("gasoline"), *power)
                }
                _ => (false, 209_000.0),
            };
            // Coaches bury the engine in insulation.
            let bigger = 10.0 * (power / 209_000.0).log10()
                - if spec.class == VehicleClass::Coach {
                    5.0
                } else {
                    0.0
                };
            e.stem.params.set(EngineParams {
                rpm,
                load,
                fan,
                cylinders: if gasoline { 8 } else { 6 },
                kind: if gasoline {
                    EngineKind::Gasoline
                } else {
                    EngineKind::Diesel
                },
                spl: if gasoline {
                    (68.0, 92.0)
                } else {
                    (81.0 + bigger, 96.0 + bigger)
                },
            });
        }
        if let (Some(g), Powertrain::Diesel { final_drive, .. }) =
            (&mut self.gearbox, &spec.powertrain)
        {
            let retarder = extra.retarder.unwrap_or(if speed > 2.5 && !self.rail {
                brake * 0.85
            } else {
                0.0
            });
            g.stem.params.set(GearboxParams {
                engine_rpm: rpm,
                shaft: wheel_turns * final_drive,
                torque: load,
                retarder,
                gear: state.gear_number,
            });
        }
        let (drive, ratio) = match (spec.class, &spec.powertrain) {
            (VehicleClass::CommuterRail, _) => (Drive::Emu, 4.3),
            // The SD-100 has DC motors, and the SD-160 has AC motors.
            (VehicleClass::LightRail, Powertrain::ElectricRail { power, .. })
                if *power < 400_000.0 =>
            {
                (Drive::Chopper, 5.7)
            }
            (VehicleClass::LightRail, _) => (Drive::Inverter, 5.7),
            _ => (Drive::Bus, 17.0),
        };
        let effort = throttle.max(if speed > 1.0 { brake } else { 0.0 });
        for m in &mut self.motors {
            m.stem.params.set(MotorParams {
                kind: drive,
                speed: wheel_turns * ratio,
                effort,
                active: effort > 0.02 && (speed > STOPPED || throttle > 0.0),
            });
        }

        // Wheels.
        let lateral = state.lateral_acceleration.abs();
        let locked = state.wheel_slip && brake > 0.3;
        let slip = if locked {
            1.0
        } else {
            {
                let scrub = extra
                    .tire_scrub
                    .map_or(smoothstep(3.2, 5.5, lateral), |v| smoothstep(0.4, 2.5, v));
                scrub.max(if state.wheel_slip { 0.6 } else { 0.0 })
            }
        };
        let first = spec.axles.first().map_or(0.0, |a| a.offset);
        let skipped = spec.axles.len() - self.tires.len().min(spec.axles.len());
        let crowd = 10.0 * (1.0 + skipped as f32).log10();
        let axles = spec.axles.iter().enumerate().skip(skipped);
        for (t, (i, a)) in self.tires.iter_mut().zip(axles) {
            let turned = match (state.wheel_rotation.get(i), last.wheels.get(i)) {
                (Some(now), Some(before)) => (now - before) * a.wheel_radius / dt.max(1e-3),
                _ => state.speed,
            };
            let spin = turned.abs() - speed;
            let sliding = state.wheel_slip || extra.abs_active;
            t.stem.params.set(TireParams {
                speed: state.speed,
                surface: extra.pavement,
                wetness: weather.wetness,
                roughness: extra.roughness,
                slip: if sliding {
                    slip.max(smoothstep(0.5, 3.0, spin.abs()))
                } else {
                    slip
                },
                spin: if sliding { spin } else { 0.0 },
                joints: extra.joints,
                offset: a.offset - first,
                gain: crowd + if a.dual { 1.5 } else { 0.0 },
            });
        }
        let curvature = extra.curvature.map_or(
            if speed > 1.0 {
                lateral / (speed * speed)
            } else {
                0.0
            },
            f32::abs,
        );
        let track_brake = extra.track_brakes
            || spec.class == VehicleClass::LightRail
                && controls.is_some_and(|c| c.emergency_brake)
                && speed > 0.1;
        for (t, g) in &mut self.trucks {
            t.stem.params.set(TruckParams {
                speed: state.speed,
                curve: smoothstep(1.0 / 220.0, 1.0 / 32.0, curvature),
                wetness: weather.wetness,
                roughness: extra.roughness,
                embedded: extra.embedded_track,
                joints: extra.joints,
                switches: extra.switches,
                offset: g.center,
                wheelbase: g.wheelbase,
                track_brake: if track_brake { 1.0 } else { 0.0 },
                sliding: locked,
                gain: if spec.class == VehicleClass::CommuterRail {
                    3.0
                } else {
                    0.0
                },
            });
        }
        if let Some(p) = &mut self.pantograph {
            p.stem.params.set(PantographParams {
                speed: state.speed,
                current: extra.line_current.unwrap_or(throttle),
                ice: smoothstep(1.0, -6.0, weather.celsius) * 0.7 + 0.3 * weather.wetness,
                live: extra.pantograph,
            });
        }

        // Air.
        let pressure = state.air_pressure[0];
        let rising = (pressure - last.air) / dt.max(1e-3);
        let pumping = extra.compressor.unwrap_or(if self.compressor {
            rising > -0.02
        } else {
            rising > 0.15
        });
        if self.compressor && !pumping {
            self.purges += 1;
        }
        self.compressor = pumping;
        let parked = controls.is_some_and(|c| c.parking_brake);
        match self.park.replace(parked) {
            Some(false) if parked => self.park_set += 1,
            Some(true) if !parked => self.park_released += 1,
            _ => {}
        }
        let kneeling = (state.kneel - last.kneel) / dt.max(1e-3);
        // The plate of a light rail car has no motor.
        let powered = f32::from(u8::from(self.ramp.is_some()));
        let ramping = powered * (state.ramp - last.ramp) / dt.max(1e-3);
        if let Some(a) = &mut self.air {
            a.stem.params.set(AirParams {
                compressor: self.compressor,
                strokes: if rpm > 0.0 { rpm / 60.0 } else { 14.0 },
                purges: self.purges,
                park_set: self.park_set,
                park_released: self.park_released,
                brake,
                abs: extra.abs_active,
                kneel: (kneeling * 4.0).clamp(-1.0, 1.0),
            });
        }

        // Doors and ramp.
        for (d, (position, door)) in self
            .doors
            .iter_mut()
            .zip(state.doors.iter().zip(&spec.doors))
        {
            let kind = if self.rail || matches!(door.kind, DoorKind::Folding) {
                Mover::ElectricDoor
            } else {
                Mover::AirDoor
            };
            d.stem.params.set(MoverParams {
                kind,
                position: *position,
            });
        }
        for (b, position) in self.bays.iter_mut().zip(&state.luggage_doors) {
            b.stem.params.set(MoverParams {
                kind: Mover::BayDoor,
                position: *position,
            });
        }
        if let Some(r) = &mut self.ramp {
            r.stem.params.set(MoverParams {
                kind: Mover::Ramp,
                position: state.ramp,
            });
        }
        let commanded = controls.map(|c| c.doors_open.clone()).unwrap_or_default();
        let closing = last
            .doors_commanded
            .iter()
            .zip(&commanded)
            .any(|(was, now)| *was && !now);
        self.door_warning = if closing { 1.3 } else { self.door_warning - dt };
        self.warning.stem.params.set(if ramping.abs() > 0.01 {
            AlarmParams {
                hz: 2750.0,
                period: 0.34,
                duty: 0.5,
                spl: 78.0,
            }
        } else if kneeling.abs() > 0.01 {
            AlarmParams {
                hz: 2750.0,
                period: 0.8,
                duty: 0.5,
                spl: 78.0,
            }
        } else if self.rail && self.door_warning > 0.0 {
            AlarmParams {
                hz: 1560.0,
                period: 0.26,
                duty: 0.55,
                spl: 76.0,
            }
        } else {
            AlarmParams::default()
        });
        if let Some(b) = &mut self.backup {
            let on = gear == Gear::Reverse;
            b.stem.params.set(AlarmParams {
                hz: if on { 1250.0 } else { 0.0 },
                period: 1.0,
                duty: 0.5,
                spl: 95.0,
            });
        }
        self.condenser.stem.params.set(FanParams {
            speed: if extra.cooling {
                0.9
            } else if self.rail {
                0.45
            } else {
                0.0
            },
            cooling: extra.cooling,
            spl: if self.rail { 74.0 } else { 70.0 },
            pitch: 236.0,
        });

        // Signals.
        let blast = self.crossing.update(extra.crossing_signal, dt);
        self.horn.stem.params.set(HornParams {
            kind: match spec.class {
                VehicleClass::LightRail => HornKind::LightRail,
                VehicleClass::CommuterRail => HornKind::Chime,
                _ => HornKind::Bus,
            },
            on: !extra.trailing && (blast || controls.is_some_and(|c| c.horn)),
        });
        // Trains without controls ring for themselves.
        let doors = state.doors.iter().copied().fold(0.0, f32::max);
        let leaving = self.departure.update(doors, dt)
            && controls.is_none()
            && spec.class == VehicleClass::LightRail;
        self.bell.stem.params.set(BellParams {
            kind: match spec.class {
                VehicleClass::LightRail if spec.id == "siemens-sd100" => BellKind::Sd100,
                VehicleClass::LightRail => BellKind::Sd160,
                VehicleClass::CommuterRail => BellKind::Train,
                _ => BellKind::Bus,
            },
            on: !extra.trailing && (leaving || controls.is_some_and(|c| c.bell)),
        });

        let shake = state
            .suspension
            .iter()
            .zip(&last.suspension)
            .map(|(a, b)| ((a - b) / dt.max(1e-3)).abs())
            .fold(0.0, f32::max)
            // Rail cars and simplified traffic have no suspension data.
            .max(speed * 0.0022 * (1.0 + 3.0 * extra.roughness));
        if let Some(c) = &mut self.cabin {
            let set_fan = FanParams {
                speed: extra.hvac,
                cooling: false,
                spl: 76.0,
                pitch: 318.0,
            };
            c.fan.stem.params.set(set_fan);
            let capacity = (spec.seats + spec.standees).max(1) as f32;
            c.rattle.stem.params.set(RattleParams {
                shake,
                rpm: if self.engine.is_some() { rpm } else { 0.0 },
                twist: (state.lateral_acceleration - last.lateral) / dt.max(1e-3) * 0.05,
                occupancy: (extra.passengers as f32 / capacity).min(1.0),
                age: if self.rail { 0.35 } else { extra.wear },
            });
            let (rate, pause) = match controls.map_or(Wipers::Off, |c| c.wipers) {
                Wipers::Off => (0.0, 0.0),
                Wipers::Intermittent => (1.1, 4.0),
                Wipers::Low => (1.1, 0.15),
                Wipers::High => (1.9, 0.0),
            };
            c.wiper.stem.params.set(WiperParams {
                rate,
                pause,
                water: weather.rain.max(weather.wetness * 0.4),
            });
            let on = !self.rail && controls.is_some_and(|c| c.blinker != Blinker::Off);
            c.clicker.stem.params.set(ClickerParams { on });
            let low =
                has_air_gauge(spec) && state.air_pressure[0].min(state.air_pressure[1]) < 60.0;
            c.buzzer.stem.params.set(AlarmParams {
                hz: if low { 2050.0 } else { 0.0 },
                period: 1.0,
                duty: 1.0,
                spl: 74.0,
            });
            let rain = weather.rain;
            c.roof_rain.stem.params.set(RainParams {
                rate: rain,
                on: Shelter::Roof,
            });
            let driven = rain * (1.0 + speed * 0.06);
            c.glass_rain.stem.params.set(RainParams {
                rate: driven.min(1.6),
                on: Shelter::Windshield,
            });
            let through = weather.wind * 0.6;
            c.wind.stem.params.set(WindParams {
                speed: (speed + through) * 0.72,
                gusts: 0.25,
            });
            // Riders talk more in a crowd, and over the noise.
            let talkers = extra.passengers as f32 * 0.22;
            set_murmurs(&mut c.loops, talkers, 2.0 * (speed / 15.0).min(1.0));
        }

        // Positions.
        let joint = if self.rail { None } else { spec.articulation };
        let world = |local: DVec3| {
            body_point(
                state.position,
                state.orientation,
                joint,
                state.articulation,
                local,
            )
        };
        let id = Some(self.id);
        self.each_stem(&mut |source, local| mixer.locate(source, world(local), id));
        // Ceiling speakers and the crowd are all around: use the nearest.
        let nearest = listener_x.clamp(-(spec.length as f64) + 1.0, -1.2);
        if let Some((e, local)) = &mut self.interior_pa {
            local.x = nearest - 0.6;
            mixer.locate(e, world(*local), id);
        }
        for (e, local) in self.exterior_pa.iter_mut().chain(&mut self.radio) {
            mixer.locate(e, world(*local), id);
        }
        if let Some(m) = self.cabin.as_mut().and_then(|c| c.murmur.as_mut()) {
            let back = (nearest - 2.5).max(-(spec.length as f64) + 1.0);
            mixer.locate(
                m,
                world(DVec3::new(back, 0.0, spec.floor_height as f64 + 1.2)),
                id,
            );
        }

        self.last = Some(Last {
            kneel: state.kneel,
            ramp: state.ramp,
            air: pressure,
            lateral: state.lateral_acceleration,
            suspension: state.suspension.clone(),
            wheels: state.wheel_rotation.clone(),
            doors_commanded: commanded,
        });
    }

    fn each_stem(&mut self, f: &mut dyn FnMut(&mut dyn Source, DVec3)) {
        macro_rules! visit {
            ($($group:expr),* $(,)?) => {$( $group.each(f); )*};
        }
        visit!(
            self.engine,
            self.gearbox,
            self.motors,
            self.tires,
            self.pantograph,
            self.air,
            self.doors,
            self.ramp,
            self.bays,
            self.condenser,
            self.horn,
            self.bell,
            self.warning,
            self.backup,
        );
        for (truck, _) in &mut self.trucks {
            truck.each(f);
        }
        if let Some(c) = &mut self.cabin {
            visit!(
                c.fan,
                c.rattle,
                c.wiper,
                c.clicker,
                c.buzzer,
                c.roof_rain,
                c.glass_rain,
                c.wind
            );
        }
    }
}

/// Stems, however many the vehicle has.
trait Group {
    fn each(&mut self, f: &mut dyn FnMut(&mut dyn Source, DVec3));
}

impl<S: Synth> Group for Placed<S> {
    fn each(&mut self, f: &mut dyn FnMut(&mut dyn Source, DVec3)) {
        f(&mut self.stem, self.local);
    }
}

impl<G: Group> Group for Option<G> {
    fn each(&mut self, f: &mut dyn FnMut(&mut dyn Source, DVec3)) {
        self.iter_mut().for_each(|g| g.each(f));
    }
}

impl<G: Group> Group for Vec<G> {
    fn each(&mut self, f: &mut dyn FnMut(&mut dyn Source, DVec3)) {
        self.iter_mut().for_each(|g| g.each(f));
    }
}

/// How open the listener's vehicle is to the outside.
pub(crate) fn shell(input: &VehicleInput, listener_x: f64, place: Place) -> Shell {
    let doors: f32 = input
        .state
        .doors
        .iter()
        .zip(&input.spec.doors)
        .map(|(open, d)| {
            let away = (listener_x + d.offset as f64).abs() as f32;
            open / (1.0 + away * 0.25)
        })
        .sum();
    let window = match place {
        Place::Cab(_) => input.details.cab_window,
        _ => input.details.windows_open,
    };
    Shell {
        open: (doors * 0.9 + window * 0.7).min(1.0),
    }
}

fn has_air_gauge(spec: &VehicleSpec) -> bool {
    !matches!(
        spec.class,
        VehicleClass::LightRail | VehicleClass::CommuterRail | VehicleClass::Cutaway
    )
}

fn guess_rpm(speed: f32) -> f32 {
    let mut rpm = 700.0 + speed * 330.0;
    while rpm > 1650.0 {
        rpm *= 0.72;
    }
    rpm.max(700.0)
}

/// Pairs neighboring axles into trucks.
fn trucks(axles: &[Axle]) -> Vec<TruckGroup> {
    axles
        .chunks(2)
        .map(|pair| {
            let (a, b) = (pair[0], pair[pair.len() - 1]);
            TruckGroup {
                center: (a.offset + b.offset) / 2.0,
                wheelbase: b.offset - a.offset,
                driven: a.driven || b.driven,
            }
        })
        .collect()
}
