//! Renders people to PNG files, to look at.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::{Parser, ValueEnum};
use glam::{DVec3, Vec3};
use rayon::prelude::*;
use rtd_core::pack::DataArgs;
use rtd_passengers::{
    ActivityKind, BagKind, Cues, Expression, FacialHair, FareMedia, Gaze, Gender, Gesture,
    Headwear, Mobility, Outfit, RiderId,
};
use rtd_people::*;
use rtd_render::*;

const TOT: Child = Child {
    look: 5,
    tone: 3,
    warm: true,
};

#[derive(Clone, Parser)]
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
    /// Closer than the sheet's view, at a point this far to the left.
    #[arg(long, default_value_t = 1.0)]
    zoom: f32,
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    left: f32,
    /// How warmly everybody dresses, from 0 to 1.
    #[arg(long)]
    warmth: Option<f32>,
    /// Shows only people within four years of this age.
    #[arg(long)]
    age: Option<u8>,
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Sheet {
    /// A row of riders from `rtd-passengers`' range of appearances.
    Lineup,
    /// A row of skiers and snowboarders.
    Skiers,
    /// Suitcases, duffels, and ski gear up close.
    Luggage,
    /// One person from several sides.
    Turn,
    Faces,
    /// Three rows of heads, as large as from the seat behind.
    Backs,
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
    /// Idling, listening, and talking, with several feelings.
    Talk,
    /// Mobility aids, standing or seated, and moving.
    Aids,
    /// Belongings.
    Things,
    /// Headwear and eyewear.
    Hats,
    /// One person in each outfit.
    Outfits,
    /// Riders in a simple bus; `--count 2` brakes hard.
    Bus,
    /// A crowd at a stop, in a bus's headlights.
    Dusk,
    /// Skiers climbing a coach's steps.
    Steps,
    /// Frames of the activity numbered by `--count`.
    Strip,
    /// Prints what people cost.
    Cost,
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
    floor: fn(Vec3) -> f32,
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
            next: 40 * studio.args.seed,
            floor: |_| 0.0,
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
                floor: &self.floor,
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
        let ahead = (target - eye).normalize();
        let target = target + Vec3::Z.cross(ahead).normalize() * self.args.left;
        let mut camera = Camera::look_at(eye.as_dvec3(), target.as_dvec3());
        camera.fov_y = fov.to_radians() / self.args.zoom;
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
        let (tailor, args, seed) = (&self.tailor, &self.args, self.args.seed);
        (0..n)
            .into_par_iter()
            .map(|i| {
                let kind = match args.age {
                    Some(0..14) => Kind::Child,
                    Some(14..18) => Kind::Student,
                    Some(_) => Kind::Pedestrian,
                    None => kinds[(i % kinds.len() as u64) as usize],
                };
                let warmth = [0.2, 0.75, 0.45][(i % 3) as usize];
                let warmth = args.warmth.unwrap_or(warmth);
                let make = |n: u64| Appearance::seeded(seed * 1000 + i + n * 97, kind, warmth);
                let suits = |a: &Appearance| args.age.is_none_or(|age| a.age.abs_diff(age) < 5);
                let a = (0..200).map(make).find(suits);
                Arc::new(tailor.make(&a.unwrap_or_else(|| make(0))))
            })
            .collect()
    }

    fn draw(&mut self, sheet: Sheet) -> Result<()> {
        let mut shot = Shot::new(self);
        let count = self.args.count;
        match sheet {
            Sheet::Lineup | Sheet::Skiers => {
                let n = count.unwrap_or(20);
                let people = match sheet {
                    Sheet::Skiers => {
                        let make =
                            |i| Appearance::seeded(self.args.seed * 100 + i, Kind::Skier, 0.85);
                        let all = (0..n).into_par_iter();
                        all.map(|i| Arc::new(self.tailor.make(&make(i)))).collect()
                    }
                    _ => self.cast(n),
                };
                let row = n.div_ceil(2) as i32;
                let wide = if matches!(sheet, Sheet::Skiers) {
                    1.05
                } else {
                    0.72
                };
                for (i, c) in people.iter().enumerate() {
                    let (k, back) = (i as i32 % row, i as i32 / row);
                    let y = (k as f32 - (row - 1) as f32 / 2.0) * wide + back as f32 * wide / 2.0;
                    let mut stage = at(-0.9 * back as f32, y, 0.0);
                    if matches!(sheet, Sheet::Skiers) {
                        stage.props = luggage().into_iter().take(4).cycle().nth(i).unwrap();
                    }
                    shot.place(c, stage);
                    if i < 3 {
                        println!("{:?} triangles, aged {}", c.triangles, c.age);
                    }
                }
                self.shoot(
                    &format!("{sheet:?}").to_lowercase(),
                    shot,
                    Vec3::new(9.0, 0.0, 1.7),
                    Vec3::new(0.0, 0.0, 0.95),
                    27.0,
                )
            }
            Sheet::Luggage => {
                let list = luggage();
                let first = self.args.seed as usize;
                let n = count.unwrap_or(8) as usize;
                for (i, props) in list.into_iter().cycle().skip(first).take(n).enumerate() {
                    let a = Appearance::seeded(300 + (first + i) as u64, Kind::Skier, 0.85);
                    let y = (i as f32 - (n - 1) as f32 / 2.0) * 1.05;
                    let mut s = at(0.0, y, 0.35);
                    s.props = props;
                    shot.place(&Arc::new(self.tailor.make(&a)), s);
                }
                self.shoot(
                    "luggage",
                    shot,
                    Vec3::new(7.0, 0.0, 1.5),
                    Vec3::new(0.0, 0.0, 0.90),
                    36.0,
                )
            }
            Sheet::Turn => {
                // The thousands of the seed choose a kind.
                let seed = self.args.seed;
                let kind = match seed / 1000 {
                    0 => None,
                    1 => Some(Kind::Skier),
                    2 => Some(Kind::OfficeWorker),
                    3 => Some(Kind::Traveler),
                    4 => Some(Kind::Operator),
                    _ => Some(Kind::Child),
                };
                let c = match kind {
                    Some(kind) => {
                        let a = Appearance::seeded(seed % 1000, kind, 0.85);
                        Arc::new(self.tailor.make(&a))
                    }
                    None => self.cast(1).remove(0),
                };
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
            Sheet::Backs => {
                for (i, c) in self.cast(count.unwrap_or(18)).iter().enumerate() {
                    let (row, y) = ((i / 6) as f32 - 1.0, (i % 6) as f32 - 2.5);
                    let turn = std::f32::consts::PI + 0.4 * ((i % 3) as f32 - 1.0);
                    let mut s = at(0.6 * row, 0.38 * y, turn);
                    s.frame.position.z = f64::from(1.75 - 0.42 * row - c.skeleton.height);
                    shot.place(c, s);
                }
                self.shoot(
                    "backs",
                    shot,
                    Vec3::new(5.0, 0.0, 1.8),
                    Vec3::new(0.0, 0.0, 1.58),
                    14.6,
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
                    let y = (i as f32 - 2.0) * 0.33;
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
                    21.0,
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
                    (
                        Unaided,
                        vec![Prop::Dog {
                            coat: [150, 146, 142],
                        }],
                    ),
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
                    vec![Prop::Stroller {
                        color: blue,
                        child: Some(TOT),
                        folded: true,
                    }],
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
                    vec![Prop::Infant(TOT)],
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
            Sheet::Talk => {
                use {ActivityKind as A, Expression as E};
                let with = A::Converse { with: RiderId(0) };
                let list = [
                    (A::Stand, E::Neutral, Gesture::None, false),
                    (A::Stand, E::Neutral, Gesture::None, false),
                    (A::Stand, E::Annoyed, Gesture::None, false),
                    (A::Stand, E::Worried, Gesture::None, false),
                    (with, E::Neutral, Gesture::None, false),
                    (A::Stand, E::Smile, Gesture::Wave, false),
                    (A::Stand, E::Neutral, Gesture::Shrug, false),
                    (A::Stand, E::Laugh, Gesture::None, false),
                    (with, E::Neutral, Gesture::None, true),
                    (with, E::Neutral, Gesture::None, true),
                    (A::Argue, E::Angry, Gesture::None, true),
                    (with, E::Smile, Gesture::None, true),
                    (with, E::Worried, Gesture::None, true),
                    (with, E::Sad, Gesture::None, true),
                    (A::Stand, E::Neutral, Gesture::CrossArms, false),
                    (A::Stand, E::Neutral, Gesture::CheckTime, false),
                ];
                let people = self.cast(list.len() as u64);
                let seated = count.is_some_and(|c| c % 2 == 0);
                for (i, ((kind, feeling, gesture, speaking), c)) in
                    list.into_iter().zip(&people).enumerate()
                {
                    let (row, k) = (i / 8, i % 8);
                    let mut s = at(-1.8 * row as f32, (k as f32 - 3.5) * 1.0, 0.3);
                    s.activity = if seated && kind == A::Stand {
                        A::Sit
                    } else {
                        kind
                    };
                    s.seat = seated.then(SeatShape::default);
                    s.cues.expression = feeling;
                    s.cues.gesture = gesture;
                    s.speaking = speaking;
                    // Everybody waits a while, to show the motion's variety.
                    let wait = 1.3 * count.unwrap_or(1) as f32 + 0.4 * i as f32;
                    shot.play(c, s, wait, |_, _| {});
                }
                self.shoot(
                    if seated { "talk-seated" } else { "talk" },
                    shot,
                    Vec3::new(9.0, 0.0, 3.2),
                    Vec3::new(-0.9, 0.0, 0.8),
                    27.0,
                )
            }
            Sheet::Cost => {
                self.cost();
                Ok(())
            }
            Sheet::Bus => self.bus(shot, count == Some(2)),
            Sheet::Dusk => self.dusk(shot),
            Sheet::Steps => self.steps(shot),
            Sheet::Strip => self.strip(shot, count.unwrap_or(0) as usize),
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

/// Floor of a coach's stairwell, climbing toward +y.
fn stairs(p: Vec3) -> f32 {
    ((p.y / 0.30).floor() + 1.0).clamp(0.0, 4.0) * 0.21
}

impl Studio {
    fn cost(&self) {
        let start = std::time::Instant::now();
        let people = self.cast(48);
        println!("{:?} to make 48 people", start.elapsed());
        for i in 0..people[0].triangles.len() {
            let sum: usize = people.iter().map(|c| c.triangles[i]).sum();
            println!("level {i}: {} triangles", sum / people.len());
        }
        let bytes: usize = people.iter().map(|c| c.bytes).sum();
        println!("{} kB of meshes each", bytes / people.len() / 1000);
        let acts = [
            ActivityKind::Sit,
            ActivityKind::UsePhone,
            ActivityKind::HoldOn,
            ActivityKind::Walk,
            ActivityKind::Stand,
        ];
        let mut actors: Vec<(Actor, Stage)> = (0..150)
            .map(|i| {
                let mut s = at(0.0, 0.0, 0.3);
                s.activity = acts[i % 5];
                match s.activity {
                    ActivityKind::Sit => s.seat = Some(SeatShape::default()),
                    ActivityKind::Walk => s.speed = 1.2,
                    ActivityKind::HoldOn => {
                        s.hold = Some(Grip {
                            at: Vec3::new(0.3, 0.2, 1.4),
                            bar: Vec3::Z,
                        })
                    }
                    _ => {}
                }
                if i % 4 == 0 {
                    s.props = vec![Prop::Tote { color: [90; 3] }];
                }
                (Actor::new(people[i % people.len()].clone(), i as u64), s)
            })
            .collect();
        let mut times: Vec<f64> = (0..600)
            .map(|_| {
                let start = std::time::Instant::now();
                for (a, s) in &mut actors {
                    s.position.x += s.speed / 60.0;
                    a.update(s, &|_| 0.0, 1.0 / 60.0);
                }
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "150 poses on one core: {:.2} ms at best, {:.2} ms median",
            times[0], times[300]
        );
    }

    fn build(&self, shot: &mut Shot, mesh: &MeshData) {
        let mesh = self.renderer.uploader().upload_mesh(mesh);
        shot.scene
            .add(Instance::new(mesh, Transform::at(DVec3::ZERO)));
    }

    /// Riders seated and standing, seen from the front of the aisle.
    fn bus(&mut self, mut shot: Shot, braking: bool) -> Result<()> {
        let mut b = MeshData::new();
        let floor: MaterialId = Surface::Rubber.into();
        let panel: MaterialId = Surface::MetalPainted.into();
        let steel: MaterialId = Surface::MetalBrushed.into();
        let seat: MaterialId = Surface::Fabric.into();
        b.cuboid(
            floor,
            Vec3::new(-9.0, -1.25, -0.05),
            Vec3::new(1.0, 1.25, 0.004),
        );
        b.cuboid(
            panel,
            Vec3::new(-9.0, -1.25, 2.2),
            Vec3::new(1.0, 1.25, 2.25),
        );
        b.cuboid(
            panel,
            Vec3::new(-9.05, -1.25, 0.0),
            Vec3::new(-9.0, 1.25, 2.2),
        );
        for s in [1.0f32, -1.0] {
            let wall = |b: &mut MeshData, x0, x1, z0, z1| {
                let y = [s * 1.25, s * 1.30];
                b.cuboid(
                    panel,
                    Vec3::new(x0, y[0].min(y[1]), z0),
                    Vec3::new(x1, y[0].max(y[1]), z1),
                );
            };
            wall(&mut b, -9.0, 1.0, 0.0, 0.92);
            wall(&mut b, -9.0, 1.0, 1.85, 2.2);
            for k in 0..7 {
                let x = -9.0 + 1.6 * k as f32;
                wall(&mut b, x, x + 0.09, 0.92, 1.85);
            }
            b.cylinder(
                steel,
                Vec3::new(-9.0, s * 0.42, 1.92),
                Vec3::new(1.0, s * 0.42, 1.92),
                0.016,
                0.016,
                10,
            );
        }
        let people = self.cast(20);
        let mut people = people.iter();
        let acts = [
            ActivityKind::UsePhone,
            ActivityKind::LookOutWindow,
            ActivityKind::Doze,
            ActivityKind::Converse { with: RiderId(0) },
            ActivityKind::Sit,
            ActivityKind::Read,
            ActivityKind::Sit,
            ActivityKind::Eat,
        ];
        let pull = if braking { Vec3::X * -3.2 } else { Vec3::ZERO };
        let mut n = 0;
        for row in 0..5 {
            let x = -1.6 - 0.80 * row as f32;
            for y in [0.99, 0.55, -0.55, -0.99f32] {
                b.cuboid(
                    seat,
                    Vec3::new(x - 0.24, y - 0.205, 0.36),
                    Vec3::new(x + 0.21, y + 0.205, 0.44),
                );
                b.cuboid(
                    seat,
                    Vec3::new(x - 0.31, y - 0.205, 0.42),
                    Vec3::new(x - 0.25, y + 0.205, 1.02),
                );
                n += 1;
                if n % 7 == 5 || n % 11 == 8 {
                    continue;
                }
                let Some(c) = people.next() else { continue };
                let mut s = at(x, y, 0.0);
                s.activity = acts[n % acts.len()];
                s.cues.gaze = match s.activity {
                    ActivityKind::UsePhone => Gaze::Phone,
                    ActivityKind::LookOutWindow => Gaze::Window,
                    ActivityKind::Read => Gaze::Down,
                    _ => Gaze::Around,
                };
                s.seat = Some(SeatShape {
                    window: y.signum(),
                    ..SeatShape::default()
                });
                s.acceleration = pull;
                s.elapsed = 5.0;
                shot.play(c, s, 2.0, |s, left| {
                    if left > 0.6 {
                        s.acceleration = Vec3::ZERO;
                    }
                });
            }
            let y = if row % 2 == 0 { 0.34 } else { -0.34 };
            b.cylinder(
                steel,
                Vec3::new(x - 0.28, y, 0.0),
                Vec3::new(x - 0.28, y, 2.2),
                0.016,
                0.016,
                12,
            );
        }
        self.build(&mut shot, &b);
        for (i, (x, y, facing, hold)) in [
            (-0.95, 0.10, 0.4, Vec3::new(-1.08, 0.42, 1.92)),
            (-2.15, -0.05, -0.5, Vec3::new(-1.88, 0.34, 1.32)),
            (-3.05, 0.02, 1.2, Vec3::new(-2.68, -0.34, 1.42)),
            (-4.0, 0.0, 0.1, Vec3::new(-3.9, -0.42, 1.92)),
        ]
        .into_iter()
        .enumerate()
        {
            let c = &self.cast(24)[20 + i];
            let mut s = at(x, y, facing);
            s.activity = if i == 1 {
                ActivityKind::UsePhone
            } else {
                ActivityKind::HoldOn
            };
            s.hold = Some(Grip {
                at: hold,
                bar: if hold.z > 1.8 { Vec3::X } else { Vec3::Z },
            });
            s.acceleration = pull;
            shot.play(c, s, 2.0, |s, left| {
                if left > 0.6 {
                    s.acceleration = Vec3::ZERO;
                }
            });
        }
        for x in [0.0, -2.5, -5.0, -7.5] {
            for y in [0.5, -0.5] {
                shot.scene.add_light(Light::point(
                    DVec3::new(x, y, 2.12),
                    [1.0, 0.96, 0.9],
                    60.0,
                    6.0,
                ));
            }
        }
        self.shoot(
            if braking { "bus-braking" } else { "bus" },
            shot,
            Vec3::new(0.85, -0.15, 1.72),
            Vec3::new(-3.2, 0.05, 0.98),
            62.0,
        )
    }

    fn dusk(&mut self, mut shot: Shot) -> Result<()> {
        shot.scene.environment.unix_time = utc(2026, 1, 14, 0.35);
        shot.scene.environment.weather = Weather::overcast();
        let kinds = [
            Kind::Pedestrian,
            Kind::OfficeWorker,
            Kind::Student,
            Kind::Traveler,
        ];
        let n = 14;
        for i in 0..n {
            let a = Appearance::seeded(self.args.seed * 900 + i, kinds[i as usize % 4], 0.85);
            let c = Arc::new(self.tailor.make(&a));
            let k = i as f32;
            let x = -k * 0.72 + 0.3 * (k * 2.3).sin();
            let mut s = at(
                x,
                1.0 + 0.55 * (k * 1.7).sin().abs() + 0.4 * (i % 3) as f32,
                -1.2 + 0.7 * (k * 3.1).sin(),
            );
            s.gaze = (i % 3 != 1).then_some(Vec3::new(9.0, -1.8, 1.8));
            s.activity = [
                ActivityKind::LookForVehicle,
                ActivityKind::UsePhone,
                ActivityKind::ShiverOrStamp,
                ActivityKind::Stand,
                ActivityKind::Stand,
            ][i as usize % 5];
            if i == 1 {
                s.activity = ActivityKind::SignalVehicle;
                s.elapsed = 1.4;
            }
            if i % 4 == 3 {
                s.props = vec![Prop::Bag {
                    kind: BagKind::Checked,
                    color: [40, 44, 60],
                    size: [500, 300, 740],
                }];
            }
            shot.place(&c, s);
        }
        let ahead = Vec3::new(-1.0, 0.04, -0.045).normalize();
        for y in [-3.0, -1.0] {
            shot.scene.add_light(Light {
                shadows: true,
                ..Light::spot(
                    DVec3::new(9.0, y, 0.85),
                    ahead,
                    [1.0, 0.95, 0.88],
                    14_000.0,
                    60.0,
                    0.12,
                    0.62,
                )
            });
        }
        shot.scene
            .add_light(Light::street_light(DVec3::new(-5.0, 3.6, 8.0)));
        self.shoot(
            "dusk",
            shot,
            Vec3::new(6.4, -2.6, 1.9),
            Vec3::new(-2.6, 1.15, 1.05),
            21.0,
        )
    }

    fn steps(&mut self, mut shot: Shot) -> Result<()> {
        shot.floor = stairs;
        let mut b = MeshData::new();
        for k in 0..4 {
            let y = 0.30 * k as f32;
            b.cuboid(
                Surface::Rubber.into(),
                Vec3::new(-3.2, y, 0.0),
                Vec3::new(
                    3.2,
                    if k == 3 { 2.5 } else { y + 0.3 },
                    0.21 * (k + 1) as f32,
                ),
            );
        }
        self.build(&mut shot, &b);
        let bag = |kind, size| Prop::Bag {
            kind,
            color: [38, 66, 118],
            size,
        };
        for i in 0..6u64 {
            let a = Appearance::seeded(self.args.seed * 70 + i, Kind::Skier, 0.8);
            let c = Arc::new(self.tailor.make(&a));
            let v = 0.42;
            let y = -0.75 + 0.36 * i as f32;
            let mut s = at(2.3 - 0.95 * i as f32, y, std::f32::consts::FRAC_PI_2);
            s.speed = v;
            s.activity = ActivityKind::StepUp;
            s.props = match i % 3 {
                0 => vec![
                    bag(BagKind::Skis, [1720, 140, 120]),
                    bag(BagKind::SkiPoles, [1200, 100, 60]),
                ],
                1 => vec![bag(BagKind::Snowboard, [1550, 300, 120])],
                _ => vec![bag(BagKind::BootBag, [450, 350, 400])],
            };
            shot.play(&c, s, 3.0, |s, left| {
                s.position.y -= v * left;
                s.position.z = stairs(s.position);
            });
        }
        self.shoot(
            "steps",
            shot,
            Vec3::new(6.2, -4.6, 1.9),
            Vec3::new(0.0, 0.2, 1.15),
            34.0,
        )
    }

    fn strip(&mut self, mut shot: Shot, which: usize) -> Result<()> {
        use ActivityKind::*;
        let (name, kind, length, props, aid) = [
            (
                "stow",
                StowBag,
                6.0,
                vec![Prop::Bag {
                    kind: BagKind::Checked,
                    color: [150, 34, 36],
                    size: [500, 300, 740],
                }],
                Mobility::Unaided,
            ),
            (
                "bike",
                LoadBike,
                14.0,
                vec![Prop::Bicycle {
                    color: [150, 34, 36],
                    electric: false,
                }],
                Mobility::Unaided,
            ),
            ("slip", Stumble, 1.2, vec![], Mobility::Unaided),
            ("fall", Fall, 0.9, vec![], Mobility::Unaided),
            ("rise", GetUp, 4.0, vec![], Mobility::Unaided),
            ("cord", PullCord, 1.8, vec![], Mobility::Unaided),
            ("cash", PayCash, 6.0, vec![], Mobility::Unaided),
            ("stand", StandUp, 1.5, vec![], Mobility::Unaided),
            (
                "stroller",
                FoldStroller,
                6.0,
                vec![Prop::Stroller {
                    child: Some(TOT),
                    folded: false,
                    color: [38, 66, 118],
                }],
                Mobility::Unaided,
            ),
            ("roll", Roll, 4.0, vec![], Mobility::ManualWheelchair),
            (
                "skis",
                StowBag,
                6.0,
                vec![Prop::Bag {
                    kind: BagKind::Skis,
                    color: [38, 66, 118],
                    size: [1720, 140, 120],
                }],
                Mobility::Unaided,
            ),
            ("strap", Stand, 6.0, vec![], Mobility::Unaided),
            ("drive", Sit, 4.0, vec![], Mobility::Unaided),
            (
                "soothe",
                SootheChild,
                4.0,
                vec![Prop::Stroller {
                    child: Some(TOT),
                    folded: false,
                    color: [38, 66, 118],
                }],
                Mobility::Unaided,
            ),
            ("smoke", Stand, 14.0, vec![], Mobility::Unaided),
        ][which % 15]
            .clone();
        let c = self.cast(which as u64 % 5 + 1).pop().unwrap();
        for i in 0..8 {
            let mut s = at((i as f32 - 3.5) * 1.1, 0.0, 0.0);
            s.activity = kind;
            s.duration = Some(length);
            s.props = props.clone();
            s.mobility = aid;
            if matches!(kind, StandUp | PullCord) {
                s.seat = Some(SeatShape::default());
            }
            if kind == Roll {
                s.speed = 0.9;
            }
            if name == "strap" {
                s.task = Some(Task::Strap);
            }
            if name == "smoke" {
                s.task = Some(Task::Smoke);
            }
            if name == "drive" {
                s.seat = Some(SeatShape {
                    height: 0.48,
                    ..SeatShape::default()
                });
                s.task = Some(Task::Drive(Wheel {
                    center: s.position + Vec3::new(0.44, 0.0, 0.86),
                    normal: Vec3::new(-0.55, 0.0, 0.83),
                    radius: 0.23,
                    turn: 0.5 * i as f32,
                }));
            }
            let e = (i as f32 + 0.5) / 8.0 * length;
            s.elapsed = e;
            shot.play(&c, s, 1.5 + e, move |s, left| {
                s.elapsed = (e - left).max(0.0);
                if left > e
                    && matches!(
                        kind,
                        StowBag | LoadBike | Stumble | Fall | PayCash | FoldStroller
                    )
                {
                    s.activity = Stand;
                }
            });
        }
        self.shoot(
            name,
            shot,
            Vec3::new(0.0, -10.0, 1.3),
            Vec3::new(0.0, 0.0, 0.85),
            28.0,
        )
    }
}

/// What each person of the luggage sheet brings; the first four are for snow.
fn luggage() -> [Vec<Prop>; 8] {
    let bag = |kind, color, size| Prop::Bag { kind, color, size };
    let (blue, red) = ([38, 66, 118], [150, 34, 36]);
    let (green, purple, black) = ([52, 84, 58], [92, 58, 118], [38, 38, 42]);
    [
        vec![
            bag(BagKind::Skis, blue, [1720, 140, 120]),
            bag(BagKind::SkiPoles, red, [1200, 100, 60]),
        ],
        vec![bag(BagKind::Snowboard, purple, [1550, 300, 120])],
        vec![bag(BagKind::SkiBag, red, [1780, 200, 140])],
        vec![bag(BagKind::BoardBag, green, [1620, 320, 160])],
        vec![bag(BagKind::Checked, red, [500, 300, 740])],
        vec![
            bag(BagKind::CarryOn, blue, [360, 230, 550]),
            bag(BagKind::Duffel, black, [750, 350, 350]),
        ],
        vec![bag(BagKind::Duffel, green, [780, 360, 360])],
        vec![bag(BagKind::BootBag, blue, [450, 350, 400])],
    ]
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::WARN)
        .init();
    let args = Args::parse();
    std::fs::create_dir_all(&args.out)?;
    for &sheet in &args.sheets {
        // A renderer keeps to one scene.
        let renderer = Renderer::new(
            Gpu::headless(&args.gpu)?,
            Settings::new(Quality::Medium),
            &args.data.dir,
        );
        let tailor = Tailor::new(renderer.uploader(), &args.data.dir)?;
        let args = args.clone();
        Studio {
            renderer,
            tailor,
            args,
        }
        .draw(sheet)?;
    }
    Ok(())
}
