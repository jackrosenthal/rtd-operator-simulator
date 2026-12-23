//! Renders buildings, stations, trees, and furniture from a driver's seat at
//! known places, without a window.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Parser;
use glam::{DVec2, DVec3, Vec2};
use rayon::prelude::*;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::pack;
use rtd_core::world::{LaneKind, RailGraph, RoadClass, RoadGraph, TERRAIN_CELLS, Tile};
use rtd_procgen::facades::Detail;
use rtd_procgen::landmarks::{self, Status};
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Furniture, Library};
use rtd_procgen::stations::{self, Service};
use rtd_procgen::streets::Streets;
use rtd_procgen::{Placed, TileInput, buildings, ground, kit, paint::GroundMaterials};
use rtd_render::*;
use rtd_world::surface::SurfaceBuilder;

#[derive(Parser)]
struct Args {
    /// Data directory that holds `pack/`.
    #[arg(long, default_value_os_t = pack::data_dir())]
    data: PathBuf,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    /// Hours after midnight, local time.
    #[arg(long, default_value_t = 11.0)]
    hour: f64,
    /// Month and day.
    #[arg(long, default_value = "6-21")]
    date: String,
    /// Tiles loaded around the camera, in each direction.
    #[arg(long, default_value_t = 2)]
    reach: i32,
    #[arg(long, default_value_t = 5)]
    frames: u32,
    /// Width of the picture; the height follows.
    #[arg(long, default_value_t = 960)]
    width: u32,
    /// Places from the list in the source, or `lat,lon,heading[,height]` with
    /// the heading in compass degrees.  `@x,y,...` counts in world meters.
    #[arg(allow_hyphen_values = true)]
    places: Vec<String>,
}

/// Name, latitude and longitude of a corner, compass heading, and eye height.
/// The camera waits 28 m before the corner, in the right lane.
const PLACES: &[(&str, f64, f64, f64, f64)] = &[
    ("colfax-broadway", 39.74008, -104.98740, 270.0, 2.4),
    ("16th-lawrence", 39.74890, -104.99655, 135.0, 2.4),
    ("downtown", 39.74613, -104.99099, 315.0, 2.4),
    ("lodo", 39.74963, -105.00035, 45.0, 2.4),
    ("wynkoop", 39.75284, -104.99973, 135.0, 2.4),
    ("east-colfax", 39.74020, -104.94192, 90.0, 2.4),
    ("capitol-hill", 39.73370, -104.97529, 0.0, 2.4),
    ("prewar", 39.72561, -104.95887, 0.0, 2.4),
    ("cherry-creek", 39.71827, -104.95920, 90.0, 2.4),
    ("five-points", 39.75481, -104.97805, 45.0, 2.4),
    ("broadway-alameda", 39.71115, -104.98760, 180.0, 2.4),
    ("boulder", 40.01742, -105.27702, 270.0, 2.4),
    ("broadway-walnut", 40.01686, -105.27964, 340.0, 2.4),
    ("campus", 40.00735, -105.27495, 150.0, 2.4),
    ("28th", 40.01463, -105.25844, 0.0, 2.4),
    ("dia", 39.84700, -104.67380, 0.0, 2.4),
    ("downing", 39.74008, -104.97340, 90.0, 2.4),
    ("civic", 39.74062, -104.98760, 0.0, 2.4),
];

struct World {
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

fn main() -> Result<()> {
    let args = Args::parse();
    let mut renderer = Renderer::new(Gpu::headless()?, Settings::new(Quality::High));
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&args.data.join("pack/roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&args.data.join("pack/rails.bin"))?);
    let network: rtd_core::network::Network = pack::load(&args.data.join("pack/network.bin"))?;
    let ridership = pack::load(&args.data.join("pack/ridership.bin")).ok();
    let horizon = Arc::new(pack::load(&args.data.join("pack/horizon.bin"))?);
    let palette = Palette::new(renderer.uploader());
    let materials = landmarks::Materials::new(renderer.uploader(), &palette);
    let mut world = World {
        service: Service::new(&network, ridership.as_ref()),
        paint: GroundMaterials::new(renderer.uploader()),
        landmarks: materials,
        streets: Streets::new(&roads, &rails),
        library: Library::new(palette, day_of_year(&args.date)?),
        surfaces: SurfaceBuilder::new(roads.clone(), rails.clone()).with_horizon(horizon),
        rails,
        roads,
        data: args.data.clone(),
        tiles: HashMap::new(),
    };
    let capture = Capture::new(renderer.gpu(), args.width, args.width * 9 / 16);
    for place in &args.places {
        let (name, eye, heading) = locate(&mut world, place)?;
        let mut scene = Scene::new();
        let (month, day) = args.date.split_once('-').context("date is month-day")?;
        let (month, day): (u32, u32) = (month.parse()?, day.parse()?);
        let summer = (3..11).contains(&month);
        let utc_hour = args.hour + if summer { 6.0 } else { 7.0 };
        scene.environment.unix_time = utc(2026, month, day, utc_hour);
        let handles = populate(
            &mut world,
            &mut scene,
            eye.truncate(),
            args.reach,
            !(7.0..18.0).contains(&args.hour),
        )?;
        let dir = DVec3::new(heading.sin(), heading.cos(), 0.01);
        let camera = Camera::look_at(eye, eye + dir);
        renderer.flush_uploads();
        // A few frames settle temporal effects and exposure.
        for _ in 0..args.frames {
            renderer.render(&mut scene, &camera, 1.0 / 60.0, capture.target(), |_| {});
        }
        let file = args.out.join(format!("{name}-{:02.0}.png", args.hour));
        capture.save_png(renderer.gpu(), &file)?;
        let s = renderer.stats();
        println!(
            "{name}: {} instances, {} draws, {:.2} M triangles",
            s.instances,
            s.draws,
            s.triangles as f64 / 1e6,
        );
        for h in handles {
            renderer.uploader().free_mesh(h);
        }
    }
    Ok(())
}

/// Point in the right lane of the street that runs closest to `along`.
fn lane(world: &World, p: Vec2, along: Vec2) -> Option<(Vec2, Vec2)> {
    let hit = (0..12)
        .filter_map(|i| {
            let q = p + along.perp() * (i as f32 - 6.0) * 4.0;
            world
                .streets
                .nearest(q, 12.0, |c| c <= RoadClass::Residential)
        })
        .filter(|h| h.dir.dot(along).abs() > 0.9)
        .min_by(|a, b| a.point.distance(p).total_cmp(&b.point.distance(p)))?;
    let e = &world.roads.edges[hit.edge.ix()];
    let forward = hit.dir.dot(along) > 0.0;
    let dir = if forward { hit.dir } else { -hit.dir };
    let sign = if forward { 1.0 } else { -1.0 };
    let offset = (0..e.lanes.len())
        .filter(|&i| e.lanes[i].forward == forward && e.lanes[i].kind == LaneKind::Drive)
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
    if name == place {
        let along = DVec2::new(heading.sin(), heading.cos());
        let back = (p - along * 28.0).as_vec2();
        if let Some(d) = lane(world, back, along.as_vec2()) {
            p = d.0.as_dvec2();
            heading = (d.1.x as f64).atan2(d.1.y as f64);
        }
    }
    let tile = world.tile(TileId::containing(p))?;
    let z = height(tile, p.as_vec2());
    Ok((name, p.extend(z as f64 + up), heading))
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

fn populate(
    world: &mut World,
    scene: &mut Scene,
    center: DVec2,
    reach: i32,
    night: bool,
) -> Result<Vec<MeshHandle>> {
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
    let mut handles = Vec::new();
    let (mut bytes, mut own, mut worst) = (0, 0, Vec::new());
    for (id, (placed, furniture, took)) in ids.iter().zip(built) {
        worst.push((took, *id));
        let instances = furniture.populate(scene);
        for &l in &furniture.lamps {
            scene.instance_mut(instances[l]).emissive = if night { 1.0 } else { 0.0 };
        }
        let dark = if night { &furniture.lights[..] } else { &[] };
        for l in furniture.always.iter().chain(dark) {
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
            .map(|e| landmarks::build(e, palette, &world.landmarks, ground))
            .collect()
    });
    for b in models {
        let mesh = up.upload_lods(&b.lods);
        handles.push(mesh);
        scene.add(Instance::new(mesh, Transform::at(b.origin)));
        if night && b.origin.truncate().distance(center) < 1500.0 {
            for l in b.lights {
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
    Ok(handles)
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
    let mut placed = buildings::build(
        &world.library.palette,
        &world.streets,
        &input,
        finest,
        &|b| {
            let ring: Vec<Vec2> = b.footprint.outer.iter().map(|&p| p.into()).collect();
            stations::replaces(tile, b) || landmarks::replaces(kit::centroid(&ring).as_dvec2())
        },
    );
    let a = cpu() - start;
    let furniture = props::build(
        &world.library,
        &world.streets,
        &world.service,
        &input,
        finest,
    );
    let b = cpu() - start;
    placed.extend(ground::build(&input, &world.surfaces, &world.paint));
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
