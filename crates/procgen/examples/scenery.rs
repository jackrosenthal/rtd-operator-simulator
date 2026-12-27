//! Renders buildings, stations, trees, and furniture from a driver's seat at
//! known places, without a window.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Parser;
use glam::{DVec2, DVec3, Vec2};
use rayon::prelude::*;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::network::{Stop, StopIx};
use rtd_core::pack::{self, DataArgs};
use rtd_core::time::ServiceTime;
use rtd_core::world::{Horizon, LaneKind, RailGraph, RoadClass, RoadGraph, Tile};
use rtd_procgen::boards::{Boards, Departure, STATIONS};
use rtd_procgen::clocks::Clock;
use rtd_procgen::facades::Detail;
use rtd_procgen::horizon::{Backdrop, Budget, Dress, SnowLine};
use rtd_procgen::landmarks::{self, Status};
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Furniture, Library};
use rtd_procgen::stations::Service;
use rtd_procgen::streets::Streets;
use rtd_procgen::{Placed, TileInput, buildings, ground, lamplight, paint::GroundMaterials};
use rtd_render::*;
use rtd_schedule::Schedule;
use rtd_world::surface::{SurfaceBuilder, TileSurface};

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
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
    /// Blue sky over the snow.
    #[arg(long)]
    clear: bool,
    /// Kilometers that one can see, in place of the weather's.
    #[arg(long)]
    visibility: Option<f32>,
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

struct World {
    data: PathBuf,
    roads: Arc<RoadGraph>,
    rails: Arc<RailGraph>,
    surfaces: SurfaceBuilder,
    backdrop: Arc<Backdrop>,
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
    let mut renderer = Renderer::new(Gpu::headless(&args.gpu)?, settings.clone(), &args.data.dir);
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&args.data.dir.join("pack/roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&args.data.dir.join("pack/rails.bin"))?);
    let schedule = Schedule::load(&args.data.dir)?;
    let mut service = Service::new(&schedule.net);
    service.limits.clone_from(&schedule.posted(&rails).signs);
    let horizon = Arc::new(pack::load::<Horizon>(
        &args.data.dir.join("pack/horizon.bin"),
    )?);
    let surfaces = SurfaceBuilder::new(roads.clone(), rails.clone())
        .with_horizon(horizon.clone())
        .with_stored(&args.data.dir);
    let palette = Palette::new(renderer.uploader());
    let materials = landmarks::Materials::new(renderer.uploader(), &palette);
    let mut world = World {
        service,
        paint: GroundMaterials::new(renderer.uploader()),
        landmarks: materials,
        streets: Streets::new(&roads, &rails),
        library: Library::new(palette, day_of_year(&args.date)?).thinned(&settings),
        backdrop: Arc::new(Backdrop::new(
            horizon,
            &surfaces,
            Budget::new(settings.lod_bias),
            renderer.uploader(),
        )),
        surfaces,
        rails,
        roads,
        data: args.data.dir.clone(),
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
                snow_cover: args.snow,
                ..Weather::clear()
            };
            if !args.clear {
                scene.environment.weather.clouds = 0.9;
                scene.environment.weather.visibility = 100_000.0;
            }
        }
        if let Some(km) = args.visibility {
            scene.environment.weather.visibility = km * 1000.0;
        }
        let start = Instant::now();
        let budget = Budget::new(settings.lod_bias);
        let mut place = populate(&mut world, &mut scene, eye, &args, budget)?;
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
            let next = match place.boards.is_empty() {
                true => Vec::new(),
                false => departures(&args.data.dir, &args.date, minute)?,
            };
            let boards = place.boards.iter();
            let boards = boards.map(|b| (b.origin, b.lod(&world.library.palette, minute, &next)));
            let hands: Vec<_> = place
                .clocks
                .iter()
                .map(|c| (c.origin, c.lod(minute)))
                .chain(boards)
                .map(|(origin, lod)| {
                    let mesh = renderer.uploader().upload_lods(&[lod]);
                    (scene.add(Instance::new(mesh, Transform::at(origin))), mesh)
                })
                .collect();
            let sun = scene.environment.celestial().sun.z;
            let dark = sun < -0.02;
            for &l in &place.lamps {
                scene.instance_mut(l).emissive = dark as u8 as f32;
            }
            for &pane in &place.daylight {
                scene.instance_mut(pane).emissive = props::daylight(sun);
            }
            let now = now(&scene, &args.date)?;
            for s in &mut place.stands {
                s.update(&mut scene, &now);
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

/// What leaves the stations with screens in the next hours of a weekday, where every
/// seventh vehicle runs late.
fn departures(data: &Path, date: &str, minute: u32) -> Result<Vec<Departure>> {
    let (month, day) = date.split_once('-').context("date is month-day")?;
    let day = Schedule::load(data)?.day(format!("2026-{month:0>2}-{day:0>2}").parse()?);
    let stops = &day.schedule.net.stops;
    let now = minute as i32 * 60;
    let (from, to) = (ServiceTime(now - 1200), ServiceTime(now + 3 * 3600));
    let mut all = Vec::new();
    for name in STATIONS {
        let station = |s: &Stop| s.is_station && s.name == name;
        let Some(place) = stops.iter().position(station) else {
            continue;
        };
        let calls = day.departures(StopIx(place as u32), from, to);
        all.extend(calls.iter().filter_map(|c| {
            let pattern = day.pattern_of(c);
            let stop = &stops[pattern.stops[c.seq as usize].stop.ix()];
            let late = match c.vehicle.0 % 7 {
                0 => 240 + 60 * (c.vehicle.0 % 11),
                _ => 0,
            };
            Departure::new(
                name,
                day.route_of(c),
                &pattern.headsign,
                stop.gate.as_deref()?,
                c.departure.0.into(),
                late.into(),
                now.into(),
            )
        }));
    }
    all.sort_by_key(Departure::wait);
    Ok(all)
}

/// What landmarks need to know about the hour that the scene shows.
fn now(scene: &Scene, date: &str) -> Result<landmarks::Now> {
    let (month, day) = date.split_once('-').context("date is month-day")?;
    let (month, day): (u32, u32) = (month.parse()?, day.parse()?);
    let offset = if (3..11).contains(&month) { 6.0 } else { 7.0 };
    let local = scene.environment.unix_time - offset * 3600.0;
    // January 1, 1970, was a Thursday.
    let weekday = ((local / 86400.0) as i64 + 3).rem_euclid(7) as u32 + 1;
    let hour = local.rem_euclid(86400.0) / 3600.0;
    Ok(landmarks::Now {
        program: landmarks::elitch_program(month, day, weekday, hour as f32),
        seconds: local.rem_euclid(86400.0),
        dark: scene.environment.celestial().sun.z < 0.03,
    })
}

/// A bus's headlights, 1.5 m below the driver's eyes.
fn low_beams(eye: DVec3, dir: DVec3) -> [Light; 2] {
    let side = dir.cross(DVec3::Z).normalize();
    [-0.95, 0.95].map(|s| {
        let at = eye + dir * 1.2 + side * (s + 0.6) - DVec3::Z * 1.5;
        let aim = dir.with_z(0.0).as_vec3().normalize();
        let light = Light::spot(at, aim, kelvin(5000.0), 22_000.0, 90.0, 0.12, 0.45);
        Light {
            shadows: false,
            pattern: Pattern::LowBeam,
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
            let mut t = pack::load(&pack::tile_path(&self.data, id))?;
            rtd_world::correct(&mut t);
            self.tiles.insert(id, t);
        }
        Ok(&self.tiles[&id])
    }
}

struct Populated {
    meshes: Vec<MeshHandle>,
    lamps: Vec<InstanceId>,
    daylight: Vec<InstanceId>,
    /// Lit after dark.
    lights: Vec<Light>,
    clocks: Vec<Clock>,
    boards: Vec<Boards>,
    /// Rides and lamps that follow opening hours.
    stands: Vec<landmarks::Stand>,
    _dress: Arc<Dress>,
}

fn populate(
    world: &mut World,
    scene: &mut Scene,
    eye: DVec3,
    args: &Args,
    budget: Budget,
) -> Result<Populated> {
    let center = eye.truncate();
    let reach = args.reach;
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
    let shown = |id: &&TileId| !world.backdrop.claims(**id);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build()?;
    let drawn: Vec<TileId> = ids.iter().filter(shown).copied().collect();
    let built: Vec<_> = pool.install(|| {
        drawn
            .par_iter()
            .map(|id| build(world, *id, center))
            .collect()
    });
    let up = world.library.palette.uploader();
    let (mut handles, mut lamps, mut daylight) = (Vec::new(), Vec::new(), Vec::new());
    let (mut lights, mut clocks) = (Vec::new(), Vec::new());
    let mut boards = Vec::new();
    let (mut bytes, mut own, mut worst) = (0, 0, Vec::new());
    for (id, (placed, furniture, took)) in drawn.iter().zip(built) {
        worst.push((took, *id));
        let instances = furniture.populate(scene);
        lamps.extend(furniture.lamps.iter().map(|&l| instances[l]));
        daylight.extend(furniture.daylight.iter().map(|&l| instances[l]));
        lights.extend(furniture.lights);
        clocks.extend(furniture.clocks);
        boards.extend(furniture.boards);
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
    let line = SnowLine {
        fresh: args.snow.min(0.9),
        ..SnowLine::typical(world.library.day)
    };
    let start = Instant::now();
    let dress = Arc::new(world.backdrop.dress(&line, false));
    let painted = start.elapsed();
    let ground = f64::from(world.backdrop.ground(center));
    let above = (eye.z - ground).max(30.0);
    let hole = ids.iter().copied().collect();
    let far = (world.backdrop).build(mid, &hole, Some(above), &dress, budget, &world.paint);
    let shape = &far.lods[0].mesh;
    println!(
        "distant land: {:.2} M triangles, {} k vertices, painted in {painted:.1?}, shaped in {:.1?}",
        shape.indices.len() as f64 / 3e6,
        shape.positions.len() / 1000,
        start.elapsed() - painted,
    );
    let mesh = up.upload_lods(&far.lods);
    handles.push(mesh);
    scene.add(Instance {
        cast_shadows: far.cast_shadows,
        ..Instance::new(mesh, Transform::at(far.origin))
    });
    let seen: Vec<_> = landmarks::entries()
        .iter()
        .filter(|e| {
            let d = e.plan().distance(center);
            e.status == Status::Modeled && e.stature() > d * 0.004
        })
        .collect();
    let beside = |id: TileId| {
        let mid = id.origin() + TILE_SIZE / 2.0;
        let near = |e: &&landmarks::Entry| e.plan().distance(mid) < TILE_SIZE * 1.2;
        seen.iter().filter(|e| e.level).any(near)
    };
    let paved: HashMap<TileId, TileSurface> = pool.install(|| {
        ids.par_iter()
            .filter(|id| beside(**id))
            .map(|id| (*id, world.surfaces.build(&world.tiles[id])))
            .collect()
    });
    let ground = |level: bool, p: DVec2| {
        let id = TileId::containing(p);
        let z = height(world.tiles.get(&id)?, p.as_vec2());
        let surface = paved.get(&id).filter(|_| level);
        let hit = surface.and_then(|s| s.below_decks(p, z.into(), 1.5));
        Some(hit.map_or(z, |h| h.z as f32))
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
                    |p| {
                        let land = || e.on_hillside().then(|| world.backdrop.land(p));
                        ground(e.level, p).or_else(land)
                    },
                )
            })
            .collect()
    });
    let mut stands = Vec::new();
    for (b, entry) in models.into_iter().zip(&seen) {
        for show in b.shows {
            let mesh = up.upload_lods(&show.lods);
            handles.push(mesh);
            stands.push(landmarks::Stand::new(scene, show, mesh, b.origin));
        }
        for piece in &b.pieces {
            let mesh = up.upload_lods(piece);
            handles.push(mesh);
            scene.add(Instance {
                cast_shadows: !entry.on_hillside(),
                ..Instance::new(mesh, Transform::at(b.origin))
            });
        }
        clocks.extend(b.clocks);
        if b.origin.truncate().distance(center) < 1500.0 {
            lights.extend(b.lights);
            for l in b.always {
                scene.add_light(l);
            }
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
        daylight,
        lights,
        clocks,
        boards,
        stands,
        _dress: dress,
    })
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
    let away = center.distance(center.clamp(id.origin(), id.origin() + TILE_SIZE)) as f32;
    let finest = match away {
        d if d < buildings::NEAR => Detail::Near,
        d if d < buildings::MIDDLE => Detail::Middle,
        _ => Detail::Far,
    };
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
    buildings::terrain(tile, p)
}
