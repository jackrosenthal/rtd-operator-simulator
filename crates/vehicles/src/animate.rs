//! Moves and lights a [`VehicleModel`] to match the simulation.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use glam::{Affine3A, Quat, Vec3};
use rtd_core::vehicle::{Blinker, Controls, Gear, VehicleState, Wipers};
use rtd_render::{ModelId, Scene, Wiper};

use crate::model::{Control, ControlKind, Motion, VehicleModel};
use crate::rail::controls;

/// What moves a [`Drive`].
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// 0 closed to 1 open, by index into `VehicleState::doors`.
    Door(usize),
    /// 0 latched to 1 open, by index into `VehicleState::luggage_doors`.
    LuggageDoor(usize),
    /// Ramp or lift, 0 stowed to 1 deployed.
    Ramp,
    /// Plate that the operator folds out at a door, by index, 0 folded away to 1
    /// on the high block.
    Plate(usize),
    /// Height of a lift's platform above the body origin.  While `Ramp` goes
    /// from `from` to 1, the platform moves from the height `stow` to the
    /// reading "lift".
    Lift { stow: f32, from: f32 },
    /// Rotation of an axle in radians.
    Wheel(usize),
    /// Compression of an axle's suspension in meters.
    Suspension(usize),
    /// Road-wheel angle in radians, positive to the left.
    Steer,
    /// Angle of the rear section in radians, positive to the left.
    Articulation,
    /// Instrument, by the needle's name.  See [`Animator::reading`].
    Reading(String),
    /// Position of a control on the way to where the operator set it.
    Control(String),
}

/// Motion added to a node's rest transform.
#[derive(Clone, Debug, PartialEq)]
pub enum Path {
    /// Radians about `axis` for each unit of input.
    Turn { axis: Vec3, gain: f32 },
    /// Meters for each unit of input.
    Slide(Vec3),
    /// Radians about `axis`, held at the ends of the range.
    Dial {
        axis: Vec3,
        input: [f32; 2],
        angle: [f32; 2],
    },
    /// Poses at rising inputs, blended between neighbors.
    Keys(Vec<Key>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub at: f32,
    pub shift: Vec3,
    pub turn: Quat,
}

impl Path {
    pub fn at(&self, t: f32) -> Affine3A {
        match self {
            Path::Turn { axis, gain } => Affine3A::from_axis_angle(*axis, t * gain),
            Path::Slide(v) => Affine3A::from_translation(*v * t),
            Path::Dial { axis, input, angle } => {
                let k = ((t - input[0]) / (input[1] - input[0])).clamp(0.0, 1.0);
                Affine3A::from_axis_angle(*axis, angle[0] + (angle[1] - angle[0]) * k)
            }
            Path::Keys(keys) => {
                let Some(i) = keys.iter().position(|k| k.at > t) else {
                    return keys.last().map_or(Affine3A::IDENTITY, |k| {
                        Affine3A::from_rotation_translation(k.turn, k.shift)
                    });
                };
                let b = keys[i];
                let a = keys[i.saturating_sub(1)];
                let k = if b.at > a.at {
                    ((t - a.at) / (b.at - a.at)).max(0.0)
                } else {
                    0.0
                };
                Affine3A::from_rotation_translation(
                    a.turn.slerp(b.turn, k),
                    a.shift.lerp(b.shift, k),
                )
            }
        }
    }
}

/// Binds a node to an input.  Several drives of one node apply in order.
#[derive(Clone, Debug)]
pub struct Drive {
    pub node: usize,
    pub input: Input,
    pub path: Path,
}

/// What the model shows beyond `VehicleState` and `Controls`.
#[derive(Clone, Debug, Default)]
pub struct Signals {
    pub stop_requested: bool,
    /// Positions of cab controls that the simulation does not read, from 0
    /// to 1, by control name.
    pub switches: HashMap<String, f32>,
    /// Overrides lamps, by node name, from 0 to 1.
    pub lamps: HashMap<String, f32>,
    /// Overrides instruments, by needle name, in the gauge's unit.
    pub readings: HashMap<String, f32>,
}

/// Placement and lighting of every node for one frame.
#[derive(Clone, Debug, Default)]
pub struct Pose {
    /// Transforms relative to the parent, one per node.
    pub local: Vec<Affine3A>,
    /// Lamp nodes and brightness, from 0 to 1.
    pub lamps: Vec<(usize, f32)>,
    pub wipers: [Option<Wiper>; 2],
}

impl Pose {
    pub fn apply(&self, scene: &mut Scene, id: ModelId) {
        for (i, xf) in self.local.iter().enumerate() {
            scene.set_node(id, i, *xf);
        }
        for &(node, level) in &self.lamps {
            if let Some(i) = scene.node_instance(id, node) {
                scene.instance_mut(i).emissive = level;
            }
        }
    }

    /// Transforms relative to the vehicle, one per node.
    pub fn world(&self, model: &VehicleModel) -> Vec<Affine3A> {
        let mut out: Vec<Affine3A> = Vec::with_capacity(self.local.len());
        for (n, local) in model.nodes.iter().zip(&self.local) {
            out.push(n.parent.map_or(*local, |p| out[p] * *local));
        }
        out
    }

    pub fn lamp(&self, node: usize) -> f32 {
        self.lamps
            .iter()
            .find(|(n, _)| *n == node)
            .map_or(0.0, |(_, l)| *l)
    }
}

/// Holds what carries over between frames: flashers, wipers, and the
/// positions of switches on the way to where the operator set them.
#[derive(Clone, Debug)]
pub struct Animator {
    lamps: Vec<usize>,
    positions: Vec<f32>,
    flasher: f32,
    wiper: f32,
    rest: Vec<Affine3A>,
}

const FLASH: f32 = 0.70;
/// Height of a lift's platform on level ground.
const LOWERED: f32 = 0.06;
const MPH: f32 = 2.236_936;
/// Travel per second of the operator's barrier, whose latch opens first, and
/// of a cab door.
const DOOR: f32 = 0.6;

impl Animator {
    pub fn new(model: &VehicleModel) -> Self {
        Self {
            lamps: (0..model.nodes.len())
                .filter(|&i| model.nodes[i].name.starts_with("lamp."))
                .collect(),
            positions: vec![f32::NAN; model.controls.len()],
            flasher: 0.0,
            wiper: 0.0,
            rest: model.nodes.iter().map(|n| n.local).collect(),
        }
    }

    pub fn update(
        &mut self,
        model: &VehicleModel,
        state: &VehicleState,
        controls: &Controls,
        signals: &Signals,
        dt: f32,
    ) -> Pose {
        self.flasher = if controls.blinker == Blinker::Off {
            0.0
        } else {
            (self.flasher + dt / FLASH).fract()
        };
        let mut local = self.rest.clone();
        for (c, at) in model.controls.iter().zip(&mut self.positions) {
            let goal = control_position(&c.name, controls, signals);
            // Pedals and the wheel follow the operator; switches snap over.
            let rate = match c.kind {
                ControlKind::Analog => f32::INFINITY,
                _ if matches!(c.name.as_str(), "barrier" | "cab_door") => DOOR,
                _ => 9.0,
            };
            *at = if at.is_nan() || rate.is_infinite() {
                goal
            } else {
                *at + (goal - *at).clamp(-rate * dt, rate * dt)
            };
        }
        for d in &model.drives {
            let axle = |v: &[f32], i: usize| v.get(i).copied().unwrap_or(0.0);
            let t = match &d.input {
                Input::Door(i) => axle(&state.doors, *i),
                Input::LuggageDoor(i) => axle(&state.luggage_doors, *i),
                Input::Ramp => state.ramp,
                Input::Plate(i) if axle(&state.doors, *i) > 0.0 => state.ramp,
                Input::Plate(_) => 0.0,
                Input::Lift { stow, from } => {
                    let deck = signals.readings.get("lift").copied().unwrap_or(LOWERED);
                    let t = ((state.ramp - from) / (1.0 - from)).clamp(0.0, 1.0);
                    stow + (deck - stow) * t * t * (3.0 - 2.0 * t)
                }
                Input::Wheel(i) => axle(&state.wheel_rotation, *i),
                Input::Suspension(i) => axle(&state.suspension, *i),
                Input::Steer => state.steer_angle,
                Input::Articulation => state.articulation,
                Input::Reading(name) => Self::reading(name, state, signals),
                Input::Control(name) => self.position(model, name),
            };
            local[d.node] *= d.path.at(t);
        }
        for (c, at) in model.controls.iter().zip(&self.positions) {
            local[c.node] *= match c.motion {
                Motion::None => Affine3A::IDENTITY,
                Motion::Turn { axis, from, to } => {
                    Affine3A::from_axis_angle(axis, from + (to - from) * *at)
                }
                Motion::Slide(v) => Affine3A::from_translation(v * *at),
            };
        }
        let wipers = self.wipers(model, controls, &mut local, dt);
        let lamps = self
            .lamps
            .iter()
            .map(|&i| (i, self.lamp(&model.nodes[i].name, state, controls, signals)))
            .collect();
        Pose {
            local,
            lamps,
            wipers,
        }
    }

    /// Where a control stood in the last frame, from 0 to 1.
    pub fn position(&self, model: &VehicleModel, name: &str) -> f32 {
        let i = model.controls.iter().position(|c| c.name == name);
        i.map(|i| self.positions[i])
            .filter(|p| p.is_finite())
            .unwrap_or(0.0)
    }

    fn wipers(
        &mut self,
        model: &VehicleModel,
        controls: &Controls,
        local: &mut [Affine3A],
        dt: f32,
    ) -> [Option<Wiper>; 2] {
        // The phase runs from 0 to 1 over a double stroke, and then on to
        // `rest` while an intermittent wiper waits at the parked end.
        let (stroke, rest) = match controls.wipers {
            Wipers::Off => (1.4, f32::INFINITY),
            Wipers::Intermittent => (1.4, 4.0),
            Wipers::Low => (1.4, 1.0),
            Wipers::High => (0.9, 1.0),
        };
        let moving = self.wiper > 0.0 || controls.wipers != Wipers::Off;
        if moving {
            self.wiper += dt / stroke;
        }
        if controls.wipers == Wipers::Off && self.wiper >= 1.0 {
            self.wiper = 0.0;
        } else if self.wiper >= rest {
            self.wiper %= rest;
        }
        let t = 0.5 - 0.5 * (self.wiper.min(1.0) * std::f32::consts::TAU).cos();
        let mut out = [None; 2];
        for (slot, w) in out.iter_mut().zip(&model.wipers) {
            let angle = w.sweep[0] + (w.sweep[1] - w.sweep[0]) * t;
            local[w.node] *= Affine3A::from_rotation_x(FRAC_PI_2 - angle);
            *slot = Some(Wiper {
                pivot: w.pivot,
                blade: w.blade,
                angle,
            });
        }
        out
    }

    /// Value of an instrument, in the unit printed on the gauge.
    pub fn reading(name: &str, state: &VehicleState, signals: &Signals) -> f32 {
        if let Some(v) = signals.readings.get(name) {
            return *v;
        }
        let running = state.engine_rpm > 300.0;
        match name {
            "needle.speed" => state.speed.abs() * MPH,
            "needle.tach" => state.engine_rpm / 100.0,
            "needle.air.0" => state.air_pressure[0],
            "needle.air.1" => state.air_pressure[1],
            "needle.volts" => 24.6 + if running { 3.0 } else { 0.0 },
            "needle.fuel" => 0.75,
            "needle.oil" if running => 25.0 + state.engine_rpm * 0.018,
            "needle.water" => 185.0,
            _ => controls::reading(name),
        }
    }

    fn lamp(&self, name: &str, s: &VehicleState, c: &Controls, signals: &Signals) -> f32 {
        if let Some(v) = signals.lamps.get(name) {
            return *v;
        }
        let flash = self.flasher < 0.5;
        let left = matches!(c.blinker, Blinker::Left | Blinker::Hazard) && flash;
        let right = matches!(c.blinker, Blinker::Right | Blinker::Hazard) && flash;
        let low_air = s.air_pressure[0].min(s.air_pressure[1]) < 65.0;
        let doors = s.doors.iter().any(|&d| d > 0.0);
        let on = match name.strip_suffix(".rear").unwrap_or(name) {
            "lamp.low_beam" | "lamp.tail" | "lamp.marker" => c.headlights,
            n if n == "lamp.dash" || n.starts_with("lamp.needle.") => {
                // Squared, so that each step of the knob looks alike.
                return f32::from(u8::from(c.headlights)) * (1.0 - c.panel_dim).powi(2);
            }
            "lamp.high_beam" | "lamp.tell.high_beams" => c.headlights && c.high_beams,
            "lamp.turn_left" | "lamp.tell.turn.left" => left,
            "lamp.turn_right" | "lamp.tell.turn.right" => right,
            "lamp.yield" => c.blinker == Blinker::Left && flash,
            "lamp.brake" => c.brake > 0.02 || c.emergency_brake,
            "lamp.reverse" => c.gear == Gear::Reverse,
            "lamp.interior" => c.interior_lights,
            // Goes out while the doors are closed, so that the windshield does
            // not reflect the front of the cabin.
            "lamp.interior.front" => c.interior_lights && doors,
            "lamp.kneel" | "lamp.tell.kneel" => s.kneel > 0.01,
            "lamp.entry" | "lamp.tell.doors" => doors,
            "lamp.stop_requested" | "lamp.tell.stop_request" => signals.stop_requested,
            "lamp.ramp" | "lamp.tell.ramp" => s.ramp > 0.0,
            "lamp.tell.parking_brake" => c.parking_brake,
            "lamp.tell.low_air" => low_air,
            "lamp.tell.abs" => s.wheel_slip,
            "lamp.validator" => true,
            _ => match indexed(name) {
                Some(("lamp.bay", i)) => s.luggage_doors.get(i).is_some_and(|&d| d > 0.0),
                _ => return controls::lamp(name, s, c, flash),
            },
        };
        f32::from(u8::from(on))
    }
}

/// Splits a name such as `bay.2`.
fn indexed(name: &str) -> Option<(&str, usize)> {
    let (kind, i) = name.rsplit_once('.')?;
    Some((kind, i.parse().ok()?))
}

/// Where the operator holds a control, from 0 to 1.  Steering runs from full
/// left to full right.
pub fn control_position(name: &str, c: &Controls, signals: &Signals) -> f32 {
    let on = |b: bool| f32::from(u8::from(b));
    let door = |i: usize| c.doors_open.get(i).copied().unwrap_or(false);
    match name {
        "steering" => (c.steering + 1.0) * 0.5,
        "throttle" => c.throttle,
        "brake" => c.brake,
        "master" => (c.master + 1.0) * 0.5,
        "parking_brake" => on(c.parking_brake),
        "gear.r" => on(c.gear == Gear::Reverse),
        "gear.n" => on(c.gear == Gear::Neutral),
        "gear.d" => on(c.gear == Gear::Drive),
        "headlights" => on(c.headlights),
        "high_beams" => on(c.high_beams),
        "interior_lights" => on(c.interior_lights),
        "dimmer" => 1.0 - c.panel_dim,
        "wipers" => match c.wipers {
            Wipers::Off => 0.0,
            Wipers::Intermittent => 1.0 / 3.0,
            Wipers::Low => 2.0 / 3.0,
            Wipers::High => 1.0,
        },
        "hazards" => on(c.blinker == Blinker::Hazard),
        "turn.left" => on(c.blinker == Blinker::Left),
        "turn.right" => on(c.blinker == Blinker::Right),
        "stalk" => match c.blinker {
            Blinker::Left => 0.0,
            Blinker::Right => 1.0,
            _ => 0.5,
        },
        "horn" => on(c.horn),
        "bell" => on(c.bell),
        "kneel" => on(c.kneel),
        "ramp" => on(c.ramp),
        "doors" => match (door(0), door(1)) {
            (true, true) => 0.0,
            (true, false) => 1.0 / 3.0,
            (false, false) => 2.0 / 3.0,
            (false, true) => 1.0,
        },
        _ => match indexed(name) {
            Some(("door", i)) => on(door(i)),
            Some(("bay", i)) => on(c.luggage_doors_open.get(i).copied().unwrap_or(false)),
            _ => controls::position(name, c)
                .or_else(|| signals.switches.get(name).copied())
                .unwrap_or(0.0),
        },
    }
}

/// Moves a control to `position`, the reverse of [`control_position`].
/// Controls that the simulation does not read change `signals`.
pub fn operate(name: &str, position: f32, c: &mut Controls, signals: &mut Signals) {
    let on = position > 0.5;
    let set = |list: &mut Vec<bool>, i: usize, open: bool| {
        if list.len() <= i {
            list.resize(i + 1, false);
        }
        list[i] = open;
    };
    let set_gear = |c: &mut Controls, g| {
        if on {
            c.gear = g;
        }
    };
    let blink = |c: &mut Controls, b| {
        c.blinker = if on {
            b
        } else if c.blinker == b {
            Blinker::Off
        } else {
            c.blinker
        };
    };
    match name {
        "steering" => c.steering = position * 2.0 - 1.0,
        "throttle" => c.throttle = position,
        "brake" => c.brake = position,
        "master" => c.master = position * 2.0 - 1.0,
        "parking_brake" => c.parking_brake = on,
        "gear.r" => set_gear(c, Gear::Reverse),
        "gear.n" => set_gear(c, Gear::Neutral),
        "gear.d" => set_gear(c, Gear::Drive),
        "headlights" => c.headlights = on,
        "high_beams" => c.high_beams = on,
        "interior_lights" => c.interior_lights = on,
        "dimmer" => c.panel_dim = 1.0 - position,
        "wipers" => {
            c.wipers = [Wipers::Off, Wipers::Intermittent, Wipers::Low, Wipers::High]
                [(position.clamp(0.0, 1.0) * 3.0).round() as usize];
        }
        "hazards" => blink(c, Blinker::Hazard),
        "turn.left" => blink(c, Blinker::Left),
        "turn.right" => blink(c, Blinker::Right),
        "stalk" => {
            c.blinker = match position {
                p if p < 0.25 => Blinker::Left,
                p if p > 0.75 => Blinker::Right,
                _ => Blinker::Off,
            };
        }
        "horn" => c.horn = on,
        "bell" => c.bell = on,
        "kneel" => c.kneel = on,
        "ramp" => c.ramp = on,
        "doors" => {
            let open = [[true, true], [true, false], [false, false], [false, true]]
                [(position.clamp(0.0, 1.0) * 3.0).round() as usize];
            set(&mut c.doors_open, 0, open[0]);
            set(&mut c.doors_open, 1, open[1]);
        }
        _ => match indexed(name) {
            Some(("door", i)) => set(&mut c.doors_open, i, on),
            Some(("bay", i)) => set(&mut c.luggage_doors_open, i, on),
            _ => {
                controls::operate(name, position, c, signals);
                signals.switches.insert(name.into(), position);
            }
        },
    }
}

/// Finds the nearest control on a ray in vehicle coordinates.  `world` comes
/// from [`Pose::world`].
pub fn pick<'a>(
    model: &'a VehicleModel,
    world: &[Affine3A],
    origin: Vec3,
    direction: Vec3,
) -> Option<(f32, &'a Control)> {
    model
        .controls
        .iter()
        .filter_map(|c| {
            let inv = world[c.node].inverse();
            let o = inv.transform_point3(origin) - c.center;
            let d = inv.transform_vector3(direction);
            // A tiny component stands in for zero, which would give NaN.
            let safe = |v: f32| if v.abs() < 1e-9 { 1e-9 } else { v };
            let r = Vec3::new(safe(d.x), safe(d.y), safe(d.z)).recip();
            let (a, b) = ((-c.half - o) * r, (c.half - o) * r);
            let near = a.min(b).max_element();
            let far = a.max(b).min_element();
            (far >= near.max(0.0)).then_some((near.max(0.0), c))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_blend_between_neighbors_and_hold_at_the_ends() {
        let key = |at, x| Key {
            at,
            shift: Vec3::X * x,
            turn: Quat::IDENTITY,
        };
        let path = Path::Keys(vec![key(0.0, 0.0), key(0.25, 1.0), key(1.0, 4.0)]);
        for (t, x) in [
            (-1.0, 0.0),
            (0.0, 0.0),
            (0.125, 0.5),
            (0.625, 2.5),
            (1.0, 4.0),
            (2.0, 4.0),
        ] {
            assert!((path.at(t).translation.x - x).abs() < 1e-5, "at {t}");
        }
    }

    #[test]
    fn operating_a_control_reads_back() {
        let (mut c, mut s) = (Controls::default(), Signals::default());
        for name in ["wipers", "doors"] {
            for k in 0..4 {
                let at = k as f32 / 3.0;
                operate(name, at, &mut c, &mut s);
                assert_eq!(control_position(name, &c, &s), at, "{name}");
            }
        }
        operate("hazards", 1.0, &mut c, &mut s);
        operate("turn.left", 0.0, &mut c, &mut s);
        assert_eq!(c.blinker, Blinker::Hazard);
        operate("fan", 0.5, &mut c, &mut s);
        assert_eq!(control_position("fan", &c, &s), 0.5);
    }

    #[test]
    fn wipers_finish_the_stroke_before_parking() {
        let mut m = VehicleModel::default();
        let node = m.node("wiper", None, Affine3A::IDENTITY);
        m.wipers.push(crate::model::WiperSpec {
            node,
            pivot: glam::Vec2::ZERO,
            blade: [0.1, 0.9],
            sweep: [0.0, 1.0],
        });
        let mut a = Animator::new(&m);
        let mut step = |w: Wipers, n: usize| {
            let c = Controls {
                wipers: w,
                ..Default::default()
            };
            let mut angle = 0.0;
            for _ in 0..n {
                let p = a.update(&m, &VehicleState::default(), &c, &Signals::default(), 0.1);
                angle = p.wipers[0].expect("wiper").angle;
            }
            angle
        };
        assert!(step(Wipers::Low, 5) > 0.5);
        assert!(step(Wipers::Off, 2) > 0.5);
        assert_eq!(step(Wipers::Off, 10), 0.0);
    }
}
