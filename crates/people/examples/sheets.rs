//! Renders people to PNG files, to look at.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::{Parser, ValueEnum};
use glam::{DVec3, Vec3};
use rayon::prelude::*;
use rtd_passengers::{ActivityKind, Cues, Expression, FareMedia, Gaze, Mobility, RiderId};
use rtd_people::*;
use rtd_render::*;

#[derive(Parser)]
struct Args {
    #[arg(value_enum)]
    sheets: Vec<Sheet>,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    #[arg(long, default_value_t = 960)]
    width: u32,
    #[arg(long, default_value_t = 540)]
    height: u32,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Views to render of `turn`, or people in `lineup`.
    #[arg(long)]
    count: Option<u64>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Sheet {
    /// A row of riders from `rtd-passengers`' range of appearances.
    Lineup,
    /// One person from several sides.
    Turn,
    Faces,
    Feelings,
    /// Frames of motion, left to right.
    Walk,
    Run,
    Sit,
    Tap,
    Acts,
}

struct Studio {
    renderer: Renderer,
    tailor: Tailor,
    args: Args,
}

struct Shot {
    scene: Scene,
    crowd: Crowd,
    next: u64,
}

impl Shot {
    fn new(studio: &Studio) -> Self {
        let mut scene = Scene::new();
        // A bright morning under thin cloud, with the sun behind the camera.
        scene.environment.unix_time = utc(2026, 5, 12, 15.2);
        scene.environment.weather = Weather {
            clouds: 0.45,
            cirrus: 0.6,
            ..Weather::clear()
        };
        let mut floor = MeshData::new();
        floor.cuboid(
            Surface::Sidewalk.into(),
            Vec3::new(-30.0, -30.0, -0.2),
            Vec3::new(30.0, 30.0, 0.0),
        );
        let floor = studio.renderer.uploader().upload_mesh(&floor);
        scene.add(Instance::new(floor, Transform::at(DVec3::ZERO)));
        Self {
            scene,
            crowd: Crowd::new(),
            next: 0,
        }
    }

    /// Plays `stage` from two seconds before, so that springs settle.
    fn place(&mut self, c: &Arc<Character>, stage: Stage) {
        self.play(c, stage, 2.0, |_, _| {});
    }

    /// Runs `seconds` of motion, with `f` setting the stage for the time
    /// left until the frame shown.
    fn play(
        &mut self,
        c: &Arc<Character>,
        stage: Stage,
        seconds: f32,
        f: impl Fn(&mut Stage, f32),
    ) {
        let id = self.next;
        self.next += 1;
        self.crowd.add(&mut self.scene, id, c.clone());
        let dt = 1.0 / 60.0;
        let n = (seconds / dt) as i32;
        let eye = stage.frame.position;
        for i in 0..=n {
            let left = (n - i) as f32 * dt;
            let mut s = stage.clone();
            s.elapsed = (s.elapsed - left).max(0.0);
            f(&mut s, left);
            let cast = [Cast {
                id,
                stage: s,
                floor: &|_| 0.0,
            }];
            self.crowd.update(&mut self.scene, &cast, eye, dt);
        }
    }
}

fn at(x: f32, y: f32, facing: f32) -> Stage {
    Stage {
        position: Vec3::new(x, y, 0.0),
        facing,
        ..Stage::standing(Transform::at(DVec3::ZERO))
    }
}

impl Studio {
    fn shoot(
        &mut self,
        name: &str,
        mut shot: Shot,
        eye: Vec3,
        target: Vec3,
        fov: f32,
    ) -> Result<()> {
        let mut camera = Camera::look_at(eye.as_dvec3(), target.as_dvec3());
        camera.fov_y = fov.to_radians();
        let (w, h) = (self.args.width, self.args.height);
        let capture = Capture::new(self.renderer.gpu(), w, h);
        self.renderer.flush_uploads();
        shot.scene.cut();
        for _ in 0..8 {
            self.renderer
                .render(&mut shot.scene, &camera, 0.3, capture.target(), |_| {});
        }
        let path = self.args.out.join(format!("{name}.png"));
        capture.save_png(self.renderer.gpu(), &path)?;
        println!("{}", path.display());
        Ok(())
    }

    fn cast(&self, n: u64) -> Vec<Arc<Character>> {
        let kinds = [
            Kind::Pedestrian,
            Kind::Student,
            Kind::Pedestrian,
            Kind::OfficeWorker,
            Kind::Pedestrian,
            Kind::ConstructionWorker,
            Kind::Child,
            Kind::Pedestrian,
            Kind::Traveler,
            Kind::Operator,
            Kind::Pedestrian,
            Kind::Skier,
        ];
        let (tailor, seed) = (&self.tailor, self.args.seed);
        (0..n)
            .into_par_iter()
            .map(|i| {
                let kind = kinds[(i % kinds.len() as u64) as usize];
                let warmth = [0.2, 0.75, 0.45][(i % 3) as usize];
                let a = Appearance::seeded(seed * 1000 + i, kind, warmth);
                Arc::new(tailor.make(&a))
            })
            .collect()
    }

    fn draw(&mut self, sheet: Sheet) -> Result<()> {
        let mut shot = Shot::new(self);
        let count = self.args.count;
        match sheet {
            Sheet::Lineup => {
                let n = count.unwrap_or(20);
                let people = self.cast(n);
                let row = n.div_ceil(2) as i32;
                for (i, c) in people.iter().enumerate() {
                    let (k, back) = (i as i32 % row, i as i32 / row);
                    let y = (k as f32 - (row - 1) as f32 / 2.0) * 0.72 + back as f32 * 0.36;
                    shot.place(c, at(-0.9 * back as f32, y, 0.0));
                    if i < 3 {
                        println!("{:?} triangles, aged {}", c.triangles, c.age);
                    }
                }
                self.shoot(
                    "lineup",
                    shot,
                    Vec3::new(9.0, 0.0, 1.7),
                    Vec3::new(0.0, 0.0, 0.95),
                    27.0,
                )
            }
            Sheet::Turn => {
                let c = self.cast(1).remove(0);
                let n = count.unwrap_or(5);
                for i in 0..n {
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    let y = (i as f32 - (n - 1) as f32 / 2.0) * 0.85;
                    shot.place(&c, at(0.0, y, a));
                }
                self.shoot(
                    "turn",
                    shot,
                    Vec3::new(6.0, 0.0, 1.3),
                    Vec3::new(0.0, 0.0, 0.92),
                    22.0,
                )
            }
            Sheet::Faces => {
                let people = self.cast(count.unwrap_or(4));
                let n = people.len() as f32;
                for (i, c) in people.iter().enumerate() {
                    // Eyes level, on lifts of different heights.
                    let y = (i as f32 - (n - 1.0) / 2.0) * 0.44;
                    let mut s = at(0.0, y, 0.35 * (i as f32 - 1.5).signum());
                    s.frame.position.z = f64::from(1.75 - c.skeleton.height);
                    let q = glam::Quat::from_rotation_z(0.6 * s.facing);
                    s.gaze =
                        Some(s.position + q * Vec3::X * 2.4 + Vec3::Z * (c.skeleton.height - 0.11));
                    shot.place(c, s);
                }
                let span = n * 0.44 * 9.0 / 16.0;
                let fov = (span / 2.4 / 2.0).atan().to_degrees() * 2.0;
                self.shoot(
                    "faces",
                    shot,
                    Vec3::new(2.4, 0.0, 1.64),
                    Vec3::new(0.0, 0.0, 1.60),
                    fov,
                )
            }
            Sheet::Feelings => {
                let c = self.cast(2).remove(1);
                let list = [
                    Expression::Neutral,
                    Expression::Smile,
                    Expression::Laugh,
                    Expression::Annoyed,
                    Expression::Angry,
                    Expression::Worried,
                    Expression::Frightened,
                    Expression::Pained,
                    Expression::Sad,
                    Expression::Weary,
                ];
                let list = &list[if count == Some(2) { 5..10 } else { 0..5 }];
                for (i, e) in list.iter().enumerate() {
                    let y = (i as f32 - 2.0) * 0.40;
                    let mut s = at(0.0, y, 0.0);
                    s.frame.position.z = f64::from(1.75 - c.skeleton.height);
                    s.gaze = Some(Vec3::new(2.4, y, c.skeleton.height - 0.1));
                    s.cues.expression = *e;
                    shot.place(&c, s);
                }
                self.shoot(
                    "feelings",
                    shot,
                    Vec3::new(2.4, 0.0, 1.45),
                    Vec3::new(0.0, 0.0, 1.45),
                    18.0,
                )
            }
            Sheet::Walk | Sheet::Run => {
                let c = self.cast(1).remove(0);
                let run = matches!(sheet, Sheet::Run);
                let v = if run { 3.2 } else { 1.35 };
                for i in 0..8 {
                    let x = (i as f32 - 3.5) * if run { 1.1 } else { 0.8 };
                    let mut s = at(x, 0.0, 0.0);
                    s.speed = v;
                    s.activity = if run {
                        ActivityKind::Run
                    } else {
                        ActivityKind::Walk
                    };
                    let lead = 2.0 + i as f32 * if run { 0.1 } else { 0.14 };
                    shot.play(&c, s, lead, |s, left| s.position.x -= v * left);
                }
                let name = if run { "run" } else { "walk" };
                self.shoot(
                    name,
                    shot,
                    Vec3::new(0.0, -9.0, 1.1),
                    Vec3::new(0.0, 0.0, 0.95),
                    if run { 30.0 } else { 24.0 },
                )
            }
            Sheet::Sit => {
                let c = self.cast(1).remove(0);
                for i in 0..8 {
                    let mut s = at((i as f32 - 3.5) * 0.85, 0.0, 0.0);
                    s.activity = ActivityKind::SitDown;
                    s.duration = Some(1.6);
                    s.elapsed = i as f32 / 7.0 * 1.8;
                    s.seat = Some(SeatShape::default());
                    let e = s.elapsed;
                    shot.play(&c, s, 1.5 + e, move |s, left| {
                        s.elapsed = (e - left).max(0.0);
                    });
                }
                self.shoot(
                    "sit",
                    shot,
                    Vec3::new(0.0, -9.0, 1.1),
                    Vec3::new(0.0, 0.0, 0.9),
                    24.0,
                )
            }
            Sheet::Tap => {
                let c = self.cast(1).remove(0);
                for i in 0..8 {
                    let x = (i as f32 - 3.5) * 0.85;
                    let mut s = at(x, 0.0, 0.0);
                    s.activity = ActivityKind::Tap {
                        media: FareMedia::MyRideCard,
                    };
                    s.duration = Some(1.6);
                    s.elapsed = i as f32 / 7.0 * 1.6;
                    let e = s.elapsed;
                    shot.play(&c, s, 1.5 + e, move |s, left| {
                        s.elapsed = (e - left).max(0.0);
                        if left > e {
                            s.activity = ActivityKind::Stand;
                        }
                    });
                }
                self.shoot(
                    "tap",
                    shot,
                    Vec3::new(0.0, -9.0, 1.1),
                    Vec3::new(0.0, 0.0, 0.9),
                    24.0,
                )
            }
            Sheet::Acts => {
                let list = [
                    ActivityKind::SignalVehicle,
                    ActivityKind::UsePhone,
                    ActivityKind::Read,
                    ActivityKind::ShiverOrStamp,
                    ActivityKind::HoldOn,
                    ActivityKind::PayCash,
                    ActivityKind::SearchForFare,
                    ActivityKind::Converse { with: RiderId(0) },
                    ActivityKind::Weep,
                    ActivityKind::Stumble,
                    ActivityKind::Sit,
                    ActivityKind::UsePhone,
                    ActivityKind::Doze,
                    ActivityKind::PullCord,
                    ActivityKind::Eat,
                    ActivityKind::RideSecured { rear_facing: false },
                    ActivityKind::MedicalEmergency,
                    ActivityKind::OnFloor,
                ];
                let people = self.cast(list.len() as u64);
                for (i, (kind, c)) in list.into_iter().zip(&people).enumerate() {
                    let row = i / 9;
                    let mut s = at(-1.6 * row as f32, ((i % 9) as f32 - 4.0) * 0.95, 0.35);
                    s.activity = kind;
                    s.elapsed = 0.75;
                    if row > 0 && kind != ActivityKind::OnFloor {
                        s.seat = Some(SeatShape::default());
                    }
                    if kind == ActivityKind::HoldOn {
                        let q = glam::Quat::from_rotation_z(s.facing);
                        s.hold = Some(Grip {
                            at: s.position + q * Vec3::new(0.3, 0.2, 1.45),
                            bar: Vec3::Z,
                        });
                    }
                    if matches!(kind, ActivityKind::RideSecured { .. }) {
                        s.mobility = Mobility::ManualWheelchair;
                    }
                    s.cues = Cues {
                        gaze: if kind == ActivityKind::UsePhone {
                            Gaze::Phone
                        } else {
                            Gaze::Ahead
                        },
                        ..Cues::default()
                    };
                    shot.place(c, s);
                }
                self.shoot(
                    "acts",
                    shot,
                    Vec3::new(9.0, 0.0, 3.2),
                    Vec3::new(-0.8, 0.0, 0.7),
                    28.0,
                )
            }
        }
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let args = Args::parse();
    std::fs::create_dir_all(&args.out)?;
    let renderer = Renderer::new(Gpu::headless()?, Settings::new(Quality::Medium));
    let tailor = Tailor::new(renderer.uploader())?;
    let sheets = args.sheets.clone();
    let mut studio = Studio {
        renderer,
        tailor,
        args,
    };
    for sheet in sheets {
        studio.draw(sheet)?;
    }
    Ok(())
}
