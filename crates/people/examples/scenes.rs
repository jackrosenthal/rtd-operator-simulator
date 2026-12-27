//! Renders people inside and beside a vehicle to PNG files, to look at.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use clap::{Parser, ValueEnum};
use glam::{DVec3, Vec3};
use rayon::prelude::*;
use rtd_core::pack::DataArgs;
use rtd_core::vehicle::{Controls, VehicleSpec, VehicleState};
use rtd_passengers::scripted::{ScriptedDriver, sample_plan};
use rtd_passengers::{
    self as riders, ActivityKind as A, BagKind, Expression as E, FareMedia, Gaze, Interior,
    Mobility, Place, RiderId, SeatKind, VehicleId,
};
use rtd_people::*;
use rtd_render::*;
use rtd_vehicles::bus::Detail;
use rtd_vehicles::{Animator, Identity, Placed, Scheme, Signals, Uploaded, VehicleModel};

#[allow(dead_code)]
#[path = "../../vehicles/examples/studio/mod.rs"]
mod studio;

#[derive(Parser)]
struct Args {
    #[arg(value_enum)]
    scenes: Vec<Scenery>,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    #[arg(long, default_value_t = 960)]
    width: u32,
    #[arg(long, default_value_t = 540)]
    height: u32,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    #[arg(long)]
    night: bool,
    /// Print what the people cost.
    #[arg(long)]
    costs: bool,
    #[arg(long, value_enum, default_value = "high")]
    quality: Preset,
    /// Name of a file in `assets/vehicles`.
    #[arg(long, default_value = "gillig-lf40-6300")]
    vehicle: String,
    /// Where to look from at the farebox, as `x,y,z`, in place of the seat.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    from: Vec<f32>,
    /// Degrees of the view's height.
    #[arg(long)]
    fov: Option<f32>,
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Preset {
    Low,
    Medium,
    High,
    Ultra,
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
enum Scenery {
    /// Riders at the farebox, one picture each, from the operator's seat.
    Farebox,
    /// A full bus, from the front of the aisle.
    Full,
    /// The same, from the rear.
    Rear,
    /// A wheelchair user on the lift: at the curb, halfway, and at the floor.
    Lift,
}

struct Bus {
    spec: VehicleSpec,
    model: VehicleModel,
    home: Transform,
    placed: Placed,
    /// Keeps the meshes.
    _uploaded: Uploaded,
    validator: Vec3,
    farebox: Vec3,
}

impl Bus {
    /// A bus in service, parked on a street.
    fn park(
        vehicle: &str,
        home: Transform,
        scene: &mut Scene,
        up: &Uploader,
        night: bool,
    ) -> Result<Self> {
        let spec: VehicleSpec = rtd_core::assets::load(&format!("vehicles/{vehicle}.toml"))?;
        let model = rtd_vehicles::build(&spec, 0, Detail::Player);
        scene.environment = studio::environment(night, false);
        studio::street(scene, up, night);
        let who = Identity {
            number: Identity::first(&spec).number,
            garage: String::new(),
        };
        let mut uploaded = Uploaded::new(&model, up);
        if let Some(scheme) = Scheme::of(&spec.id, &who) {
            uploaded = uploaded.dress(&model, up, scheme, 2048);
        }
        let placed = Placed::new(&model, &uploaded, up, scene, home, 0, &who);
        let state = VehicleState {
            doors: vec![0.0; spec.doors.len()],
            wheel_rotation: vec![0.0; spec.axles.len()],
            suspension: vec![0.0; spec.axles.len()],
            air_pressure: [118.0, 108.0],
            engine_rpm: 700.0,
            ..Default::default()
        };
        let controls = Controls {
            parking_brake: true,
            headlights: night,
            interior_lights: night,
            doors_open: vec![false; spec.doors.len()],
            ..Default::default()
        };
        let pose =
            Animator::new(&model).update(&model, &state, &controls, &Signals::default(), 0.0);
        placed.update(scene, home, &pose);
        let input = studio::input(&spec, ("15", "Union Station"), &[who.number], night);
        studio::show(&placed, scene, up, spec.class, &input);
        let screen = |name: &str| -> Result<Vec3> {
            let s = model.screens.iter().find(|s| s.name == name);
            let s = s.with_context(|| format!("no {name}"))?;
            Ok(model.rest(s.node).translation.into())
        };
        let slot = model.find("farebox.slot");
        Ok(Self {
            validator: screen("validator").unwrap_or_default(),
            farebox: slot.map_or(Vec3::ZERO, |n| model.rest(n).translation.into()),
            spec,
            model,
            home,
            placed,
            _uploaded: uploaded,
        })
    }

    fn interior(&self) -> &Interior {
        &self.model.interior
    }
}

fn person(tailor: &Tailor, seed: u64, i: u64) -> Arc<Character> {
    let kinds = [
        Kind::Pedestrian,
        Kind::OfficeWorker,
        Kind::Pedestrian,
        Kind::Student,
        Kind::Pedestrian,
        Kind::ConstructionWorker,
        Kind::Pedestrian,
        Kind::Traveler,
    ];
    let kind = match kinds[(i % 8) as usize] {
        Kind::ConstructionWorker if i % 24 != 5 => Kind::Pedestrian,
        kind => kind,
    };
    let warmth = [0.35, 0.6, 0.2][(i % 3) as usize];
    Arc::new(tailor.make(&Appearance::seeded(seed * 1000 + i, kind, warmth)))
}

/// Plays about four seconds, and leaves the last pose in the scene.  Speakers
/// stop on an open mouth.
fn play(crowd: &mut Crowd, scene: &mut Scene, id: u64, c: Arc<Character>, stage: &Stage) {
    scene.label = "people";
    crowd.add(scene, id, c);
    let floor = stage.position.z;
    let n = 240;
    for i in 0..n + 120 {
        let open = crowd.actor(id).is_some_and(|a| a.morphs()[7] > 0.3);
        if i > n && (open || !stage.speaking) {
            break;
        }
        let mut s = stage.clone();
        s.elapsed = (s.elapsed + (i as f32 - n as f32) / 60.0).max(0.0);
        let cast = [Cast {
            id,
            stage: s,
            floor: &|_| floor,
        }];
        crowd.update(scene, &cast, DVec3::ZERO, 1.0 / 60.0);
    }
}

struct Studio {
    renderer: Renderer,
    args: Args,
}

impl Studio {
    fn shoot(&mut self, name: &str, scene: &mut Scene, camera: &Camera) -> Result<()> {
        let capture = Capture::new(self.renderer.gpu(), self.args.width, self.args.height);
        self.renderer.flush_uploads();
        scene.cut();
        for _ in 0..20 {
            self.renderer
                .render(scene, camera, 0.3, capture.target(), |_| {});
        }
        let night = if self.args.night { "-night" } else { "" };
        let path = self.args.out.join(format!("{name}{night}.png"));
        capture.save_png(self.renderer.gpu(), &path)?;
        println!("{}", path.display());
        if self.args.costs {
            self.costs(scene, camera, capture.target());
        }
        Ok(())
    }

    fn costs(&mut self, scene: &mut Scene, camera: &Camera, target: Target<'_>) {
        // Shadows and mirrors take turns, so one frame does not tell all.
        const FRAMES: u32 = 8;
        let mut rows = std::collections::BTreeMap::<(&str, &str), [u64; 3]>::new();
        for _ in 0..FRAMES {
            self.renderer.render(scene, camera, 0.02, target, |_| {});
            for c in self.renderer.costs(scene) {
                let what = [c.label, "everything"];
                for row in what
                    .map(|w| [(w, c.view), (w, "all")])
                    .into_iter()
                    .flatten()
                {
                    let cell = rows.entry(row).or_default();
                    cell[0] += u64::from(c.instances);
                    cell[1] += u64::from(c.draws);
                    cell[2] += c.triangles;
                }
            }
        }
        for ((label, view), cell) in rows {
            let [instances, draws, triangles] = cell.map(|n| n / u64::from(FRAMES));
            println!(
                "{label:<12}{view:<8}{instances:>6} instances{draws:>6} draws{triangles:>9} triangles"
            );
        }
        let bytes = self.renderer.stats().scene_bytes;
        println!("{} MB in the scene", bytes / 1_000_000);
    }

    fn camera(&self, eye: Vec3, target: Vec3, fov: f32) -> Camera {
        Camera {
            fov_y: self.args.fov.unwrap_or(fov).to_radians(),
            ..Camera::look_at(eye.as_dvec3(), target.as_dvec3())
        }
    }

    fn farebox(&mut self, mut scene: Scene, bus: &Bus, tailor: &Tailor) -> Result<()> {
        let at = bus.interior().farebox.context("nowhere to pay")?;
        ensure!(bus.farebox != Vec3::ZERO, "no farebox");
        let list = [
            (
                A::Tap {
                    media: FareMedia::MyRideCard,
                },
                E::Neutral,
                false,
            ),
            (A::TalkToOperator, E::Smile, true),
            (A::TalkToOperator, E::Confused, true),
            (A::Argue, E::Angry, true),
            (A::PayCash, E::Neutral, false),
            (A::TalkToOperator, E::Laugh, true),
            (A::TalkToOperator, E::Sad, true),
            (A::ShowPass, E::Weary, false),
        ];
        let eye = bus.model.eye;
        let seed = self.args.seed;
        for (i, (kind, feeling, speaking)) in list.into_iter().enumerate() {
            let mut crowd = Crowd::new();
            let c = person(tailor, seed, i as u64);
            let face = at.z + c.skeleton.height - 0.16;
            let mut s = Stage::standing(Transform::default());
            s.position = at;
            let pays = matches!(kind, A::Tap { .. } | A::PayCash);
            let to = if pays { bus.farebox } else { eye } - at;
            s.facing = to.y.atan2(to.x);
            s.activity = kind;
            s.elapsed = 4.0;
            s.duration = match kind {
                A::Tap { .. } | A::ShowPass => Some(8.0),
                A::PayCash => Some(9.0),
                _ => None,
            };
            s.target = Some(match kind {
                A::PayCash => bus.farebox,
                _ => bus.validator,
            });
            s.gaze = (!pays).then_some(eye);
            s.cues.expression = feeling;
            s.speaking = speaking;
            s.sky = sky_aboard(s.position, Some(at));
            play(&mut crowd, &mut scene, 1, c, &s);
            let target = at.with_z(face - 0.12);
            println!("{:.2} m away", eye.distance(at.with_z(face)));
            let from = match self.args.from[..] {
                [x, y, z] => Vec3::new(x, y, z),
                _ => eye,
            };
            let camera = self.camera(from, target, 42.0);
            self.shoot(&format!("farebox-{}", i + 1), &mut scene, &camera)?;
            crowd.remove(&mut scene, 1);
        }
        Ok(())
    }

    /// Runs trips until somebody boards by the lift.
    fn lift(&mut self, mut scene: Scene, bus: &Bus, tailor: &Tailor) -> Result<()> {
        const BUS: VehicleId = VehicleId(1);
        const CURB: f32 = 0.15;
        const DT: f32 = 1.0 / 30.0;
        let plan = sample_plan(9 * 3600);
        let env = riders::Environment::default();
        let mut settings = riders::Settings {
            seed: self.args.seed,
            automatic_operator: true,
            ..Default::default()
        };
        settings.rates.mobility_aids = 40.0;
        let mut world = riders::World::new(settings, riders::Characters::load()?);
        let first = f64::from(plan.stops[0].departure.0);
        let mut clock = first - 900.0;
        let cars = vec![bus.interior().clone()];
        world.begin_trip(BUS, plan.clone(), cars, clock, &env, 0);
        let mut driver = ScriptedDriver::new(BUS, &bus.spec, 1, &plan, 0);
        let mut animator = Animator::new(&bus.model);
        let mut signals = Signals::default();
        let mut crowd = Crowd::new();
        let mut names = vec!["lift-floor", "lift-halfway", "lift-ground"];
        while let Some(&name) = names.last() {
            ensure!(!driver.finished(), "nobody boarded by the lift");
            clock += f64::from(DT);
            let cars = driver.step(&world, clock, DT);
            let mut input = driver.input(&cars);
            input.lift_ground = CURB;
            world.step(DT, clock, &env, &[input]);
            world.drain_events();
            let user = world
                .aboard(BUS)
                .find(|r| r.activity.kind == A::TravelRamp { boarding: true });
            let Some(r) = user else {
                continue;
            };
            let Place::Aboard { pos, .. } = r.place else {
                continue;
            };
            let cabin = world.cabin(BUS).context("no cabin")?;
            let door = cabin.lift_door().context("no lift")?;
            let sill = cabin.cars[0].doors[door].sill;
            for (name, ground) in [("lift.outer", true), ("lift.inner", false)] {
                let flat = f32::from(u8::from(cabin.platform_at(0, door, ground)));
                signals.readings.insert(name.into(), flat);
            }
            signals.readings.insert("lift".into(), cabin.platform());
            let pose = animator.update(&bus.model, &cars[0], &Controls::default(), &signals, DT);
            bus.placed.update(&mut scene, bus.home, &pose);
            if crowd.actor(r.id.0).is_none() {
                let c = Arc::new(tailor.make(&Appearance::of(&r.person)));
                crowd.add(&mut scene, r.id.0, c);
            }
            let mut stage = Stage::of(r, bus.home);
            stage.sky = 1.0;
            let cast = [Cast {
                id: r.id.0,
                stage,
                floor: &|_| pos.z,
            }];
            crowd.update(&mut scene, &cast, DVec3::ZERO, DT);
            let centered = (pos.y - sill.y).abs() < 0.8;
            let reached = match name {
                "lift-ground" => centered,
                "lift-halfway" => pos.z > 0.5 * (CURB + sill.z),
                _ => pos.z > sill.z - 0.005,
            };
            if !reached {
                continue;
            }
            println!(
                "{name}: rider at {pos}, platform at {:.2} m",
                cabin.platform()
            );
            names.pop();
            let at = bus.home.position.as_vec3() + sill;
            let from = match self.args.from[..] {
                [x, y, z] => Vec3::new(x, y, z),
                _ => at.with_z(1.7) + Vec3::new(3.2, -3.6, 0.0),
            };
            let camera = self.camera(from, at.with_z(1.0) - Vec3::Y * 0.6, 46.0);
            let name = format!("{name}-{}", bus.spec.id);
            self.shoot(&name, &mut scene, &camera)?;
        }
        Ok(())
    }

    fn full(&mut self, mut scene: Scene, bus: &Bus, tailor: &Tailor, rear: bool) -> Result<()> {
        let inside = bus.interior();
        let mut stages = Vec::new();
        let acts = [
            A::UsePhone,
            A::LookOutWindow,
            A::Sit,
            A::Converse { with: RiderId(0) },
            A::Read,
            A::Sit,
            A::Doze,
            A::UsePhone,
            A::Sit,
        ];
        for (n, seat) in inside.seats.iter().enumerate() {
            let filled = match seat.kind {
                SeatKind::Flip(_) => n % 3 != 1,
                _ => n % 6 != 4,
            };
            if !filled {
                continue;
            }
            let mut s = Stage::standing(Transform::default());
            s.position = seat.pos;
            s.facing = seat.facing;
            s.activity = acts[n % acts.len()];
            s.elapsed = 30.0;
            s.speaking = n % 18 == 3;
            s.cues.gaze = match s.activity {
                A::UsePhone => Gaze::Phone,
                A::Read => Gaze::Down,
                A::LookOutWindow => Gaze::Window,
                _ => Gaze::Around,
            };
            s.cues.expression = [E::Neutral, E::Smile, E::Neutral, E::Weary][n % 4];
            s.seat = Some(SeatShape {
                window: seat.pos.y.signum() * seat.facing.cos().signum(),
                ..SeatShape::default()
            });
            stages.push(s);
        }
        // Leaves the view from the rear open.
        let end = if rear {
            3.6 - bus.model.length
        } else {
            f32::MIN
        };
        let spots = inside.standing.iter().filter(|s| s.pos.x > end);
        for (n, spot) in spots.step_by(2).enumerate() {
            let mut s = Stage::standing(Transform::default());
            s.position = spot.pos;
            let side = if spot.pos.y < 0.0 { -1.0 } else { 1.0 };
            s.facing = [1.2 * side, 0.3, 2.6, -1.4][n % 4];
            s.activity = [A::HoldOn, A::UsePhone, A::HoldOn][n % 3];
            s.cues.gaze = if n % 3 == 1 {
                Gaze::Phone
            } else {
                Gaze::Around
            };
            s.elapsed = 30.0;
            let taste = (n as f32 * 0.618).fract();
            s.hold = Grip::near(&inside.rails, s.position, s.facing, 1.72, taste);
            if n == 2 {
                s.props = vec![Prop::Bag {
                    kind: BagKind::CarryOn,
                    color: [44, 52, 74],
                    size: [360, 230, 560],
                }];
            }
            stages.push(s);
        }
        if let Some(area) = inside.securements.first() {
            let mut s = Stage::standing(Transform::default());
            s.position = area.pos;
            s.activity = A::RideSecured { rear_facing: false };
            s.mobility = Mobility::ManualWheelchair;
            stages.retain(|s| s.position.distance(area.pos) > 0.95 || s.seat.is_none());
            stages.push(s);
        }
        let seed = self.args.seed;
        let people: Vec<_> = (0..stages.len() as u64)
            .into_par_iter()
            .map(|i| person(tailor, seed, i + 20))
            .collect();
        let mut crowd = Crowd::new();
        for (i, (s, c)) in stages.iter().zip(&people).enumerate() {
            let mut s = s.clone();
            s.sky = sky_aboard(s.position, inside.farebox);
            play(&mut crowd, &mut scene, i as u64, c.clone(), &s);
        }
        println!("{} people aboard", stages.len());
        let bytes: usize = people.iter().map(|c| c.bytes).sum();
        println!("{} MB of meshes for them", bytes / 1_000_000);
        let floor = inside.aisle.first().map_or(0.4, |p| p.z);
        let l = bus.model.length;
        let (eye, target) = if rear {
            (
                Vec3::new(-l + 1.4, 0.1, floor + 1.95),
                Vec3::new(-l * 0.4, 0.0, floor + 1.0),
            )
        } else {
            (
                Vec3::new(-1.9, -0.15, floor + 1.62),
                Vec3::new(-l * 0.6, 0.0, floor + 0.95),
            )
        };
        let camera = self.camera(eye, target, 62.0);
        self.shoot(if rear { "full-rear" } else { "full" }, &mut scene, &camera)
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::WARN)
        .init();
    let args = Args::parse();
    std::fs::create_dir_all(&args.out)?;
    let quality = match args.quality {
        Preset::Low => Quality::Low,
        Preset::Medium => Quality::Medium,
        Preset::High => Quality::High,
        Preset::Ultra => Quality::Ultra,
    };
    let renderer = Renderer::new(
        Gpu::headless(&args.gpu)?,
        Settings::new(quality),
        &args.data.dir,
    );
    let up = renderer.uploader().clone();
    let tailor = Tailor::new(&up, &args.data.dir)?;
    let mut studio = Studio { renderer, args };
    // A renderer keeps to one scene.
    let scenery = *studio.args.scenes.first().context("name a scene")?;
    let mut scene = Scene::new();
    // A lift needs the bus closer to the curb than the middle of the lane.
    let aside = if scenery == Scenery::Lift { -0.9 } else { 0.0 };
    let home = Transform::at(DVec3::new(0.0, aside, 0.0));
    let args = &studio.args;
    let bus = Bus::park(&args.vehicle, home, &mut scene, &up, args.night)?;
    match scenery {
        Scenery::Farebox => studio.farebox(scene, &bus, &tailor),
        Scenery::Lift => studio.lift(scene, &bus, &tailor),
        s => studio.full(scene, &bus, &tailor, s == Scenery::Rear),
    }
}
