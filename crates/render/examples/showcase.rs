//! Renders test scenes to PNG files, without a window.
//!
//! `cargo run --example showcase -- --out /tmp/shots noon rain`

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Result, bail};
use clap::Parser;
use glam::{Affine3A, DVec3, Mat3, Quat, Vec2, Vec3};
use rtd_core::pack::DataArgs;
use rtd_render::*;

#[derive(Parser)]
struct Args {
    /// Scenes to render: noon, sunset, night, rain, snow, overcast, cab,
    /// cabnight, people, crowd, or materials.
    scenes: Vec<String>,
    /// Directory for the images.
    #[arg(long, default_value = ".")]
    out: PathBuf,
    #[arg(long, default_value_t = 960)]
    width: u32,
    #[arg(long, default_value_t = 540)]
    height: u32,
    /// Frames rendered before the capture, to fill the temporal history.
    #[arg(long, default_value_t = 16)]
    frames: u32,
    /// Meters per second of forward camera motion.
    #[arg(long, default_value_t = 0.0)]
    speed: f64,
    #[arg(long, default_value = "high")]
    quality: String,
    #[arg(long, default_value_t = 0.0)]
    motion_blur: f32,
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::WARN)
        .init();
    let args = Args::parse();
    let quality = match args.quality.as_str() {
        "low" => Quality::Low,
        "medium" => Quality::Medium,
        "high" => Quality::High,
        "ultra" => Quality::Ultra,
        q => bail!("unknown quality {q}"),
    };
    let mut settings = Settings::new(quality);
    settings.motion_blur = args.motion_blur;
    let start = Instant::now();
    let mut renderer = Renderer::new(Gpu::headless(&args.gpu)?, settings, &args.data.dir);
    println!("set up in {:.1?}", start.elapsed());
    let capture = Capture::new(renderer.gpu(), args.width, args.height);
    let names = if args.scenes.is_empty() {
        ["noon", "sunset", "night", "rain", "snow", "cab", "people"]
            .map(String::from)
            .to_vec()
    } else {
        args.scenes
    };
    let world = World::new(renderer.uploader());
    for name in names {
        let start = Instant::now();
        let mut scene = Scene::new();
        let mut camera = world.compose(&mut scene, &name)?;
        renderer.flush_uploads();
        scene.cut();
        let dt = 1.0 / 60.0;
        let step = (camera.rotation * Vec3::X).as_dvec3() * args.speed * f64::from(dt);
        for _ in 0..args.frames.max(1) {
            camera.position += step;
            for v in &mut scene.views {
                v.camera.position += step;
                v.corners.iter_mut().for_each(|c| *c += step);
            }
            for w in scene.windshield.wipers.iter_mut().flatten() {
                w.angle -= 0.06;
            }
            renderer.render(&mut scene, &camera, dt, capture.target(), |_| {});
        }
        capture.save_png(renderer.gpu(), &args.out.join(format!("{name}.png")))?;
        println!("{name} in {:.1?}: {:?}", start.elapsed(), renderer.stats());
    }
    Ok(())
}

/// Meshes shared by the scenes.
struct World {
    street: MeshHandle,
    buildings: Vec<MeshHandle>,
    mountains: MeshHandle,
    bus: Model,
    lamp: MeshHandle,
    tree: MeshHandle,
    signs: MeshHandle,
    signal: MeshHandle,
    cab: MeshHandle,
    person: MeshHandle,
    spheres: MeshHandle,
}

const WEST: Quat = Quat::from_xyzw(0.0, 0.0, 1.0, 0.0);

impl World {
    fn new(up: &Uploader) -> Self {
        Self {
            street: up.upload_mesh(&street(up)),
            buildings: (0..5).map(|i| up.upload_mesh(&building(up, i))).collect(),
            mountains: up.upload_mesh(&mountains(up)),
            bus: bus(up),
            lamp: up.upload_mesh(&lamp(up)),
            tree: up.upload_mesh(&tree(up)),
            signs: up.upload_mesh(&signs(up)),
            signal: up.upload_mesh(&signal(up)),
            cab: up.upload_mesh(&cab(up)),
            person: {
                let near = person(up, 20);
                let far = person(up, 8);
                up.upload_lods(&[
                    Lod {
                        mesh: near,
                        screen_size: 0.15,
                    },
                    Lod {
                        mesh: far,
                        screen_size: 0.0,
                    },
                ])
            },
            spheres: up.upload_mesh(&spheres(up)),
        }
    }

    fn compose(&self, scene: &mut Scene, name: &str) -> Result<Camera> {
        let env = &mut scene.environment;
        let summer = |hour| utc(2026, 6, 21, hour);
        let mut night = false;
        env.unix_time = summer(20.5);
        match name {
            "noon" | "cab" | "materials" | "people" | "crowd" => env.weather.clouds = 0.35,
            "sunset" => {
                env.unix_time = summer(26.1);
                env.weather.cirrus = 0.6;
                env.weather.clouds = 0.3;
                env.windows_lit = 0.6;
            }
            "night" | "cabnight" => {
                env.unix_time = summer(28.6);
                night = true;
            }
            "rain" => {
                env.unix_time = summer(26.75);
                env.weather = Weather::raining(0.7);
                night = true;
            }
            "snow" => {
                env.unix_time = utc(2026, 12, 22, 21.0);
                env.weather = Weather::snowing(0.6);
            }
            "overcast" => env.weather = Weather::overcast(),
            _ => bail!("unknown scene {name}"),
        }
        let at = |x: f64, y: f64| Transform::at(DVec3::new(x, y, 0.0));
        scene.add(Instance::new(self.street, at(0.0, 0.0)));
        scene.add(Instance {
            cast_shadows: false,
            ..Instance::new(self.mountains, at(0.0, 0.0))
        });
        scene.add(Instance::new(self.signs, at(0.0, 0.0)));
        for side in [-1.0, 1.0] {
            for i in 0..14 {
                let x = 150.0 - f64::from(i) * 28.0;
                let k = (i * 3 + i32::from(side > 0.0) * 2) as usize % self.buildings.len();
                let turn = if side > 0.0 { 0.0 } else { PI };
                scene.add(Instance {
                    seed: f32::from(i as i16) * 0.37 + side as f32 * 0.11,
                    ..Instance::new(
                        self.buildings[k],
                        Transform::heading(DVec3::new(x, side * 12.0, 0.15), turn),
                    )
                });
                let x = x + 10.0;
                scene.add(Instance {
                    emissive: if night { 1.0 } else { 0.0 },
                    ..Instance::new(
                        self.lamp,
                        Transform::heading(DVec3::new(x, side * 8.0, 0.15), turn),
                    )
                });
                if night {
                    let mut l = Light::street_light(DVec3::new(x, side * 6.0, 9.0));
                    l.shadows = (x - 10.0).abs() < 30.0;
                    scene.add_light(l);
                }
                if name != "snow" {
                    scene.add(Instance {
                        seed: x.sin() as f32,
                        ..Instance::new(
                            self.tree,
                            Transform::heading(DVec3::new(x - 13.0, side * 8.6, 0.15), x as f32),
                        )
                    });
                }
            }
        }
        for (x, y) in [(-22.0, 8.0), (-22.0, -8.0)] {
            scene.add(Instance::new(self.signal, at(x, y)));
        }
        let mut cam = Camera::look_at(DVec3::new(27.0, -5.2, 1.75), DVec3::new(0.0, 0.2, 2.1));
        cam.fov_y = 0.85;
        let bus = Transform {
            position: DVec3::new(8.0, 1.9, 0.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        match name {
            "cab" | "cabnight" => self.drive(scene, &mut cam, night),
            "people" | "crowd" => {
                self.crowd(scene, if name == "crowd" { 300 } else { 9 });
                cam = Camera::look_at(DVec3::new(6.2, -9.0, 1.75), DVec3::new(0.0, -9.6, 1.2));
                cam.fov_y = 0.7;
            }
            "materials" => {
                scene.add(Instance::new(self.spheres, at(14.0, -2.0)));
                cam = Camera::look_at(DVec3::new(21.5, -4.5, 2.3), DVec3::new(14.0, -2.0, 1.0));
                cam.fov_y = 0.7;
            }
            _ => {
                let id = scene.add_model(&self.bus, bus);
                self.headlights(scene, id, night);
                let id = scene.add_model(
                    &self.bus,
                    Transform::heading(DVec3::new(-34.0, -1.9, 0.0), PI),
                );
                self.headlights(scene, id, night);
                self.crowd(scene, 14);
            }
        }
        Ok(cam)
    }

    fn headlights(&self, scene: &mut Scene, bus: ModelId, night: bool) {
        for y in [-0.95, 0.95] {
            let mut l = Light::spot(
                DVec3::new(6.2, y, 0.8),
                Vec3::new(1.0, 0.0, -0.06),
                kelvin(5000.0),
                20_000.0,
                70.0,
                0.12,
                0.5,
            );
            l.attached = Some((bus, 0));
            l.enabled = night;
            l.shadows = y > 0.0;
            scene.add_light(l);
        }
        let mut dome = Light::point(DVec3::new(0.0, 0.0, 2.6), kelvin(4500.0), 60.0, 7.0);
        dome.attached = Some((bus, 0));
        dome.enabled = night;
        scene.add_light(dome);
    }

    /// The driver's view, heading west.
    fn drive(&self, scene: &mut Scene, cam: &mut Camera, night: bool) {
        scene.environment.weather = Weather::raining(if night { 0.6 } else { 0.35 });
        let origin = DVec3::new(20.0, 1.9, 0.0);
        let place = Transform {
            position: origin,
            rotation: WEST,
            scale: Vec3::ONE,
        };
        scene.add(Instance::new(self.cab, place));
        let world = |p: Vec3| origin + (WEST * p).as_dvec3();
        *cam = Camera::look_at(
            world(Vec3::new(0.0, 0.55, 1.95)),
            world(Vec3::new(5.0, 0.35, 1.2)),
        );
        cam.fov_y = 1.2;
        cam.near = 0.1;
        for (id, y, turn) in [(0, 1.62, -0.42), (1, -1.62, 0.6)] {
            let rot = WEST * Quat::from_rotation_z(PI + turn);
            let center = world(Vec3::new(1.55, y, 1.85));
            let (eye, size) = (cam.position, Vec2::new(0.26, 0.42));
            let view = SecondaryView::mirror(ViewId(id), eye, (center, rot), size, 0.25, 300.0);
            scene.views.push(view);
        }
        scene.windshield = Windshield {
            size: Vec2::new(2.3, 1.4),
            wipers: [0.35, 1.45].map(|x| {
                Some(Wiper {
                    pivot: Vec2::new(x, 0.0),
                    blade: [0.25, 1.1],
                    angle: 2.6,
                })
            }),
        };
        if night {
            for y in [-0.95, 0.95] {
                scene.add_light(Light {
                    shadows: true,
                    ..Light::spot(
                        world(Vec3::new(2.2, y, 0.8)),
                        WEST * Vec3::new(1.0, 0.0, -0.07),
                        kelvin(5000.0),
                        20_000.0,
                        80.0,
                        0.12,
                        0.5,
                    )
                });
            }
        }
        let id = scene.add_model(
            &self.bus,
            Transform::heading(DVec3::new(42.0, -1.9, 0.0), PI),
        );
        self.headlights(scene, id, night);
        self.crowd(scene, 14);
    }

    fn crowd(&self, scene: &mut Scene, count: u32) {
        let poses: Vec<PoseId> = (0..12)
            .map(|i| scene.add_pose(&pose(i as f32 / 12.0 * TAU, 0.2 + 0.08 * (i % 4) as f32)))
            .collect();
        let skins = [0xf0c8a8, 0xc68e63, 0x8a5a3a, 0x4f3222].map(srgb);
        let hairs = [0x1b1512, 0x4a2f1b, 0xa97f4a, 0x6d6a66].map(srgb);
        let shirts = [0x8b1d2c, 0x204a72, 0x4c5b3c, 0xc9b79a, 0x2a2a2e, 0xb06a1c].map(srgb);
        let pants = [0x1f2a3e, 0x2b2b2d, 0x6d5a43].map(srgb);
        for i in 0..count {
            let k = i as usize;
            let mut f = Figure::new(poses[(k * 5) % poses.len()]);
            f.colors[0] = skins[(k * 7 + 1) % 4];
            f.colors[1] = hairs[(k * 5 + 2) % 4];
            f.colors[2] = shirts[(k * 5) % 6];
            f.colors[3] = pants[k % 3];
            f.morphs[0] = (k * 37 % 100) as f32 / 100.0;
            let (row, col) = (i / 5, i % 5);
            let position = DVec3::new(
                2.4 - f64::from(row) * 1.7 + f64::from(col % 2) * 0.6,
                -10.8 + f64::from(col) * 0.72,
                0.15,
            );
            scene.add(Instance {
                figure: Some(f),
                ..Instance::new(
                    self.person,
                    Transform {
                        scale: Vec3::splat(0.93 + (k * 13 % 10) as f32 * 0.012),
                        ..Transform::heading(position, (k as f32 * 2.4).sin() * 0.5)
                    },
                )
            });
        }
    }
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn strip(m: &mut MeshData, mat: MaterialId, x: [f32; 2], y: [f32; 2], z: f32) {
    m.quad(
        mat,
        [
            v(x[0], y[0], z),
            v(x[1], y[0], z),
            v(x[1], y[1], z),
            v(x[0], y[1], z),
        ],
    );
}

fn street(up: &Uploader) -> MeshData {
    let mut m = MeshData::new();
    let world = |s| up.add_material(&Material::surface(s).mapped(Mapping::World));
    let asphalt = world(Surface::Asphalt);
    let walk = world(Surface::Sidewalk);
    let curb = world(Surface::ConcreteWall);
    let grass = world(Surface::Grass);
    let ends = [-400.0, 400.0];
    // Rows of quads keep the crown's normals smooth.
    let profile =
        [-7.0, -3.5, 0.0, 3.5, 7.0].map(|y: f32| v(0.0, y, 0.09 - (y / 7.0).powi(2) * 0.09));
    for w in profile.windows(2) {
        for i in 0..100 {
            let (a, b) = (i as f32 * 8.0 - 400.0, i as f32 * 8.0 - 392.0);
            m.quad(
                asphalt,
                [
                    v(a, w[0].y, w[0].z),
                    v(b, w[0].y, w[0].z),
                    v(b, w[1].y, w[1].z),
                    v(a, w[1].y, w[1].z),
                ],
            );
        }
    }
    for s in [-1.0f32, 1.0] {
        m.cuboid(
            curb,
            v(-400.0, (7.0 * s).min(7.15 * s), -0.2),
            v(400.0, (7.0 * s).max(7.15 * s), 0.15),
        );
        let y = |a: f32, b: f32| [(a * s).min(b * s), (a * s).max(b * s)];
        strip(&mut m, walk, ends, y(7.15, 12.5), 0.15);
        strip(&mut m, grass, ends, y(12.5, 400.0), 0.12);
    }
    let paint = |color: u32, wear| {
        up.add_material(&Material {
            shading: Shading::Decal { wear },
            retroreflection: 0.25,
            mapping: Mapping::World,
            ..Material::tinted(Surface::RoadPaint, srgb(color))
        })
    };
    let white = paint(0xe6e6e0, 0.35);
    let yellow = paint(0xe0a417, 0.3);
    for y in [-0.18, 0.08] {
        strip(&mut m, yellow, ends, [y, y + 0.1], 0.096);
    }
    for i in 0..66 {
        let x = i as f32 * 12.0 - 396.0;
        for y in [-3.6, 3.5] {
            strip(&mut m, white, [x, x + 3.0], [y, y + 0.1], 0.075);
        }
    }
    for i in 0..12 {
        let y = -6.6 + i as f32 * 1.15;
        let z = 0.095 - ((y.abs() - 0.3).max(0.0) / 7.0).powi(2) * 0.09;
        strip(&mut m, white, [-18.0, -15.0], [y, y + 0.6], z);
    }
    let patch = up.add_material(&Material {
        shading: Shading::Decal { wear: 0.05 },
        mapping: Mapping::World,
        ..Material::surface(Surface::AsphaltNew)
    });
    strip(&mut m, patch, [11.0, 16.0], [-3.2, -1.0], 0.095);
    m
}

fn building(up: &Uploader, kind: usize) -> MeshData {
    let mut m = MeshData::new();
    let (surface, bay, story, window, height) = [
        (Surface::BrickRed, 3.0, 3.6, [1.3, 2.0], 14.4),
        (Surface::ConcretePanel, 3.2, 3.4, [2.6, 1.9], 34.0),
        (Surface::BrickTan, 2.6, 3.3, [1.1, 1.7], 9.9),
        (Surface::GranitePavers, 1.6, 3.8, [1.45, 3.3], 57.0),
        (Surface::Stucco, 3.5, 3.2, [1.6, 1.5], 12.8),
    ][kind];
    let wall = up.add_material(&Material {
        shading: Shading::Facade {
            bay,
            story,
            window,
            lit: 0.35,
        },
        grime: 0.25,
        ..Material::surface(surface)
    });
    let shop = up.add_material(&Material {
        shading: Shading::Window {
            room: [5.0, 3.6, 7.0],
            lit: 0.8,
            lamps: 1.0,
        },
        ..Material::default()
    });
    let trim = up.add_material(&Material::surface(Surface::ConcreteWall).mapped(Mapping::Object));
    let roof = up.add_material(&Material::surface(Surface::RoofGravel).mapped(Mapping::World));
    let awning = up.add_material(&Material {
        shading: Shading::Cloth { sheen: 0.3 },
        double_sided: true,
        ..Material::plain(
            srgb([0x7a1f1f, 0x1f4a3a, 0x203a5f, 0x222222, 0x8a5a20][kind]),
            0.9,
        )
    });
    let (w, d, base) = (12.6, 16.0, 4.2);
    let corners = [(-w, 0.0), (w, 0.0), (w, d), (-w, d)];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let len = v(b.0 - a.0, b.1 - a.1, 0.0).length();
        let uv = [(0.0, 0.0), (len, 0.0), (len, height), (0.0, height)].map(Vec2::from);
        m.quad_uv(
            wall,
            [
                v(a.0, a.1, base),
                v(b.0, b.1, base),
                v(b.0, b.1, base + height),
                v(a.0, a.1, base + height),
            ],
            uv,
        );
        let uv = [(0.0, 0.0), (len, 0.0), (len, base), (0.0, base)].map(Vec2::from);
        m.quad_uv(
            if i == 0 { shop } else { trim },
            [
                v(a.0, a.1, 0.0),
                v(b.0, b.1, 0.0),
                v(b.0, b.1, base),
                v(a.0, a.1, base),
            ],
            uv,
        );
    }
    let top = base + height;
    strip(&mut m, roof, [-w, w], [0.0, d], top - 0.4);
    m.cuboid(
        trim,
        v(-w - 0.15, -0.25, top - 0.2),
        v(w + 0.15, 0.2, top + 0.5),
    );
    m.cuboid(
        trim,
        v(-w - 0.1, -0.18, base - 0.35),
        v(w + 0.1, 0.1, base + 0.05),
    );
    m.cuboid(trim, v(-w, -0.12, 0.0), v(w, 0.05, 0.5));
    for i in 0..6 {
        let x = -w + i as f32 * w * 0.4;
        m.cuboid(trim, v(x - 0.25, -0.15, 0.0), v(x + 0.25, 0.1, base));
    }
    for i in [0, 2, 3] {
        let x = -w + (i as f32 * 0.4 + 0.2) * w;
        m.quad(
            awning,
            [
                v(x - 2.0, -1.5, 2.8),
                v(x + 2.0, -1.5, 2.8),
                v(x + 2.0, -0.1, 3.6),
                v(x - 2.0, -0.1, 3.6),
            ],
        );
    }
    m
}

/// A ridge 25 to 60 km west, like the Front Range.
fn mountains(up: &Uploader) -> MeshData {
    let mut m = MeshData::new();
    let rock = up.add_material(&Material {
        tile: 1500.0,
        second_surface: Some(Surface::Snow),
        weathered: false,
        ..Material::tinted(Surface::Rock, srgb(0x59604f)).mapped(Mapping::World)
    });
    let noise = |x: f32, y: f32| {
        let mut h = 0.0;
        let mut a = 1.0;
        let mut f = 1.0 / 9000.0;
        for i in 0..7 {
            let (px, py) = (x * f + i as f32 * 3.7, y * f + i as f32 * 1.9);
            let s = (px * 2.1 + (py * 1.7).sin() * 1.3).sin() * (py * 2.3 + (px * 1.3).cos()).cos();
            h += (1.0 - s.abs()) * a;
            a *= 0.52;
            f *= 1.93;
        }
        h
    };
    let (nx, ny) = (90, 260);
    for j in 0..=ny {
        for i in 0..=nx {
            let x = -20_000.0 - i as f32 * 450.0;
            let y = (j as f32 - ny as f32 / 2.0) * 450.0;
            let rise = ((-x - 20_000.0) / 22_000.0).clamp(0.0, 1.0);
            let z = noise(x, y) * 1300.0 * rise.powf(0.7) - 60.0;
            let snow = ((z - 1750.0) / 500.0).clamp(0.0, 1.0);
            let k = m.vertex(v(x, y, z), Vec3::Z, Vec2::ZERO) as usize;
            m.paint(k, [255, 255, 255, 255 - (snow * 255.0) as u8]);
        }
    }
    let mut ix = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let a = j * (nx + 1) + i;
            let (b, c, d) = (a + 1, a + nx + 1, a + nx + 2);
            ix.extend([a, b, c, b, d, c]);
        }
    }
    m.triangles(rock, &ix);
    m.smooth_normals();
    m
}

fn image(w: u32, h: u32, f: impl Fn(f32, f32) -> [u8; 4]) -> Image {
    let mut rgba = Vec::new();
    for y in 0..h {
        for x in 0..w {
            rgba.extend(f((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32));
        }
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}

/// Outline of a box with rounded edges, as a loop around the x axis.
fn rounded(w: f32, z0: f32, z1: f32, r: f32) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::new();
    for (cy, cz, a0) in [
        (w - r, z0 + r, -PI / 2.0),
        (w - r, z1 - r, 0.0),
        (-w + r, z1 - r, PI / 2.0),
        (-w + r, z0 + r, PI),
    ] {
        for i in 0..=6 {
            let a = a0 + i as f32 / 6.0 * PI / 2.0;
            let n = v(0.0, a.cos(), a.sin());
            out.push((v(0.0, cy, cz) + n * r, n));
        }
    }
    out
}

fn bus(up: &Uploader) -> Model {
    let paint = |c| up.add_material(&Material::car_paint(srgb(c)));
    let white = paint(0xf2f3f4);
    let red = paint(0xb3202c);
    let black = up.add_material(&Material::plain(srgb(0x16171a), 0.35));
    let glass = up.add_material(&Material::glass(srgb(0x51605a), 0.55));
    let rubber = up.add_material(&Material::surface(Surface::Rubber).mapped(Mapping::Object));
    let alloy = up.add_material(&Material::metal(srgb(0xd5d8da), 0.22));
    let floor = up.add_material(&Material::surface(Surface::FloorVinyl).mapped(Mapping::Object));
    let seat = up.add_material(&Material {
        shading: Shading::Cloth { sheen: 0.4 },
        ..Material::tinted(Surface::Fabric, srgb(0x1f3d78)).mapped(Mapping::Object)
    });
    let lens = up.add_material(&Material {
        emissive: [9000.0, 9200.0, 9500.0],
        ..Material::plain([0.8; 3], 0.1)
    });
    let sign = up.create_image(image(128, 16, |x, y| {
        let (c, r) = ((x * 128.0) as i32, (y * 16.0) as i32);
        let on = (2..14).contains(&r) && (c / 3 * 7 + r / 3 * 5) % 11 < 5 && c % 9 < 7;
        if on {
            [255, 150, 20, 255]
        } else {
            [0, 0, 0, 255]
        }
    }));
    let led = up.add_material(&Material {
        shading: Shading::Screen { led: [128.0, 16.0] },
        ..Material::screen(sign, 3000.0)
    });

    let mut m = MeshData::new();
    let (half, w) = (6.1, 1.29);
    // Shell in bands: skirt, stripe, window band, and roof.
    let shell = rounded(w, 0.35, 3.1, 0.16);
    let n = shell.len();
    for i in 0..n {
        let (a, b) = (shell[i], shell[(i + 1) % n]);
        let mid = (a.0.z + b.0.z) * 0.5;
        let vertical = (a.0.z - b.0.z).abs() > 1.0;
        let mut cuts = vec![(0.0, 1.0, white)];
        if vertical {
            let t = |z: f32| (z - a.0.z) / (b.0.z - a.0.z);
            let (mut lo, mut hi) = (t(1.0), t(1.25));
            let (mut g0, mut g1) = (t(1.4), t(2.6));
            if a.0.z > b.0.z {
                (lo, hi, g0, g1) = (g1, g0, hi, lo);
                cuts = vec![
                    (0.0, lo, white),
                    (hi, g0, white),
                    (g0, g1, red),
                    (g1, 1.0, white),
                ];
            } else {
                cuts = vec![
                    (0.0, lo, white),
                    (lo, hi, red),
                    (hi, g0, white),
                    (g1, 1.0, white),
                ];
            }
        }
        let _ = mid;
        for (t0, t1, mat) in cuts {
            let p = |t: f32, x: f32| a.0.lerp(b.0, t) + Vec3::X * x;
            let k = |t: f32| a.1.lerp(b.1, t).normalize();
            let i = [(t0, -half), (t0, half), (t1, half), (t1, -half)]
                .map(|(t, x)| m.vertex(p(t, x), k(t), Vec2::ZERO));
            m.triangles(mat, &[i[0], i[2], i[1], i[0], i[3], i[2]]);
        }
    }
    for side in [-1.0f32, 1.0] {
        for i in 0..7 {
            let x = -5.9 + i as f32 * 1.72;
            let mut p = [
                v(x, side * w, 1.4),
                v(x + 1.62, side * w, 1.4),
                v(x + 1.62, side * w, 2.6),
                v(x, side * w, 2.6),
            ];
            let pillar = [v(x + 1.62, 0.0, 1.4), v(x + 1.72, 0.0, 2.6)];
            m.cuboid(
                black,
                pillar[0] + Vec3::Y * (side * (w - 0.02) - 0.02),
                pillar[1] + Vec3::Y * (side * (w - 0.02) + 0.02),
            );
            if side > 0.0 {
                p.reverse();
            }
            m.quad(glass, p);
        }
    }
    // Ends, slightly inset.
    for s in [-1.0f32, 1.0] {
        let x = half * s;
        let mut face = |mat, y: [f32; 2], z: [f32; 2], dx: f32| {
            let mut p = [
                v(x + dx * s, y[0], z[0]),
                v(x + dx * s, y[1], z[0]),
                v(x + dx * s, y[1], z[1]),
                v(x + dx * s, y[0], z[1]),
            ];
            let mut uv = [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)].map(Vec2::from);
            if s < 0.0 {
                p.reverse();
                uv = [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(Vec2::from);
            }
            m.quad_uv(mat, p, uv);
        };
        face(white, [-1.14, 1.14], [0.36, 1.1], 0.0);
        face(red, [-1.14, 1.14], [1.1, 1.25], 0.0);
        face(glass, [-1.14, 1.14], [1.25, 2.6], 0.0);
        face(black, [-1.14, 1.14], [2.6, 3.0], 0.0);
        face(led, [-0.8, 0.8], [2.68, 2.92], 0.01);
        if s > 0.0 {
            face(lens, [-1.08, -0.78], [0.72, 0.88], 0.01);
            face(lens, [0.78, 1.08], [0.72, 0.88], 0.01);
        }
        m.cuboid(black, v(x - 0.08, -1.2, 0.3), v(x + 0.08, 1.2, 0.55));
    }
    let start = m.positions.len();
    strip(&mut m, floor, [-6.0, 6.0], [-1.2, 1.2], 0.42);
    for i in 0..9 {
        let x = -5.0 + i as f32 * 1.05;
        for y in [-1.15f32, 0.35] {
            m.cuboid(seat, v(x, y, 0.8), v(x + 0.45, y + 0.8, 0.9));
            m.cuboid(seat, v(x - 0.08, y, 0.85), v(x, y + 0.8, 1.6));
        }
    }
    for o in &mut m.occlusion[start..] {
        *o = 70;
    }
    let mut wheel = MeshData::new();
    wheel.cylinder(rubber, v(0.0, -0.14, 0.0), v(0.0, 0.14, 0.0), 0.5, 0.5, 40);
    wheel.cylinder(alloy, v(0.0, -0.15, 0.0), v(0.0, 0.15, 0.0), 0.29, 0.29, 32);
    wheel.cylinder(black, v(0.0, -0.17, 0.0), v(0.0, 0.17, 0.0), 0.11, 0.09, 20);

    let mut model = Model::default();
    let body = model.node("body", None, Affine3A::IDENTITY, Some(up.upload_mesh(&m)));
    let wheel = up.upload_mesh(&wheel);
    for x in [-3.2, 3.6] {
        for y in [-1.17, 1.17] {
            let local = Affine3A::from_translation(v(x, y, 0.5));
            model.node("wheel", Some(body), local, Some(wheel));
        }
    }
    model
}

fn lamp(up: &Uploader) -> MeshData {
    let mut m = MeshData::new();
    let steel = up.add_material(&Material::metal(srgb(0x8d9194), 0.45));
    let led = up.add_material(&Material {
        emissive: kelvin(4000.0).map(|c| c * 30_000.0),
        ..Material::plain([0.6; 3], 0.3)
    });
    m.cylinder(steel, Vec3::ZERO, v(0.0, 0.0, 9.0), 0.1, 0.06, 16);
    m.cylinder(steel, v(0.0, 0.0, 8.9), v(0.0, -2.0, 9.2), 0.045, 0.04, 12);
    m.cuboid(steel, v(-0.14, -2.4, 9.12), v(0.14, -1.7, 9.24));
    m.cuboid(led, v(-0.11, -2.35, 9.1), v(0.11, -1.8, 9.121));
    m
}

fn tree(up: &Uploader) -> MeshData {
    let mut m = MeshData::new();
    let bark = up.add_material(&Material::surface(Surface::Bark).mapped(Mapping::Object));
    let leaf = up.create_image(image(256, 256, |x, y| {
        // Scattered leaves on a card.
        let mut hit = 0.0f32;
        for i in 0..46 {
            let h = |k: f32| {
                ((i as f32 * 12.9898 + k * 78.233).sin() * 43758.547)
                    .fract()
                    .abs()
            };
            let (r, a) = (h(1.0).sqrt() * 0.42, h(2.0) * TAU);
            let (dx, dy) = (x - 0.5 - r * a.cos(), y - 0.5 - r * a.sin());
            let (s, c) = (h(3.0) * TAU).sin_cos();
            let (u, w) = (dx * c + dy * s, -dx * s + dy * c);
            if (u / 0.075).powi(2) + (w / (0.034 * (1.1 - (u / 0.09).abs()))).powi(2) < 1.0 {
                hit = hit.max(0.6 + 0.4 * h(4.0) - (w.abs() < 0.003) as u8 as f32 * 0.15);
            }
        }
        let c = |v: f32| (v * hit.max(0.7)) as u8;
        [c(118.0), c(146.0), c(62.0), if hit > 0.0 { 255 } else { 0 }]
    }));
    let leaves = up.add_material(&Material {
        shading: Shading::Foliage {
            translucency: 0.6,
            wind: 0.06,
        },
        color_map: Some(leaf),
        double_sided: true,
        alpha_test: true,
        roughness: 0.55,
        ..Material::default()
    });
    m.cylinder(bark, Vec3::ZERO, v(0.05, 0.0, 2.8), 0.16, 0.11, 12);
    let h = |i: u32, k: f32| {
        ((i as f32 * 127.1 + k * 311.7).sin() * 43758.547)
            .fract()
            .abs()
    };
    for i in 0..7 {
        let a = i as f32 * 2.4;
        let tip = v(a.cos() * 1.5, a.sin() * 1.5, 3.6 + h(i, 1.0) * 1.6);
        m.cylinder(
            bark,
            v(0.04, 0.0, 2.2 + h(i, 2.0) * 0.6),
            tip,
            0.06,
            0.02,
            7,
        );
    }
    let center = v(0.0, 0.0, 4.6);
    for i in 0..230 {
        let z = h(i, 1.0) * 2.0 - 1.0;
        let a = h(i, 2.0) * TAU;
        let r = (1.0 - z * z).sqrt();
        let dir = v(r * a.cos(), r * a.sin(), z);
        let p = center + dir * v(2.1, 2.1, 1.9) * (0.45 + 0.55 * h(i, 3.0).sqrt());
        let q = Quat::from_euler(
            glam::EulerRot::ZYX,
            h(i, 4.0) * TAU,
            h(i, 5.0) * 3.0,
            h(i, 6.0),
        );
        let (sx, sy) = (q * Vec3::X * 0.62, q * Vec3::Y * 0.62);
        let start = m.positions.len();
        let uv = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(Vec2::from);
        m.quad_uv(
            leaves,
            [p - sx - sy, p + sx - sy, p + sx + sy, p - sx + sy],
            uv,
        );
        // Normals from the crown's shape light the cards as one volume.
        let depth = (p - center).length() / 2.1;
        for k in start..m.positions.len() {
            m.normals[k] = (m.positions[k] - center + Vec3::Z * 0.5).normalize();
            m.occlusion[k] = (90.0 + 150.0 * depth.min(1.0)) as u8;
        }
    }
    m
}

fn signs(up: &Uploader) -> MeshData {
    let mut m = MeshData::new();
    let steel =
        up.add_material(&Material::surface(Surface::MetalGalvanized).mapped(Mapping::Object));
    let face = up.create_image(image(128, 128, |x, y| {
        let r = v(x - 0.5, y - 0.5, 0.0).length();
        let bar = (y - 0.5).abs() < 0.09 && (x - 0.5).abs() < 0.33;
        match () {
            _ if bar => [250, 250, 250, 255],
            _ if r < 0.47 => [190, 24, 36, 255],
            _ => [245, 245, 245, 255],
        }
    }));
    let sign = up.add_material(&Material {
        retroreflection: 1.0,
        roughness: 0.35,
        ..Material::image(face)
    });
    let uv = [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)].map(Vec2::from);
    for i in 0..10 {
        let x = 130.0 - i as f32 * 26.0;
        for y in [-7.8f32, 7.8] {
            m.cylinder(steel, v(x, y, 0.15), v(x, y, 3.0), 0.03, 0.03, 10);
            let p = [(-0.38, 2.2), (0.38, 2.2), (0.38, 2.96), (-0.38, 2.96)];
            m.quad_uv(sign, p.map(|(dy, z)| v(x + 0.035, y + dy, z)), uv);
            m.quad(steel, p.map(|(dy, z)| v(x + 0.033, y - dy, z)));
        }
    }
    m
}

fn signal(up: &Uploader) -> MeshData {
    let mut m = MeshData::new();
    let steel = up.add_material(&Material::plain(srgb(0x3a3f3c), 0.5));
    let yellow = up.add_material(&Material::plain(srgb(0xd9a21b), 0.5));
    let glow = |c: [f32; 3]| {
        up.add_material(&Material {
            emissive: c,
            ..Material::plain([0.05; 3], 0.2)
        })
    };
    let lamps = [
        glow([9000.0, 300.0, 150.0]),
        glow([20.0, 12.0, 2.0]),
        glow([1.0, 14.0, 9.0]),
    ];
    m.cylinder(steel, v(0.0, 0.0, 0.0), v(0.0, 0.0, 6.2), 0.13, 0.1, 16);
    for dy in [-0.7] {
        m.cuboid(yellow, v(-0.12, dy - 0.18, 4.6), v(0.08, dy + 0.18, 5.75));
        m.cylinder(steel, v(0.0, dy, 5.2), v(0.0, 0.0, 5.2), 0.04, 0.04, 8);
        for (i, lamp) in lamps.iter().enumerate() {
            let z = 5.55 - i as f32 * 0.37;
            m.cylinder(*lamp, v(0.0, dy, z), v(0.1, dy, z), 0.14, 0.14, 24);
        }
    }
    m
}

/// Front of the driver's area; x forward from the driver.
fn cab(up: &Uploader) -> MeshData {
    let mut m = MeshData::new();
    let dash = up
        .add_material(&Material::tinted(Surface::Plastic, srgb(0x2c2d30)).mapped(Mapping::Object));
    let trim = up.add_material(&Material::plain(srgb(0x1b1c1e), 0.6));
    let wheel = up.add_material(&Material::plain(srgb(0x111112), 0.45));
    let glass = up.add_material(&Material {
        shading: Shading::Glass {
            opacity: 0.08,
            rain: GlassRain::Windshield,
        },
        ..Material::glass([0.75, 0.85, 0.8], 0.08)
    });
    let gauge = up.create_image(image(256, 128, |x, y| {
        let (dx, dy) = ((x * 2.0).fract() - 0.5, y - 0.5);
        let (r, a) = (dx.hypot(dy), dy.atan2(dx));
        let tick = r > 0.36 && r < 0.42 && (a * 12.0 / PI).rem_euclid(1.0) < 0.2;
        let needle = r < 0.36 && (a + 2.3).abs() < 0.04;
        match () {
            _ if needle => [255, 60, 30, 255],
            _ if tick => [230, 240, 255, 255],
            _ => [6, 8, 12, 255],
        }
    }));
    let screen = up.add_material(&Material::screen(gauge, 250.0));
    // Windshield, then its frame.
    let x = 1.5;
    m.quad_uv(
        glass,
        [
            v(x, -1.15, 1.05),
            v(x, 1.15, 1.05),
            v(x - 0.12, 1.15, 2.45),
            v(x - 0.12, -1.15, 2.45),
        ],
        [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(Vec2::from),
    );
    let inside = m.positions.len();
    m.cuboid(dash, v(0.75, -1.25, 0.6), v(1.52, 1.25, 1.02));
    m.cuboid(trim, v(1.2, -1.25, 2.42), v(1.52, 1.25, 2.9));
    for y in [-1.25f32, 1.13] {
        m.cuboid(trim, v(1.38, y, 0.9), v(1.52, y + 0.12, 2.6));
    }
    m.quad_uv(
        screen,
        [
            v(0.8, 0.83, 1.04),
            v(0.8, 0.27, 1.04),
            v(0.95, 0.27, 1.24),
            v(0.95, 0.83, 1.24),
        ],
        [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)].map(Vec2::from),
    );
    let tilt = Mat3::from_rotation_y(-0.9);
    let at = |a: f32, r: f32| v(0.62, 0.55, 1.12) + tilt * v(0.0, a.cos() * r, a.sin() * r);
    for i in 0..48 {
        let a = |i: i32| i as f32 / 48.0 * TAU;
        m.cylinder(wheel, at(a(i), 0.24), at(a(i + 1), 0.24), 0.016, 0.016, 10);
    }
    for a in [0.0, PI, -PI / 2.0] {
        m.cylinder(wheel, at(a, 0.0), at(a, 0.24), 0.018, 0.014, 8);
    }
    for o in &mut m.occlusion[inside..] {
        *o = 120;
    }
    // Mirrors match `World::drive`.
    for (id, y, turn) in [(0, 1.62f32, -0.42f32), (1, -1.62, 0.6)] {
        let mat = up.add_material(&Material {
            shading: Shading::Mirror { view: ViewId(id) },
            ..Material::plain([0.9; 3], 0.02)
        });
        let q = Quat::from_rotation_z(PI + turn);
        let c = v(1.55, y, 1.85);
        let p = [(-0.13, -0.21), (0.13, -0.21), (0.13, 0.21), (-0.13, 0.21)];
        m.quad_uv(
            mat,
            p.map(|(a, b)| c + q * v(0.0, a, b)),
            [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)].map(Vec2::from),
        );
        let mut shell = MeshData::new();
        shell.cuboid(trim, v(-0.08, -0.15, -0.23), v(-0.004, 0.15, 0.23));
        m.append(&shell, Affine3A::from_rotation_translation(q, c));
        m.cylinder(trim, c, v(1.45, y * 0.75, 2.2), 0.014, 0.014, 8);
    }
    m
}

const JOINTS: [[f32; 3]; 11] = [
    [0.0, 0.0, 0.95],
    [0.0, 0.0, 1.15],
    [0.0, 0.0, 1.5],
    [0.0, 0.19, 1.42],
    [0.0, 0.22, 1.13],
    [0.0, -0.19, 1.42],
    [0.0, -0.22, 1.13],
    [0.0, 0.1, 0.93],
    [0.0, 0.1, 0.5],
    [0.0, -0.1, 0.93],
    [0.0, -0.1, 0.5],
];
const PARENTS: [usize; 11] = [0, 0, 1, 1, 3, 1, 5, 0, 7, 0, 9];

/// Walk cycle at `phase`, as mesh-to-posed bone transforms.
fn pose(phase: f32, stride: f32) -> [Affine3A; 11] {
    let swing = phase.sin() * stride;
    let knee = |p: f32| (p.cos().max(0.0)) * stride * 1.6;
    let bend = [
        0.0,
        0.04,
        0.0,
        swing,
        -0.35,
        -swing,
        -0.35,
        -swing,
        knee(phase + PI),
        swing,
        knee(phase),
    ];
    let mut out = [Affine3A::IDENTITY; 11];
    for i in 0..11 {
        let j = Vec3::from(JOINTS[i]);
        let local = Affine3A::from_translation(j)
            * Affine3A::from_rotation_y(bend[i])
            * Affine3A::from_translation(-j);
        out[i] = if i == 0 {
            local
        } else {
            out[PARENTS[i]] * local
        };
    }
    out
}

/// Point, half width, half depth, two bones, and the share of the second bone.
type Ring = ([f32; 3], f32, f32, u8, u8, f32);

/// Skinned test figure.  Tint slots: 1 skin, 2 hair, 3 shirt, and 4 pants.
fn person(up: &Uploader, seg: u32) -> MeshData {
    let slot = |shading, slot, rough| up.add_material(&Material::slot(shading, slot, rough));
    let skin = slot(Shading::Skin, 1, 0.5);
    let hair = slot(Shading::Hair, 2, 0.4);
    let cloth = Shading::Cloth { sheen: 0.5 };
    let shirt = slot(cloth, 3, 0.85);
    let pants = slot(cloth, 4, 0.9);
    let shoe = up.add_material(&Material::plain(srgb(0x1a1a1c), 0.5));
    let mut m = MeshData::new();
    let mut joints: Vec<[u8; 4]> = Vec::new();
    let mut weights: Vec<[u8; 4]> = Vec::new();
    let mut tube = |m: &mut MeshData, mat, rings: &[Ring]| {
        let base = m.positions.len() as u32;
        for (k, r) in rings.iter().enumerate() {
            for i in 0..=seg {
                let a = i as f32 / seg as f32 * TAU;
                let p = Vec3::from(r.0) + v(a.cos() * r.2, a.sin() * r.1, 0.0);
                let uv = Vec2::new(i as f32 / seg as f32 * 0.6, k as f32 * 0.1);
                m.vertex(p, v(a.cos(), a.sin(), 0.0), uv);
                let w = (r.5 * 255.0) as u8;
                joints.push([r.3, r.4, 0, 0]);
                weights.push([255 - w, w, 0, 0]);
            }
        }
        let mut ix = Vec::new();
        let up = rings.last().unwrap().0[2] > rings[0].0[2];
        for k in 0..rings.len() as u32 - 1 {
            for i in 0..seg {
                let a = base + k * (seg + 1) + i;
                let (b, c, d) = (a + 1, a + seg + 1, a + seg + 2);
                if up {
                    ix.extend([a, b, c, b, d, c]);
                } else {
                    ix.extend([a, c, b, b, c, d]);
                }
            }
        }
        m.triangles(mat, &ix);
    };
    let ellipsoid = |c: [f32; 3], w: f32, d: f32, h: f32, bone: u8, from: f32| {
        (0..=10)
            .map(|i| {
                let t = from + (1.0 - from) * i as f32 / 10.0;
                let a = (t - 0.5) * PI;
                let k = a.cos().max(0.02);
                (
                    [c[0], c[1], c[2] + a.sin() * h],
                    w * k,
                    d * k,
                    bone,
                    bone,
                    0.0,
                )
            })
            .collect::<Vec<_>>()
    };
    tube(
        &mut m,
        shirt,
        &[
            ([0.0, 0.0, 0.9], 0.165, 0.115, 0, 1, 0.0),
            ([0.0, 0.0, 1.0], 0.16, 0.11, 0, 1, 0.3),
            ([0.0, 0.0, 1.1], 0.155, 0.105, 0, 1, 0.7),
            ([0.0, 0.0, 1.22], 0.168, 0.112, 1, 1, 0.0),
            ([0.0, 0.0, 1.34], 0.18, 0.112, 1, 1, 0.0),
            ([0.0, 0.0, 1.42], 0.175, 0.095, 1, 1, 0.0),
            ([0.0, 0.0, 1.47], 0.11, 0.07, 1, 1, 0.0),
            ([0.0, 0.0, 1.49], 0.06, 0.06, 1, 1, 0.0),
        ],
    );
    tube(
        &mut m,
        skin,
        &[
            ([0.0, 0.0, 1.46], 0.055, 0.055, 1, 2, 0.0),
            ([0.01, 0.0, 1.56], 0.05, 0.052, 1, 2, 0.8),
        ],
    );
    tube(
        &mut m,
        skin,
        &ellipsoid([0.02, 0.0, 1.65], 0.073, 0.092, 0.115, 2, 0.0),
    );
    tube(
        &mut m,
        skin,
        &ellipsoid([0.115, 0.0, 1.635], 0.014, 0.018, 0.024, 2, 0.0),
    );
    tube(
        &mut m,
        hair,
        &ellipsoid([-0.008, 0.0, 1.672], 0.082, 0.098, 0.112, 2, 0.42),
    );
    for (s, up_arm, low_arm, up_leg, low_leg) in [(1.0f32, 3, 4, 7, 8), (-1.0, 5, 6, 9, 10)] {
        let y = |y: f32| s * y;
        tube(
            &mut m,
            shirt,
            &[
                ([0.0, y(0.165), 1.45], 0.03, 0.03, up_arm, low_arm, 0.0),
                ([0.0, y(0.19), 1.42], 0.052, 0.058, up_arm, low_arm, 0.0),
                ([0.0, y(0.205), 1.3], 0.05, 0.054, up_arm, low_arm, 0.0),
                ([0.0, y(0.215), 1.18], 0.044, 0.046, up_arm, low_arm, 0.2),
            ],
        );
        tube(
            &mut m,
            skin,
            &[
                ([0.0, y(0.214), 1.2], 0.036, 0.038, up_arm, low_arm, 0.2),
                ([0.0, y(0.22), 1.12], 0.034, 0.036, up_arm, low_arm, 0.6),
                ([0.0, y(0.222), 1.04], 0.033, 0.035, low_arm, low_arm, 0.0),
                ([0.0, y(0.225), 0.9], 0.024, 0.026, low_arm, low_arm, 0.0),
                ([0.0, y(0.225), 0.84], 0.02, 0.042, low_arm, low_arm, 0.0),
                ([0.0, y(0.222), 0.74], 0.012, 0.028, low_arm, low_arm, 0.0),
            ],
        );
        tube(
            &mut m,
            pants,
            &[
                ([0.0, y(0.075), 0.98], 0.085, 0.11, 0, up_leg, 0.3),
                ([0.0, y(0.085), 0.86], 0.088, 0.1, up_leg, up_leg, 0.0),
                ([0.0, y(0.095), 0.65], 0.07, 0.08, up_leg, up_leg, 0.0),
                ([0.0, y(0.1), 0.5], 0.056, 0.062, up_leg, low_leg, 0.5),
                ([0.0, y(0.1), 0.35], 0.054, 0.06, low_leg, low_leg, 0.0),
                ([0.0, y(0.1), 0.08], 0.05, 0.056, low_leg, low_leg, 0.0),
            ],
        );
        tube(
            &mut m,
            shoe,
            &[
                ([0.045, y(0.1), 0.0], 0.046, 0.125, low_leg, low_leg, 0.0),
                ([0.045, y(0.1), 0.04], 0.048, 0.128, low_leg, low_leg, 0.0),
                ([0.03, y(0.1), 0.075], 0.042, 0.095, low_leg, low_leg, 0.0),
                ([0.0, y(0.1), 0.1], 0.036, 0.045, low_leg, low_leg, 0.0),
            ],
        );
    }
    m.smooth_normals();
    let belly = m
        .positions
        .iter()
        .map(|p| {
            let w = (-((p.z - 1.08) / 0.16).powi(2)).exp() * f32::from(p.y.abs() < 0.18);
            v(p.x.max(0.0) * 1.1, p.y * 0.35, 0.0) * w
        })
        .collect();
    m.skin = Some(Skin {
        joints,
        weights,
        morphs: vec![Morph {
            positions: belly,
            normals: Vec::new(),
        }],
    });
    m
}

/// Material balls: rough to smooth, then special shading.
fn spheres(up: &Uploader) -> MeshData {
    let mut m = MeshData::new();
    let mut row = |y: f32, z: f32, mats: &[Material]| {
        for (i, mat) in mats.iter().enumerate() {
            let id = up.add_material(mat);
            let c = v(0.0, y + i as f32 * 0.85, z);
            m.sphere(id, c, 0.38, 48);
        }
    };
    let steps = [0.05, 0.2, 0.4, 0.6, 0.9];
    row(
        -1.7,
        0.5,
        &steps.map(|r| Material::metal([0.9, 0.7, 0.4], r)),
    );
    row(
        -1.7,
        1.35,
        &steps.map(|r| Material::plain(srgb(0x2f6aa0), r)),
    );
    let object = |s| Material::surface(s).mapped(Mapping::Object);
    row(
        -1.7,
        2.2,
        &[
            Material::car_paint(srgb(0xb3202c)),
            Material {
                shading: Shading::CarPaint { flake: 0.6 },
                ..Material::car_paint(srgb(0x4a5a68))
            },
            object(Surface::BrickRed),
            object(Surface::MetalTread),
            object(Surface::Rock),
        ],
    );
    row(
        -1.7,
        3.05,
        &[
            object(Surface::WoodPlanks),
            object(Surface::Gravel),
            object(Surface::MetalRusty),
            object(Surface::Fabric),
            object(Surface::Granite),
        ],
    );
    m
}
