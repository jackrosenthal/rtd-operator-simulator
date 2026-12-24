//! Renders buildings, stations, trees, and furniture from a driver's seat at
//! known places, without a window.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Parser;
use glam::{DVec2, DVec3, Vec2, Vec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::pack;
use rtd_core::world::{
    LaneKind, Prop, PropKind, RailGraph, RoadClass, RoadGraph, TERRAIN_CELLS, Tile,
};
use rtd_procgen::clocks::Clock;
use rtd_procgen::facades::Detail;
use rtd_procgen::kit::Builder;
use rtd_procgen::landmarks::{self, Status};
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Furniture, Library, Mount, TurnSign, turn_sign};
use rtd_procgen::stations::Service;
use rtd_procgen::streets::Streets;
use rtd_procgen::{Placed, TileInput, buildings, ground, lamplight, paint::GroundMaterials};
use rtd_render::*;
use rtd_world::surface::SurfaceBuilder;
use serde::Deserialize;

#[derive(Parser)]
struct Args {
    /// Data directory that holds `pack/`.
    #[arg(long, default_value_os_t = pack::data_dir())]
    data: PathBuf,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    /// Hours after midnight, local time, or `day`, `dusk`, and `night`.
    #[arg(long, value_delimiter = ',', default_value = "day")]
    times: Vec<String>,
    /// Month and day.
    #[arg(long, default_value = "6-21")]
    date: String,
    /// Tiles loaded around the camera, in each direction.
    #[arg(long, default_value_t = 2)]
    reach: i32,
    /// At least 4, which let the exposure settle.
    #[arg(long, default_value_t = 6)]
    frames: u32,
    /// Width of the picture; the height follows.
    #[arg(long, default_value_t = 960)]
    width: u32,
    /// Wet ground after rain, 0 to 1.
    #[arg(long, default_value_t = 0.0)]
    wet: f32,
    /// Settled snow, 0 to 1, under an overcast sky.
    #[arg(long, default_value_t = 0.0)]
    snow: f32,
    /// Leave the bus's low beams off after dark.
    #[arg(long)]
    unlit: bool,
    /// Degrees to turn the view to the right, e.g., to face the shops.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    turn: f64,
    /// Meters before the camera left out, e.g., for a photographer indoors.
    #[arg(long, default_value_t = 0.05)]
    near: f32,
    /// low, medium, high, or ultra.
    #[arg(long, default_value = "high", value_parser = quality)]
    quality: Quality,
    /// TOML file with operator turn signs to fasten to the closest stop signs:
    /// `[[sign]]` tables with `at` in world meters, `mount`, and `panels`.
    #[arg(long)]
    signs: Option<PathBuf>,
    /// Appended to file names.
    #[arg(long, default_value = "")]
    tag: String,
    /// `all`, places from the list in the source, or `lat,lon,heading[,height[,pitch,fov]]`
    /// in degrees, with the heading from north.  `@x,y,...` counts in world meters.
    /// Heights over 1000 are elevations.
    #[arg(allow_hyphen_values = true)]
    places: Vec<String>,
}

/// Name, latitude and longitude, compass heading, and eye height.
///
/// Places up to `VIEWS` review the city as a whole.  Heights of 2.4 m are a
/// bus driver's: the camera moves to the right lane, 28 m before the corner.
/// Other heights stand at the spot.
const PLACES: &[(&str, f64, f64, f64, f64)] = &[
    ("colfax-broadway", 39.74008, -104.98740, 270.0, 2.4),
    ("colfax-downing", 39.74008, -104.97340, 90.0, 2.4),
    ("federal-alameda", 39.71115, -105.02510, 0.0, 2.4),
    ("broadway-denver", 39.71790, -104.98755, 180.0, 2.4),
    ("16th-street", 39.74650, -104.99370, 135.0, 2.4),
    ("union-station", 39.75265, -104.99905, 315.0, 2.0),
    ("train-hall", 39.75375, -105.00110, 40.0, 2.9),
    ("civic-center", 39.74062, -104.98760, 0.0, 2.4),
    ("boulder-station", 40.01640, -105.27635, 340.0, 2.4),
    ("boulder-broadway", 40.01686, -105.27964, 340.0, 2.4),
    ("table-mesa", 39.98640, -105.23320, 300.0, 2.4),
    ("aurora-street", 39.68800, -104.82200, 90.0, 2.4),
    ("boulder-canyon", 40.01360, -105.31200, 260.0, 2.4),
    ("airport", 39.84700, -104.67380, 0.0, 2.4),
    ("rail-platform", 39.70125, -104.99010, 345.0, 2.6),
    ("capitol-hill", 39.73370, -104.97529, 0.0, 2.4),
    // Close-ups.
    ("downtown", 39.74613, -104.99099, 315.0, 2.4),
    ("lodo", 39.74963, -105.00035, 45.0, 2.4),
    ("east-colfax", 39.74020, -104.94192, 90.0, 2.4),
    ("aurora-colfax", 39.74020, -104.86900, 90.0, 2.4),
    ("prewar", 39.72561, -104.95887, 0.0, 2.4),
    ("cherry-creek", 39.71827, -104.95920, 90.0, 2.4),
    ("five-points", 39.75481, -104.97805, 45.0, 2.4),
    ("campus", 40.00735, -105.27495, 150.0, 2.4),
    ("28th", 40.01463, -105.25844, 0.0, 2.4),
];
const VIEWS: usize = 16;

#[derive(Default, Deserialize)]
struct Signs {
    sign: Vec<Placement>,
}

#[derive(Deserialize)]
struct Placement {
    at: Vec2,
    mount: Mount,
    #[serde(flatten)]
    sign: TurnSign,
}

struct World {
    signs: Vec<Placement>,
    data: PathBuf,
    roads: Arc<RoadGraph>,
    rails: Arc<RailGraph>,
    surfaces: SurfaceBuilder,
    streets: Streets,
    service: Service,
    paint: GroundMaterials,
    landmarks: landmarks::Materials,
    library: Library,
    tiles: HashMap<TileId, Tile>,
}

fn quality(text: &str) -> Result<Quality, String> {
    Ok(match text {
        "low" => Quality::Low,
        "medium" => Quality::Medium,
        "high" => Quality::High,
        "ultra" => Quality::Ultra,
        _ => return Err("expected low, medium, high, or ultra".to_owned()),
    })
}

fn main() -> Result<()> {
    let args = Args::parse();
    let start = Instant::now();
    let settings = Settings::new(args.quality);
    let mut renderer = Renderer::new(Gpu::headless()?, settings.clone());
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&args.data.join("pack/roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&args.data.join("pack/rails.bin"))?);
    let network: rtd_core::network::Network = pack::load(&args.data.join("pack/network.bin"))?;
    let ridership = pack::load(&args.data.join("pack/ridership.bin")).ok();
    let horizon = Arc::new(pack::load(&args.data.join("pack/horizon.bin"))?);
    let palette = Palette::new(renderer.uploader());
    let materials = landmarks::Materials::new(renderer.uploader(), &palette);
    let signs: Signs = match &args.signs {
        Some(path) => toml::from_str(&std::fs::read_to_string(path)?)?,
        None => Signs::default(),
    };
    let mut world = World {
        signs: signs.sign,
        service: Service::new(&network, ridership.as_ref()),
        paint: GroundMaterials::new(renderer.uploader()),
        landmarks: materials,
        streets: Streets::new(&roads, &rails),
        library: Library::new(palette, day_of_year(&args.date)?).thinned(&settings),
        surfaces: SurfaceBuilder::new(roads.clone(), rails.clone())
            .with_horizon(horizon)
            .with_stored(&args.data),
        rails,
        roads,
        data: args.data.clone(),
        tiles: HashMap::new(),
    };
    let capture = Capture::new(renderer.gpu(), args.width, args.width * 9 / 16);
    println!("loaded in {:.1?}", start.elapsed());
    let all = || PLACES[..VIEWS].iter().map(|p| p.0.to_owned()).collect();
    let places: Vec<String> = if args.places == ["all"] {
        all()
    } else {
        args.places.clone()
    };
    for place in &places {
        let (name, eye, heading) = locate(&mut world, place)?;
        let (pitch, fov) = lens(place);
        let mut scene = Scene::new();
        if args.wet > 0.0 {
            scene.environment.weather.wetness = args.wet;
        }
        if args.snow > 0.0 {
            scene.environment.weather = Weather {
                clouds: 0.9,
                visibility: 20_000.0,
                snow_cover: args.snow,
                ..Weather::clear()
            };
        }
        let start = Instant::now();
        let place = populate(&mut world, &mut scene, eye.truncate(), args.reach)?;
        println!("built in {:.1?}", start.elapsed());
        let ahead = DVec3::new(heading.sin(), heading.cos(), 0.0);
        let look = heading + args.turn.to_radians();
        let dir = DVec3::new(look.sin(), look.cos(), pitch.to_radians().tan());
        let camera = Camera {
            fov_y: fov.to_radians() as f32,
            near: args.near,
            ..Camera::look_at(eye, eye + dir)
        };
        scene.environment.city_glow = buildings::district::city_glow(eye.truncate().as_vec2());
        renderer.flush_uploads();
        for time in &args.times {
            let start = Instant::now();
            let minute = set_time(&mut scene, &args.date, time)?;
            let hands: Vec<_> = place
                .clocks
                .iter()
                .map(|c| {
                    let mesh = renderer
                        .uploader()
                        .upload_lods(&[c.lod(&world.library.palette, minute)]);
                    (
                        scene.add(Instance::new(mesh, Transform::at(c.origin))),
                        mesh,
                    )
                })
                .collect();
            let dark = scene.environment.celestial().sun.z < -0.02;
            for &l in &place.lamps {
                scene.instance_mut(l).emissive = dark as u8 as f32;
            }
            let mut lit = Vec::new();
            if dark {
                lit.extend(place.lights.iter().map(|l| scene.add_light(*l)));
                if !args.unlit {
                    lit.extend(low_beams(eye, ahead).map(|l| scene.add_light(l)));
                }
            }
            scene.cut();
            // Long steps let the exposure settle.
            for i in 0..args.frames {
                let dt = if i < 3 { 2.0 } else { 1.0 / 60.0 };
                renderer.render(&mut scene, &camera, dt, capture.target(), |_| {});
            }
            for l in lit {
                scene.remove_light(l);
            }
            for (instance, mesh) in hands {
                scene.remove(instance);
                renderer.uploader().free_mesh(mesh);
            }
            let file = args.out.join(format!("{name}-{time}{}.png", args.tag));
            capture.save_png(renderer.gpu(), &file)?;
            let s = renderer.stats();
            println!(
                "{name} {time}: {} instances, {} draws, {:.2} M triangles, {} lights, {} MB, {:.0?}",
                s.instances,
                s.draws,
                s.triangles as f64 / 1e6,
                s.lights,
                s.scene_bytes >> 20,
                start.elapsed(),
            );
        }
        for h in place.meshes {
            renderer.uploader().free_mesh(h);
        }
    }
    Ok(())
}

/// Sets the hour, or finds the moment in the evening when the sun reaches the
/// height that a name stands for.  Returns the minute of the day.
fn set_time(scene: &mut Scene, date: &str, time: &str) -> Result<u32> {
    let (month, day) = date.split_once('-').context("date is month-day")?;
    let (month, day): (u32, u32) = (month.parse()?, day.parse()?);
    let offset = if (3..11).contains(&month) { 6.0 } else { 7.0 };
    let e = &mut scene.environment;
    let mut at = |hour: f64| {
        e.unix_time = utc(2026, month, day, hour + offset);
        e.celestial().sun.z.asin().to_degrees()
    };
    let minute = |hour: f64| (hour * 60.0) as u32;
    let altitude = match time {
        "day" => {
            at(11.0);
            return Ok(11 * 60);
        }
        "dusk" => -4.0,
        "night" => -20.0,
        hour => {
            let hour = hour.parse().context("times are hours or names")?;
            at(hour);
            return Ok(minute(hour));
        }
    };
    let mut hour = 14.0;
    while at(hour) > altitude {
        hour += 0.02;
    }
    Ok(minute(hour))
}

/// A bus's headlights, 1.5 m below the driver's eyes.
fn low_beams(eye: DVec3, dir: DVec3) -> [Light; 2] {
    let side = dir.cross(DVec3::Z).normalize();
    [-0.95, 0.95].map(|s| {
        let at = eye + dir * 1.2 + side * (s + 0.6) - DVec3::Z * 1.5;
        let aim = (dir - DVec3::Z * 0.045).as_vec3().normalize();
        let light = Light::spot(at, aim, kelvin(5000.0), 11_000.0, 110.0, 0.12, 0.85);
        Light {
            shadows: true,
            ..light
        }
    })
}

/// Point in the right lane of the street that runs closest to `along`.
fn lane(world: &World, p: Vec2, along: Vec2) -> Option<(Vec2, Vec2)> {
    let drivable = |c| c <= RoadClass::Residential || c == RoadClass::Busway;
    let grid = |i: i32| Vec2::new((i % 25 - 12) as f32, (i / 25 - 12) as f32) * 10.0;
    let hit = [1.0, 4.0]
        .into_iter()
        .flat_map(|k| (0..625).map(move |i| grid(i) * k))
        .filter_map(|q| world.streets.nearest(p + q, 12.0, drivable))
        .filter(|h| h.dir.dot(along).abs() > 0.9)
        .min_by(|a, b| a.point.distance(p).total_cmp(&b.point.distance(p)))?;
    let e = &world.roads.edges[hit.edge.ix()];
    let forward = hit.dir.dot(along) > 0.0;
    let dir = if forward { hit.dir } else { -hit.dir };
    let sign = if forward { 1.0 } else { -1.0 };
    let offset = (0..e.lanes.len())
        .filter(|&i| {
            let kind = e.lanes[i].kind;
            e.lanes[i].forward == forward && matches!(kind, LaneKind::Drive | LaneKind::Bus)
        })
        .map(|i| e.lane_offset(i) * sign)
        .fold(0.0, f32::max);
    Some((hit.point - dir.perp() * offset, dir))
}

fn day_of_year(date: &str) -> Result<u32> {
    let (month, day) = date.split_once('-').context("date is month-day")?;
    let (month, day): (usize, u32) = (month.parse()?, day.parse()?);
    let before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    Ok(before[month - 1] + day)
}

fn locate(world: &mut World, place: &str) -> Result<(String, DVec3, f64)> {
    let (name, lat, lon, heading, up) = match PLACES.iter().find(|p| p.0 == place) {
        Some(p) => (p.0.to_owned(), p.1, p.2, p.3, p.4),
        None => {
            let world = place.strip_prefix('@');
            let list = world.unwrap_or(place).split(',');
            let mut v: Vec<f64> = list.filter_map(|s| s.parse().ok()).collect();
            if world.is_some() && v.len() > 2 {
                (v[0], v[1]) = geo::unproject(DVec2::new(v[0], v[1]));
            }
            let [lat, lon, heading, rest @ ..] = &v[..] else {
                bail!("unknown place {place}");
            };
            let name = place.replace(',', "_");
            (
                name,
                *lat,
                *lon,
                *heading,
                rest.first().copied().unwrap_or(2.4),
            )
        }
    };
    let mut p = geo::project(lat, lon);
    let mut heading = heading.to_radians();
    if up == 2.4 {
        let along = DVec2::new(heading.sin(), heading.cos());
        let back = (p - along * 28.0).as_vec2();
        if let Some(d) = lane(world, back, along.as_vec2()) {
            p = d.0.as_dvec2();
            heading = (d.1.x as f64).atan2(d.1.y as f64);
        }
    }
    let tile = world.tile(TileId::containing(p))?;
    let z = if up > 1000.0 {
        0.0
    } else {
        height(tile, p.as_vec2()) as f64
    };
    Ok((name, p.extend(z + up), heading))
}

/// Pitch and vertical field of view in degrees.
fn lens(place: &str) -> (f64, f64) {
    let v: Vec<f64> = place.split(',').skip(4).flat_map(str::parse).collect();
    let [pitch, fov] = v[..] else {
        return (0.6, 55.0);
    };
    (pitch, fov)
}

impl World {
    fn tile(&mut self, id: TileId) -> Result<&Tile> {
        if !self.tiles.contains_key(&id) {
            let t = pack::load(&pack::tile_path(&self.data, id))?;
            self.tiles.insert(id, t);
        }
        Ok(&self.tiles[&id])
    }
}

struct Populated {
    meshes: Vec<MeshHandle>,
    lamps: Vec<InstanceId>,
    /// Lit after dark.
    lights: Vec<Light>,
    clocks: Vec<Clock>,
}

fn populate(world: &mut World, scene: &mut Scene, center: DVec2, reach: i32) -> Result<Populated> {
    let mid = TileId::containing(center);
    let ids: Vec<TileId> = (-reach..=reach)
        .flat_map(|x| (-reach..=reach).map(move |y| (x, y)))
        .map(|(x, y)| TileId {
            x: mid.x + x,
            y: mid.y + y,
        })
        .filter(|id| world.tile(*id).is_ok())
        .collect();
    let world = &*world;
    let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build()?;
    let built: Vec<_> =
        pool.install(|| ids.par_iter().map(|id| build(world, *id, center)).collect());
    let up = world.library.palette.uploader();
    let (mut handles, mut lamps) = (Vec::new(), Vec::new());
    let (mut lights, mut clocks) = (Vec::new(), Vec::new());
    let (mut bytes, mut own, mut worst) = (0, 0, Vec::new());
    for (id, (placed, furniture, took)) in ids.iter().zip(built) {
        worst.push((took, *id));
        let instances = furniture.populate(scene);
        lamps.extend(furniture.lamps.iter().map(|&l| instances[l]));
        lights.extend(furniture.lights);
        clocks.extend(furniture.clocks);
        for l in &furniture.always {
            scene.add_light(*l);
        }
        for p in placed.iter().chain(&furniture.meshes) {
            for l in &p.lods {
                bytes += l.mesh.positions.len() * 36 + l.mesh.indices.len() * 4;
            }
            own += p.lods[0].mesh.indices.len() / 3;
            let mesh = up.upload_lods(&p.lods);
            handles.push(mesh);
            scene.add(Instance {
                cast_shadows: p.cast_shadows,
                ..Instance::new(mesh, Transform::at(p.origin))
            });
        }
    }
    for s in &world.signs {
        let Some((at, heading)) = post(world, s) else {
            continue;
        };
        println!("turn sign at {:.1},{:.1}, faces {heading:.2}", at.x, at.y);
        let detail = [(true, 0.03), (false, 0.0)].map(|(fine, screen_size)| {
            let mut b = Builder::new();
            let palette = &world.library.palette;
            turn_sign(&mut b, palette, Vec3::ZERO, heading, s.mount, &s.sign, fine);
            Lod {
                mesh: b.finish(),
                screen_size,
            }
        });
        let mesh = up.upload_lods(&detail);
        handles.push(mesh);
        scene.add(Instance::new(mesh, Transform::at(at)));
    }
    let seen: Vec<_> = landmarks::entries()
        .iter()
        .filter(|e| {
            let d = e.plan().distance(center);
            e.status == Status::Modeled && e.height as f64 > d * 0.004
        })
        .collect();
    let ground = |p: DVec2| {
        let tile = world.tiles.get(&TileId::containing(p))?;
        Some(height(tile, p.as_vec2()))
    };
    let palette = &world.library.palette;
    let models: Vec<_> = pool.install(|| {
        seen.par_iter()
            .map(|e| {
                landmarks::build(
                    e,
                    palette,
                    &world.landmarks,
                    world.library.day,
                    &world.streets,
                    ground,
                )
            })
            .collect()
    });
    for b in models {
        for piece in &b.pieces {
            let mesh = up.upload_lods(piece);
            handles.push(mesh);
            scene.add(Instance::new(mesh, Transform::at(b.origin)));
        }
        clocks.extend(b.clocks);
        if b.origin.truncate().distance(center) < 1500.0 {
            lights.extend(b.lights);
        }
    }
    worst.sort_by_key(|w| w.0.iter().sum::<Duration>());
    for (took, id) in worst.iter().rev().take(2) {
        println!(
            "{id:?}: buildings {:.0?}, furniture {:.0?}, ground {:.0?}",
            took[0], took[1], took[2]
        );
    }
    println!(
        "{} MB and {:.2} M triangles of tile meshes",
        bytes >> 20,
        own as f64 / 1e6
    );
    Ok(Populated {
        meshes: handles,
        lamps,
        lights,
        clocks,
    })
}

/// Foot and heading of the post closest to a turn sign.
fn post(world: &World, s: &Placement) -> Option<(DVec3, f32)> {
    let tile = world.tiles.get(&TileId::containing(s.at.as_dvec2()))?;
    let at = |p: &Prop| Vec2::new(p.pos[0], p.pos[1]);
    let p = tile
        .props
        .iter()
        .filter(|p| match s.mount {
            Mount::Stop => matches!(p.kind, PropKind::BusStopSign { .. }),
            Mount::Traffic => p.kind == PropKind::StopSign,
        })
        .min_by(|a, b| at(a).distance(s.at).total_cmp(&at(b).distance(s.at)))?;
    let q = at(p).as_dvec2();
    let near = p.pos[2] as f64;
    let ground = world.surfaces.build(tile).at(q, near, 2.5);
    Some((q.extend(ground.map_or(near, |h| h.z)), p.heading))
}

type Built = (Vec<Placed>, Furniture, [Duration; 3]);

fn build(world: &World, id: TileId, center: DVec2) -> Built {
    let tile = &world.tiles[&id];
    let surface = world.surfaces.build(tile);
    let input = TileInput {
        tile,
        roads: &world.roads,
        rails: &world.rails,
        surface: &surface,
    };
    // Tiles that reach within the near distance of the camera.
    let lo = id.origin() - buildings::NEAR as f64;
    let hi = id.origin() + TILE_SIZE + buildings::NEAR as f64;
    let close = center.cmpge(lo).all() && center.cmple(hi).all();
    let finest = if close { Detail::Near } else { Detail::Middle };
    let start = cpu();
    let built = buildings::build(&world.library.palette, &world.streets, &input, finest);
    let a = cpu() - start;
    let mut furniture = props::build(
        &world.library,
        &world.streets,
        &world.service,
        &input,
        finest,
    );
    let b = cpu() - start;
    furniture.lights.extend(built.lights);
    furniture.always.extend(built.always);
    lamplight::fix(&input, &mut furniture.lights);
    let mut placed = built.meshes;
    placed.extend(ground::build(&input, &world.surfaces, &world.paint, finest));
    (placed, furniture, [a, b - a, cpu() - start - b])
}

/// Time that this thread spent running, which holds up on a busy machine.
fn cpu() -> Duration {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    let ns = stat.split(' ').next().and_then(|s| s.parse().ok());
    Duration::from_nanos(ns.unwrap_or(0))
}

fn height(tile: &Tile, p: Vec2) -> f32 {
    let q = (p - tile.id.origin().as_vec2()) / (TILE_SIZE as f32 / TERRAIN_CELLS as f32);
    let (i, j) = (q.x as usize, q.y as usize);
    tile.terrain[j.min(TERRAIN_CELLS) * (TERRAIN_CELLS + 1) + i.min(TERRAIN_CELLS)]
}
