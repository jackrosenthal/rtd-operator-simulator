//! Vehicles in a scene.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use glam::{Affine3A, DQuat, DVec3, Vec3};
use rtd_render::{
    GlassRain, Instance, InstanceId, Light, LightId, LightKind, Lod, Mark, Material, MaterialId,
    MeshData, MeshHandle, Pattern, Scene, Shading, Transform, Uploader, kelvin, srgb,
};

use super::figure::{self, LOOKS};
use super::styles::{VARIANTS, parks};
use super::{Lamp, Rim, SHINY, SIZES, Section, Shape, Spot, TAPE, art, mesh, parked, wheel};
use crate::build::Builder;
use crate::canvas::Uv;
use crate::palette::{self, Mat};

/// Parts of vehicles farther away stand still.
const LIVELY: f32 = 110.0;
/// Headlamps farther away light no pavement.
const BEAMS: f32 = 90.0;
const GLOW: f32 = 40.0;

/// Style, and radius and width in millimeters.
type WheelKey = (Rim, u32, u32);

/// Meshes and materials of every variant, for any number of vehicles.
pub struct Fleet {
    up: Uploader,
    materials: Vec<MaterialId>,
    signs: Vec<Uv>,
    plates: Vec<MeshHandle>,
    wheels: Mutex<HashMap<WheelKey, MeshHandle>>,
    drivers: Mutex<HashMap<i32, Vec<MeshHandle>>>,
    ready: Vec<OnceLock<(Vec<Section>, Mark)>>,
}

fn materials(
    up: &Uploader,
    plates: rtd_render::TextureId,
    signs: rtd_render::TextureId,
) -> Vec<MaterialId> {
    let pane = |color: u32, opacity: f32| Material {
        shading: Shading::Glass {
            opacity,
            rain: GlassRain::Drops,
        },
        ..Material::plain(srgb(color), 0.03)
    };
    palette::entries()
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            let is = |m: Mat| i == m as usize;
            let mut m = Material {
                tint_slot: None,
                ..e.material
            };
            if is(Mat::Gloss) {
                m = Material {
                    tint_slot: Some(0),
                    shading: Shading::CarPaint { flake: 0.1 },
                    roughness: 0.38,
                    grime: 0.02,
                    ..m
                };
            } else if is(SHINY) {
                m = Material {
                    tint_slot: None,
                    ..Material::plain([1.0; 3], 0.08)
                };
            } else if is(TAPE) {
                m = Material {
                    tint_slot: None,
                    retroreflection: 0.7,
                    ..Material::plain([1.0; 3], 0.35)
                };
            } else if is(Mat::LampRed) {
                m.color = srgb(0xa80d14);
            } else if is(Mat::LampAmber) {
                m.color = srgb(0xb4560c);
            } else if is(Mat::Windshield) {
                m = pane(0x5d6b66, 0.3);
            } else if is(Mat::Glass) {
                m = pane(0x14181a, 0.8);
            } else if is(Mat::Clear) {
                m = pane(0xe8eef0, 0.06);
            } else if is(Mat::Slot) {
                m = Material {
                    tint_slot: None,
                    color_map: Some(plates),
                    retroreflection: 0.4,
                    ..Material::plain([1.0; 3], 0.4)
                };
            } else if is(Mat::Sign) {
                m = Material {
                    tint_slot: None,
                    color_map: Some(signs),
                    shading: Shading::Decal { wear: 0.0 },
                    ..Material::plain([1.0; 3], 0.4)
                };
            }
            // Nothing else shows an image.
            if !is(Mat::Slot) && !is(Mat::Sign) {
                m.color_map = None;
                m.emissive_map = None;
            }
            m.dusty = !is(Mat::Slot);
            up.add_material(&m)
        })
        .collect()
}

impl Fleet {
    pub fn new(up: &Uploader) -> Arc<Self> {
        let (plate_image, plate_meshes) = art::plates();
        let (sign_image, signs) = art::signs();
        let materials = materials(
            up,
            up.create_image(plate_image),
            up.create_image(sign_image),
        );
        let mut fleet = Self {
            up: up.clone(),
            materials,
            signs,
            plates: Vec::new(),
            wheels: Mutex::default(),
            drivers: Mutex::default(),
            ready: VARIANTS.iter().map(|_| OnceLock::new()).collect(),
        };
        fleet.plates = plate_meshes
            .into_iter()
            .map(|m| fleet.upload(vec![m], &[0.006]))
            .collect();
        Arc::new(fleet)
    }

    /// Builds every variant on `threads` worker threads.
    pub fn prepare(self: &Arc<Self>, threads: usize) {
        let next = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for _ in 0..threads {
            let (fleet, next) = (self.clone(), next.clone());
            std::thread::spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= VARIANTS.len() {
                        return;
                    }
                    fleet.sections(i);
                }
            });
        }
    }

    /// Waits for every variant.
    pub fn finish(&self) {
        for i in 0..VARIANTS.len() {
            self.sections(i);
        }
    }

    /// Whether [`Placed::new`] returns at once, and every part shows.
    pub fn ready(&self, variant: usize) -> bool {
        let built = self.ready[variant].get();
        built.is_some_and(|(_, mark)| self.up.reached(*mark))
    }

    /// Whether [`Fleet::parked`] returns at once for every variant.
    pub fn ready_to_park(&self) -> bool {
        let parking = (0..VARIANTS.len()).filter(|&i| parks(&VARIANTS[i]));
        parking.into_iter().all(|i| self.ready(i))
    }

    fn upload(&self, meshes: Vec<MeshData>, sizes: &[f32]) -> MeshHandle {
        let lods: Vec<Lod> = meshes
            .into_iter()
            .zip(sizes)
            .map(|(mut mesh, &screen_size)| {
                for s in &mut mesh.sections {
                    s.material = self.materials[s.material.0 as usize];
                }
                Lod { mesh, screen_size }
            })
            .collect();
        self.up.upload_lods(&lods)
    }

    fn sections(&self, i: usize) -> &[Section] {
        let (sections, _) = self.ready[i].get_or_init(|| {
            let v = &VARIANTS[i];
            let sections = (0..v.sections)
                .map(|s| self.pack(i, Shape::build(v, s, &self.signs)))
                .collect();
            (sections, self.up.mark())
        });
        sections
    }

    fn pack(&self, variant: usize, shape: Shape) -> Section {
        let v = &VARIANTS[variant];
        let radius = shape.body[0].bounds().radius();
        let parked = parks(v).then(|| {
            let (meshes, sizes) = parked::levels(v, &shape);
            self.upload(meshes, &sizes)
        });
        // Parts switch detail together with the body, although each is
        // measured by a smaller sphere.
        let sizes = |m: &MeshData| {
            let share = m.bounds().radius() / radius;
            SIZES.map(|s| s * share)
        };
        let lamps = shape
            .lamps
            .into_iter()
            .map(|(l, meshes)| {
                let s = sizes(&meshes[0]);
                (l, self.upload(meshes, &s))
            })
            .collect();
        let wheels = shape
            .wheels
            .iter()
            .map(|w| {
                let width = v.tire(w);
                let r = w.at.z;
                let share = Vec3::new(r, r, width * 0.5).length() / radius;
                (*w, self.wheel(v.rim(w), r, width, share, v.cycle()))
            })
            .collect();
        let phases = shape
            .phases
            .into_iter()
            .map(|meshes| {
                let s = sizes(&meshes[0]);
                self.upload(meshes, &s)
            })
            .collect();
        let drivers = shape
            .seat
            .map(|_| self.drivers(shape.reach, radius))
            .unwrap_or_default();
        Section {
            body: self.upload(shape.body, &SIZES),
            lamps,
            wheels,
            plates: shape.plates,
            seat: shape.seat,
            beam: shape.beam,
            glow: shape.glow,
            phases,
            drivers,
            parked,
        }
    }

    /// A car without anyone in it, with the front at the origin of the
    /// transform, or `None` for variants which do not park.  Wear follows from
    /// `look`, as in [`Placed::new`], and so does the color without `paint`.
    pub fn parked(
        &self,
        variant: usize,
        look: u32,
        paint: Option<u32>,
        grime: f32,
    ) -> Option<Instance> {
        let mesh = self.sections(variant)[0].parked?;
        let mut i = Instance::new(mesh, Transform::default());
        let usual = || VARIANTS[variant].paint(share(look, 1));
        i.tint = srgb(paint.unwrap_or_else(usual));
        i.dirt = wear(look, grime);
        i.seed = share(look, 4);
        Some(i)
    }

    fn wheel(&self, rim: Rim, radius: f32, width: f32, share: f32, cycle: bool) -> MeshHandle {
        let mm = |v: f32| (v * 1000.0).round() as u32;
        let mut made = self.wheels.lock().expect("no thread panicked");
        *made.entry((rim, mm(radius), mm(width))).or_insert_with(|| {
            let levels = [0.7, 0.32].map(|detail| {
                let mut b = Builder::new(detail);
                if cycle {
                    super::cycle::wheel(&mut b, radius, width);
                } else {
                    wheel::wheel(&mut b, radius, width, rim);
                }
                mesh::reduce(b.mesh, if detail > 0.5 { 0.0012 } else { 0.006 })
            });
            // Farther away, the body's mesh includes the wheels.
            let last = if cycle { SIZES[3] } else { SIZES[1] };
            self.upload(levels.into(), &[SIZES[0] * share, last * 0.97 * share])
        })
    }

    /// Drivers who reach a wheel this far away, and then passengers.
    fn drivers(&self, reach: f32, radius: f32) -> Vec<MeshHandle> {
        let key = (reach * 20.0).round() as i32;
        let mut made = self.drivers.lock().expect("no thread panicked");
        made.entry(key)
            .or_insert_with(|| {
                [Some(key as f32 / 20.0), None]
                    .into_iter()
                    .flat_map(|reach| LOOKS.iter().map(move |l| (l, reach)))
                    .map(|(l, reach)| {
                        let levels = [0.6, 0.3].map(|detail| {
                            let mut b = Builder::new(detail);
                            figure::seated(&mut b, l, reach);
                            mesh::reduce(b.mesh, if detail > 0.5 { 0.003 } else { 0.01 })
                        });
                        let share = levels[0].bounds().radius() / radius;
                        self.upload(levels.into(), &[SIZES[0] * share, 0.15 * share])
                    })
                    .collect()
            })
            .clone()
    }

    /// Triangles of each level, for all sections and separate parts.
    pub fn count(&self, variant: usize) -> [usize; 4] {
        let v = &VARIANTS[variant];
        let tris = |m: &MeshData| m.indices.len() / 3;
        let mut out = [0; 4];
        for s in 0..v.sections {
            let shape = Shape::build(v, s, &self.signs);
            for (o, m) in out.iter_mut().zip(&shape.body) {
                *o += tris(m);
            }
            for (o, detail) in out.iter_mut().zip([0.7, 0.32]) {
                for w in &shape.wheels {
                    let mut b = Builder::new(detail);
                    if v.cycle() {
                        super::cycle::wheel(&mut b, w.at.z, v.tire(w));
                    } else {
                        wheel::wheel(&mut b, w.at.z, v.tire(w), v.rim(w));
                    }
                    let tolerance = if detail > 0.5 { 0.0012 } else { 0.006 };
                    *o += tris(&mesh::reduce(b.mesh, tolerance));
                }
            }
            if shape.seat.is_some() {
                let mut b = Builder::new(0.6);
                figure::seated(&mut b, &LOOKS[0], Some(shape.reach));
                out[0] += tris(&mesh::reduce(b.mesh, 0.003));
            }
        }
        out
    }
}

/// What a vehicle does at one moment.
#[derive(Clone, Copy, Debug, Default)]
pub struct State<'a> {
    /// Front of each section on the ground.
    pub poses: &'a [(DVec3, DQuat)],
    /// Meters per second squared.
    pub acceleration: f32,
    /// Meters driven.
    pub odometer: f64,
    pub head: bool,
    pub brake: bool,
    pub left: bool,
    pub right: bool,
    pub reverse: bool,
    pub beacon: bool,
    /// Seconds, for flashing lamps.
    pub time: f64,
    /// Daylight from 0 to 1.
    pub daylight: f32,
    /// Meters from the camera.
    pub away: f32,
}

struct Piece {
    body: InstanceId,
    lamps: Vec<(Lamp, InstanceId)>,
    wheels: Vec<(Spot, InstanceId)>,
    /// Plates and people, which move with the body.
    riders: Vec<(Affine3A, InstanceId)>,
    /// Between the headlamps.
    beam: Option<Vec3>,
    /// Behind the tail lamps.
    glow: Option<Vec3>,
    lights: [Option<LightId>; 2],
    /// Legs of a cyclist, and the mesh for each step.
    legs: Option<(InstanceId, Vec<MeshHandle>)>,
}

/// One vehicle in a scene.
pub struct Placed {
    variant: usize,
    pieces: Vec<Piece>,
    /// Offsets flashing lamps between vehicles.
    phase: f64,
    /// Whether the headlamps glow by day.
    daytime: bool,
    steer: f32,
    dive: f32,
    before: Option<(DVec3, f64)>,
    /// Pose and lamps shown last.
    shown: Option<(DVec3, DQuat, u32)>,
}

fn wear(look: u32, grime: f32) -> f32 {
    (share(look, 2).powi(3) * 0.5 + grime * (0.25 + 0.75 * share(look, 3))).min(1.0)
}

/// Mixes a vehicle's seed for one choice.
pub(super) fn share(look: u32, salt: u32) -> f32 {
    let mut h = (look ^ salt.wrapping_mul(0x9e37_79b9)).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h >> 8) as f32 / (1 << 24) as f32
}

impl Placed {
    /// Adds a vehicle whose paint, plates, driver, and wear follow from
    /// `look`.  `grime` runs from 0 for a dry summer to 1 for a salted winter
    /// road.
    pub fn new(
        fleet: &Fleet,
        variant: usize,
        look: u32,
        occupied: bool,
        grime: f32,
        scene: &mut Scene,
    ) -> Self {
        let v = &VARIANTS[variant];
        let tint = srgb(v.paint(share(look, 1)));
        let choose = |salt: u32, n: usize| (share(look, salt) * n as f32) as usize;
        let dirt = wear(look, grime);
        let number = choose(5, fleet.plates.len());
        let mut add = |mesh: MeshHandle, dirt: f32| {
            let mut i = Instance::new(mesh, Transform::default());
            i.tint = tint;
            i.seed = share(look, 4);
            i.dirt = dirt;
            scene.add(i)
        };
        let pieces = fleet
            .sections(variant)
            .iter()
            .map(|s| {
                let mut riders: Vec<(Affine3A, InstanceId)> = s
                    .plates
                    .iter()
                    .map(|&(at, front)| {
                        let xf = Affine3A::from_translation(at) * art::turned(front);
                        (xf, add(fleet.plates[number], dirt))
                    })
                    .collect();
                if let (Some(seat), true) = (s.seat, occupied) {
                    let n = LOOKS.len();
                    let driver = s.drivers[choose(6, n)];
                    riders.push((Affine3A::from_translation(seat), add(driver, 0.0)));
                    if share(look, 7) < 0.28 {
                        let at = Vec3::new(seat.x, -seat.y, seat.z);
                        let rider = s.drivers[n + choose(8, n)];
                        riders.push((Affine3A::from_translation(at), add(rider, 0.0)));
                    }
                }
                Piece {
                    body: add(s.body, dirt),
                    lamps: s.lamps.iter().map(|&(l, m)| (l, add(m, 0.0))).collect(),
                    wheels: s.wheels.iter().map(|&(w, m)| (w, add(m, dirt))).collect(),
                    riders,
                    beam: s.beam.map(|p| Vec3::new(p.x + 0.1, 0.0, p.z)),
                    glow: s.glow,
                    lights: [None; 2],
                    legs: s.phases.first().map(|&m| (add(m, 0.0), s.phases.clone())),
                }
            })
            .collect();
        Self {
            variant,
            pieces,
            phase: f64::from(share(look, 9)) * 10.0,
            daytime: occupied && share(look, 10) < 0.6,
            steer: 0.0,
            dive: 0.0,
            before: None,
            shown: None,
        }
    }

    pub fn update(&mut self, scene: &mut Scene, s: &State, dt: f32) {
        let v = &VARIANTS[self.variant];
        let Some(&(front, facing)) = s.poses.first() else {
            return;
        };
        let near = s.away < LIVELY;
        let time = s.time + self.phase;
        let blink = (time * 1.5).fract() < 0.55;
        let beacon = s.beacon.then(|| {
            let (rate, bursts) = if v.siren { (1.9, 3.0) } else { (1.0, 1.0) };
            let f = (time * rate).fract() * 2.0;
            let on = (f.fract() * bursts).fract() < if v.siren { 0.5 } else { 0.95 };
            (on && f < 1.0, on && f >= 1.0)
        });
        // Signals that show in sunlight would dazzle at night.
        let signal = 0.3 + 0.9 * s.daylight;
        let level = |l: Lamp| -> f32 {
            let lit = |on: bool| if on { signal } else { 0.0 };
            match l {
                Lamp::Head if s.head => 1.0,
                Lamp::Head if self.daytime => 0.04,
                Lamp::Head => 0.0,
                Lamp::Tail if s.brake => signal,
                Lamp::Tail => 0.2 * lit(s.head),
                Lamp::Brake => lit(s.brake),
                Lamp::Left => lit(s.left && blink),
                Lamp::Right => lit(s.right && blink),
                Lamp::Reverse => lit(s.reverse),
                Lamp::Marker => 0.4 * lit(s.head),
                Lamp::BeaconA => lit(beacon.is_some_and(|b| b.0)),
                Lamp::BeaconB => lit(beacon.is_some_and(|b| b.1)),
            }
        };
        let look = [
            Lamp::Head,
            Lamp::Tail,
            Lamp::Left,
            Lamp::Right,
            Lamp::Reverse,
            Lamp::BeaconA,
            Lamp::BeaconB,
        ]
        .iter()
        .fold(u32::from(near), |m, &l| {
            m * 5 + (level(l) * 3.0).ceil() as u32
        });
        if self.shown == Some((front, facing, look)) {
            return;
        }
        self.shown = Some((front, facing, look));

        let heading = {
            let d = facing * DVec3::X;
            d.y.atan2(d.x)
        };
        if let Some((p, h)) = self.before {
            let run = p.distance(front);
            let turn = (heading - h).sin().atan2((heading - h).cos());
            let wheels = &self.pieces[0].wheels;
            let base = wheels.iter().map(|w| w.0.at.x).fold(0.0f32, f32::max)
                - wheels.iter().map(|w| w.0.at.x).fold(0.0f32, f32::min);
            if run > 0.004 && run < 4.0 {
                let sign = if s.reverse { -1.0 } else { 1.0 };
                let want = (turn / run) as f32 * base.max(1.0) * sign;
                let want = want.atan().clamp(-0.6, 0.6);
                self.steer += (want - self.steer) * (dt * 5.0).min(1.0);
            }
        }
        self.before = Some((front, heading));
        let want = (-s.acceleration * v.dive).clamp(-0.03, 0.03);
        self.dive += (want - self.dive) * (dt * 4.0).min(1.0);

        for (piece, &(at, facing)) in self.pieces.iter_mut().zip(s.poses) {
            let turn = facing.as_quat();
            // Springs let the body pitch about its middle.
            let pivot = Vec3::new(-v.length * 0.5, 0.0, 0.4);
            let body = Affine3A::from_translation(pivot)
                * Affine3A::from_rotation_y(self.dive)
                * Affine3A::from_translation(-pivot);
            let set = |scene: &mut Scene, id: InstanceId, xf: Affine3A| {
                let (_, r, p) = xf.to_scale_rotation_translation();
                let at = at + facing * p.as_dvec3();
                scene.set_transform(id, Transform::new(at, (turn * r).normalize()));
            };
            set(scene, piece.body, body);
            for &(l, id) in &piece.lamps {
                let glow = level(l);
                scene.instance_mut(id).visible = glow > 0.0;
                if glow > 0.0 {
                    scene.instance_mut(id).emissive = glow;
                    set(scene, id, body);
                }
            }
            for &(_, id) in &piece.riders {
                scene.instance_mut(id).visible = near;
            }
            for &(_, id) in &piece.wheels {
                scene.instance_mut(id).visible = near;
            }
            if let Some((id, steps)) = &piece.legs {
                // One turn of the pedals covers five meters.
                let turn = (s.odometer / 5.0).rem_euclid(1.0) * steps.len() as f64;
                scene.instance_mut(*id).mesh = steps[turn as usize % steps.len()];
                set(scene, *id, body);
            }
            if near {
                for &(xf, id) in &piece.riders {
                    set(scene, id, body * xf);
                }
                for (w, id) in &piece.wheels {
                    let roll = (s.odometer / f64::from(w.at.z)) % std::f64::consts::TAU;
                    let steer = if w.steers { self.steer } else { 0.0 };
                    let xf = Affine3A::from_translation(w.at)
                        * Affine3A::from_rotation_z(steer)
                        * Affine3A::from_rotation_y(roll as f32)
                        * art::turned(w.left);
                    set(scene, *id, xf);
                }
            }
            let red = level(Lamp::Tail);
            let wants = [
                (piece.beam, s.head && s.away < BEAMS, 0),
                (piece.glow, red > 0.0 && s.away < GLOW, 1),
            ];
            for (from, on, k) in wants {
                let Some(p) = from.filter(|_| on) else {
                    if let Some(id) = piece.lights[k].take() {
                        scene.remove_light(id);
                    }
                    continue;
                };
                let id = *piece.lights[k].get_or_insert_with(|| {
                    scene.add_light(if k == 0 {
                        // One light stands for both lamps.
                        Light {
                            pattern: Pattern::LowBeam,
                            ..Light::spot(at, Vec3::X, kelvin(4600.0), 24_000.0, 70.0, 0.1, 0.4)
                        }
                    } else {
                        Light::spot(at, Vec3::NEG_X, [1.0, 0.05, 0.02], 1.0, 9.0, 0.3, 1.2)
                    })
                });
                let light = scene.light_mut(id);
                light.position = at + facing * p.as_dvec3();
                let aim = if k == 0 {
                    Vec3::new(1.0, -0.02, 0.0)
                } else {
                    light.intensity = 60.0 * red;
                    Vec3::new(-1.0, 0.0, -0.4)
                };
                if let LightKind::Spot { direction, .. } = &mut light.kind {
                    *direction = turn * aim.normalize();
                }
            }
        }
    }

    pub fn remove(self, scene: &mut Scene) {
        for p in self.pieces {
            let parts = p.lamps.iter().map(|l| l.1);
            let parts = parts.chain(p.wheels.iter().map(|w| w.1));
            let parts = parts.chain(p.riders.iter().map(|r| r.1));
            let parts: Vec<_> = parts.chain(p.legs.iter().map(|l| l.0)).collect();
            scene.remove(p.body);
            for id in parts {
                scene.remove(id);
            }
            for id in p.lights.into_iter().flatten() {
                scene.remove_light(id);
            }
        }
    }
}
