//! A vehicle which stands still, so that the player can look around and try
//! the doors.

use std::sync::Arc;

use glam::{DQuat, DVec3, Vec3};
use rtd_core::vehicle::{
    Controls, Door, Gear, MobilityAid, VehicleClass, VehicleSpec, VehicleState,
};
use rtd_physics::{BusConfig, DoorLeaf};
use rtd_render::{Scene, Uploader};
use rtd_vehicles::{Animator, Identity, Placed, Pose, Signals};

use super::View;
use super::consist::Car;
use super::displays::{Lapse, Signs};
use super::numbered;
use super::shop::Product;
use crate::sim::is_rail;

/// Seconds for which the player looks at one livery before the finest paint is
/// worth the work.
const REST: f32 = 0.35;
/// Vehicles to keep for the next look: the player's, and those of traffic.
const KEEP: [usize; 2] = [1, 12];
/// Seconds to swing up the luggage doors.
const BAYS: f32 = 1.6;

/// One vehicle with one livery.
#[derive(Clone, Debug)]
pub struct Outfit {
    pub spec: Arc<VehicleSpec>,
    /// Id of the livery.
    pub livery: String,
    /// Fleet number of each car.
    pub numbers: Vec<u32>,
}

impl PartialEq for Outfit {
    fn eq(&self, other: &Self) -> bool {
        self.spec.id == other.spec.id
            && self.livery == other.livery
            && self.numbers == other.numbers
    }
}

/// What the player tries out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tries {
    pub doors: bool,
    /// The ramp or the lift.
    pub ramp: bool,
    pub kneel: bool,
    pub lights: bool,
    /// Doors of the luggage bays.
    pub bays: bool,
}

impl Tries {
    /// What a type of vehicle has.
    pub fn of(spec: &VehicleSpec) -> Self {
        Self {
            doors: true,
            ramp: spec.doors.iter().any(boards),
            kneel: !is_rail(spec.class) && spec.class != VehicleClass::Cutaway,
            lights: true,
            bays: !spec.luggage_doors.is_empty(),
        }
    }
}

fn boards(door: &Door) -> bool {
    door.mobility_aid.is_some()
}

fn toward(value: &mut f32, on: bool, step: f32) {
    *value += (f32::from(u8::from(on)) - *value).clamp(-step, step);
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Doors, ramp, and suspension, which stay as they are when the livery changes.
struct Motion {
    limits: BusConfig,
    leaves: Vec<DoorLeaf>,
    state: VehicleState,
    controls: Controls,
    kneel: f32,
    bays: f32,
    tries: Tries,
    moving: bool,
}

impl Motion {
    fn new(spec: &VehicleSpec) -> Self {
        Self {
            limits: BusConfig::for_spec(spec),
            leaves: spec.doors.iter().map(DoorLeaf::new).collect(),
            state: VehicleState {
                doors: vec![0.0; spec.doors.len()],
                luggage_doors: vec![0.0; spec.luggage_doors.len()],
                wheel_rotation: vec![0.0; spec.axles.len()],
                suspension: vec![0.0; spec.axles.len()],
                engine_rpm: 700.0,
                air_pressure: [118.0, 108.0],
                ..VehicleState::default()
            },
            controls: Controls {
                doors_open: vec![false; spec.doors.len()],
                luggage_doors_open: vec![false; spec.luggage_doors.len()],
                parking_brake: true,
                gear: Gear::Neutral,
                ..Controls::default()
            },
            kneel: 0.0,
            bays: 0.0,
            tries: Tries::default(),
            moving: false,
        }
    }

    /// What moves slowly.
    fn poses(&self) -> [f32; 4] {
        let doors = self.state.doors.iter().sum();
        [doors, self.state.ramp, self.kneel, self.bays]
    }

    fn step(&mut self, spec: &VehicleSpec, tries: Tries, dt: f32) {
        let before = self.poses();
        let ready = |(d, leaf): (&Door, &DoorLeaf)| boards(d) && leaf.fully_open();
        let ready = spec.doors.iter().zip(&self.leaves).any(ready);
        let s = &mut self.state;
        toward(
            &mut s.ramp,
            tries.ramp && ready,
            dt / self.limits.ramp_time as f32,
        );
        let rail = is_rail(spec.class);
        for (i, (d, leaf)) in spec.doors.iter().zip(&mut self.leaves).enumerate() {
            // The door of a lift serves the lift alone.
            let riders = d.mobility_aid != Some(MobilityAid::Lift);
            let open = tries.doors && riders && (!rail || d.right_side)
                || boards(d) && (tries.ramp || s.ramp > 0.0);
            s.doors[i] = leaf.step(open, f64::from(dt));
            self.controls.doors_open[i] = open;
        }
        toward(&mut self.bays, tries.bays, dt / BAYS);
        for (i, d) in spec.luggage_doors.iter().enumerate() {
            let open = tries.bays && d.right_side;
            self.controls.luggage_doors_open[i] = open;
            s.luggage_doors[i] = if d.right_side { ease(self.bays) } else { 0.0 };
        }
        let time = if tries.kneel {
            self.limits.kneel_time
        } else {
            self.limits.raise_time
        };
        toward(&mut self.kneel, tries.kneel, dt / time as f32);
        s.kneel = self.kneel;
        if let Some((front, rear)) = ends(spec) {
            let slope = self.drop() / (rear - front);
            for (x, a) in self.state.suspension.iter_mut().zip(&spec.axles) {
                *x = slope * (rear - a.offset);
            }
        }
        let c = &mut self.controls;
        c.kneel = tries.kneel;
        c.ramp = tries.ramp;
        c.headlights = tries.lights;
        c.interior_lights = tries.lights;
        self.moving = self.tries != tries || self.poses() != before;
        self.tries = tries;
    }

    /// Meters by which the front axle's suspension has sunk.
    fn drop(&self) -> f32 {
        ease(self.kneel) * self.limits.kneel_drop as f32
    }

    /// Where the body is, given the place at ride height.
    fn body(&self, spec: &VehicleSpec, (p, q): (DVec3, DQuat)) -> (DVec3, DQuat) {
        let Some((front, rear)) = ends(spec) else {
            return (p, q);
        };
        let slope = f64::from(self.drop() / (rear - front));
        let down = DVec3::NEG_Z * slope * f64::from(rear);
        (p + q * down, q * DQuat::from_rotation_y(slope))
    }
}

/// Distances of the first and the last axle behind the front.
fn ends(spec: &VehicleSpec) -> Option<(f32, f32)> {
    let (a, b) = (spec.axles.first()?.offset, spec.axles.last()?.offset);
    (b > a).then_some((a, b))
}

struct Unit {
    car: Car,
    product: Arc<Product>,
    placed: Placed,
    animator: Animator,
    signals: Signals,
    signs: Signs,
    pose: Pose,
}

impl Unit {
    fn new(
        product: Arc<Product>,
        who: &Identity,
        spec: &VehicleSpec,
        car: Car,
        up: &Uploader,
        scene: &mut Scene,
    ) -> Self {
        let model = &product.model;
        let mut signals = Signals::default();
        car.equip(spec, &mut signals);
        Self {
            car,
            placed: Placed::new(
                model,
                &product.uploaded,
                up,
                scene,
                Default::default(),
                0,
                who,
            ),
            animator: Animator::new(model),
            signals,
            signs: Signs::new(spec.class),
            pose: Pose::default(),
            product,
        }
    }
}

struct Shown {
    outfit: Outfit,
    /// Whether this is the model which the player drives.
    fine: bool,
    units: Vec<Unit>,
}

/// Where the vehicle stands, and what the signs and the lamps depend on.
pub struct Place<'a> {
    /// The leading end of each car.
    pub cars: &'a [(DVec3, DQuat)],
    pub sign: Option<(&'a str, &'a str)>,
    /// Daylight from 0 to 1.
    pub ambient: f32,
}

#[derive(Default)]
pub struct Exhibit {
    pub tries: Tries,
    /// Waits for the finest version of another livery, e.g., because only that
    /// one has a cab.
    pub patient: bool,
    motion: Option<Motion>,
    /// What the player asked for last, and for how many seconds.
    wanted: Option<(Outfit, f32)>,
    shown: Option<Shown>,
}

impl Exhibit {
    /// Whether the scene has a vehicle.
    pub fn ready(&self) -> bool {
        self.shown.is_some()
    }

    /// Whether the scene has the vehicle which the player asked for, in the
    /// finest version.
    pub fn done(&self) -> bool {
        let wanted = self.wanted.as_ref().map(|w| &w.0);
        self.shown
            .as_ref()
            .is_some_and(|s| s.fine && Some(&s.outfit) == wanted)
    }

    /// Whether the vehicle is done, and stands still.
    pub fn settled(&self) -> bool {
        self.done() && self.motion.as_ref().is_some_and(|m| !m.moving)
    }

    pub fn spec(&self) -> Option<&VehicleSpec> {
        self.shown.as_ref().map(|s| &*s.outfit.spec)
    }

    /// The operator's eye, in the first car's coordinates, once there is a cab.
    pub fn eye(&self) -> Option<Vec3> {
        let shown = self.shown.as_ref().filter(|s| s.fine)?;
        Some(shown.units.first()?.product.model.eye)
    }

    /// Where the first car's body is, given the place where the car stands.
    pub fn body(&self, at: (DVec3, DQuat)) -> (DVec3, DQuat) {
        match (&self.shown, &self.motion) {
            (Some(s), Some(m)) if !is_rail(s.outfit.spec.class) => m.body(&s.outfit.spec, at),
            _ => at,
        }
    }

    /// Shows in the mirrors what an eye sees there, or leaves them blank.
    pub fn mirrors(&self, scene: &mut Scene, eye: Option<DVec3>) {
        let unit = self.shown.as_ref().and_then(|s| s.units.first());
        scene.views = match unit.zip(eye) {
            Some((u, eye)) => u.placed.views(&u.product.model, scene, eye),
            None => Vec::new(),
        };
    }

    /// Moves what moves, and changes the vehicle once `outfit` is ready.  `next`
    /// lists what the player may look at soon.
    pub fn update(
        &mut self,
        view: &mut View,
        outfit: &Outfit,
        next: &[Outfit],
        place: &Place<'_>,
        dt: f32,
    ) {
        match &mut self.wanted {
            Some((w, rested)) if *w == *outfit => *rested += dt,
            w => *w = Some((outfit.clone(), 0.0)),
        }
        let rested = self.wanted.as_ref().map_or(0.0, |w| w.1);
        self.dress(view, outfit, rested, next);
        let Some(shown) = &mut self.shown else { return };
        let spec = shown.outfit.spec.clone();
        let motion = self.motion.get_or_insert_with(|| Motion::new(&spec));
        motion.step(&spec, self.tries, dt);
        let flat = f32::from(u8::from(motion.state.ramp > 0.95));
        let up = view.palette.uploader().clone();
        let scene = &mut view.scene;
        for (u, &at) in shown.units.iter_mut().zip(place.cars) {
            let (p, q) = if is_rail(spec.class) {
                at
            } else {
                motion.body(&spec, at)
            };
            let model = &u.product.model;
            let outer = u.signals.readings.entry("lift.outer".into()).or_default();
            *outer += (flat - *outer).clamp(-dt / 0.8, dt / 0.8);
            let state = u.car.state(&spec, &motion.state);
            u.pose = u
                .animator
                .update(model, &state, &motion.controls, &u.signals, dt);
            u.placed.update(scene, u.car.place(&spec, p, q), &u.pose);
            let lapse = Lapse {
                dt,
                ambient: place.ambient,
            };
            u.signs.update(scene, place.sign, &u.placed, &up, lapse);
        }
        if let Some(u) = shown.units.first() {
            scene.windshield = rtd_render::Windshield {
                size: u.product.model.windshield,
                wipers: u.pose.wipers,
            };
        }
    }

    /// Changes the vehicle as soon as a better one is ready.
    fn dress(&mut self, view: &mut View, outfit: &Outfit, rested: f32, next: &[Outfit]) {
        let shown = self.shown.as_ref().filter(|s| s.outfit == *outfit);
        if shown.is_some_and(|s| s.fine) {
            if !view.shop.building(false)
                && let Some(o) = next.iter().take(KEEP[1] - 2).find(|o| !known(view, o))
            {
                products(view, o, false);
            }
            return;
        }
        let coarse = shown.is_some();
        let same = |s: &Shown| s.outfit.spec.id == outfit.spec.id;
        let waits = self.patient && self.shown.as_ref().is_some_and(same);
        let fine = (waits || rested > REST)
            .then(|| products(view, outfit, true))
            .flatten();
        let made = match fine {
            Some(p) => Some((p, true)),
            None if coarse || waits => None,
            None => products(view, outfit, false).map(|p| (p, false)),
        };
        let Some((products, fine)) = made else { return };
        let another = self
            .shown
            .as_ref()
            .is_none_or(|s| s.outfit.spec.id != outfit.spec.id);
        if another {
            self.motion = None;
            let has = Tries::of(&outfit.spec);
            let t = &mut self.tries;
            t.ramp &= has.ramp;
            t.kneel &= has.kneel;
            t.bays &= has.bays;
        }
        self.strike(view);
        let up = view.palette.uploader().clone();
        let count = products.len();
        view.scene.label = "own vehicle";
        let units = products.into_iter().zip(&outfit.numbers).enumerate();
        let units = units
            .map(|(index, (p, &n))| {
                let car = Car { index, count };
                let who = numbered(&outfit.spec, Some(n));
                Unit::new(p, &who, &outfit.spec, car, &up, &mut view.scene)
            })
            .collect();
        self.shown = Some(Shown {
            outfit: outfit.clone(),
            fine,
            units,
        });
        view.shop.tidy(KEEP);
    }

    /// Takes the vehicle out of the scene.
    pub fn strike(&mut self, view: &mut View) {
        let Some(shown) = self.shown.take() else {
            return;
        };
        view.scene.views.clear();
        let up = view.palette.uploader().clone();
        for u in shown.units {
            u.placed.remove(&mut view.scene, &up);
        }
    }
}

fn known(view: &View, outfit: &Outfit) -> bool {
    outfit.numbers.iter().all(|&n| {
        let who = numbered(&outfit.spec, Some(n));
        view.shop
            .knows(&outfit.spec, false, &who, Some(&outfit.livery))
    })
}

/// The product for each car, once all are ready.
fn products(view: &mut View, outfit: &Outfit, player: bool) -> Option<Vec<Arc<Product>>> {
    let snow = view.scene.environment.weather.snow_cover;
    let livery = Some(outfit.livery.as_str());
    let orders: Vec<_> = outfit
        .numbers
        .iter()
        .enumerate()
        .map(|(i, &n)| {
            let who = numbered(&outfit.spec, Some(n));
            // As in a shift, only the first car has a cab.
            let cab = player && i == 0;
            view.shop.get(&outfit.spec, cab, &who, livery, snow)
        })
        .collect();
    orders.into_iter().collect()
}
