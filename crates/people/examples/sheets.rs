//! Renders people to PNG files, to look at.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::{Parser, ValueEnum};
use glam::{DVec3, Vec3};
use rayon::prelude::*;
use rtd_passengers::{
    ActivityKind, BagKind, Cues, Expression, FacialHair, FareMedia, Gaze, Gender, Headwear,
    Mobility, Outfit, RiderId,
};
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
    /// One person's head from three sides.
    Head,
    /// One face, close.
    Portrait,
    Feelings,
    /// Frames of motion, left to right.
    Walk,
    Run,
    Sit,
    Tap,
    Acts,
    /// Mobility aids, standing or seated, and moving.
    Aids,
    /// Belongings.
    Things,
    /// Headwear and eyewear.
    Hats,
    /// One person in each outfit.
    Outfits,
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
            next: 40,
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
            Sheet::Head => {
                let c = self.cast(count.unwrap_or(1)).pop().unwrap();
                for i in 0..3 {
                    let y = (i as f32 - 1.0) * 0.42;
                    let mut s = at(0.0, y, [0.0, 0.7, 1.5][i]);
                    s.frame.position.z = f64::from(1.75 - c.skeleton.height);
                    let q = glam::Quat::from_rotation_z(s.facing);
                    s.gaze =
                        Some(s.position + q * Vec3::X * 3.0 + Vec3::Z * (c.skeleton.height - 0.11));
                    shot.place(&c, s);
                    println!(
                        "{:?}",
                        shot.crowd
                            .actor(40 + i as u64)
                            .map(|a| (a.eyes(), a.morphs()))
                    );
                }
                self.shoot(
                    "head",
                    shot,
                    Vec3::new(2.4, 0.0, 1.62),
                    Vec3::new(0.0, 0.0, 1.61),
                    16.5,
                )
            }
            Sheet::Portrait => {
                let c = self.cast(count.unwrap_or(1)).pop().unwrap();
                for i in 0..2 {
                    let y = (i as f32 - 0.5) * 0.30;
                    let mut s = at(0.0, y, [0.1, -0.9][i]);
                    s.frame.position.z = f64::from(1.75 - c.skeleton.height);
                    s.gaze = Some(if i == 0 {
                        Vec3::new(1.4, 0.0, c.skeleton.height - 0.12)
                    } else {
                        Vec3::new(1.4, y - 1.6, c.skeleton.height - 0.12)
                    });
                    shot.place(&c, s);
                }
                self.shoot(
                    "portrait",
                    shot,
                    Vec3::new(1.4, 0.0, 1.65),
                    Vec3::new(0.0, 0.0, 1.635),
                    13.5,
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
            Sheet::Aids => {
                use Mobility::*;
                let list = [
                    (ManualWheelchair, vec![]),
                    (PowerWheelchair, vec![]),
                    (Scooter, vec![]),
                    (Walker, vec![]),
                    (Cane, vec![]),
                    (Crutches, vec![]),
                    (Unaided, vec![Prop::WhiteCane]),
                    (Unaided, vec![Prop::ServiceDog]),
                ];
                let people = self.cast(list.len() as u64);
                let moving = count == Some(2);
                for (i, ((mobility, props), c)) in list.into_iter().zip(&people).enumerate() {
                    let mut s = at(0.0, (i as f32 - 3.5) * 1.05, 0.65);
                    s.mobility = mobility;
                    s.props = props;
                    let v = if moving { 0.9 } else { 0.0 };
                    s.speed = v;
                    let ahead = glam::Quat::from_rotation_z(s.facing) * Vec3::X;
                    if moving {
                        s.activity = ActivityKind::Walk;
                    }
                    shot.play(c, s, 2.3, |s, left| s.position -= ahead * v * left);
                }
                let name = if moving { "aids-moving" } else { "aids" };
                self.shoot(
                    name,
                    shot,
                    Vec3::new(8.0, 0.0, 1.5),
                    Vec3::new(0.0, 0.0, 0.78),
                    34.0,
                )
            }
            Sheet::Hats => {
                use Headwear::*;
                let set = [Beanie, Cap, SunHat, CowboyHat, HardHat]
                    .into_iter()
                    .chain([BikeHelmet, Hijab, Turban, Headwrap, None]);
                let set: Vec<_> = set
                    .skip(if count == Some(2) { 5 } else { 0 })
                    .take(5)
                    .collect();
                for (i, h) in set.into_iter().enumerate() {
                    let kind = if h == HardHat {
                        Kind::ConstructionWorker
                    } else {
                        Kind::Pedestrian
                    };
                    let mut seed = self.args.seed * 100 + i as u64;
                    let woman = matches!(h, SunHat | Hijab | Headwrap);
                    let mut a = Appearance::seeded(seed, kind, 0.4);
                    while (a.gender == Gender::Woman) != woman {
                        seed += 10;
                        a = Appearance::seeded(seed, kind, 0.4);
                    }
                    a.look.headwear = h;
                    a.look.glasses = i % 2 == 0;
                    a.look.face_mask = h == None;
                    if h == Turban {
                        a.look.facial_hair = FacialHair::Beard;
                    }
                    let c = Arc::new(self.tailor.make(&a));
                    let y = (i as f32 - 2.0) * 0.42;
                    let mut s = at(0.0, y, 0.45);
                    s.frame.position.z = f64::from(1.75 - c.skeleton.height);
                    s.gaze = Some(Vec3::new(2.4, y + 0.4, c.skeleton.height - 0.12));
                    shot.place(&c, s);
                }
                let name = if count == Some(2) { "hats-2" } else { "hats" };
                self.shoot(
                    name,
                    shot,
                    Vec3::new(2.4, 0.0, 1.62),
                    Vec3::new(0.0, 0.0, 1.58),
                    25.0,
                )
            }
            Sheet::Outfits => {
                use Outfit::*;
                let set = [
                    Casual,
                    Office,
                    Suit,
                    Scrubs,
                    HighVisibility,
                    Kitchen,
                    Retail,
                    Security,
                    SchoolClothes,
                    Athletic,
                    Outdoor,
                    TeamJersey,
                    Dressy,
                    Layered,
                ];
                let looks: Vec<Appearance> = set
                    .into_iter()
                    .enumerate()
                    .map(|(i, o)| {
                        let warmth = if o == Outdoor || o == Layered {
                            0.9
                        } else {
                            0.3
                        };
                        let mut a = Appearance::seeded(
                            self.args.seed * 50 + i as u64,
                            Kind::Pedestrian,
                            warmth,
                        );
                        a.look.outfit = o;
                        a.backpack = false;
                        a
                    })
                    .chain(
                        [Kind::Operator, Kind::Skier]
                            .into_iter()
                            .map(|k| Appearance::seeded(self.args.seed * 50, k, 0.3)),
                    )
                    .collect();
                let part = count.unwrap_or(1) as usize - 1;
                for (i, a) in looks.iter().skip(part * 8).take(8).enumerate() {
                    let c = Arc::new(self.tailor.make(a));
                    shot.place(&c, at(0.0, (i as f32 - 3.5) * 0.72, 0.3));
                }
                self.shoot(
                    &format!("outfits-{}", part + 1),
                    shot,
                    Vec3::new(7.0, 0.0, 1.35),
                    Vec3::new(0.0, 0.0, 0.92),
                    26.0,
                )
            }
            Sheet::Things => {
                let bag = |kind, color, size| Prop::Bag { kind, color, size };
                let blue = [38, 66, 118];
                let red = [150, 34, 36];
                let list = [
                    vec![bag(BagKind::Checked, red, [500, 300, 740]), Prop::Cup],
                    vec![
                        bag(BagKind::Skis, blue, [1720, 140, 120]),
                        bag(BagKind::SkiPoles, red, [1200, 100, 60]),
                        bag(BagKind::BootBag, [38, 38, 42], [450, 350, 400]),
                    ],
                    vec![bag(BagKind::Snowboard, blue, [1550, 300, 120])],
                    vec![Prop::Stroller { color: blue }],
                    vec![Prop::Bicycle {
                        color: red,
                        electric: false,
                    }],
                    vec![Prop::Groceries, Prop::Groceries],
                    vec![Prop::Umbrella {
                        color: red,
                        open: true,
                    }],
                    vec![Prop::Tote { color: blue }, Prop::Flowers],
                    vec![bag(BagKind::Duffel, blue, [750, 350, 350])],
                    vec![Prop::Infant { color: blue }],
                    vec![Prop::Handbag { color: red }],
                    vec![Prop::PetCarrier { color: blue }],
                    vec![Prop::FoldingCart],
                    vec![Prop::GuitarCase, Prop::Skateboard],
                    vec![
                        Prop::Sack {
                            color: [52, 54, 58],
                        },
                        Prop::Bedroll,
                    ],
                    vec![Prop::Flag { color: red }, Prop::ToolBag],
                ];
                let people = self.cast(list.len() as u64);
                let seated = count == Some(2);
                for (i, (props, c)) in list.into_iter().zip(&people).enumerate() {
                    let row = i / 8;
                    let mut s = at(-2.0 * row as f32, ((i % 8) as f32 - 3.5) * 1.12, 0.5);
                    s.props = props;
                    if seated {
                        s.seat = Some(SeatShape::default());
                        s.activity = ActivityKind::Sit;
                    }
                    shot.place(c, s);
                }
                let name = if seated { "things-seated" } else { "things" };
                self.shoot(
                    name,
                    shot,
                    Vec3::new(9.0, 0.0, 3.4),
                    Vec3::new(-0.9, 0.0, 0.62),
                    32.0,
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
